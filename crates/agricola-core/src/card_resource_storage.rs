//! Card resources belong to successful storage operations, outside personal stock.
use super::*;
use crate::action_spaces::{CardActionSpaceChoice, CardActionSpaceRef};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardStoredGoodsObservation {
    pub source: CardActionSpaceRef,
    pub goods: Inventory,
}
impl Game {
    pub(crate) fn chapel_source(&self, space: &str) -> Option<CardActionSpaceRef> {
        let action = self.state.spaces.iter().find(|action| action.id == space)?;
        let action_spaces::ActionSpaceSource::Card { source } = action.source else {
            return None;
        };
        (source.card == CardId::Chapel
            && space == action_spaces::CHAPEL_SPACE
            && self.validate_owned_action_source(source).is_ok())
        .then_some(source)
    }
    pub(crate) fn chapel_choices(&self, player: usize, space: &str) -> Vec<Command> {
        if self.chapel_source(space).is_none() {
            return vec![];
        }
        let actor = &self.state.players[player];
        let maximum = actor
            .begging
            .min(actor.inventory.get(&Good::Stone).copied().unwrap_or(0))
            .min(2) as u8;
        (0..=maximum)
            .map(|amount| Command::ChooseCardActionSpace {
                player,
                choice: CardActionSpaceChoice::ReturnBegging { amount },
            })
            .collect()
    }
    pub(crate) fn choose_chapel(&mut self, player: usize, amount: u8) -> Result<(), RuleError> {
        check_player(player)?;
        if !self.state.lifecycle.is_empty() {
            return Err(RuleError::ResolutionPending);
        }
        let pending = self
            .state
            .pending
            .as_ref()
            .ok_or(RuleError::NoResolutionPending)?;
        if pending.player != player
            || pending.stage != Stage::ActionChoice
            || !pending.completion.is_work_turn()
        {
            return Err(RuleError::InvalidDecision(
                "Chapel requires its current action choice".into(),
            ));
        }
        let source = self
            .chapel_source(&pending.space)
            .ok_or_else(|| RuleError::InvalidDecision("action is not an active Chapel".into()))?;
        self.validate_chapel_payment(player, amount)?;
        let parent = pending.action_event_id;
        let action_cause = pending.action_cause;
        let operation = self.operation("goods-pay", Some(parent))?;
        let mut steps = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            rounds::LifecycleEffect::ChapelExchange {
                player,
                source,
                amount,
            },
        );
        for step in &mut steps {
            step.event.action_cause = action_cause;
            step.event.subject = Some(rounds::LifecycleSubject::CardStoragePayment {
                source,
                player,
                goods: goods(&[(Good::Stone, u32::from(amount))]),
            });
        }
        self.state.pending.as_mut().unwrap().stage = Stage::ActionUseBody;
        self.state.lifecycle.extend(steps);
        Ok(())
    }
    fn validate_chapel_payment(&self, player: usize, amount: u8) -> Result<(), RuleError> {
        let actor = &self.state.players[player];
        if amount > 2
            || actor.begging < u32::from(amount)
            || actor.inventory.get(&Good::Stone).copied().unwrap_or(0) < u32::from(amount)
        {
            return Err(RuleError::InvalidDecision(
                "Chapel returns at most two affordable begging cards".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn complete_chapel(
        &mut self,
        player: usize,
        source: CardActionSpaceRef,
        amount: u8,
        operation: &OperationRef,
    ) -> Result<(), RuleError> {
        let pending = self
            .state
            .pending
            .as_ref()
            .ok_or(RuleError::NoResolutionPending)?;
        if pending.player != player
            || pending.stage != Stage::ActionUseBody
            || Some(pending.action_event_id) != operation.parent_event_id
            || self.chapel_source(&pending.space) != Some(source)
        {
            return Err(RuleError::InvalidDecision(
                "Chapel payment lost its actual action source".into(),
            ));
        }
        self.validate_chapel_payment(player, amount)?;
        farm_actions::pay_inventory(
            &mut self.state.players[player].inventory,
            &goods(&[(Good::Stone, u32::from(amount))]),
        )?;
        self.retire_begging(player, u32::from(amount))?;
        Ok(())
    }
    pub(crate) fn stored_card_goods_observations(&self) -> Vec<CardStoredGoodsObservation> {
        let mut stored = std::collections::BTreeMap::<(usize, CardId, u64), Inventory>::new();
        let mut completed = std::collections::BTreeSet::new();
        for event in &self.state.lifecycle_trace {
            if event.boundary.is_some() {
                continue;
            }
            let (source, stored_goods) = match &event.result {
                Some(rounds::LifecycleResult::ChapelExchange { source, stones, .. }) => {
                    (*source, goods(&[(Good::Stone, u32::from(*stones))]))
                }
                Some(rounds::LifecycleResult::HungerWallPayment { source, .. }) => {
                    (*source, goods(&[(Good::Clay, 1)]))
                }
                _ => continue,
            };
            if !completed.insert(event.operation.event_id)
                || self.validate_owned_action_source(source).is_err()
            {
                continue;
            }
            if stored_goods.values().any(|&amount| amount > 0) {
                add_goods(
                    stored
                        .entry((source.owner, source.card, source.activation_event_id))
                        .or_default(),
                    &stored_goods,
                );
            }
        }
        for state in &self.state.card_animal_states {
            let (
                crate::occupation_sources::RuleSource::Physical { source },
                crate::card_animals::CardAnimalHolding::StoredGoods { goods },
            ) = (state.source, &state.holding)
            else {
                continue;
            };
            if matches!(
                source.card,
                CardId::MarketSquare
                    | CardId::AngryDuck
                    | CardId::FishPond
                    | CardId::Hoarder
                    | CardId::StorehouseMinder
                    | CardId::SodaProducer
                    | CardId::Bathroom
                    | CardId::Chocolade
                    | CardId::GoodsFraudster
                    | CardId::Workaholic
                    | CardId::GoodFriend
                    | CardId::SailboatConstructor
            ) && self.state.card_table.rule_source_live(state.source)
            {
                stored.insert(
                    (source.owner, source.card, source.activation_event_id),
                    goods.clone(),
                );
            }
        }
        stored
            .into_iter()
            .map(
                |((owner, card, activation_event_id), goods)| CardStoredGoodsObservation {
                    source: CardActionSpaceRef {
                        owner,
                        card,
                        activation_event_id,
                    },
                    goods,
                },
            )
            .collect()
    }
    pub(crate) fn stored_card_resource_points(&self, player: usize) -> i32 {
        let chicken_points = self
            .stored_good_source(player, CardId::FreeRangeChickens)
            .filter(|source| self.state.card_table.effect_is_active(source.card))
            .map_or(0, |source| {
                let food = self.stored_good_remaining(source, Good::Food);
                resource_points(source.card, &goods(&[(Good::Food, food)]))
            });
        self.bountiful_harvest_points(player)
            + chicken_points
            + self
                .stored_card_goods_observations()
                .iter()
                .filter(|stored| stored.source.owner == player)
                .map(|stored| resource_points(stored.source.card, &stored.goods))
                .sum::<i32>()
    }
}

fn resource_points(card: CardId, stock: &Inventory) -> i32 {
    cards::card(card)
        .expect("stored resource card remains executable")
        .modifiers
        .iter()
        .filter_map(|modifier| match modifier {
            cards::Modifier::StoredResourceEndBonus {
                good,
                resources_per_point,
                maximum,
            } => {
                let points = stock.get(good).copied().unwrap_or(0) / resources_per_point;
                Some(points.min(maximum.unwrap_or(u32::MAX)) as i32)
            }
            _ => None,
        })
        .sum()
}
