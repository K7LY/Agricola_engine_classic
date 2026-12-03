use crate::card_table::CardPlayHistory;
use crate::rounds::LifecycleEffect;
use crate::{
    CardId, Game, Good, Inventory, LifecycleEvent, LifecycleResult, Pending, RuleError, Stage,
    goods,
};
use std::collections::VecDeque;

pub(crate) fn ingredients() -> Inventory {
    goods(&[(Good::Grain, 1), (Good::Vegetable, 1), (Good::Cattle, 1)])
}

pub(crate) fn meal(vegetable_food_reduction: u32) -> Inventory {
    goods(&[(Good::Food, 5_u32.saturating_sub(vegetable_food_reduction))])
}

impl Game {
    pub(crate) fn queue_hash_with_fries(
        &mut self,
        pending: &Pending,
        event_id: u64,
    ) -> Result<(), RuleError> {
        let source = self
            .state
            .card_table
            .successful_plays()
            .find(|played| {
                played.card == CardId::HashWithFries
                    && played.owner == pending.player
                    && played.event_id == event_id
            })
            .ok_or_else(|| RuleError::InvalidDecision("missing Hash with Fries play".into()))?;
        let operation = self.operation("goods-convert", Some(event_id))?;
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(source.owner),
            LifecycleEffect::ServeHashWithFries { source },
        );
        for step in &mut queue {
            step.event.action_cause = pending.action_cause();
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        Ok(())
    }

    pub(crate) fn serve_hash_with_fries(
        &mut self,
        source: CardPlayHistory,
        event: &LifecycleEvent,
    ) -> Result<LifecycleResult, RuleError> {
        let input = ingredients();
        let output = meal(self.vegetable_food_reduction(source.owner));
        let pending = self
            .state
            .pending
            .as_ref()
            .filter(|pending| {
                pending.player == source.owner
                    && pending.card_event_id == Some(source.event_id)
                    && pending
                        .card_result
                        .as_ref()
                        .is_some_and(|result| result.card == source.card)
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("Hash with Fries needs its completed card play".into())
            })?;
        let paid = self.state.trace.iter().rev().any(|entry| {
            entry.actor == source.owner
                && entry.stage == Stage::CardPaymentBody
                && entry
                    .operation
                    .as_ref()
                    .is_some_and(|op| Some(op.event_id) == pending.card_payment_event_id)
                && entry
                    .card
                    .as_ref()
                    .is_some_and(|card| card.card == source.card && card.payment == input)
        });
        if source.card != CardId::HashWithFries || !paid || event.boundary.is_some()
            || event.actor != Some(source.owner) || event.operation.parent_event_id != Some(source.event_id)
            || self.state.lifecycle_trace.iter().rev().any(|event| {
                event.boundary.is_none() && matches!(event.result, Some(LifecycleResult::SettledCardPlayConversion { source: prior, .. }) if prior == source)
            })
        {
            return Err(RuleError::InvalidDecision("Hash with Fries lost its paid ingredients".into()));
        }
        let food = self.state.players[source.owner]
            .inventory
            .entry(Good::Food)
            .or_default();
        *food = food
            .checked_add(output[&Good::Food])
            .ok_or_else(|| RuleError::InvalidDecision("Hash with Fries food overflow".into()))?;
        self.record_action_receipt(event.action_cause, source.owner, &output);
        Ok(LifecycleResult::SettledCardPlayConversion {
            source,
            input,
            output,
        })
    }
}
