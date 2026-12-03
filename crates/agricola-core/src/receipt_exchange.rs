use super::*;
use crate::matched_accumulation::AccumulationChoice;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceivedGoodExchange {
    pub give: Good,
    pub take: AccumulationChoice,
}

impl Game {
    pub(crate) fn open_receipt_stock(&self) -> Vec<(usize, Good, u32)> {
        let mut stock = BTreeMap::new();
        for frame in &self.state.timing_frames {
            if let (Some(received), Some(player)) =
                (&frame.context.remaining_received, frame.context.actor)
            {
                for (&good, &count) in received {
                    if count > 0 {
                        stock.entry((player, good)).or_insert_with(|| {
                            self.state.players[player]
                                .inventory
                                .get(&good)
                                .copied()
                                .unwrap_or(0)
                        });
                    }
                }
            }
        }
        stock
            .into_iter()
            .map(|((player, good), count)| (player, good, count))
            .collect()
    }

    pub(crate) fn consume_receipt_stock(&mut self, stock: Vec<(usize, Good, u32)>) {
        for (player, good, before) in stock {
            let mut spent = before.saturating_sub(
                self.state.players[player]
                    .inventory
                    .get(&good)
                    .copied()
                    .unwrap_or(0),
            );
            // Spending from an overlapping receipt consumes the newest units first.
            for frame in self.state.timing_frames.iter_mut().rev() {
                if spent == 0 {
                    break;
                }
                if frame.context.actor == Some(player)
                    && let Some(remaining) = frame
                        .context
                        .remaining_received
                        .as_mut()
                        .and_then(|received| received.get_mut(&good))
                {
                    let debit = spent.min(*remaining);
                    *remaining -= debit;
                    spent -= debit;
                }
            }
        }
    }

    pub(super) fn alchemist_exchanges(&self, context: &TimingContext) -> Vec<ReceivedGoodExchange> {
        let (Some(actor), Some(remaining), Some(origin)) = (
            context.actor,
            &context.remaining_received,
            context
                .goods_receipt
                .as_ref()
                .and_then(|r| r.action_origin(context.action_space.as_deref())),
        ) else {
            return vec![];
        };
        let live = |s: &ActionSpace| {
            s.implementation.usable()
                && match s.source {
                    crate::action_spaces::ActionSpaceSource::Board => true,
                    crate::action_spaces::ActionSpaceSource::Card { source } => {
                        self.validate_owned_action_source(source).is_ok()
                    }
                }
        };
        let Some(origin) = self.state.spaces.iter().find(|s| s.id == origin && live(s)) else {
            return vec![];
        };
        let stock = &self.state.players[actor].inventory;
        let mut exchanges = Vec::new();
        for (&give, &amount) in remaining {
            if amount == 0
                || stock.get(&give).copied().unwrap_or(0) == 0
                || !(cards::is_building_resource(give)
                    || matches!(give, Good::Sheep | Good::Boar | Good::Cattle))
                || origin.accumulation.get(&give) == Some(&u32::MAX)
            {
                continue;
            }
            for space in self
                .state
                .spaces
                .iter()
                .filter(|s| !s.refill.is_empty() && live(s))
            {
                for good in [Good::Wood, Good::Clay] {
                    let just_returned = space.id == origin.id && give == good;
                    if (just_returned || space.accumulation.get(&good).copied().unwrap_or(0) > 0)
                        && (give == good || stock.get(&good) != Some(&u32::MAX))
                    {
                        exchanges.push(ReceivedGoodExchange {
                            give,
                            take: AccumulationChoice {
                                space: space.id.clone(),
                                good,
                            },
                        });
                    }
                }
            }
        }
        exchanges
    }

