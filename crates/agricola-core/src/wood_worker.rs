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
            .wood_worker_food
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
        *self.state.wood_worker_food.entry(space.into()).or_default() += 1;
        let reward = goods(&[(Good::Wood, 1)]);
        add_goods(&mut self.state.players[player].inventory, &reward);
        self.record_action_receipt(self.active_action_conversion_cause(player), player, &reward);
        Ok(())
    }

    pub(crate) fn wood_worker_food_projection(&self, player: usize, space: &str) -> Option<Self> {
        let food = self.state.wood_worker_food.get(space).copied()?;
        if food == 0 {
            return None;
        }
        self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            .checked_add(food)?;
        let mut projected = self.clone();
        projected.state.wood_worker_food.remove(space);
        add_goods(
            &mut projected.state.players[player].inventory,
            &goods(&[(Good::Food, food)]),
        );
        Some(projected)
    }

    pub(crate) fn queue_wood_worker_food(&mut self, pending: &Pending) -> Result<(), RuleError> {
        let Some(food) = self.state.wood_worker_food.get(&pending.space).copied() else {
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

    pub(crate) fn take_wood_worker_food(
        &mut self,
        player: usize,
        space: &str,
        food: u32,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        if self.state.pending.as_ref().is_none_or(|pending| {
            pending.player != player || pending.space != space || pending.action_cause() != cause
        }) || food == 0
            || self.state.wood_worker_food.get(space).copied() != Some(food)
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
        self.state.wood_worker_food.remove(space);
        let receipt = goods(&[(Good::Food, food)]);
        add_goods(&mut self.state.players[player].inventory, &receipt);
        self.record_action_receipt(cause, player, &receipt);
        Ok(())
    }
}
