//! The personal stone count qualifies the action before any action goods arrive.
use crate::occupation_sources::PhysicalRuleSource;
use crate::*;

impl Game {
    pub(crate) fn hovering_stone_source(
        &self,
        player: usize,
        space: &str,
    ) -> Option<PhysicalRuleSource> {
        self.state.card_table.activation(CardId::HoveringStone)?;
        let instant = self.scheduled_space_round(space)?;
        let held = self.state.players[player]
            .inventory
            .get(&Good::Stone)
            .copied()
            .unwrap_or(0);
        if held != u32::from(instant) {
            return None;
        }
        self.state
            .card_table
            .physical_rule_source(player, CardId::HoveringStone)
    }

    pub(crate) fn pass_hovering_stone_after_receipt(
        &mut self,
        source: PhysicalRuleSource,
        key: BoundaryKey,
        trigger: u64,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let paid = self.state.lifecycle_trace.iter().rev()
            .take_while(|event| event.round == self.state.round)
            .any(|event| {
                event.boundary.is_none()
                    && matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source: receipt, goods: received, .. })
                        if receipt.key == key && receipt.source.physical() == source
                            && receipt.trigger_event_id == trigger && *received == goods(&[(Good::Stone, 1)]))
            });
        if !paid {
            return Err(RuleError::InvalidDecision(
                "Hovering Stone requires its completed stone receipt".into(),
            ));
        }
        let recipient = self
            .state
            .card_table
            .pass_left_after_use(source)
            .map_err(crate::card_actions::card_error)?;
        let operation = self.operation("card-pass", Some(trigger))?;
        self.state.lifecycle_trace.push(LifecycleEvent {
            action_cause: cause,
            operation,
            boundary: None,
            round: self.state.round,
            actor: Some(source.owner),
            subject: None,
            result: Some(LifecycleResult::CardPassedAfterUse { source, recipient }),
        });
        Ok(())
    }
}
