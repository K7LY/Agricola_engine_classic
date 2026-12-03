//! Individual food needs qualify actual workers; card payments never create food.
use super::*;
use crate::action_spaces::CardActionSpaceRef;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IndividualFeedingRequirement {
    pub worker: WorkerRef,
    pub food: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClayFeedingOption {
    pub source: CardActionSpaceRef,
    pub worker: WorkerRef,
}

impl Game {
    fn bible_worker_used(&self, player: usize, worker: WorkerRef) -> bool {
        if !rounds::is_harvest_round(self.state.round) {
            return false;
        }
        self.state.trace[self.state.round_context.work_trace_start..]
            .iter()
            .any(|entry| {
                if entry.actor != player
                    || !matches!(
                        entry.space.as_str(),
                        "plow_field" | "plow_and_sow" | "grain_seeds" | "vegetable" | "day_laborer"
                    )
                {
                    return false;
                }
                match entry.stage {
                    Stage::WorkerPlaceBody => entry
                        .action_use
                        .as_ref()
                        .and_then(|fact| fact.placement)
                        .is_some_and(|fact| fact.worker == worker),
                    Stage::WorkerMoveBody => matches!(
                        worker,
                        WorkerRef::Family { index }
                            if entry.action_use.as_ref()
                                .and_then(|fact| fact.movement.as_ref())
                                .is_some_and(|fact| fact.worker == index)
                    ),
                    _ => false,
                }
            })
    }

    pub(crate) fn individual_feeding_requirements(
        &self,
        player: usize,
    ) -> Vec<IndividualFeedingRequirement> {
        let actor = &self.state.players[player];
        let modifiers = self.feeding_modifiers(player);
        let bible = modifiers.contains(&cards::Modifier::BibleFeedingDiscount);
        let fruitcake = actor.fruitcake_harvest == Some(self.state.round)
            && self
                .state
                .card_table
                .rule_source(player, CardId::Fruitcake)
                .is_some();
        let mut mature_index = 0;
        actor
            .people()
            .into_iter()
            .filter_map(|worker| {
                let base = match worker {
                    WorkerRef::Family { index } if actor.newborns.contains(&index) => 1,
                    WorkerRef::Family { .. } | WorkerRef::ReedHut => {
                        mature_index += 1;
                        cards::feeding_food_required(mature_index, 0, &modifiers)
                            - cards::feeding_food_required(mature_index - 1, 0, &modifiers)
                    }
                    WorkerRef::Guest { index } if actor.guest_workers[index].is_room_resident() => {
                        2
                    }
                    WorkerRef::Guest { .. } => return None,
                };
                Some(IndividualFeedingRequirement {
                    worker,
                    food: base.saturating_sub(
                        u32::from(bible && self.bible_worker_used(player, worker))
                            + u32::from(fruitcake && matches!(worker, WorkerRef::Family { .. })),
                    ),
                })
            })
            .collect()
    }

    pub(crate) fn hunger_wall_source(&self) -> Option<CardActionSpaceRef> {
        self.state
            .players
            .iter()
            .enumerate()
            .find_map(|(owner, _)| {
                self.state
                    .card_table
                    .active_owned(owner)
                    .ok()?
                    .contains(&CardId::HungerWall)
                    .then(|| CardActionSpaceRef {
                        owner,
                        card: CardId::HungerWall,
                        activation_event_id: self
                            .state
                            .card_table
                            .activation(CardId::HungerWall)
                            .expect("active owned card")
                            .event_id,
                    })
            })
    }

    pub(crate) fn clay_feeding_options(&self, player: usize) -> Vec<ClayFeedingOption> {
        let Some(source) = self.hunger_wall_source() else {
            return vec![];
        };
        if self.state.players[player]
            .inventory
            .get(&Good::Clay)
            .copied()
            .unwrap_or(0)
            == 0
        {
            return vec![];
        }
        self.individual_feeding_requirements(player)
            .into_iter()
            .filter(|member| member.food == 2)
            .map(|member| ClayFeedingOption {
                source,
                worker: member.worker,
            })
            .collect()
    }

    pub(crate) fn clay_feeding_actions(&self, player: usize) -> Vec<Command> {
        let required = self.feeding_required(player);
        let available = self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        self.clay_feeding_options(player)
            .into_iter()
            .flat_map(|option| {
                (0..=(required - 2).min(available)).map(move |food| Command::FeedWithClay {
                    player,
                    source: option.source,
                    worker: option.worker,
                    food,
                })
            })
            .collect()
    }

    pub(crate) fn validate_hunger_wall_payment(
        &self,
        player: usize,
        source: CardActionSpaceRef,
        worker: WorkerRef,
    ) -> Result<(), RuleError> {
        if self.hunger_wall_source() != Some(source)
            || !self
                .clay_feeding_options(player)
                .contains(&ClayFeedingOption { source, worker })
        {
            return Err(RuleError::InvalidDecision(
                "Hunger Wall requires one current two-food member and personal clay".into(),
            ));
        }
        self.validate_owned_action_source(source)
    }

    pub(crate) fn complete_hunger_wall_payment(
        &mut self,
        player: usize,
        source: CardActionSpaceRef,
        person: WorkerIdentity,
        operation: &OperationRef,
    ) -> Result<(), RuleError> {
        if self.state.phase != Phase::Feeding
            || operation.target != "goods-pay"
            || !self.state.lifecycle.iter().any(|step| {
                Some(step.event.operation.event_id) == operation.parent_event_id
                    && matches!(
                        step.effect,
                        rounds::LifecycleEffect::Feed {
                            player: feeding_player,
                            clay: Some(payment),
                            ..
                        } if feeding_player == player && payment == (source, person)
                    )
            })
        {
            return Err(RuleError::InvalidDecision(
                "Hunger Wall lost its actual family feeding operation".into(),
            ));
        }
        let worker = self
            .resolve_worker_identity(player, person)
            .ok_or_else(|| {
                RuleError::InvalidDecision("Hunger Wall feeding person is no longer present".into())
            })?;
        self.validate_hunger_wall_payment(player, source, worker)?;
        farm_actions::pay_inventory(
            &mut self.state.players[player].inventory,
            &goods(&[(Good::Clay, 1)]),
        )
    }
}
