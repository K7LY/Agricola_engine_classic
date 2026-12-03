//! Hovering Stone passes only after the recipient receives its stone.
use crate::occupation_sources::PhysicalRuleSource;
use crate::*;

impl Game {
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
