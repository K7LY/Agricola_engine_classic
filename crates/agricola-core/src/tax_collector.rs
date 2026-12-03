use super::*;

impl Game {
    pub(crate) fn completed_card_payment(&self, operation: u64) -> Option<&Inventory> {
        self.completed_card_play(operation)
            .map(|(_, fact)| &fact.payment)
    }

    pub(crate) fn completed_card_play(
        &self,
        operation: u64,
    ) -> Option<(usize, &crate::card_actions::CardPlayFact)> {
        self.state.trace.iter().find_map(|entry| {
            (entry.stage == Stage::CardBody
                && entry
                    .operation
                    .as_ref()
                    .is_some_and(|op| op.event_id == operation))
            .then_some(entry.card.as_ref())
            .flatten()
            .filter(|fact| fact.result.is_some())
            .map(|fact| (entry.actor, fact))
        })
    }

    pub(crate) fn first_paid_resource_claim(
        &self,
        source: occupation_sources::RuleSource,
        operation: u64,
    ) -> Option<Good> {
        self.state.lifecycle_trace.iter().find_map(|event| {
            if event.boundary.is_some() {
                return None;
            }
            let Some(rounds::LifecycleResult::AbilityReceipt {
                source: receipt,
                goods,
                ..
            }) = &event.result
            else {
                return None;
            };
            if receipt.source != source
                || receipt.card() != CardId::TaxCollector
                || receipt.key.ability_index() != Some(0)
                || receipt.trigger_event_id != operation
            {
                return None;
            }
            goods
                .iter()
                .find_map(|(&good, &amount)| (amount == 1).then_some(good))
        })
    }
}
