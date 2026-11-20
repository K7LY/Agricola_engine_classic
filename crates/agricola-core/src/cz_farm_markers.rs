//! Purpose markers spend real pieces without running ordinary construction.
use super::*;

impl Game {
    pub(crate) fn queue_hops_receipt(
        &mut self,
        player: usize,
        source: AbilityReceiptSource,
        fences: u8,
        movement: &OperationRef,
    ) -> Result<(), RuleError> {
        let receive = self.operation("goods-receive", Some(movement.event_id))?;
        let bundle_id = self.allocate_id()?;
        let goods = goods(&[(Good::Food, u32::from(fences))]);
        let mut steps = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &receive,
            Some(player),
            rounds::LifecycleEffect::ReceiveAbility {
                from: GoodsSource::GeneralStock,
                player,
                bundle_id,
                source: source.clone(),
                goods: goods.clone(),
            },
        );
        for step in &mut steps {
            step.event.subject = Some(rounds::LifecycleSubject::AbilityReceipt {
                bundle_id,
                source: source.clone(),
                from: GoodsSource::GeneralStock,
                goods: goods.clone(),
            });
        }
        let position = self
            .state
            .lifecycle
            .iter()
            .position(|step| step.event.operation != *movement)
            .unwrap_or(self.state.lifecycle.len());
        for (offset, step) in steps.into_iter().enumerate() {
            self.state.lifecycle.insert(position + offset, step);
        }
        Ok(())
    }
}
