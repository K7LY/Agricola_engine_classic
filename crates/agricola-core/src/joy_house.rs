use crate::occupation_sources::RuleSource;
use crate::rounds::LifecycleEffect;
use crate::*;
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JoyHouseLodging {
    pub source: AbilityReceiptSource,
    pub worker: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JoyHousePair {
    pub source: AbilityReceiptSource,
    pub worker: usize,
    pub upper: String,
    pub lower: String,
}

impl Game {
    pub(crate) fn joy_house_lodging_choices(&self, player: usize) -> Vec<usize> {
        if self.state.phase != Phase::WorkPhaseComplete
            || !self.action_food_ability_payment_available(player, &goods(&[(Good::Food, 1)]))
        {
            return vec![];
        }
        self.state.players[player].family_worker_indexes().collect()
    }

    fn joy_house_lodged_worker(
        &self,
        source: RuleSource,
        current_worker_event_id: u64,
    ) -> Option<usize> {
        let player = source.user();
        let (worker, lodging_event) =
            self.state.lifecycle_trace.iter().rev().find_map(|event| {
                match (&event.result, event.boundary) {
                    (Some(LifecycleResult::JoyHouseLodging { lodging }), None)
                        if lodging.source.source == source =>
                    {
                        Some((lodging.worker, event.operation.event_id))
                    }
                    _ => None,
                }
            })?;
        let person = WorkerRef::Family { index: worker };
        let already_used = self.state.trace.iter().rev().any(|event| {
            event.actor == player
                && event.stage == Stage::WorkerPlaceBody
                && event.operation.as_ref().is_some_and(|op| {
                    op.event_id > lodging_event && op.event_id != current_worker_event_id
                })
                && event
                    .action_use
                    .as_ref()
                    .and_then(|action| action.placement)
                    .is_some_and(|placement| placement.worker == person)
        }) || self.state.lifecycle_trace.iter().rev().any(|event| {
            event.boundary.is_none()
                && event.operation.event_id > lodging_event
                && matches!(event.result, Some(LifecycleResult::CardWorkerPlacement {
                    source, person: WorkerIdentity::Family { index }, ..
                }) if source.user() == player && index == worker)
        });
        (!already_used).then_some(worker)
    }

    pub(crate) fn joy_house_lower_spaces(
        &self,
        source: RuleSource,
        action_event_id: u64,
    ) -> Vec<String> {
        let player = source.user();
        let Some(pending) = self.state.pending.as_ref().filter(|pending| {
            self.state.phase == Phase::Work
                && pending.player == player
                && pending.action_event_id == action_event_id
                && pending.action_use.placement.is_some()
                && pending
                    .golem_repeat
                    .is_none_or(|repeat| repeat.stage == golem::RepeatStage::Second)
                && pending.action_cause().is_some()
                && self.state.round_context.joy_house_pair.is_none()
        }) else {
            return vec![];
        };
        let Some(worker) = self.joy_house_lodged_worker(source, pending.worker_event_id) else {
            return vec![];
        };
        let person = WorkerRef::Family { index: worker };
        if self.acting_worker_for_pending(player, pending) != Some(person)
            || !self.action_food_ability_payment_available(player, &goods(&[(Good::Food, 1)]))
        {
            return vec![];
        }
        let mut quote = self.clone();
        if farm_actions::pay_inventory(
            &mut quote.state.players[player].inventory,
            &goods(&[(Good::Food, 1)]),
        )
        .is_err()
        {
            return vec![];
        }
        quote.state.pending = None;
        quote
            .state
            .spaces
            .iter()
            .filter_map(|space| {
                let id = space.id.as_str();
                (cards::action_space_directly_above(
                    &pending.space,
                    id,
                    &self.round_order,
                    self.green_action_layout(),
                ) && space.implementation.usable()
                    && quote.action_space_fee(player, id).is_ok()
                    && quote.placement_permission(player, person, id).is_ok()
                    && (quote.printed_space_action_available(player, person, id)
                        || quote.marked_space_bake_available(player, id)))
                .then(|| space.id.clone())
            })
            .collect()
    }

    pub(crate) fn joy_house_upper_occupant(&self, space: &str) -> Option<WorkerPlacement> {
        let pair = self.state.round_context.joy_house_pair.as_ref()?;
        let player = pair.source.source.user();
        let worker = WorkerRef::Family { index: pair.worker };
        (space == pair.upper
            && self.state.players[player]
                .person_location(worker)
                .and_then(|location| location.as_deref())
                == Some(pair.lower.as_str()))
        .then_some(WorkerPlacement { player, worker })
    }

    pub(crate) fn queue_joy_house_payment(
        &mut self,
        source: &AbilityReceiptSource,
        queue: &mut VecDeque<LifecycleStep>,
    ) -> Result<(), RuleError> {
        let cost = goods(&[(Good::Food, 1)]);
        let operation = self.operation("goods-pay", Some(source.trigger_event_id))?;
        let first = queue.len();
        Self::queue_operation(
            queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(source.source.user()),
            LifecycleEffect::PayAbility {
                player: source.source.user(),
                source: source.clone(),
                goods: cost.clone(),
            },
        );
        for step in queue.iter_mut().skip(first) {
            step.event.subject = Some(LifecycleSubject::AbilityPayment {
                source: source.clone(),
                goods: cost.clone(),
            });
        }
        Ok(())
    }

    fn paid_for_joy_house(&self, source: &AbilityReceiptSource, event: &LifecycleEvent) -> bool {
        let player = source.source.user();
        source.card() == CardId::JoyHouse && source.key_matches_source()
            && self.state.card_table.rule_source_live(source.source)
            && event.actor == Some(player) && event.boundary.is_none()
            && event.operation.parent_event_id == Some(source.trigger_event_id)
            && self.timing_effect_in_flight(source.key)
            && self.state.lifecycle_trace.iter().rev().any(|event| {
                event.boundary.is_none() && event.actor == Some(player)
                    && matches!((&event.subject, &event.result),
                        (Some(LifecycleSubject::AbilityPayment { source: paid, .. }), Some(LifecycleResult::Payment { goods: cost }))
                        if paid == source && *cost == goods(&[(Good::Food, 1)]))
            })
    }

    pub(crate) fn validate_joy_house_lodging(
        &self,
        lodging: &JoyHouseLodging,
        event: &LifecycleEvent,
    ) -> Result<(), RuleError> {
        let player = lodging.source.source.user();
        if self.paid_for_joy_house(&lodging.source, event)
            && self.state.players[player]
                .person_location(WorkerRef::Family {
                    index: lodging.worker,
                })
                .is_some()
        {
            Ok(())
        } else {
            Err(RuleError::InvalidDecision(
                "Joy House lodging lost its paid family member".into(),
            ))
        }
    }

    pub(crate) fn enter_joy_house_lower_space(
        &mut self,
        pair: &JoyHousePair,
        event: &LifecycleEvent,
    ) -> Result<(), RuleError> {
        let player = pair.source.source.user();
        let worker = WorkerRef::Family { index: pair.worker };
        let legal = self.state.pending.as_ref().is_some_and(|action| {
            action.player == player
                && action.worker == worker
                && action.space == pair.lower
                && action.suspended_pending.as_ref().is_some_and(|original| {
                    original.action_event_id == pair.source.trigger_event_id
                        && original.space == pair.upper
                })
                && self
                    .placement_permission(player, worker, &pair.lower)
                    .is_ok()
        });
        if !legal || !self.paid_for_joy_house(&pair.source, event) {
            return Err(RuleError::InvalidDecision(
                "Joy House pair lost its paid second action".into(),
            ));
        }
        let location = self.state.players[player]
            .person_location_mut(worker)
            .filter(|location| location.as_deref() == Some(pair.upper.as_str()))
            .ok_or_else(|| RuleError::InvalidDecision("Joy House family member moved".into()))?;
        *location = Some(pair.lower.clone());
        self.state.round_context.joy_house_pair = Some(pair.clone());
        self.capture_regular_placement(player);
        Ok(())
    }
}
