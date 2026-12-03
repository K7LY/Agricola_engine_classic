use crate::rounds::{LifecycleEffect, LifecycleStep};
use std::collections::VecDeque;

use super::*;

impl Game {
    pub(crate) fn wood_worker_trade_space(&self, player: usize, action_id: u64) -> Option<&str> {
        let pending = self.state.pending.as_ref()?;
        if pending.player != player
            || pending.action_cause()?.action_event_id != action_id
            || !matches!(pending.worker, WorkerRef::Family { .. })
            || !self
                .state
                .spaces
                .iter()
                .any(|space| space.id == pending.space)
            || self.state.players[player]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                == 0
        {
            return None;
        }
        self.state.players[player]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0)
            .checked_add(1)?;
        self.state
            .next_visitor_food
            .get(&pending.space)
            .copied()
            .unwrap_or(0)
            .checked_add(1)?;
        Some(&pending.space)
    }

    pub(crate) fn buy_wood_worker_stock(
        &mut self,
        player: usize,
        source: &AbilityReceiptSource,
        space: &str,
    ) -> Result<(), RuleError> {
        if source.card() != CardId::WoodWorker
            || !self.ability_payment_active(player, source)
            || self.wood_worker_trade_space(player, source.trigger_event_id) != Some(space)
        {
            return Err(RuleError::InvalidDecision("stale Wood Worker trade".into()));
        }
        farm_actions::pay_inventory(
            &mut self.state.players[player].inventory,
            &goods(&[(Good::Food, 1)]),
        )?;
        *self
            .state
            .next_visitor_food
            .entry(space.into())
            .or_default() += 1;
        let reward = goods(&[(Good::Wood, 1)]);
        add_goods(&mut self.state.players[player].inventory, &reward);
        self.record_action_receipt(self.active_action_conversion_cause(player), player, &reward);
        Ok(())
    }

    pub(crate) fn next_visitor_projection(&self, player: usize, space: &str) -> Option<Self> {
        let food = self
            .state
            .next_visitor_food
            .get(space)
            .copied()
            .unwrap_or(0);
        let stone = self
            .live_chisel_arrow()
            .is_some_and(|arrow| arrow.space == space && arrow.facing.is_none());
        let grain = self.returnee_grain_index(player, space);
        if food == 0 && !stone && grain.is_none() {
            return None;
        }
        let mut projected = self.clone();
        let stock = &mut projected.state.players[player].inventory;
        if food > 0 {
            let amount = stock.entry(Good::Food).or_default();
            *amount = amount.checked_add(food)?;
            projected.state.next_visitor_food.remove(space);
        }
        if stone {
            let amount = stock.entry(Good::Stone).or_default();
            *amount = amount.checked_add(1)?;
            projected.state.chisel_arrow.as_mut()?.facing = Some(player);
        }
        if let Some(index) = grain {
            let amount = stock.entry(Good::Grain).or_default();
            *amount = amount.checked_add(1)?;
            projected.state.returnee_grain.remove(index);
        }
        Some(projected)
    }

    pub(crate) fn queue_next_visitor_food(&mut self, pending: &Pending) -> Result<(), RuleError> {
        let Some(food) = self.state.next_visitor_food.get(&pending.space).copied() else {
            return Ok(());
        };
        let operation = self.operation("goods-receive", Some(pending.action_event_id))?;
        let mut steps = VecDeque::<LifecycleStep>::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(pending.player),
            LifecycleEffect::TakeWoodWorkerFood {
                player: pending.player,
                space: pending.space.clone(),
                food,
            },
        );
        for step in &mut steps {
            step.event.action_cause = pending.action_cause();
        }
        self.state.lifecycle.extend(steps);
        Ok(())
    }

    pub(crate) fn take_next_visitor_food(
        &mut self,
        player: usize,
        space: &str,
        food: u32,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        if self.state.pending.as_ref().is_none_or(|pending| {
            pending.player != player || pending.space != space || pending.action_cause() != cause
        }) || food == 0
            || self.state.next_visitor_food.get(space).copied() != Some(food)
        {
            return Err(RuleError::InvalidDecision(
                "stale Wood Worker food receipt".into(),
            ));
        }
        self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            .checked_add(food)
            .ok_or_else(|| {
                RuleError::InvalidDecision("Wood Worker food receipt overflow".into())
            })?;
        self.state.next_visitor_food.remove(space);
        let receipt = goods(&[(Good::Food, food)]);
        add_goods(&mut self.state.players[player].inventory, &receipt);
        self.record_action_receipt(cause, player, &receipt);
        Ok(())
    }
}

