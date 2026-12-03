use crate::occupation_sources::RuleSource;

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ResourceLoanDraft {
    pub(crate) bonus: Good,
    pub(crate) order: Vec<Good>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResourceLoanTarget {
    Pending(ActionUseCause),
    Deferred(ActionUseCause),
}

pub(crate) struct ResourceLoanQuote {
    pub(crate) target: ResourceLoanTarget,
    pub(crate) resources: Inventory,
    bonus_types: Vec<Good>,
}

fn invalid() -> RuleError {
    RuleError::InvalidDecision("invalid Resource Lender choice".into())
}

pub(crate) fn eligible_bundle(bundle: &GoodsFact) -> bool {
    bundle.base
        && matches!(
            bundle.from,
            GoodsSource::ActionSpace { .. } | GoodsSource::GeneralStock
        )
}

pub(crate) fn remove_building_resources(goods: &mut Inventory) {
    goods.retain(|&good, _| !cards::is_building_resource(good));
}

pub(crate) fn building_resources(bundles: &[GoodsFact]) -> Inventory {
    let mut resources = Inventory::new();
    for bundle in bundles.iter().filter(|bundle| eligible_bundle(bundle)) {
        for (&good, &amount) in &bundle.goods {
            if cards::is_building_resource(good) && amount > 0 {
                *resources.entry(good).or_default() += amount;
            }
        }
    }
    resources
}

impl ResourceLoanQuote {
    pub(crate) fn choices(&self, draft: Option<&ResourceLoanDraft>) -> Vec<Good> {
        let Some(draft) = draft else {
            return self.bonus_types.clone();
        };
        let mut available = self.resources.clone();
        *available.entry(draft.bonus).or_default() += 1;
        for &good in &draft.order {
            farm_actions::pay_inventory(&mut available, &goods(&[(good, 1)]))
                .expect("draft chooses from the held resources");
        }
        available.into_keys().collect()
    }

    pub(crate) fn select(
        &self,
        draft: Option<&ResourceLoanDraft>,
        good: Good,
        round: u8,
    ) -> Result<(ResourceLoanDraft, bool), RuleError> {
        if !self.choices(draft).contains(&good) {
            return Err(invalid());
        }
        let mut selected = draft.cloned().unwrap_or(ResourceLoanDraft {
            bonus: good,
            order: vec![],
        });
        if draft.is_some() {
            selected.order.push(good);
        }
        let total = self
            .resources
            .values()
            .fold(1_u32, |sum, n| sum.saturating_add(*n));
        let complete = selected.order.len() as u32 == total.min(u32::from(14 - round));
        Ok((selected, complete))
    }
}

impl Game {
    pub(crate) fn resource_lender_source(&self, pending: &Pending) -> Option<RuleSource> {
        if pending.action_cause()?.action_event_id != pending.action_event_id
            || building_resources(&pending.bundles).is_empty()
        {
            return None;
        }
        self.state
            .card_table
            .rule_source(pending.player, CardId::ResourceLender)
    }

    pub(crate) fn release_resource_lender_hold(&mut self, pending: &mut Pending) {
        if pending.resource_lender_source.take().is_none() {
            return;
        }
        let resources = building_resources(&pending.bundles);
        add_goods(
            &mut self.state.players[pending.player].inventory,
            &resources,
        );
        if let Some(opportunity) = &mut pending.pieceworker {
            add_goods(&mut opportunity.funding, &resources);
        }
        if let Some(cause) = pending.action_cause() {
            pending.record_receipt(cause, pending.player, &resources);
        }
    }

    pub(crate) fn resource_loan_quote(
        &self,
        source: RuleSource,
        operation: &OperationRef,
        cause: Option<ActionUseCause>,
    ) -> Option<ResourceLoanQuote> {
        let cause = cause?;
        if source.card() != CardId::ResourceLender
            || source.user() != cause.player
            || !self.state.card_table.rule_source_live(source)
            || operation.target != "goods-take"
            || operation.parent_event_id != Some(cause.action_event_id)
        {
            return None;
        }
        let (target, original, resources) = if let Some(pending) =
            self.state.pending.as_ref().filter(|pending| {
                pending.resource_lender_source == Some(source)
                    && pending.stage == Stage::GoodsReceiptReactions
                    && pending.action_cause() == Some(cause)
                    && pending.take_event_id == Some(operation.event_id)
            }) {
            (
                ResourceLoanTarget::Pending(cause),
                building_resources(pending.original_take_snapshot.as_ref()?),
                building_resources(&pending.bundles),
            )
        } else if self.state.phase == Phase::ReturnHome
            && !self
                .state
                .round_context
                .deferred_resource_loans
                .contains(&cause.action_event_id)
        {
            let (original, resources) = self.deferred_resource_loan_goods(cause)?;
            (ResourceLoanTarget::Deferred(cause), original, resources)
        } else {
            return None;
        };
        (!original.is_empty()).then(|| ResourceLoanQuote {
            target,
            resources,
            bonus_types: original.into_keys().collect(),
        })
    }

    pub(crate) fn commit_resource_loan(
        &mut self,
        source: RuleSource,
        operation: &OperationRef,
        target: ResourceLoanTarget,
        order: &[Good],
    ) -> Result<(), RuleError> {
        let round = self.state.round;
        let physical = source.physical();
        self.state
            .card_table
            .create_reservations(card_table::ReservationBatch {
                owner: source.user(),
                source: physical.card,
                source_activation_event_id: physical.activation_event_id,
                cause_event_id: operation.event_id,
                created_round: round,
                receipts: order
                    .iter()
                    .enumerate()
                    .map(|(index, &good)| cards::ScheduledReceipt {
                        round: round + index as u8 + 1,
                        goods: goods(&[(good, 1)]),
                        resolution: cards::ReservationResolution::Receive,
                    })
                    .collect(),
                repeat: cards::ScheduleRepeat::PerTrigger,
            })
            .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
        match target {
            ResourceLoanTarget::Pending(cause) => {
                let pending = self
                    .state
                    .pending
                    .as_mut()
                    .filter(|pending| {
                        pending.action_cause() == Some(cause)
                            && pending.resource_lender_source == Some(source)
                    })
                    .ok_or_else(invalid)?;
                for bundle in pending
                    .bundles
                    .iter_mut()
                    .filter(|bundle| eligible_bundle(bundle))
                {
                    remove_building_resources(&mut bundle.goods);
                }
                pending.resource_lender_source = None;
            }
            ResourceLoanTarget::Deferred(cause) => {
                self.state
                    .round_context
                    .deferred_resource_loans
                    .insert(cause.action_event_id);
            }
        }
        Ok(())
    }
}
