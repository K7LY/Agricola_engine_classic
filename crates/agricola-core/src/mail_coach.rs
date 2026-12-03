//! Original action goods held until the English Mail Coach returning-home phase.
use super::*;
use crate::rounds::LifecycleEffect;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeferredActionReceipt {
    pub player: usize,
    pub driver: crate::occupation_sources::RuleSource,
    pub cause: ActionUseCause,
    pub bundles: Vec<GoodsFact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeferredActionBundleSource {
    player: usize,
    driver: crate::occupation_sources::RuleSource,
    cause: ActionUseCause,
    bundle_id: u64,
}

impl Game {
    pub(crate) fn defer_mail_coach_goods(
        &mut self,
        pending: &mut Pending,
    ) -> Result<(), RuleError> {
        if self.state.phase != Phase::Work {
            return Ok(());
        }
        let Some(cause) = pending.action_cause() else {
            return Ok(());
        };
        let Some(driver) = (0..PLAYER_COUNT)
            .filter(|&owner| owner != pending.player)
            .find_map(|owner| {
                self.state
                    .card_table
                    .rule_cards(owner)
                    .ok()?
                    .iter()
                    .find_map(|&card| {
                        let definition = cards::card(card).ok()?;
                        definition
                            .modifiers
                            .contains(&cards::Modifier::DelayOtherActionGoods)
                            .then(|| {
                                self.state
                                    .card_table
                                    .rule_source(owner, card)
                                    .expect("live driver source")
                            })
                    })
            })
        else {
            return Ok(());
        };
        let mut bundles = vec![];
        for bundle in &mut pending.bundles {
            if !bundle.base
                || !matches!(
                    bundle.from,
                    GoodsSource::GeneralStock | GoodsSource::ActionSpace { .. }
                )
            {
                continue;
            }
            let delayed: Inventory = bundle
                .goods
                .iter()
                .filter(|(good, _)| **good != Good::Food)
                .map(|(&good, &amount)| (good, amount))
                .collect();
            if delayed.is_empty() {
                continue;
            }
            let mut held = bundle.clone();
            held.goods = delayed;
            bundle.goods.retain(|good, _| *good == Good::Food);
            // Food is a separate immediate receipt; reusing the held goods
            // operation would credit two bodies under one source identity.
            if !bundle.goods.is_empty() {
                bundle.bundle_id = self.allocate_id()?;
                bundle.receive_event_id = self.allocate_id()?;
            }
            bundles.push(held);
        }
        if !bundles.is_empty() {
            self.state
                .round_context
                .deferred_action_receipts
                .push(DeferredActionReceipt {
                    player: pending.player,
                    driver,
                    cause,
                    bundles,
                });
        }
        Ok(())
    }

    fn deferred_bundle_received(&self, bundle_id: u64) -> bool {
        self.state.lifecycle_trace.iter().any(|event| event.boundary.is_none()
            && matches!(&event.result, Some(LifecycleResult::DeferredActionReceipt { bundle_id: actual, .. }) if *actual == bundle_id))
    }

    fn remaining_deferred_receipt(&self, receipt: &DeferredActionReceipt) -> DeferredActionReceipt {
        let mut remaining = receipt.clone();
        for event in &self.state.lifecycle_trace {
            let (
                Some(LifecycleSubject::ActionPurchase { purchase, .. }),
                Some(LifecycleResult::PlayerTransfer { recipient, goods }),
            ) = (&event.subject, &event.result)
            else {
                continue;
            };
            if event.boundary.is_some()
                || purchase.seller != receipt.player
                || *recipient != receipt.player
                || *goods != crate::goods(&[(Good::Food, 1)])
            {
                continue;
            }
            if let Some(bundle) = remaining.bundles.iter_mut().find(|bundle| {
                bundle.bundle_id == purchase.bundle_id
                    && bundle.take_event_id == purchase.take_event_id
                    && bundle.receive_event_id == purchase.receive_event_id
                    && bundle.from == purchase.from
            }) {
                farm_actions::pay_inventory(
                    &mut bundle.goods,
                    &crate::goods(&[(purchase.terms.good, 1)]),
                )
                .expect("committed purchases only debit available held goods");
            }
        }
        remaining
    }

    pub(crate) fn deferred_action_purchase_target(
        &self,
        trigger_id: u64,
        terms: action_purchases::ActionPurchaseTerms,
    ) -> Option<(DeferredActionReceipt, GoodsFact)> {
        if !matches!(
            (self.state.phase, terms.first_in_round),
            (Phase::Work, true) | (Phase::ReturnHome, false)
        ) {
            return None;
        }
        for receipt in self.deferred_action_receipts() {
            let bundle = receipt.bundles.iter().find(|bundle| {
                (if terms.first_in_round {
                    bundle.take_event_id == trigger_id
                } else {
                    bundle.receive_event_id == trigger_id
                }) && bundle.goods.get(&terms.good).copied().unwrap_or(0) > 0
            });
            let Some(bundle) = bundle.cloned() else {
                continue;
            };
            let actual_boundary = if terms.first_in_round {
                self.state.trace.iter().any(|event| {
                    event.stage == Stage::GoodsTakeAfter
                        && event.action_cause == Some(receipt.cause)
                        && event.operation.as_ref().is_some_and(|operation| {
                            operation.event_id == trigger_id && operation.target == "goods-take"
                        })
                })
            } else {
                self.state.lifecycle_trace.iter().any(|event| {
                    event.boundary == Some(Boundary::Before)
                        && event.action_cause == Some(receipt.cause)
                        && event.operation.event_id == trigger_id
                        && event.operation.target == "goods-receive"
                })
            };
            if actual_boundary {
                return Some((receipt, bundle));
            }
        }
        None
    }

    pub(crate) fn deferred_action_receipts(&self) -> Vec<DeferredActionReceipt> {
        self.state
            .round_context
            .deferred_action_receipts
            .iter()
            .filter_map(|receipt| {
                let mut remaining = self.remaining_deferred_receipt(receipt);
                remaining
                    .bundles
                    .retain(|bundle| !self.deferred_bundle_received(bundle.bundle_id));
                (!remaining.bundles.is_empty()).then_some(remaining)
            })
            .collect()
    }

    pub(crate) fn deferred_action_received_aggregate(&self, receive_id: u64) -> Option<Inventory> {
        let original = self
            .state
            .round_context
            .deferred_action_receipts
            .iter()
            .find(|receipt| {
                receipt
                    .bundles
                    .iter()
                    .any(|bundle| bundle.receive_event_id == receive_id)
            })?;
        let mut goods = Inventory::new();
        if original
            .bundles
            .first()
            .is_some_and(|bundle| bundle.receive_event_id == receive_id)
        {
            for event in &self.state.lifecycle_trace {
                if event.boundary.is_none()
                    && let Some(LifecycleResult::DeferredActionReceipt { receipt, bundle_id }) =
                        &event.result
                    && receipt.player == original.player
                    && receipt.driver == original.driver
                    && receipt.cause == original.cause
                    && let Some(bundle) = receipt
                        .bundles
                        .iter()
                        .find(|bundle| bundle.bundle_id == *bundle_id)
                {
                    add_goods(&mut goods, &bundle.goods);
                    if let Some(returned) = self.returned_receipt_material(event.operation.event_id)
                    {
                        crate::farm_actions::pay_inventory(
                            &mut goods,
                            &crate::goods(&[(returned, 1)]),
                        )
                        .expect("returned good is part of the receipt");
                    }
                }
            }
        }
        Some(goods)
    }

    pub(crate) fn deferred_resource_loan_goods(
        &self,
        cause: ActionUseCause,
    ) -> Option<(Inventory, Inventory)> {
        let original = self
            .state
            .round_context
            .deferred_action_receipts
            .iter()
            .find(|receipt| receipt.cause == cause)?;
        let unbought = self.remaining_deferred_receipt(original);
        Some((
            resource_lender::building_resources(&original.bundles),
            resource_lender::building_resources(&unbought.bundles),
        ))
    }

    pub(crate) fn queue_mail_coach_receipts(
        &mut self,
        queue: &mut std::collections::VecDeque<LifecycleStep>,
        round: u8,
    ) -> Result<(), RuleError> {
        for receipt in self.deferred_action_receipts() {
            let loan_possible = self
                .state
                .card_table
                .rule_source(receipt.player, CardId::ResourceLender)
                .is_some()
                && self
                    .deferred_resource_loan_goods(receipt.cause)
                    .is_some_and(|(original, _)| !original.is_empty());
            let mut bodies = vec![];
            let mut after = vec![];
            for bundle in &receipt.bundles {
                let operation = OperationRef {
                    event_id: bundle.receive_event_id,
                    parent_event_id: Some(receipt.cause.action_event_id),
                    target: "goods-receive".into(),
                };
                let first = queue.len();
                Self::queue_operation(
                    queue,
                    Phase::ReturnHome,
                    round,
                    &operation,
                    Some(receipt.player),
                    LifecycleEffect::ReceiveDeferredActionBundle {
                        source: DeferredActionBundleSource {
                            player: receipt.player,
                            driver: receipt.driver,
                            cause: receipt.cause,
                            bundle_id: bundle.bundle_id,
                        },
                    },
                );
                for step in queue.iter_mut().skip(first) {
                    step.event.action_cause = Some(receipt.cause);
                    step.event.subject = Some(LifecycleSubject::DeferredActionReceipt {
                        receipt: receipt.clone(),
                        bundle_id: bundle.bundle_id,
                    });
                }
                // The original action delivers all its bundles before its receipt
                // reactions, including Resource Seller's combined opportunity.
                after.push(queue.pop_back().expect("receipt after boundary"));
                if loan_possible {
                    bodies.push(queue.pop_back().expect("receipt body"));
                }
            }
            if loan_possible {
                // Settle every buyer before the lender orders the remaining take.
                let operation =
                    self.operation("goods-take", Some(receipt.cause.action_event_id))?;
                let mut step = LifecycleStep::new(
                    Phase::ReturnHome,
                    round,
                    &operation,
                    Some(Boundary::During),
                    Some(receipt.player),
                    LifecycleEffect::None,
                );
                step.event.action_cause = Some(receipt.cause);
                queue.push_back(step);
                queue.extend(bodies);
            }
            queue.extend(after);
        }
        Ok(())
    }

    pub(crate) fn receive_deferred_action_bundle(
        &mut self,
        source: &DeferredActionBundleSource,
        operation: &OperationRef,
    ) -> Result<LifecycleResult, RuleError> {
        let original = self
            .state
            .round_context
            .deferred_action_receipts
            .iter()
            .find(|receipt| {
                receipt.player == source.player
                    && receipt.driver == source.driver
                    && receipt.cause == source.cause
            });
        if self.state.phase != Phase::ReturnHome || self.deferred_bundle_received(source.bundle_id)
        {
            return Err(RuleError::InvalidDecision(
                "deferred action receipt is no longer held".into(),
            ));
        }
        let mut receipt = self.remaining_deferred_receipt(original.ok_or_else(|| {
            RuleError::InvalidDecision("deferred action receipt source changed".into())
        })?);
        if self
            .state
            .round_context
            .deferred_resource_loans
            .contains(&receipt.cause.action_event_id)
        {
            for bundle in receipt
                .bundles
                .iter_mut()
                .filter(|bundle| resource_lender::eligible_bundle(bundle))
            {
                resource_lender::remove_building_resources(&mut bundle.goods);
            }
        }
        let bundle = receipt
            .bundles
            .iter()
            .find(|bundle| {
                bundle.bundle_id == source.bundle_id
                    && bundle.receive_event_id == operation.event_id
                    && operation.parent_event_id == Some(receipt.cause.action_event_id)
                    && operation.target == "goods-receive"
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("deferred bundle does not belong to its action".into())
            })?;
        for (&good, &amount) in &bundle.goods {
            self.state.players[receipt.player]
                .inventory
                .get(&good)
                .copied()
                .unwrap_or(0)
                .checked_add(amount)
                .ok_or_else(|| RuleError::InvalidDecision("receipt count overflow".into()))?;
        }
        add_goods(
            &mut self.state.players[receipt.player].inventory,
            &bundle.goods,
        );
        let animals = animal_actions::has_animals(&bundle.goods);
        if animals || Self::night_watch_bundle(bundle) {
            let after_index = self
                .state
                .lifecycle
                .iter()
                .position(|step| {
                    step.event.operation.event_id == bundle.receive_event_id
                        && step.event.boundary == Some(Boundary::After)
                })
                .expect("held receipt has its after boundary");
            if animals {
                self.open_housing(
                    receipt.player,
                    operation.clone(),
                    after_index + 1,
                    Some(receipt.cause),
                );
            } else {
                self.queue_night_watch_exchange(receipt.player, bundle, after_index + 1)?;
            }
        }
        Ok(LifecycleResult::DeferredActionReceipt {
            receipt,
            bundle_id: source.bundle_id,
        })
    }
}