impl Game {
    pub(crate) fn add_visitor_food(&mut self, space: &str) -> Result<(), RuleError> {
        let pile = self
            .state
            .next_visitor_food
            .entry(space.into())
            .or_default();
        *pile = pile
            .checked_add(1)
            .ok_or_else(|| RuleError::InvalidDecision("visitor food overflow".into()))?;
        Ok(())
    }

    pub(crate) fn next_visitor_food_destinations(&self) -> Vec<String> {
        self.state
            .spaces
            .iter()
            .filter(|space| {
                space.implementation.usable()
                    && self.state.next_visitor_food.get(&space.id) != Some(&u32::MAX)
            })
            .map(|space| space.id.clone())
            .collect()
    }

    pub(crate) fn place_reserved_visitor_food(
        &mut self,
        source: &AbilityReceiptSource,
        space: &str,
    ) -> Result<(), RuleError> {
        let BoundaryKey::Reservation { id } = source.key else {
            return Err(RuleError::InvalidDecision(
                "visitor food requires a reservation".into(),
            ));
        };
        if source.card() != CardId::Absinthe
            || self.state.phase != Phase::Work
            || source.trigger_event_id != self.state.round_context.work_id
            || !self.ability_payment_active(source.source.user(), source)
            || !self
                .next_visitor_food_destinations()
                .iter()
                .any(|id| id == space)
            || !self.state.card_table.reservations().any(|r| {
                r.id == id && r.resolution == cards::ReservationResolution::PlaceNextVisitorFood
            })
        {
            return Err(RuleError::InvalidDecision(
                "visitor food reservation changed".into(),
            ));
        }
        self.state
            .card_table
            .complete_reservation(id, self.state.round)
            .map_err(crate::card_actions::card_error)?
            .ok_or_else(|| RuleError::InvalidDecision("visitor food was already placed".into()))?;
        self.add_visitor_food(space)
    }

    pub(crate) fn golden_helmet_spaces(
        &self,
        player: usize,
        placement_event_id: u64,
    ) -> Vec<String> {
        if !crate::rounds::is_harvest_round(self.state.round) {
            return vec![];
        }
        let placed_on_board = self.state.trace.iter().rev().any(|event| {
            event.actor == player
                && event.stage == Stage::WorkerPlaceBody
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|operation| operation.event_id == placement_event_id)
                && event
                    .action_use
                    .as_ref()
                    .is_some_and(|action| action.placement.is_some())
        });
        let placed_on_card = self.state.lifecycle_trace.iter().rev().any(|event| {
            event.actor == Some(player)
                && event.boundary.is_none()
                && event.round == self.state.round
                && event.operation.event_id == placement_event_id
                && matches!(
                    event.result,
                    Some(LifecycleResult::CardWorkerPlacement { .. })
                )
        });
        if !placed_on_board && !placed_on_card {
            return vec![];
        }
        self.next_visitor_food_destinations()
    }

    pub(crate) fn place_golden_helmet_marker(
        &mut self,
        source: &AbilityReceiptSource,
        space: &str,
    ) -> Result<(), RuleError> {
        let player = source.source.user();
        if source.card() != CardId::GoldenHelmet
            || !self.ability_payment_active(player, source)
            || !self
                .golden_helmet_spaces(player, source.trigger_event_id)
                .iter()
                .any(|id| id == space)
        {
            return Err(RuleError::InvalidDecision(
                "Golden Helmet requires a qualified placement and action space".into(),
            ));
        }
        self.add_visitor_food(space)
    }
}
