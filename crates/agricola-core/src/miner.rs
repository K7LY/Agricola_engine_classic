use super::*;
use crate::occupation_sources::RuleSource;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MinerStoneClaim {
    pub source: RuleSource,
    pub day_labourer: OperationRef,
    pub round: u8,
}

impl Game {
    pub(crate) fn miner_stone_claims(&self, source: RuleSource) -> Vec<MinerStoneClaim> {
        if source.card() != CardId::Miner || !self.state.card_table.rule_source_live(source) {
            return vec![];
        }
        let Some(active) = self.state.card_table.activation(source.card()) else {
            return vec![];
        };
        let trace = &self.state.trace[self.state.round_context.work_trace_start..];
        let start = if active.round == self.state.round {
            let Some(index) = trace.iter().position(|entry| {
                entry.stage == Stage::CardBody
                    && entry
                        .operation
                        .as_ref()
                        .is_some_and(|op| op.event_id == active.event_id)
                    && entry
                        .card
                        .as_ref()
                        .is_some_and(|fact| fact.card == source.card() && fact.result.is_some())
            }) else {
                return vec![];
            };
            index + 1
        } else {
            0
        };
        let mut claims = vec![];
        for entry in &trace[start..] {
            if entry.stage != Stage::ActionUseAfter
                || entry.actor != source.user()
                || entry.space != "day_laborer"
                || !entry
                    .action_use
                    .as_ref()
                    .is_some_and(|action| action.placement.is_some() || action.movement.is_some())
            {
                continue;
            }
            let Some(operation) = &entry.operation else {
                continue;
            };
            if let RuleSource::Borrowed { source: borrowed } = source
                && operation.event_id <= borrowed.event_id
            {
                continue;
            }
            let claim = MinerStoneClaim {
                source,
                day_labourer: operation.clone(),
                round: self.state.round,
            };
            if !claims.contains(&claim) {
                claims.push(claim);
            }
        }
        if !claims.is_empty() {
            let paid: std::collections::HashSet<_> = self
                .state
                .lifecycle_trace
                .iter()
                .filter_map(|event| match &event.result {
                    Some(LifecycleResult::CardActionSpaceReceipt {
                        claim: Some(paid), ..
                    }) if paid.source == source && paid.round == self.state.round => {
                        Some(paid.day_labourer.event_id)
                    }
                    _ => None,
                })
                .collect();
            claims.retain(|claim| !paid.contains(&claim.day_labourer.event_id));
        }
        claims
    }
    pub(crate) fn miner_stone_spaces(&self, source: RuleSource) -> Vec<String> {
        if self.miner_stone_claims(source).is_empty() {
            return vec![];
        }
        self.state
            .spaces
            .iter()
            .filter(|space| {
                matches!(space.id.as_str(), "stone_1" | "stone_2")
                    && space.accumulation.get(&Good::Stone).copied().unwrap_or(0) > 0
            })
            .map(|space| space.id.clone())
            .collect()
    }
    pub(crate) fn validate_miner_receipt(
        &self,
        source: &AbilityReceiptSource,
        claim: &MinerStoneClaim,
        space: &str,
        receipt: &Inventory,
    ) -> Result<(), RuleError> {
        if source.source != claim.source
            || !self.miner_stone_claims(claim.source).contains(claim)
            || !matches!(space, "stone_1" | "stone_2")
            || self
                .state
                .spaces
                .iter()
                .find(|s| s.id == space)
                .is_none_or(|s| {
                    s.accumulation.get(&Good::Stone).copied().unwrap_or(0) == 0
                        || receipt
                            != &goods(&[(
                                Good::Stone,
                                s.accumulation.get(&Good::Stone).copied().unwrap_or(0),
                            )])
                })
        {
            return Err(RuleError::InvalidDecision(
                "Miner receipt lost its Day Labourer claim or current stone accumulation".into(),
            ));
        }
        Ok(())
    }
}
