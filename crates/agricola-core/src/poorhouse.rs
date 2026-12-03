use super::*;
use crate::rounds::{LifecycleEffect, LifecycleStep, LifecycleSubject};
use std::collections::VecDeque;

impl Game {
    pub(crate) fn poorhouse_recipients(&self, owner: usize) -> Vec<usize> {
        let food = |player: usize| {
            self.state.players[player]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
        };
        let minimum = (0..PLAYER_COUNT)
            .map(food)
            .min()
            .expect("table contains players");
        if food(owner) == minimum {
            return vec![owner];
        }
        (0..PLAYER_COUNT)
            .filter(|&player| food(player) == minimum)
            .collect()
    }

    pub(crate) fn poorhouse_draw(
        &mut self,
        source: AbilityReceiptSource,
        operation: &OperationRef,
    ) -> Result<(usize, bool), RuleError> {
        let owner = source.source.user();
        if source.card() != CardId::Poorhouse
            || !self.ability_payment_active(owner, &source)
            || operation.parent_event_id != Some(source.trigger_event_id)
        {
            return Err(RuleError::InvalidDecision(
                "stale Poorhouse opportunity".into(),
            ));
        }
        let recipients = self.poorhouse_recipients(owner);
        let random = recipients.len() > 1;
        let recipient = if random {
            let drawn = self
                .state
                .card_random
                .draw_indices(recipients.len() as u32, 1)?[0];
            self.undo = None;
            recipients[drawn as usize]
        } else {
            recipients[0]
        };
        let receipt = self.operation("goods-receive", Some(operation.event_id))?;
        let bundle_id = self.allocate_id()?;
        let goods = goods(&[(Good::Food, 1)]);
        let mut steps = VecDeque::<LifecycleStep>::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &receipt,
            Some(recipient),
            LifecycleEffect::ReceiveAbility {
                from: GoodsSource::GeneralStock,
                player: recipient,
                bundle_id,
                source: source.clone(),
                goods: goods.clone(),
            },
        );
        for step in &mut steps {
            step.event.subject = Some(LifecycleSubject::AbilityReceipt {
                bundle_id,
                source: source.clone(),
                from: GoodsSource::GeneralStock,
                goods: goods.clone(),
            });
        }
        let after = self
            .state
            .lifecycle
            .iter()
            .take_while(|step| step.event.operation == *operation)
            .count();
        for (offset, step) in steps.into_iter().enumerate() {
            self.state.lifecycle.insert(after + offset, step);
        }
        Ok((recipient, random))
    }
}
