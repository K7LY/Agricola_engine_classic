use super::*;
use crate::occupation_sources::PhysicalRuleSource;
use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DisasterPayment {
    StoredFood {
        stock: crate::card_table::CardPlayHistory,
    },
    NegativePoint,
}

impl Game {
    pub(crate) fn disaster_rounds(&self) -> Option<RangeInclusive<u8>> {
        let round = self.state.round;
        let current_harvest_started = self
            .state
            .lifecycle_trace
            .iter()
            .rev()
            .take_while(|event| event.round == round)
            .any(|event| {
                event.operation.target == "harvest" && event.boundary == Some(Boundary::Start)
            });
        let mut harvests = (round..=14)
            .filter(|&r| rounds::is_harvest_round(r) && (r > round || !current_harvest_started));
        let first = harvests.next()?;
        Some(first + 1..=harvests.next()?)
    }

    pub(crate) fn disaster_due(&self, source: PhysicalRuleSource) -> bool {
        self.state
            .trace
            .iter()
            .rev()
            .filter(|entry| {
                entry.actor == source.owner
                    && entry.stage == Stage::CardBody
                    && entry
                        .operation
                        .as_ref()
                        .is_some_and(|op| op.event_id == source.activation_event_id)
            })
            .find_map(|entry| {
                entry
                    .card
                    .as_ref()?
                    .result
                    .as_ref()?
                    .disaster_rounds
                    .as_ref()
            })
            .is_some_and(|rounds| rounds.contains(&self.state.round))
    }

    pub(crate) fn resolve_disaster_dues(
        &mut self,
        source: PhysicalRuleSource,
        payer: usize,
    ) -> Result<LifecycleResult, RuleError> {
        check_player(payer)?;
        if source.card != CardId::YearOfDisaster
            || source.owner == payer
            || self
                .state
                .card_table
                .physical_rule_source(source.owner, source.card)
                != Some(source)
            || !self.disaster_due(source)
        {
            return Err(RuleError::InvalidDecision(
                "disaster payment lacks a live assessment".into(),
            ));
        }
        if self.state.players[payer]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            > 0
        {
            let payment = goods(&[(Good::Food, 1)]);
            farm_actions::pay_inventory(&mut self.state.players[payer].inventory, &payment)?;
            return Ok(LifecycleResult::Payment { goods: payment });
        }
        let outcome = if let Some(stock) = self
            .stored_good_source(payer, CardId::BountifulHarvest)
            .filter(|&s| self.stored_good_remaining(s, Good::Food) > 0)
        {
            DisasterPayment::StoredFood { stock }
        } else {
            DisasterPayment::NegativePoint
        };
        Ok(LifecycleResult::DisasterDues { source, outcome })
    }
}
