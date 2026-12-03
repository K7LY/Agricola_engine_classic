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
                    Stage::WorkerMoveBody => entry
                        .action_use
                        .as_ref()
                        .and_then(|fact| fact.movement.as_ref())
                        .is_some_and(|fact| {
                            Some(fact.worker.identity()) == self.worker_identity(player, worker)
                        }),
                    _ => false,
                }
            })
    }

    pub(crate) fn individual_feeding_requirements(
        &self,
        player: usize,
    ) -> Vec<IndividualFeedingRequirement> {
        self.feeding_member_plan(player, None, u32::MAX).0
    }

    pub(crate) fn feeding_member_plan(
        &self,
        player: usize,
        clay_worker: Option<WorkerRef>,
        selected_food: u32,
    ) -> (Vec<IndividualFeedingRequirement>, u32) {
        let available_vegetable_food = self.potato_feeding_food(player).min(selected_food);
        self.base_feeding_options(player)
            .into_iter()
            .filter(|members| {
                clay_worker.is_none_or(|worker| {
                    members
                        .iter()
                        .any(|member| member.worker == worker && member.food == 2)
                })
            })
            .map(|mut members| {
                let mut vegetable_food = available_vegetable_food;
                members.retain_mut(|member| {
                    if Some(member.worker) == clay_worker {
                        return false;
                    }
                    if member.food > 1 && vegetable_food > 0 {
                        member.food = 1;
                        vegetable_food -= 1;
                    }
                    true
                });
                (members, available_vegetable_food - vegetable_food)
            })
            .min_by_key(|(members, vegetable_food_used)| {
                (
                    members.iter().map(|member| member.food).sum::<u32>(),
                    *vegetable_food_used,
                )
            })
            .expect("ordinary feeding or a verified alternate payment")
    }

    fn base_feeding_options(&self, player: usize) -> Vec<Vec<IndividualFeedingRequirement>> {
        let modifiers = self.feeding_modifiers(player);
        if !modifiers.contains(&cards::Modifier::FryCookFeeding) {
            return vec![self.base_feeding_requirements(player, &modifiers, None)];
        }

        let actor = &self.state.players[player];
        let adults = actor
            .people()
            .into_iter()
            .filter(|worker| match worker {
                WorkerRef::Family { index } => !actor.newborns.contains(index),
                WorkerRef::ReedHut => true,
                WorkerRef::Guest { .. } => false,
            })
            .count();
        if adults <= 2 {
            return vec![self.base_feeding_requirements(player, &modifiers, Some([1, 2]))];
        }

        // The discounted pair can affect individual substitutions even when the
        // total before substitutions is fixed.
        (1..adults)
            .flat_map(|first| (first + 1..=adults).map(move |second| [first, second]))
            .map(|pair| self.base_feeding_requirements(player, &modifiers, Some(pair)))
            .collect()
    }

    fn base_feeding_requirements(
        &self,
        player: usize,
        modifiers: &[cards::Modifier],
        discounted_adults: Option<[usize; 2]>,
    ) -> Vec<IndividualFeedingRequirement> {
        let actor = &self.state.players[player];
        let cook = modifiers.contains(&cards::Modifier::FeedAllButTwoAtOne);
        let institute = modifiers.contains(&cards::Modifier::FeedFourthAndFifthFamilyAtOne);
        let bible = modifiers.contains(&cards::Modifier::BibleFeedingDiscount);
        let fruitcake = actor.fruitcake_harvest == Some(self.state.round)
            && self
                .state
                .card_table
                .rule_source(player, CardId::Fruitcake)
                .is_some();
        let mut mature_index = 0;
        let mut family_position = 0;
        actor
            .people()
            .into_iter()
            .filter_map(|worker| {
                let family = matches!(worker, WorkerRef::Family { .. });
                family_position += u32::from(family);
                let base = match worker {
                    WorkerRef::Family { index } if actor.newborns.contains(&index) => 1,
                    WorkerRef::Family { .. } | WorkerRef::ReedHut => {
                        mature_index += 1;
                        let base = 2 - u32::from(
                            (cook && mature_index > 2)
                                || (institute && family && matches!(family_position, 4 | 5)),
                        );
                        match discounted_adults {
                            Some(pair) if pair.contains(&mature_index) => base - 1,
                            Some(_) => base + 1,
                            None => base,
                        }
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

    pub(crate) fn potato_feeding_food(&self, player: usize) -> u32 {
        if self.state.phase != Phase::Feeding
            || self
                .state
                .card_table
                .rule_source(player, CardId::PotatoEater)
                .is_none()
        {
            return 0;
        }
        self.state
            .round_context
            .potato_feeding_food
            .get(&player)
            .copied()
            .unwrap_or(0)
    }

    pub(crate) fn update_potato_feeding_food(&mut self, event: &LifecycleEvent) {
        fn vegetable_food(input: &Inventory, output: &Inventory) -> u32 {
            if input.get(&Good::Vegetable).copied().unwrap_or(0) > 0
                && input
                    .iter()
                    .all(|(&good, &amount)| good == Good::Vegetable || amount == 0)
            {
                output.get(&Good::Food).copied().unwrap_or(0)
            } else {
                0
            }
        }
        if let Some(player) = event.actor
            && event.operation.target == "goods-convert"
            && self
                .state
                .card_table
                .rule_source(player, CardId::PotatoEater)
                .is_some()
        {
            let food = match &event.result {
                Some(
                    LifecycleResult::Conversion { input, output, .. }
                    | LifecycleResult::CardConversion { input, output, .. }
                    | LifecycleResult::AbilityConversion { input, output, .. }
                    | LifecycleResult::TableConversion { input, output, .. },
                ) => vegetable_food(input, output),
                Some(LifecycleResult::CardConversionBatch { contributions, .. }) => contributions
                    .iter()
                    .map(|recipe| vegetable_food(&recipe.input, &recipe.output))
                    .fold(0, u32::saturating_add),
                Some(LifecycleResult::StoredCropConversion { quote, .. }) => {
                    vegetable_food(&quote.input, &quote.output)
                }
                _ => 0,
            };
            if food > 0 {
                let stock = self
                    .state
                    .round_context
                    .potato_feeding_food
                    .entry(player)
                    .or_default();
                *stock = stock.saturating_add(food);
            }
        }
        self.state
            .round_context
            .potato_feeding_food
            .retain(|&player, amount| {
                // Other payments can exhaust ordinary food before the vegetable food.
                *amount = (*amount).min(
                    self.state.players[player]
                        .inventory
                        .get(&Good::Food)
                        .copied()
                        .unwrap_or(0),
                );
                *amount > 0
            });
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
        let mut options = Vec::new();
        for member in self.base_feeding_options(player).into_iter().flatten() {
            if member.food == 2 {
                let option = ClayFeedingOption {
                    source,
                    worker: member.worker,
                };
                if !options.contains(&option) {
                    options.push(option);
                }
            }
        }
        options
    }

    pub(crate) fn clay_feeding_actions(&self, player: usize) -> Vec<Command> {
        let available = self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        self.clay_feeding_options(player)
            .into_iter()
            .flat_map(|option| {
                let required = self.feeding_plan_required(player, Some(option.worker), u32::MAX);
                (0..=required.min(available)).map(move |food| Command::FeedWithClay {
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
