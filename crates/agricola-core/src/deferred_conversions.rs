use super::*;
use crate::rounds::{LifecycleEffect, LifecycleResult};
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeferredConversionOutput {
    pub source: crate::mooch::ConversionSource,
    pub conversion: OperationRef,
    pub recipe_index: usize,
    pub goods: Inventory,
}

impl Game {
    pub(crate) fn defer_conversion_output(
        &mut self,
        player: usize,
        card: CardId,
        recipe_index: usize,
        output: &Inventory,
        operation: &OperationRef,
    ) -> Result<(), RuleError> {
        if output.is_empty() {
            return Ok(());
        }
        let source = self.conversion_source(player, card, recipe_index)?;
        self.state
            .deferred_conversion_outputs
            .push(DeferredConversionOutput {
                source,
                conversion: operation.clone(),
                recipe_index,
                goods: output.clone(),
            });
        Ok(())
    }

    pub(crate) fn queue_deferred_conversion_outputs(
        &mut self,
        queue: &mut VecDeque<LifecycleStep>,
        phase: Phase,
        round: u8,
        field_phase: &OperationRef,
        owner: Option<usize>,
    ) -> Result<(), RuleError> {
        let outputs: Vec<_> = self
            .state
            .deferred_conversion_outputs
            .iter()
            .filter(|output| {
                owner.is_none_or(|player| player == output.source.user())
                    && self.harvest_participates(output.source.user(), field_phase)
            })
            .cloned()
            .collect();
        for output in outputs {
            let operation =
                self.operation("deferred-conversion-fulfill", Some(field_phase.event_id))?;
            Self::queue_operation(
                queue,
                phase,
                round,
                &operation,
                Some(output.source.user()),
                LifecycleEffect::FulfillDeferredConversionOutput { output },
            );
        }
        Ok(())
    }

    pub(crate) fn fulfill_deferred_conversion_output(
        &mut self,
        output: DeferredConversionOutput,
    ) -> Result<LifecycleResult, RuleError> {
        let index = self
            .state
            .deferred_conversion_outputs
            .iter()
            .position(|pending| pending == &output)
            .ok_or_else(|| {
                RuleError::InvalidDecision(
                    "deferred conversion already fulfilled or changed".into(),
                )
            })?;
        let stock = &mut self.state.players[output.source.user()].inventory;
        for (&good, &amount) in &output.goods {
            stock
                .get(&good)
                .copied()
                .unwrap_or(0)
                .checked_add(amount)
                .ok_or_else(|| {
                    RuleError::InvalidDecision("deferred conversion output overflow".into())
                })?;
        }
        add_goods(stock, &output.goods);
        self.state.deferred_conversion_outputs.remove(index);
        Ok(LifecycleResult::DeferredConversionFulfillment { output })
    }
}
