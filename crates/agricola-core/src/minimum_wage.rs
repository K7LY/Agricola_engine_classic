use super::*;

impl Game {
    pub(crate) fn settle_minimum_wage(&mut self) -> Result<(), RuleError> {
        let card = CardId::MinimumWage;
        if self.state.phase == Phase::GameComplete || !self.state.card_table.effect_is_active(card)
        {
            return Ok(());
        }
        let owner = (0..PLAYER_COUNT)
            .find(|&p| {
                self.state
                    .card_table
                    .owned(p)
                    .is_ok_and(|owned| owned.contains(&card))
            })
            .ok_or_else(|| RuleError::InvalidDecision("active wage card lacks an owner".into()))?;
        if self.state.players[owner]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            > 0
        {
            return Ok(());
        }
        let source = self
            .state
            .card_table
            .rule_source(owner, card)
            .ok_or_else(|| RuleError::InvalidDecision("wage card lacks an active source".into()))?;
        if self.source_used_in_round(source.use_key()) || self.personal_supply_card_food(owner) > 0
        {
            return Ok(());
        }
        let resume = (self.state.lifecycle.is_empty() && self.state.pending.is_none())
            .then_some(self.state.current_player);
        let cause = self.active_action_conversion_cause(owner);
        let parent = cause.map_or(self.state.round_context.round_id, |a| a.action_event_id);
        self.record_source_use(source.use_key(), cause.map(|a| a.work_turn_event_id))?;
        self.queue_rule_card_receipts(
            source,
            parent,
            vec![(owner, goods(&[(Good::Food, 1)]))],
            cause,
        )?;
        if let Some(player) = resume {
            let receipt = self
                .state
                .lifecycle
                .back()
                .expect("wage receipt was queued")
                .event
                .operation
                .clone();
            self.state.lifecycle.push_back(rounds::LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &receipt,
                None,
                None,
                rounds::LifecycleEffect::RestoreDecisionPlayer { player },
            ));
        }
        self.refresh_lifecycle_state();
        Ok(())
    }
}
