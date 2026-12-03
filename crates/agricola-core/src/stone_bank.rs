use super::*;

impl Pending {
    fn stone_bank_retention(&self) -> Option<&AbilityReceiptSource> {
        self.take_retentions
            .iter()
            .map(|r| &r.source)
            .find(|source| source.card() == CardId::StoneBank)
    }

    pub(crate) fn original_resources_available_for_loan(&self) -> Option<Inventory> {
        let original = self.original_take_snapshot.as_ref()?;
        let mut resources = resource_lender::building_resources(original);
        if self.stone_bank_retention().is_some()
            && original.iter().any(|b| {
                b.base
                    && matches!(&b.from, GoodsSource::ActionSpace {space} if *space==self.space)
                    && b.goods.contains_key(&Good::Stone)
            })
        {
            farm_actions::pay_inventory(&mut resources, &goods(&[(Good::Stone, 1)])).ok()?;
        }
        Some(resources)
    }
}

impl Game {
    pub(crate) fn bank_taken_stone(&mut self, pending: &mut Pending) -> Result<(), RuleError> {
        let Some(retention) = pending.stone_bank_retention() else {
            return Ok(());
        };
        let source = self
            .stored_good_source(pending.player, CardId::StoneBank)
            .filter(|source| source.event_id == retention.activation_event_id())
            .ok_or_else(|| RuleError::InvalidDecision("stone bank source changed".into()))?;
        let Some(bundle) = pending.bundles.iter_mut().find(|b| {
            b.base
                && matches!(&b.from, GoodsSource::ActionSpace{space} if *space == pending.space)
                && b.goods.contains_key(&Good::Stone)
        }) else {
            return Ok(());
        };
        if bundle.goods.remove(&Good::Stone) != Some(1) {
            return Err(RuleError::InvalidDecision(
                "stone bank requires exactly one taken stone".into(),
            ));
        }
        let operation = self.operation("card-stock-deposit", pending.take_event_id)?;
        self.state.lifecycle_trace.push(LifecycleEvent {
            operation,
            action_cause: pending.action_cause(),
            boundary: None,
            round: self.state.round,
            actor: Some(pending.player),
            subject: None,
            result: Some(LifecycleResult::StoredGoodChange {
                source,
                good: Good::Stone,
                amount: 1,
                change: stored_goods::StoredGoodChange::Deposit,
            }),
        });
        Ok(())
    }
}
