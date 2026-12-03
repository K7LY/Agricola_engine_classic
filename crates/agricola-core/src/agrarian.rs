//! An Agrarian payment remains owned until a visitor receives it or the round ends.
use std::collections::{BTreeSet, VecDeque};

use crate::rounds::{LifecycleEffect, LifecycleSubject};
use crate::*;

pub(crate) const FIELD_SPACE: &str = "plow_field";

impl Game {
    fn pending_agrarian_food(&self) -> Vec<(u64, usize)> {
        if !self.state.card_table.has_been_played(CardId::Agrarian) {
            return vec![];
        }
        let mut taken = BTreeSet::new();
        self.state
            .lifecycle_trace
            .iter()
            .rev()
            .take_while(|event| event.round == self.state.round)
            .filter(|event| event.boundary.is_none())
            .filter_map(|event| match event.result.as_ref()? {
                LifecycleResult::AgrarianFoodReceived { placement, .. } => {
                    taken.insert(*placement);
                    None
                }
                LifecycleResult::AgrarianFoodPlaced { source }
                    if !taken.contains(&event.operation.event_id) =>
                {
                    Some((event.operation.event_id, source.source.user()))
                }
                _ => None,
            })
            .collect()
    }

    pub(crate) fn agrarian_food_on_field(&self) -> usize {
        self.pending_agrarian_food().len()
    }

    pub(crate) fn queue_agrarian_food_for_visitor(
        &mut self,
        pending: &Pending,
    ) -> Result<(), RuleError> {
        if pending.space != FIELD_SPACE {
            return Ok(());
        }
        self.queue_agrarian_food(Some(pending), pending.action_event_id)
    }

    pub(crate) fn queue_agrarian_refunds(&mut self, round_event_id: u64) -> Result<(), RuleError> {
        self.queue_agrarian_food(None, round_event_id)
    }

    fn queue_agrarian_food(
        &mut self,
        visitor: Option<&Pending>,
        parent: u64,
    ) -> Result<(), RuleError> {
        let mut steps = VecDeque::new();
        for (placement, owner) in self.pending_agrarian_food() {
            let player = visitor.map_or(owner, |pending| pending.player);
            let refund = visitor.is_none();
            let receipt = self.operation("goods-receive", Some(parent))?;
            let start = steps.len();
            Self::queue_operation(
                &mut steps,
                if refund {
                    Phase::RoundEnd
                } else {
                    self.state.phase
                },
                self.state.round,
                &receipt,
                Some(player),
                LifecycleEffect::ReceiveAgrarianFood {
                    player,
                    placement,
                    refund,
                },
            );
            for step in steps.iter_mut().skip(start) {
                step.event.subject =
                    Some(LifecycleSubject::AgrarianFoodReceipt { placement, refund });
                step.event.action_cause = visitor.and_then(Pending::action_cause);
            }
        }
        if visitor.is_some() {
            self.state.lifecycle.append(&mut steps);
        } else if !steps.is_empty() {
            steps.append(&mut self.state.lifecycle);
            self.state.lifecycle = steps;
        }
        Ok(())
    }

    pub(crate) fn receive_agrarian_food(
        &mut self,
        player: usize,
        placement: u64,
        refund: bool,
        event: &LifecycleEvent,
    ) -> Result<LifecycleResult, RuleError> {
        let Some((_, owner)) = self
            .pending_agrarian_food()
            .into_iter()
            .find(|&(id, _)| id == placement)
        else {
            return Err(RuleError::InvalidDecision(
                "Agrarian food is no longer on the action space".into(),
            ));
        };
        let reachable = if refund {
            player == owner
                && event.operation.parent_event_id == Some(self.state.round_context.round_id)
        } else {
            self.state.pending.as_ref().is_some_and(|pending| {
                pending.player == player
                    && pending.space == FIELD_SPACE
                    && event.operation.parent_event_id == Some(pending.action_event_id)
                    && pending.action_cause() == event.action_cause
            })
        };
        if !reachable {
            return Err(RuleError::InvalidDecision(
                "Agrarian food destination changed".into(),
            ));
        }
        let food = self.state.players[player]
            .inventory
            .entry(Good::Food)
            .or_default();
        *food = food
            .checked_add(1)
            .ok_or_else(|| RuleError::InvalidDecision("Agrarian food overflow".into()))?;
        self.record_action_receipt(event.action_cause, player, &goods(&[(Good::Food, 1)]));
        Ok(LifecycleResult::AgrarianFoodReceived { placement, refund })
    }
}
