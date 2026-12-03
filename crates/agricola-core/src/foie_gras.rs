//! An earlier visit can earn food only from a later distinct person's visit.
use crate::occupation_sources::PhysicalRuleSource;
use crate::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MiddleBoardSpace {
    Fishing,
    ReedBank,
}
impl MiddleBoardSpace {
    fn paired(self) -> Self {
        match self {
            Self::Fishing => Self::ReedBank,
            Self::ReedBank => Self::Fishing,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Fishing => "fishing",
            Self::ReedBank => "reed_bank",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FoieGrasClaim {
    source: PhysicalRuleSource,
    waits_for: MiddleBoardSpace,
    person: WorkerIdentity,
}

impl Game {
    pub(crate) fn settle_foie_gras_action(&mut self, pending: &Pending) -> Result<(), RuleError> {
        if self.state.phase != Phase::Work
            || self.state.card_table.activation(CardId::FoieGras).is_none()
        {
            return Ok(());
        }
        let space = match pending.space.as_str() {
            "fishing" => MiddleBoardSpace::Fishing,
            "reed_bank" => MiddleBoardSpace::ReedBank,
            _ => return Ok(()),
        };
        if pending.action_use.placement.is_none() && pending.action_use.movement.is_none() {
            return Ok(());
        }
        let Some(person) = self.worker_identity(pending.player, pending.worker) else {
            return Ok(());
        };

        let mut earned = Vec::new();
        self.state.round_context.foie_gras_claims.retain(|&claim| {
            if claim.waits_for == space
                && (claim.source.owner != pending.player || claim.person != person)
            {
                earned.push(claim.source);
                false
            } else {
                true
            }
        });
        for source in earned {
            if self
                .state
                .card_table
                .physical_rule_source(source.owner, source.card)
                == Some(source)
            {
                self.queue_card_receipts(
                    source.card,
                    source.activation_event_id,
                    pending.action_event_id,
                    vec![(source.owner, goods(&[(Good::Food, 2)]))],
                    pending.action_cause(),
                )?;
            }
        }
        let waits_for = space.paired();
        if let Some(source) = self
            .state
            .card_table
            .physical_rule_source(pending.player, CardId::FoieGras)
            && self.space_occupants(waits_for.id()).is_empty()
            && !self.state.trace[self.state.round_context.work_trace_start..]
                .iter()
                .any(|event| event.stage == Stage::ActionUseAfter && event.space == waits_for.id())
        {
            self.state
                .round_context
                .foie_gras_claims
                .push(FoieGrasClaim {
                    source,
                    waits_for,
                    person,
                });
        }
        Ok(())
    }
}
