//! Optional doubling separates a physical action take, its fixed bonus and artist tolls.
use crate::rule_actions::AbilityReceiptSource;
use crate::{Game, Good, GoodsSource, Inventory, Pending, RuleError, Stage, cards::CardId};
use serde::{Deserialize, Serialize};

const FISHING_TOLL_CARDS: [CardId; 5] = [
    CardId::FishingRod,
    CardId::Raft,
    CardId::Canoe,
    CardId::FishTrap,
    CardId::LandingNet,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionFoodPayment {
    pub source: crate::occupation_sources::RuleSource,
    pub goods: Inventory,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionFoodDouble {
    pub source: AbilityReceiptSource,
    pub food: u32,
    pub bonus_bundle_id: u64,
    pub payments: Vec<ActionFoodPayment>,
}

fn physical_action_food(pending: &Pending) -> Option<u32> {
    pending
        .bundles
        .iter()
        .filter(|bundle| {
            bundle.base
                && matches!(&bundle.from,GoodsSource::ActionSpace {space} if space==&pending.space)
        })
        .try_fold(0u32, |total, bundle| {
            total.checked_add(bundle.goods.get(&Good::Food).copied().unwrap_or(0))
        })
}

impl Game {
    /// Food promised to an accepted double is unavailable to a new ability
    /// payment. Only the physical take and its fixed bonus fund that promise;
    /// unresolved rewards remain independent until actually received.
    pub(crate) fn action_food_ability_payment_available(
        &self,
        player: usize,
        payment: &Inventory,
    ) -> bool {
        payment.get(&Good::Food).copied().unwrap_or(0) <= self.unreserved_action_food(player)
    }

    pub(crate) fn unreserved_action_food(&self, player: usize) -> u32 {
        let mut reserved = self.unpaid_action_food_fee_food(player);
        let mut pending = self.state.pending.as_ref();
        while let Some(action) = pending {
            if action.player == player
                && let Some(contract) = &action.action_food_double
            {
                let mut incoming = action
                    .bundles
                    .iter()
                    .skip(action.received_count)
                    .filter(|bundle| {
                        bundle.bundle_id == contract.bonus_bundle_id
                            || (bundle.base
                                && matches!(&bundle.from,
                                GoodsSource::ActionSpace { space } if space == &action.space))
                    })
                    .fold(0u32, |total, bundle| {
                        total.saturating_add(bundle.goods.get(&Good::Food).copied().unwrap_or(0))
                    });
                if contract.source.card() == CardId::Juggler {
                    incoming =
                        incoming.saturating_add(self.queued_ability_food(contract.bonus_bundle_id));
                }
                reserved = reserved.saturating_add(
                    u32::try_from(contract.payments.len())
                        .unwrap_or(u32::MAX)
                        .saturating_sub(incoming),
                );
            }
            pending = action.suspended_pending.as_deref();
        }
        self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            .saturating_sub(reserved)
    }

    fn action_food_payments(
        &self,
        player: usize,
        source: CardId,
    ) -> Result<Vec<ActionFoodPayment>, RuleError> {
        let mut payments = vec![];
        let toll_cards: Vec<_> = match source {
            CardId::Fisherman => FISHING_TOLL_CARDS.to_vec(),
            CardId::Juggler => [
                101311, 101167, 101257, 101249, 101269, 101212, 101342, 101169,
            ]
            .map(|numeric| CardId::try_from(numeric).expect("classic artist identity"))
            .to_vec(),
            _ => {
                return Err(RuleError::InvalidDecision(
                    "unknown action food double source".into(),
                ));
            }
        };
        for recipient in 0..self.state.players.len() {
            if recipient == player {
                continue;
            }
            let owned = self
                .state
                .card_table
                .rule_cards(recipient)
                .expect("known player");
            for &card in &toll_cards {
                if owned.contains(&card) {
                    payments.push(ActionFoodPayment {
                        source: self
                            .state
                            .card_table
                            .rule_source(recipient, card)
                            .expect("live toll source"),
                        goods: crate::goods(&[(Good::Food, 1)]),
                    });
                }
            }
        }
        Ok(payments)
    }
    fn validate_action_food_recipients(
        &self,
        payments: &[ActionFoodPayment],
    ) -> Result<(), RuleError> {
        for recipient in 0..self.state.players.len() {
            let amount = u32::try_from(
                payments
                    .iter()
                    .filter(|payment| payment.source.user() == recipient)
                    .count(),
            )
            .map_err(|_| RuleError::InvalidDecision("action food toll overflow".into()))?;
            if self.state.players[recipient]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                .checked_add(amount)
                .is_none()
            {
                return Err(RuleError::InvalidDecision(
                    "action food recipient overflow".into(),
                ));
            }
        }
        Ok(())
    }
    pub(crate) fn action_food_double_payments(
        &self,
        player: usize,
        food: u32,
    ) -> Result<Vec<ActionFoodPayment>, RuleError> {
        let pending = self
            .state
            .pending
            .as_ref()
            .filter(|pending| {
                pending.player == player
                    && ((pending.space == "fishing" && pending.stage == Stage::GoodsTakeBody)
                        || (["traveling_players", "p5_build_room_or_traveling_players"]
                            .contains(&pending.space.as_str())
                            && pending.stage == Stage::GoodsTakeSettlement
                            && pending.taken
                            && pending.received_count == pending.bundles.len()
                            && pending
                                .action_cause()
                                .is_some_and(|cause| cause.player == player)))
                    && pending.action_food_double.is_none()
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("action food double lost its pending take".into())
            })?;
        let physical = physical_action_food(pending)
            .ok_or_else(|| RuleError::InvalidDecision("action food quantity overflow".into()))?;
        if physical == 0 || physical != food {
            return Err(RuleError::InvalidDecision(
                "action food double does not match physical Food".into(),
            ));
        }
        let source = if pending.space == "fishing" {
            CardId::Fisherman
        } else {
            CardId::Juggler
        };
        let payments = self.action_food_payments(player, source)?;
        let available = self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            .checked_add(if source == CardId::Fisherman {
                food.checked_mul(2).ok_or_else(|| {
                    RuleError::InvalidDecision("action food double overflow".into())
                })?
            } else {
                food
            })
            .ok_or_else(|| RuleError::InvalidDecision("action food inventory overflow".into()))?;
        if usize::try_from(available).expect("Food fits usize") < payments.len() {
            return Err(RuleError::InsufficientGoods);
        }
        self.validate_action_food_recipients(&payments)?;
        Ok(payments)
    }
    pub(crate) fn record_action_food_double(
        &mut self,
        player: usize,
        source: AbilityReceiptSource,
        food: u32,
    ) -> Result<(), RuleError> {
        let payments = self.action_food_double_payments(player, food)?;
        let trigger = self
            .state
            .pending
            .as_ref()
            .and_then(|pending| pending.take_event_id);
        if source.key != source.source.boundary_key(0)
            || source.source.user() != player
            || !self.state.card_table.rule_source_live(source.source)
            || !matches!(source.card(), CardId::Fisherman | CardId::Juggler)
            || self.state.pending.as_ref().is_none_or(|pending| {
                (pending.space == "fishing") != (source.card() == CardId::Fisherman)
            })
            || trigger != Some(source.trigger_event_id)
        {
            return Err(RuleError::InvalidDecision(
                "action food double requires its bound take ability".into(),
            ));
        }
        let bundle_id = self.allocate_id()?;
        let receive_event_id = self.allocate_id()?;
        let pending = self
            .state
            .pending
            .as_mut()
            .expect("validated action food take");
        let action_cause = pending.action_cause();
        if source.card() == CardId::Fisherman {
            pending.bundles.push(crate::GoodsFact {
                bundle_id,
                receive_event_id,
                goods: crate::goods(&[(Good::Food, food)]),
                from: GoodsSource::GeneralStock,
                cause: crate::ActionCause {
                    event_id: pending.action_event_id,
                    space: pending.space.clone(),
                },
                take_event_id: source.trigger_event_id,
                base: false,
            });
        }
        pending.action_food_double = Some(ActionFoodDouble {
            source: source.clone(),
            food,
            bonus_bundle_id: bundle_id,
            payments,
        });
        if source.card() == CardId::Juggler {
            let operation = crate::OperationRef {
                event_id: receive_event_id,
                parent_event_id: Some(source.trigger_event_id),
                target: "goods-receive".into(),
            };
            let goods = crate::goods(&[(Good::Food, food)]);
            let mut queue = std::collections::VecDeque::new();
            Self::queue_operation(
                &mut queue,
                self.state.phase,
                self.state.round,
                &operation,
                Some(player),
                crate::rounds::LifecycleEffect::ReceiveAbility {
                    from: GoodsSource::GeneralStock,
                    player,
                    bundle_id,
                    source: source.clone(),
                    goods: goods.clone(),
                },
            );
            for step in &mut queue {
                step.event.action_cause = action_cause;
                step.event.subject = Some(crate::rounds::LifecycleSubject::AbilityReceipt {
                    bundle_id,
                    source: source.clone(),
                    from: GoodsSource::GeneralStock,
                    goods: goods.clone(),
                });
            }
            queue.append(&mut self.state.lifecycle);
            self.state.lifecycle = queue;
        }
        Ok(())
    }
    pub(crate) fn queue_action_food_fees(
        &mut self,
        pending: &mut Pending,
    ) -> Result<(), RuleError> {
        let Some(contract) = pending.action_food_double.take() else {
            return Ok(());
        };
        if pending.received_count != pending.bundles.len() {
            return Err(RuleError::InvalidDecision(
                "action food fees require completed receipts".into(),
            ));
        }
        let operation = self.operation("goods-transfer", Some(contract.source.trigger_event_id))?;
        let mut queue = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(pending.player),
            crate::rounds::LifecycleEffect::TransferActionFoodFees {
                payer: pending.player,
                contract: contract.clone(),
            },
        );
        for step in &mut queue {
            step.event.subject = Some(crate::rounds::LifecycleSubject::ActionFoodDouble {
                contract: contract.clone(),
            });
        }
        self.state.lifecycle.extend(queue);
        Ok(())
    }
    pub(crate) fn transfer_action_food_fees(
        &mut self,
        payer: usize,
        contract: &ActionFoodDouble,
    ) -> Result<(), RuleError> {
        let bonus_received = match contract.source.card() {
            CardId::Fisherman => self.state.pending.as_ref().is_some_and(|pending| {
                pending.bundles.iter().any(|bundle| {
                    bundle.bundle_id == contract.bonus_bundle_id && !bundle.base
                        && bundle.from == GoodsSource::GeneralStock
                        && bundle.goods == crate::goods(&[(Good::Food, contract.food)])
                })
            }),
            CardId::Juggler => self.state.lifecycle_trace.iter().any(|event| {
                event.boundary.is_none() && matches!(&event.result,
                    Some(crate::rounds::LifecycleResult::AbilityReceipt { bundle_id, source, goods, .. })
                        if *bundle_id == contract.bonus_bundle_id && source == &contract.source
                            && goods == &crate::goods(&[(Good::Food, contract.food)]))
            }),
            _ => false,
        };
        if contract.source.key != contract.source.source.boundary_key(0)
            || contract.source.source.user() != payer
            || !self
                .state
                .card_table
                .rule_source_live(contract.source.source)
            || !matches!(contract.source.card(), CardId::Fisherman | CardId::Juggler)
            || self.action_food_payments(payer, contract.source.card())? != contract.payments
            || !self.state.pending.as_ref().is_some_and(|pending| {
                pending.player == payer
                    && pending.take_event_id == Some(contract.source.trigger_event_id)
                    && pending.taken
                    && pending.received_count == pending.bundles.len()
                    && physical_action_food(pending) == Some(contract.food)
                    && (pending.space == "fishing") == (contract.source.card() == CardId::Fisherman)
                    && bonus_received
            })
        {
            return Err(RuleError::InvalidDecision(
                "stale action food contract".into(),
            ));
        }
        self.validate_action_food_recipients(&contract.payments)?;
        let total = u32::try_from(contract.payments.len()).expect("bounded classic toll cards");
        let cost: Inventory = crate::goods(&[(Good::Food, total)]);
        crate::farm_actions::pay_inventory(&mut self.state.players[payer].inventory, &cost)?;
        for payment in &contract.payments {
            crate::add_goods(
                &mut self.state.players[payment.source.user()].inventory,
                &payment.goods,
            );
        }
        Ok(())
    }
}