    pub(crate) fn return_alchemist_good(
        &mut self,
        source: AbilityReceiptSource,
        origin: String,
        exchange: ReceivedGoodExchange,
        operation: &OperationRef,
        action_cause: Option<ActionUseCause>,
    ) -> Result<LifecycleResult, RuleError> {
        let player = source.source.user();
        let valid = source.card() == CardId::Alchemist
            && self.ability_payment_active(player, &source)
            && self.state.timing_frames.last().is_some_and(|frame| {
                frame.context.goods_receipt.as_ref().and_then(|receipt| {
                    receipt.action_origin(frame.context.action_space.as_deref())
                }) == Some(origin.as_str())
                    && self.alchemist_exchanges(&frame.context).contains(&exchange)
            });
        if !valid {
            return Err(invalid(
                "the selected goods are no longer available for exchange",
            ));
        }

        let returned = goods(&[(exchange.give, 1)]);
        let taken = goods(&[(exchange.take.good, 1)]);
        let receive = self.operation("goods-receive", Some(operation.event_id))?;
        let bundle_id = self.allocate_id()?;
        crate::farm_actions::pay_inventory(&mut self.state.players[player].inventory, &returned)?;
        let pile = self
            .state
            .spaces
            .iter_mut()
            .find(|s| s.id == origin)
            .ok_or_else(|| invalid("the original action space is unavailable"))?;
        crate::shared_conversions::checked_receive(&mut pile.accumulation, &returned)?;
        if crate::animal_actions::has_animals(&returned) {
            self.consume_terminal_animals(player, &returned);
            self.state.players[player].housing_pending = true;
            if !self.triggering_receipt_has_housing(player, source.trigger_event_id) {
                self.open_housing(player, operation.clone(), 1, action_cause);
            }
        }

        let mut steps = VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &receive,
            Some(player),
            LifecycleEffect::ReceiveActionSpaceGoods {
                claim: None,
                player,
                bundle_id,
                source: source.clone(),
                space: exchange.take.space.clone(),
                goods: taken.clone(),
            },
        );
        for step in &mut steps {
            step.event.action_cause = action_cause;
            step.event.subject = Some(rounds::LifecycleSubject::AbilityReceipt {
                bundle_id,
                source: source.clone(),
                from: GoodsSource::ActionSpace {
                    space: exchange.take.space.clone(),
                },
                goods: taken.clone(),
            });
        }
        let position = self
            .state
            .lifecycle
            .iter()
            .take_while(|step| step.event.operation == *operation)
            .count();
        for (offset, step) in steps.into_iter().enumerate() {
            self.state.lifecycle.insert(position + offset, step);
        }
        Ok(LifecycleResult::ActionSpaceGoodsPlacement {
            goods: returned,
            space: origin,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarketTrade {
    pub give: Good,
    pub take: Good,
}

impl MarketTrade {
    pub(crate) fn payment(self) -> Inventory {
        goods(&[(self.give, 1), (Good::Food, 1)])
    }
}

impl Game {
    pub(crate) fn stock_market_square(
        &mut self,
        player: usize,
        card: CardId,
        activation: u64,
        stock: Inventory,
    ) -> Result<(), RuleError> {
        let source = self
            .state
            .card_table
            .rule_source(player, card)
            .filter(|source| {
                card == CardId::MarketSquare && source.activation_event_id() == activation
            })
            .ok_or_else(|| invalid("market stock requires its current activation"))?;
        if self.stored_goods_for_source(source).is_some()
            || stock
                .iter()
                .any(|(&good, &n)| !cards::is_building_resource(good) || n == 0)
            || stock.values().try_fold(0u32, |sum, &n| sum.checked_add(n)) != Some(4)
        {
            return Err(invalid(
                "Market Square requires four building resources on play",
            ));
        }
        self.state
            .card_animal_states
            .push(card_animals::CardAnimalState {
                source,
                holding: card_animals::CardAnimalHolding::StoredGoods { goods: stock },
            });
        Ok(())
    }

    pub(super) fn market_square_trades(&self, context: &TimingContext) -> Vec<MarketTrade> {
        let (Some(player), Some(received)) = (context.actor, &context.remaining_received) else {
            return vec![];
        };
        let Some((source, stock)) =
            self.state
                .card_animal_states
                .iter()
                .find_map(|state| match &state.holding {
                    card_animals::CardAnimalHolding::StoredGoods { goods }
                        if state.source.card() == CardId::MarketSquare
                            && self.state.card_table.rule_source_live(state.source) =>
                    {
                        Some((state.source, goods))
                    }
                    _ => None,
                })
        else {
            return vec![];
        };
        let personal = &self.state.players[player].inventory;
        if personal.get(&Good::Food).copied().unwrap_or(0) == 0
            || (player != source.user()
                && self.state.players[source.user()].inventory.get(&Good::Food) == Some(&u32::MAX))
        {
            return vec![];
        }
        let mut trades = Vec::new();
        for (&give, &count) in received {
            if !cards::is_building_resource(give)
                || count == 0
                || personal.get(&give).copied().unwrap_or(0) == 0
            {
                continue;
            }
            for (&take, &available) in stock {
                if give != take && available > 0 && personal.get(&take) != Some(&u32::MAX) {
                    trades.push(MarketTrade { give, take });
                }
            }
        }
        trades
    }

    pub(crate) fn complete_market_square_trade(
        &mut self,
        player: usize,
        source: AbilityReceiptSource,
        trade: MarketTrade,
        operation: &OperationRef,
    ) -> Result<(), RuleError> {
        if source.card() != CardId::MarketSquare
            || !self.ability_payment_active(player, &source)
            || !self
                .state
                .timing_frames
                .last()
                .is_some_and(|frame| self.market_square_trades(&frame.context).contains(&trade))
        {
            return Err(invalid("the selected market trade is no longer available"));
        }
        let state = self
            .state
            .card_animal_states
            .iter_mut()
            .find(|state| state.source == source.source)
            .ok_or_else(|| invalid("market stock is unavailable"))?;
        let card_animals::CardAnimalHolding::StoredGoods { goods: stock } = &mut state.holding
        else {
            return Err(invalid("market stock is unavailable"));
        };
        let taken = goods(&[(trade.take, 1)]);
        crate::farm_actions::pay_inventory(stock, &taken)?;
        add_goods(stock, &goods(&[(trade.give, 1)]));
        crate::farm_actions::pay_inventory(
            &mut self.state.players[player].inventory,
            &trade.payment(),
        )?;
        // Follow-up receipts are inserted directly after the payment. Queue the
        // fee first so the customer receives the new material before the owner collects.
        self.queue_follow_up_receipt(
            source.source.user(),
            source.clone(),
            goods(&[(Good::Food, 1)]),
            GoodsSource::PlayerStock { player },
            operation,
        )?;
        let from = GoodsSource::CardStock {
            card: source.card(),
            activation_event_id: source.activation_event_id(),
        };
        self.queue_follow_up_receipt(player, source, taken, from, operation)
    }
}
