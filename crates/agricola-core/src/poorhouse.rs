use super::*;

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
        self.queue_follow_up_receipt(
            recipient,
            source,
            goods(&[(Good::Food, 1)]),
            GoodsSource::GeneralStock,
            operation,
        )?;
        Ok((recipient, random))
    }
}
