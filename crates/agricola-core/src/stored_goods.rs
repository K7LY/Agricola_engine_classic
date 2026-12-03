//! Stored goods belong to a successful card activation. Actual Body results own
//! the balance; a placement payment buys one operation, not a reusable permission.
use crate::{
    card_table::CardPlayHistory, occupation_sources::RuleSource, rounds::LifecycleEffect, *,
};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum StoredGoodAction {
    ExchangeGiftSheep,
    Deposit { amount: u32 },
    Withdraw { amount: u32 },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum StoredGoodChange {
    Deposit,
    BakingSubstitution {
        choice: u64,
    },
    AuctionPayment {
        reservation_id: u64,
    },
    HarvestDeposit {
        harvest: crate::bountiful_harvest::HarvestScope,
        receipt_key: BoundaryKey,
        trigger_event_id: u64,
    },
    SupplyDeposit {
        round_event_id: u64,
    },
    TriggeredSupplyDeposit {
        receipt_key: BoundaryKey,
        trigger_event_id: u64,
    },
    ElderAction {
        receipt_key: BoundaryKey,
        trigger_event_id: u64,
        action: ElderAction,
    },
    AccountantPurchase {
        receipt_key: BoundaryKey,
        trigger_event_id: u64,
        product: Good,
    },
    TriggeredSupplyReturn {
        receipt_key: BoundaryKey,
        trigger_event_id: u64,
    },
    RoundFuel {
        round_event_id: u64,
    },
    PlacementPayment {
        worker_event_id: u64,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElderAction {
    Fishing,
    Bake,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardStockDestination {
    Owner,
    GeneralSupply,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlacementPermission {
    SourceAccess(RuleSource),
    StoredFood {
        source: CardPlayHistory,
        payment_event_id: Option<u64>,
    },
}
pub(crate) fn on_play_deposit(card: CardId) -> Option<(Good, std::ops::RangeInclusive<u32>)> {
    match card {
        CardId::Bureaucrat => Some((Good::Food, 0..=3)),
        CardId::JeneverDistillery => Some((Good::Wood, 1..=4)),
        _ => None,
    }
}

pub(crate) fn ledger_card_stock_good(card: CardId) -> Option<Good> {
    match card {
        CardId::Bureaucrat
        | CardId::BountifulHarvest
        | CardId::OakCask
        | CardId::Brakelhuhner
        | CardId::KitchenTable
        | CardId::FreeRangeChickens
        | CardId::WormBait
        | CardId::Accountant
        | CardId::Elder => Some(Good::Food),
        CardId::StoneBank | CardId::DiamondTradingPost => Some(Good::Stone),
        CardId::GrainSilo => Some(Good::Grain),
        CardId::BeanBasket => Some(Good::Vegetable),
        CardId::Brickyard | CardId::Golem => Some(Good::Clay),
        CardId::PineForest | CardId::CutWillows | CardId::JeneverDistillery => Some(Good::Wood),
        _ => None,
    }
}

impl Game {
    pub(crate) fn stored_good_source(&self, owner: usize, card: CardId) -> Option<CardPlayHistory> {
        if !self.state.card_table.owned(owner).ok()?.contains(&card) {
            return None;
        }
        let activation = self.state.card_table.activation(card)?;
        self.state.card_table.successful_plays().find(|source| {
            source.owner == owner && source.card == card && source.event_id == activation.event_id
        })
    }
    fn require_active_stored_good_source(&self, source: CardPlayHistory) -> Result<(), RuleError> {
        if (ledger_card_stock_good(source.card).is_none() && source.card != CardId::Cosmographer)
            || self.stored_good_source(source.owner, source.card) != Some(source)
            || !self.state.card_table.effect_is_active(source.card)
        {
            return Err(RuleError::InvalidDecision(
                "stored-good source changed".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn stored_good_remaining(&self, source: CardPlayHistory, good: Good) -> u32 {
        if source.card == CardId::Cosmographer {
            return u32::from(
                self.state.players[source.owner]
                    .farm
                    .cosmography()
                    .is_some_and(|markers| match good {
                        Good::Reed => markers.reed.is_some(),
                        Good::Stone => markers.stone.is_some(),
                        _ => false,
                    }),
            );
        }
        let mut balance = match (source.card, good) {
            (CardId::Golem, Good::Clay) => self.golem_paid_clay(source),
            (CardId::BeanBasket, Good::Vegetable)
            | (CardId::Brakelhuhner | CardId::Elder, Good::Food) => 2,
            (CardId::DiamondTradingPost, Good::Stone) => 3,
            _ => 0,
        };
        for event in self
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none())
        {
            match &event.result {
                Some(LifecycleResult::ImmediateCardReceipt {
                    stored_food: Some(payment),
                    ..
                }) if good == Good::Food
                    && payment.source.physical().card == source.card
                    && payment.source.physical().owner == source.owner
                    && payment.source.physical().activation_event_id == source.event_id =>
                {
                    balance = balance
                        .checked_sub(payment.amount.get())
                        .expect("payment requires stored food");
                }
                Some(LifecycleResult::DisasterDues {
                    outcome: crate::year_of_disaster::DisasterPayment::StoredFood { stock },
                    ..
                }) if *stock == source && good == Good::Food => {
                    balance = balance
                        .checked_sub(1)
                        .expect("assessment requires stored food");
                }
                Some(LifecycleResult::StoredGoodChange {
                    source: actual,
                    good: actual_good,
                    amount,
                    change,
                }) if *actual == source && *actual_good == good => match change {
                    StoredGoodChange::Deposit
                    | StoredGoodChange::BakingSubstitution { .. }
                    | StoredGoodChange::SupplyDeposit { .. }
                    | StoredGoodChange::TriggeredSupplyDeposit { .. }
                    | StoredGoodChange::HarvestDeposit { .. } => {
                        balance = balance.checked_add(*amount).expect("stored quantity fits")
                    }
                    StoredGoodChange::PlacementPayment { .. }
                    | StoredGoodChange::RoundFuel { .. }
                    | StoredGoodChange::AuctionPayment { .. }
                    | StoredGoodChange::AccountantPurchase { .. }
                    | StoredGoodChange::ElderAction { .. }
                    | StoredGoodChange::TriggeredSupplyReturn { .. } => {
                        balance = balance
                            .checked_sub(*amount)
                            .expect("payment cannot exceed stored quantity")
                    }
                },
                Some(LifecycleResult::ImmediateCardReceipt {
                    card,
                    activation_event_id,
                    from: GoodsSource::CardStock { .. },
                    goods,
                    ..
                }) if *card == source.card && *activation_event_id == source.event_id => {
                    balance = balance
                        .checked_sub(goods.get(&good).copied().unwrap_or(0))
                        .expect("withdrawal cannot exceed stored quantity")
                }
                _ => {}
            }
        }
        balance
    }
    pub(crate) fn brakel_hen_points(&self, player: usize) -> i32 {
        let retains_food = self
            .stored_good_source(player, CardId::Brakelhuhner)
            .filter(|source| self.require_active_stored_good_source(*source).is_ok())
            .is_some_and(|source| self.stored_good_remaining(source, Good::Food) >= 4);
        2 * i32::from(retains_food)
    }
    fn available_stored_good(&self, source: CardPlayHistory, good: Good) -> u32 {
        let reserved: u32 = self
            .state
            .lifecycle
            .iter()
            .filter_map(|step| match step.effect {
                LifecycleEffect::WithdrawStoredGood {
                    source: actual,
                    good: actual_good,
                    amount,
                    ..
                } if actual == source && actual_good == good => Some(amount),
                _ => None,
            })
            .sum();
        self.stored_good_remaining(source, good)
            .checked_sub(reserved)
            .expect("withdrawal reservations fit stock")
    }
    fn withdrawable_stored_good(&self, source: CardPlayHistory, good: Good) -> u32 {
        let unpaid_placement = good == Good::Food
            && self.state.pending.as_ref().is_some_and(|pending| {
                matches!(pending.placement_permission,
                    Some(PlacementPermission::StoredFood {
                        source: actual,
                        payment_event_id: None,
                    }) if actual == source)
            });
        self.available_stored_good(source, good)
            .checked_sub(u32::from(unpaid_placement))
            .expect("accepted placement reserves one stored Food")
    }
    fn auction_food_stores(
        &self,
        player: usize,
    ) -> impl Iterator<Item = (CardPlayHistory, u32)> + '_ {
        // Spending from the chicken stock first cannot cost more points than
        // the one point per Food awarded by Bountiful Harvest.
        [CardId::FreeRangeChickens, CardId::BountifulHarvest]
            .into_iter()
            .filter_map(move |card| self.stored_good_source(player, card))
            .filter(|&source| self.require_active_stored_good_source(source).is_ok())
            .map(|source| (source, self.withdrawable_stored_good(source, Good::Food)))
    }

    pub(crate) fn auction_available_food(&self, player: usize) -> u32 {
        let stock = self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        self.auction_food_stores(player)
            .fold(stock, |total, (_, stored)| total.saturating_add(stored))
    }

    pub(crate) fn pay_auction_from_personal_supply(
        &mut self,
        player: usize,
        reservation_id: u64,
        food: u32,
        operation: &OperationRef,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let held = self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        let from_stock = held.min(food);
        let mut remaining = food - from_stock;
        let debits: Vec<_> = self
            .auction_food_stores(player)
            .filter_map(|(source, balance)| {
                let amount = balance.min(remaining);
                remaining -= amount;
                (amount > 0).then_some((source, amount))
            })
            .collect();
        if remaining != 0 {
            return Err(RuleError::InsufficientGoods);
        }
        crate::farm_actions::pay_inventory(
            &mut self.state.players[player].inventory,
            &crate::goods(&[(Good::Food, from_stock)]),
        )?;
        for (source, amount) in debits {
            let debit_operation = self.operation("card-stock-payment", Some(operation.event_id))?;
            self.state
                .lifecycle_trace
                .push(crate::rounds::LifecycleEvent {
                    action_cause,
                    operation: debit_operation,
                    boundary: None,
                    round: self.state.round,
                    actor: Some(player),
                    subject: None,
                    result: Some(LifecycleResult::StoredGoodChange {
                        source,
                        good: Good::Food,
                        amount,
                        change: StoredGoodChange::AuctionPayment { reservation_id },
                    }),
                });
        }
        Ok(())
    }
    fn deposited(&self, source: CardPlayHistory) -> bool {
        self.state.lifecycle_trace.iter().any(|event| event.boundary.is_none() && matches!(event.result,Some(LifecycleResult::StoredGoodChange {source:actual,change:StoredGoodChange::Deposit,..}) if actual==source))
    }
    fn used_stored_placement(&self, source: CardPlayHistory) -> bool {
        self.state.lifecycle_trace.iter().any(|event| event.round==self.state.round && event.boundary.is_none() && matches!(event.result,Some(LifecycleResult::StoredGoodChange {source:actual,change:StoredGoodChange::PlacementPayment {..},..}) if actual==source))
    }
    pub(crate) fn queue_stored_good_deposit(
        &mut self,
        source: CardPlayHistory,
        maximum: u32,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let operation = self.operation("card-stock", Some(source.event_id))?;
        let mut marker = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &operation,
            None,
            Some(source.owner),
            LifecycleEffect::AwaitStoredGoodDeposit { source, maximum },
        );
        marker.event.action_cause = cause;
        self.state.lifecycle.push_front(marker);
        Ok(())
    }
    pub(crate) fn stored_good_deposit_choices(&self) -> Option<Vec<Command>> {
        let LifecycleEffect::AwaitStoredGoodDeposit { source, maximum } =
            self.state.lifecycle.front()?.effect
        else {
            return None;
        };
        if self.require_active_stored_good_source(source).is_err() {
            return Some(vec![]);
        }
        let (good, amounts) = on_play_deposit(source.card)?;
        let max = maximum.min(
            self.state.players[source.owner]
                .inventory
                .get(&good)
                .copied()
                .unwrap_or(0),
        );
        Some(
            amounts
                .take_while(|&amount| amount <= max)
                .map(|amount| Command::UseStoredGood {
                    player: source.owner,
                    source,
                    action: StoredGoodAction::Deposit { amount },
                })
                .collect(),
        )
    }
    pub(crate) fn stored_good_choices(&self, player: usize) -> Vec<Command> {
        if self.state.phase == Phase::GameComplete
            || self.state.lifecycle.iter().any(|step| {
                matches!(
                    step.effect,
                    LifecycleEffect::WithdrawStoredGood { .. }
                        | LifecycleEffect::ExchangeGiftSheep { .. }
                        | LifecycleEffect::ChangeStoredGood { .. }
                )
            })
        {
            return vec![];
        }
        let gift = self.state.players[player]
            .gift_sheep
            .first()
            .copied()
            .filter(|_| !self.vegetarian_animal_food_forbidden(player))
            .map(|source| Command::UseStoredGood {
                player,
                source,
                action: StoredGoodAction::ExchangeGiftSheep,
            });
        [
            CardId::Bureaucrat,
            CardId::BountifulHarvest,
            CardId::OakCask,
            CardId::JeneverDistillery,
            CardId::DiamondTradingPost,
            CardId::Brakelhuhner,
            CardId::Elder,
            CardId::FreeRangeChickens,
        ]
        .into_iter()
        .filter_map(|card| self.stored_good_source(player, card))
        .filter(|&source| self.require_active_stored_good_source(source).is_ok())
        .flat_map(|source| {
            let good = ledger_card_stock_good(source.card).expect("withdrawable stock");
            let balance = self.withdrawable_stored_good(source, good);
            let minimum = if source.card == CardId::OakCask {
                balance.max(1)
            } else {
                1
            };
            (minimum..=balance).map(move |amount| Command::UseStoredGood {
                player,
                source,
                action: StoredGoodAction::Withdraw { amount },
            })
        })
        .chain(gift)
        .collect()
    }
    pub(crate) fn use_stored_good(
        &mut self,
        player: usize,
        source: CardPlayHistory,
        action: StoredGoodAction,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if player != source.owner {
            return Err(RuleError::WrongPlayer {
                expected: source.owner,
                actual: player,
            });
        }
        let mut queue = VecDeque::new();
        if action != StoredGoodAction::ExchangeGiftSheep {
            self.require_active_stored_good_source(source)?;
        }
        match action {
            StoredGoodAction::ExchangeGiftSheep => {
                if !self
                    .stored_good_choices(player)
                    .contains(&Command::UseStoredGood {
                        player,
                        source,
                        action,
                    })
                {
                    return Err(RuleError::InvalidDecision(
                        "gift sheep is unavailable".into(),
                    ));
                }
                self.begin_conversion_attempt(player);
                let action_cause = self.active_action_conversion_cause(player);
                let operation = self.operation("goods-convert", Some(source.event_id))?;
                Self::queue_operation(
                    &mut queue,
                    self.state.phase,
                    self.state.round,
                    &operation,
                    Some(player),
                    LifecycleEffect::ExchangeGiftSheep { source },
                );
                for step in &mut queue {
                    step.event.action_cause = action_cause;
                    step.event.result = Some(LifecycleResult::Conversion {
                        input: goods(&[(Good::Sheep, 1)]),
                        output: goods(&[(Good::Food, 2)]),
                        transfer_target: GoodsSource::GeneralStock,
                    });
                }
                if self.state.lifecycle.is_empty() && self.state.pending.is_none() {
                    queue.push_back(LifecycleStep::new(
                        self.state.phase,
                        self.state.round,
                        &operation,
                        None,
                        None,
                        LifecycleEffect::RestoreDecisionPlayer {
                            player: self.state.current_player,
                        },
                    ));
                }
            }
            StoredGoodAction::Deposit { amount } => {
                let good = ledger_card_stock_good(source.card).expect("validated stored good");
                let Some(marker) = self.state.lifecycle.front() else {
                    return Err(RuleError::InvalidDecision(
                        "not awaiting a card deposit".into(),
                    ));
                };
                let LifecycleEffect::AwaitStoredGoodDeposit {
                    source: expected,
                    maximum,
                } = marker.effect
                else {
                    return Err(RuleError::InvalidDecision(
                        "not awaiting a card deposit".into(),
                    ));
                };
                if source != expected
                    || amount > maximum
                    || !on_play_deposit(source.card)
                        .is_some_and(|(_, amounts)| amounts.contains(&amount))
                    || self.deposited(source)
                    || amount
                        > self.state.players[player]
                            .inventory
                            .get(&good)
                            .copied()
                            .unwrap_or(0)
                {
                    return Err(RuleError::InvalidDecision("invalid card deposit".into()));
                }
                let cause = marker.event.action_cause;
                self.state.lifecycle.pop_front();
                let operation = self.operation(
                    if amount == 0 {
                        "card-stock"
                    } else {
                        "goods-pay"
                    },
                    Some(source.event_id),
                )?;
                Self::queue_operation(
                    &mut queue,
                    self.state.phase,
                    self.state.round,
                    &operation,
                    Some(player),
                    LifecycleEffect::ChangeStoredGood {
                        source,
                        good,
                        amount,
                        change: StoredGoodChange::Deposit,
                    },
                );
                for step in &mut queue {
                    step.event.action_cause = cause;
                    step.event.subject = Some(LifecycleSubject::StoredGoodPayment {
                        source,
                        good,
                        amount,
                        from: GoodsSource::PlayerStock { player },
                        to: GoodsSource::CardStock {
                            card: source.card,
                            activation_event_id: source.event_id,
                        },
                    });
                }
            }
            StoredGoodAction::Withdraw { amount } => {
                let good = ledger_card_stock_good(source.card).expect("validated stored good");
                if !self
                    .stored_good_choices(player)
                    .contains(&Command::UseStoredGood {
                        player,
                        source,
                        action,
                    })
                    || amount == 0
                    || amount > self.withdrawable_stored_good(source, good)
                {
                    return Err(RuleError::InvalidDecision("invalid card withdrawal".into()));
                }
                self.begin_conversion_attempt(player);
                if self.undo.is_none() {
                    self.begin_attempt(player);
                }
                let operation = self.operation("goods-receive", Some(source.event_id))?;
                let bundle_id = self.allocate_id()?;
                Self::queue_operation(
                    &mut queue,
                    self.state.phase,
                    self.state.round,
                    &operation,
                    Some(player),
                    LifecycleEffect::WithdrawStoredGood {
                        source,
                        good,
                        amount,
                        bundle_id,
                    },
                );
                for step in &mut queue {
                    step.event.subject = Some(LifecycleSubject::ImmediateCardReceipt {
                        bundle_id,
                        card: source.card,
                        activation_event_id: source.event_id,
                        from: GoodsSource::CardStock {
                            card: source.card,
                            activation_event_id: source.event_id,
                        },
                        goods: goods(&[(good, amount)]),
                    });
                }
                if self.state.lifecycle.is_empty() && self.state.pending.is_none() {
                    queue.push_back(LifecycleStep::new(
                        self.state.phase,
                        self.state.round,
                        &operation,
                        None,
                        None,
                        LifecycleEffect::RestoreDecisionPlayer {
                            player: self.state.current_player,
                        },
                    ));
                }
            }
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn bureaucrat_placement_source(
        &self,
        player: usize,
        space: &str,
    ) -> Option<CardPlayHistory> {
        let source = self.stored_good_source(player, CardId::Bureaucrat)?;
        self.require_active_stored_good_source(source).ok()?;
        let action = self.state.spaces.iter().find(|action| action.id == space)?;
        if self.available_stored_good(source, Good::Food) == 0
            || self.used_stored_placement(source)
            || (!action.refill.is_empty()
                && action.accumulation.values().all(|amount| *amount == 0)
                && action.immediate.is_empty())
        {
            return None;
        }
        Some(source)
    }
    pub(crate) fn queue_placement_stock_payment(
        &mut self,
        pending: &mut Pending,
    ) -> Result<(), RuleError> {
        let Some(PlacementPermission::StoredFood {
            source,
            payment_event_id: None,
        }) = pending.placement_permission
        else {
            return Ok(());
        };
        if self.bureaucrat_placement_source(pending.player, &pending.space) != Some(source)
            || self.space_occupants(&pending.space).len() != 1
        {
            return Err(RuleError::InvalidDecision(
                "occupied placement changed before payment".into(),
            ));
        }
        let operation = self.operation("goods-pay", Some(pending.worker_event_id))?;
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(pending.player),
            LifecycleEffect::ChangeStoredGood {
                source,
                good: Good::Food,
                amount: 1,
                change: StoredGoodChange::PlacementPayment {
                    worker_event_id: pending.worker_event_id,
                },
            },
        );
        for step in &mut queue {
            step.event.action_cause = pending.action_cause();
            step.event.subject = Some(LifecycleSubject::StoredGoodPayment {
                source,
                good: Good::Food,
                amount: 1,
                from: GoodsSource::CardStock {
                    card: source.card,
                    activation_event_id: source.event_id,
                },
                to: GoodsSource::GeneralStock,
            });
        }
        pending.placement_permission = Some(PlacementPermission::StoredFood {
            source,
            payment_event_id: Some(operation.event_id),
        });
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        Ok(())
    }
    pub(crate) fn change_stored_good(
        &mut self,
        source: CardPlayHistory,
        good: Good,
        amount: u32,
        change: StoredGoodChange,
        event_id: u64,
    ) -> Result<(), RuleError> {
        self.require_active_stored_good_source(source)?;
        if ledger_card_stock_good(source.card) != Some(good) {
            return Err(RuleError::InvalidDecision("wrong stored good".into()));
        }
        match change {
            StoredGoodChange::AuctionPayment { .. } => {
                return Err(RuleError::InvalidDecision("auction payment requires its revealed bid".into()));
            }
            StoredGoodChange::HarvestDeposit {harvest,receipt_key,trigger_event_id} => {
                if source.card != CardId::BountifulHarvest || good != Good::Food || amount != 1
                    || !self.bountiful_deposit_trigger_active(source,receipt_key,trigger_event_id,harvest)
                {return Err(RuleError::InvalidDecision("Bountiful Harvest deposit lost its qualifying actual harvest".into()));}
                self.stored_good_remaining(source,good).checked_add(amount).ok_or_else(||RuleError::InvalidDecision("harvest storage overflow".into()))?;
            }
            StoredGoodChange::SupplyDeposit { round_event_id } => {
                if source.card != CardId::PineForest || good != Good::Wood || amount != 1
                    || self.state.phase != Phase::RoundStart
                    || self.state.round_context.round_id != round_event_id
                    || self.state.players[source.owner].inventory.get(&Good::Wood).copied().unwrap_or(0) != 0
                    || self.stored_good_remaining(source, good) >= 5
                    || self.state.lifecycle_trace.iter().any(|event| event.round == self.state.round && event.boundary.is_none() && matches!(event.result, Some(LifecycleResult::StoredGoodChange { source: actual, change: StoredGoodChange::SupplyDeposit { .. }, .. }) if actual == source))
                {
                    return Err(RuleError::InvalidDecision("Pine Forest deposit lost its live round or zero-wood condition".into()));
                }
            }
            StoredGoodChange::ElderAction { receipt_key, trigger_event_id, action } => {
                if source.card != CardId::Elder || amount != 1
                    || !matches!(self.live_card_stock_effect(source, receipt_key, trigger_event_id), Some(cards::Effect::ElderAction))
                    || !self.elder_actions(source.owner).contains(&action)
                {
                    return Err(RuleError::InvalidDecision("Elder lost its stored Food or action".into()));
                }
            }
            StoredGoodChange::AccountantPurchase { receipt_key, trigger_event_id, product } => {
                if source.card != CardId::Accountant
                    || !matches!(
                        self.live_card_stock_effect(source, receipt_key, trigger_event_id),
                        Some(cards::Effect::AccountantTrade { options }) if options.iter().any(|offer| {
                            offer.input == goods(&[(Good::Food, amount)])
                                && offer.output == goods(&[(product, 1)])
                        })
                    )
                {
                    return Err(RuleError::InvalidDecision("accountant trade lost its stored payment".into()));
                }
            }
            StoredGoodChange::TriggeredSupplyDeposit { receipt_key, trigger_event_id }
            | StoredGoodChange::TriggeredSupplyReturn { receipt_key, trigger_event_id } => {
                let expected = self.live_card_stock_effect(source, receipt_key, trigger_event_id);
                let valid = match (change, expected) {
                    (StoredGoodChange::TriggeredSupplyReturn { .. }, Some(cards::Effect::TradeDiamondStone { .. })) => source.card == CardId::DiamondTradingPost && good == Good::Stone && amount == 1,
                    (
                        StoredGoodChange::TriggeredSupplyDeposit { .. },
                        Some(cards::Effect::DepositSupplyToCardStock {
                            good: offered,
                            amount: quantity,
                            ..
                        }),
                    )
                    | (
                        StoredGoodChange::TriggeredSupplyReturn { .. },
                        Some(cards::Effect::RemoveFromCardStock {
                            good: offered,
                            amount: quantity,
                            destination: CardStockDestination::GeneralSupply,
                            ..
                        }),
                    ) => offered == good && quantity.get() == amount,
                    _ => false,
                };
                if !valid || self.state.lifecycle_trace.iter().any(|event| {
                    event.boundary.is_none() && matches!(
                        event.result,
                        Some(LifecycleResult::StoredGoodChange {
                            source: actual,
                            change: actual_change,
                            ..
                        }) if actual == source && actual_change == change
                    )
                }) {
                    return Err(RuleError::InvalidDecision(
                        "supply movement lost its live card stock opportunity".into(),
                    ));
                }
                if source.card == CardId::DiamondTradingPost && matches!(change, StoredGoodChange::TriggeredSupplyReturn { .. }) {
                    let rule = self.state.card_table.rule_source(source.owner, source.card).expect("validated active stock");
                    self.record_source_use(rule.use_key(), None)?;
                }
                if matches!(change, StoredGoodChange::TriggeredSupplyDeposit { .. }) {
                    self.stored_good_remaining(source, good)
                        .checked_add(amount)
                        .ok_or_else(|| RuleError::InvalidDecision("card stock deposit overflow".into()))?;
                }
            }
            StoredGoodChange::RoundFuel { round_event_id } => {
                if source.card != CardId::Golem
                    || good != Good::Clay
                    || amount != 1
                    || self.state.phase != Phase::RoundStart
                    || self.state.round_context.round_id != round_event_id
                    || !self.golem_fuel_due(source)
                {
                    return Err(RuleError::InvalidDecision(
                        "Golem round fuel source changed".into(),
                    ));
                }
            }
            StoredGoodChange::BakingSubstitution { choice } => {
                let accepted = self.state.lifecycle_trace.iter().any(|event| {
                    event.boundary.is_none() && event.operation.event_id == choice
                        && event.actor == Some(source.owner) && matches!(event.result,
                            Some(LifecycleResult::ImmediateCardChoice {
                                source_card: CardId::KitchenTable,
                                option: ImmediateCardOption::StoreKitchenTableFood,
                            }))
                });
                let already_deposited = self.state.lifecycle_trace.iter().any(|event| {
                    event.boundary.is_none() && matches!(event.result,
                        Some(LifecycleResult::StoredGoodChange {
                            change: StoredGoodChange::BakingSubstitution { choice: used }, ..
                        }) if used == choice)
                });
                if source.card != CardId::KitchenTable || amount != 1 || !accepted || already_deposited {
                    return Err(RuleError::InvalidDecision("stale Kitchen Table baking substitution".into()));
                }
                self.stored_good_remaining(source, good).checked_add(amount)
                    .ok_or_else(|| RuleError::InvalidDecision("Kitchen Table stock overflow".into()))?;
                farm_actions::pay_inventory(&mut self.state.players[source.owner].inventory, &goods(&[(good, 1)]))?;
            }
            StoredGoodChange::Deposit => {
                if !on_play_deposit(source.card).is_some_and(|(_, amounts)| amounts.contains(&amount)) || self.deposited(source) {
                    return Err(RuleError::InvalidDecision(
                        "card deposit already resolved".into(),
                    ));
                }
                farm_actions::pay_inventory(
                    &mut self.state.players[source.owner].inventory,
                    &goods(&[(good, amount)]),
                )?;
            }
            StoredGoodChange::PlacementPayment { worker_event_id } => {
                let pending = self
                    .state
                    .pending
                    .as_ref()
                    .ok_or(RuleError::NoResolutionPending)?;
                let space = self.state.round_context.draisine_placements.iter().find(|p|
                    p.worker_event_id == worker_event_id && matches!(p.second_permission,
                        Some(PlacementPermission::StoredFood {payment_event_id:Some(id),..}) if id == event_id))
                    .map_or(pending.space.as_str(), |p| p.route.second.as_str());
                if pending.player != source.owner
                    || pending.worker_event_id != worker_event_id
                    || !matches!(pending.stage, Stage::WorkerPlaceBody | Stage::WorkerMoveBody)
                    || amount != 1
                    || self.bureaucrat_placement_source(source.owner, space)
                        != Some(source)
                    || self.space_occupants(space).len() != 1
                {
                    return Err(RuleError::InvalidDecision(
                        "card-stock placement payment changed".into(),
                    ));
                }
            }
        }
        Ok(())
    }
    pub(crate) fn validate_placement_permission(&self, pending: &Pending) -> Result<(), RuleError> {
        if let crate::PendingCompletion::BackDoor {
            activation_event_id,
            ..
        } = pending.completion
        {
            return self.validate_back_door_placement(pending, activation_event_id);
        }
        if let Some(PlacementPermission::SourceAccess(source)) = pending.placement_permission
            && matches!(source, RuleSource::Borrowed { .. })
            && !self.state.card_table.rule_source_live(source)
        {
            return Err(RuleError::InvalidDecision(
                "inactive placement rule source".into(),
            ));
        }
        if let Some(PlacementPermission::StoredFood {
            source,
            payment_event_id: Some(id),
        }) = pending.placement_permission
        {
            self.validate_board_action_access(pending.player, &pending.space)?;
            self.require_active_stored_good_source(source)?;
            let paid=self.state.lifecycle_trace.iter().any(|event|event.operation.event_id==id && event.boundary.is_none() && event.round==self.state.round && matches!(event.result,Some(LifecycleResult::StoredGoodChange {source:actual,good:Good::Food,amount:1,change:StoredGoodChange::PlacementPayment {worker_event_id}}) if actual==source && worker_event_id==pending.worker_event_id));
            if !paid
                || source.owner != pending.player
                || self.space_occupants(&pending.space).len() != 1
            {
                return Err(RuleError::InvalidDecision(
                    "paid occupied-space permission changed".into(),
                ));
            }
        } else if self.placement_permission_after_pair_origin(
            pending.player,
            pending.worker,
            &pending.space,
            match pending.completion {
                crate::PendingCompletion::PersonPairSecond {
                    first_work_turn_event_id,
                    ..
                } => Some(first_work_turn_event_id),
                _ => None,
            },
        )? != pending.placement_permission
        {
            return Err(RuleError::InvalidDecision(
                "stale occupied-space permission".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn queue_pine_forest_release(
        &mut self,
        source: CardPlayHistory,
        deposit: &OperationRef,
    ) -> Result<(), RuleError> {
        // The deposit Body result is appended immediately after this resolver.
        if self.stored_good_remaining(source, Good::Wood) != 4 {
            return Ok(());
        }
        let operation = self.operation("goods-receive", Some(deposit.event_id))?;
        let bundle_id = self.allocate_id()?;
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(source.owner),
            LifecycleEffect::WithdrawStoredGood {
                source,
                good: Good::Wood,
                amount: 5,
                bundle_id,
            },
        );
        for step in &mut queue {
            step.event.subject = Some(LifecycleSubject::ImmediateCardReceipt {
                bundle_id,
                card: source.card,
                activation_event_id: source.event_id,
                from: GoodsSource::CardStock {
                    card: source.card,
                    activation_event_id: source.event_id,
                },
                goods: goods(&[(Good::Wood, 5)]),
            });
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        Ok(())
    }
    pub(crate) fn withdraw_stored_good_body(
        &mut self,
        source: CardPlayHistory,
        good: Good,
        amount: u32,
    ) -> Result<(), RuleError> {
        self.require_active_stored_good_source(source)?;
        let balance = self.stored_good_remaining(source, good);
        let permitted = (matches!(
            source.card,
            CardId::Bureaucrat
                | CardId::BountifulHarvest
                | CardId::JeneverDistillery
                | CardId::DiamondTradingPost
                | CardId::Brakelhuhner
                | CardId::FreeRangeChickens
                | CardId::Elder
        ) && ledger_card_stock_good(source.card) == Some(good)
            && amount > 0
            && amount <= balance)
            || (source.card == CardId::OakCask
                && good == Good::Food
                && amount > 0
                && amount == balance)
            || (source.card == CardId::PineForest
                && good == Good::Wood
                && amount == 5
                && balance == 5)
            || self.active_card_stock_withdrawal(source, good, amount);
        if !permitted {
            return Err(RuleError::InvalidDecision(
                "stored withdrawal source or balance changed".into(),
            ));
        }
        let current = self.state.players[source.owner]
            .inventory
            .get(&good)
            .copied()
            .unwrap_or(0);
        let next = current
            .checked_add(amount)
            .ok_or_else(|| RuleError::InvalidDecision("stored receipt overflow".into()))?;
        if source.card == CardId::Cosmographer {
            let farm = &mut self.state.players[source.owner].farm;
            *farm = farm
                .take_cosmography_good(good)
                .map_err(|e| RuleError::InvalidFarmPlan(e.to_string()))?;
        }
        self.state.players[source.owner]
            .inventory
            .insert(good, next);
        Ok(())
    }
}
