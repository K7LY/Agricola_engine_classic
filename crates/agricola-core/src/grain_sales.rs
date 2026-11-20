//! Owned grain offered to the table before conversion; inventories remain canonical.
use crate::{rounds::LifecycleEffect, *};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrainSaleRef {
    pub attempt_event_id: u64,
    pub source_card: CardId,
    pub activation_event_id: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GrainSale {
    pub seller: usize,
    pub source: AbilityReceiptSource,
    pub responses: u8,
    pub bidders: Vec<usize>,
}
impl GrainSale {
    pub(crate) fn actor(&self) -> usize {
        if self.responses == 4 {
            self.seller
        } else {
            (self.seller + usize::from(self.responses) + 1) % PLAYER_COUNT
        }
    }
}
fn invalid(message: &str) -> RuleError {
    RuleError::InvalidDecision(message.into())
}

fn quote_sale(seller: &Inventory, buyer: Option<&Inventory>) -> Result<(), RuleError> {
    let mut seller = seller.clone();
    farm_actions::pay_inventory(&mut seller, &goods(&[(Good::Grain, 1)]))?;
    let food = if let Some(buyer) = buyer {
        let mut buyer = buyer.clone();
        farm_actions::pay_inventory(&mut buyer, &goods(&[(Good::Food, 2)]))?;
        buyer
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| invalid("grain receipt overflow"))?;
        2
    } else {
        3
    };
    seller
        .get(&Good::Food)
        .copied()
        .unwrap_or(0)
        .checked_add(food)
        .ok_or_else(|| invalid("food receipt overflow"))?;
    Ok(())
}
impl Game {
    pub(crate) fn grain_sale(&self) -> Option<(&GrainSale, GrainSaleRef)> {
        let step = self.state.lifecycle.front()?;
        let LifecycleEffect::AwaitGrainSale { sale } = &step.effect else {
            return None;
        };
        Some((
            sale,
            GrainSaleRef {
                attempt_event_id: step.event.operation.event_id,
                source_card: sale.source.card(),
                activation_event_id: sale.source.activation_event_id(),
            },
        ))
    }
    pub(crate) fn resolve_grain_sale(&self, card: CardId) -> Result<GrainSaleRef, RuleError> {
        self.grain_sale()
            .filter(|(_, reference)| reference.source_card == card)
            .map(|(_, reference)| reference)
            .ok_or_else(|| invalid("no active source grain sale"))
    }
    fn live_bidders(&self, sale: &GrainSale) -> Vec<usize> {
        sale.bidders
            .iter()
            .copied()
            .filter(|&buyer| {
                quote_sale(
                    &self.state.players[sale.seller].inventory,
                    Some(&self.state.players[buyer].inventory),
                )
                .is_ok()
            })
            .collect()
    }
    pub(crate) fn grain_sale_choices(&self) -> Vec<Command> {
        let Some((sale, reference)) = self.grain_sale() else {
            return vec![];
        };
        if self
            .validate_grain_sale_source(sale.seller, &sale.source)
            .is_err()
        {
            return vec![];
        }
        let player = sale.actor();
        if sale.responses < 4 {
            let mut commands = vec![Command::OfferGrain {
                player,
                sale: reference,
                buy: false,
            }];
            if quote_sale(
                &self.state.players[sale.seller].inventory,
                Some(&self.state.players[player].inventory),
            )
            .is_ok()
            {
                commands.push(Command::OfferGrain {
                    player,
                    sale: reference,
                    buy: true,
                });
            }
            commands
        } else {
            let bidders = self.live_bidders(sale);
            if bidders.is_empty() {
                if quote_sale(&self.state.players[player].inventory, None).is_err() {
                    return vec![];
                }
                vec![Command::SelectGrainBuyer {
                    player,
                    sale: reference,
                    buyer: None,
                }]
            } else {
                bidders
                    .into_iter()
                    .map(|buyer| Command::SelectGrainBuyer {
                        player,
                        sale: reference,
                        buyer: Some(buyer),
                    })
                    .collect()
            }
        }
    }
    pub(crate) fn offer_grain(
        &mut self,
        player: usize,
        reference: GrainSaleRef,
        buy: bool,
    ) -> Result<(), RuleError> {
        if !self.grain_sale_choices().contains(&Command::OfferGrain {
            player,
            sale: reference,
            buy,
        }) {
            return Err(invalid("stale or unavailable grain offer"));
        }
        let LifecycleEffect::AwaitGrainSale { sale } =
            &mut self.state.lifecycle.front_mut().unwrap().effect
        else {
            unreachable!()
        };
        if buy {
            sale.bidders.push(player);
        }
        sale.responses += 1;
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn select_grain_buyer(
        &mut self,
        player: usize,
        reference: GrainSaleRef,
        buyer: Option<usize>,
    ) -> Result<(), RuleError> {
        if !self
            .grain_sale_choices()
            .contains(&Command::SelectGrainBuyer {
                player,
                sale: reference,
                buyer,
            })
        {
            return Err(invalid("stale or unavailable grain buyer"));
        }
        let step = self.state.lifecycle.pop_front().unwrap();
        let LifecycleEffect::AwaitGrainSale { sale } = step.effect else {
            unreachable!()
        };
        let operation = self.operation(
            if buyer.is_some() {
                "goods-transfer"
            } else {
                "goods-convert"
            },
            Some(reference.attempt_event_id),
        )?;
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::CompleteGrainSale {
                seller: player,
                source: sale.source.clone(),
                buyer,
            },
        );
        if buyer.is_none() {
            for step in &mut queue {
                step.event.subject = Some(LifecycleSubject::AbilityConversion {
                    source: sale.source.clone(),
                    input: goods(&[(Good::Grain, 1)]),
                    output: goods(&[(Good::Food, 3)]),
                });
            }
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn commit_grain_sale(
        &mut self,
        seller: usize,
        source: AbilityReceiptSource,
        buyer: Option<usize>,
        operation: &OperationRef,
    ) -> Result<LifecycleResult, RuleError> {
        self.validate_grain_sale_source(seller, &source)?;
        if let Some(buyer) = buyer {
            check_player(buyer)?;
            if buyer == seller {
                return Err(invalid("seller cannot buy own grain"));
            }
        }
        quote_sale(
            &self.state.players[seller].inventory,
            buyer.map(|buyer| &self.state.players[buyer].inventory),
        )?;
        farm_actions::pay_inventory(
            &mut self.state.players[seller].inventory,
            &goods(&[(Good::Grain, 1)]),
        )?;
        if let Some(buyer) = buyer {
            farm_actions::pay_inventory(
                &mut self.state.players[buyer].inventory,
                &goods(&[(Good::Food, 2)]),
            )?;
            let mut queue = VecDeque::new();
            for (player, from, goods) in [
                (seller, buyer, goods(&[(Good::Food, 2)])),
                (buyer, seller, goods(&[(Good::Grain, 1)])),
            ] {
                let receipt = self.operation("goods-receive", Some(operation.event_id))?;
                let bundle_id = self.allocate_id()?;
                let from = GoodsSource::PlayerStock { player: from };
                let first = queue.len();
                Self::queue_operation(
                    &mut queue,
                    self.state.phase,
                    self.state.round,
                    &receipt,
                    Some(player),
                    LifecycleEffect::ReceiveAbility {
                        from: from.clone(),
                        player,
                        bundle_id,
                        source: source.clone(),
                        goods: goods.clone(),
                    },
                );
                for step in queue.iter_mut().skip(first) {
                    step.event.subject = Some(LifecycleSubject::AbilityReceipt {
                        bundle_id,
                        source: source.clone(),
                        from: from.clone(),
                        goods: goods.clone(),
                    });
                }
            }
            queue.append(&mut self.state.lifecycle);
            self.state.lifecycle = queue;
            Ok(LifecycleResult::GrainTrade {
                source,
                seller,
                buyer,
                grain: 1,
                food: 2,
            })
        } else {
            let input = goods(&[(Good::Grain, 1)]);
            let output = goods(&[(Good::Food, 3)]);
            add_goods(&mut self.state.players[seller].inventory, &output);
            Ok(LifecycleResult::AbilityConversion {
                bonus_points: 0,
                source,
                input,
                output,
                transfer_target: GoodsSource::GeneralStock,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Game {
        let mut game = Game::new(0, 0).unwrap();
        game.state.card_table = card_table::CardTable::new([
            vec![CardId::CornProfiteer],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::CornProfiteer,
                &game.state.players[0].inventory,
                cards::CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let id = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, id).unwrap();
        game.state.players[0].inventory.insert(Good::Grain, 2);
        game
    }
    fn open(game: &mut Game) -> GrainSaleRef {
        let command = game
            .legal_actions()
            .into_iter()
            .find(|c| matches!(c, Command::ChooseEffect { player: 0, .. }))
            .unwrap();
        game.apply(&format!("claim-{}", game.ledger.len()), command)
            .unwrap();
        for _ in 0..30 {
            if let Some((_, reference)) = game.grain_sale() {
                return reference;
            }
            game.apply(&format!("advance-{}", game.ledger.len()), Command::Advance)
                .unwrap();
        }
        panic!("offer marker did not open")
    }
    fn offer(game: &mut Game, reference: GrainSaleRef, player: usize, buy: bool) {
        game.apply(
            &format!("offer-{}", game.ledger.len()),
            Command::OfferGrain {
                player,
                sale: reference,
                buy,
            },
        )
        .unwrap();
    }
    fn finish(game: &mut Game) {
        for _ in 0..60 {
            if !game.legal_actions().contains(&Command::Advance) {
                return;
            }
            game.apply(&format!("finish-{}", game.ledger.len()), Command::Advance)
                .unwrap();
        }
        panic!("receipt children did not finish")
    }
    #[test]
    fn i_corn_profiteer_actual_offers_choose_one_live_buyer_and_physical_receipts() {
        let mut game = fixture();
        let reference = open(&mut game);
        let before = game.state.players.clone();
        offer(&mut game, reference, 1, true);
        offer(&mut game, reference, 2, true);
        offer(&mut game, reference, 3, false);
        offer(&mut game, reference, 4, false);
        assert_eq!(
            game.state.players, before,
            "offers do not move physical stock"
        );
        assert!(!game.legal_actions().contains(&Command::SelectGrainBuyer {
            player: 0,
            sale: reference,
            buyer: None
        }));
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        assert_eq!(restored, game);
        game.apply(
            "select",
            Command::SelectGrainBuyer {
                player: 0,
                sale: reference,
                buyer: Some(2),
            },
        )
        .unwrap();
        restored
            .apply(
                "select",
                Command::SelectGrainBuyer {
                    player: 0,
                    sale: reference,
                    buyer: Some(2),
                },
            )
            .unwrap();
        finish(&mut game);
        finish(&mut restored);
        assert_eq!(game, restored);
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            before[0].inventory[&Good::Food] + 2
        );
        assert_eq!(
            game.state.players[2].inventory[&Good::Food],
            before[2].inventory[&Good::Food] - 2
        );
        assert_eq!(game.state.players[2].inventory.get(&Good::Grain), Some(&1));
        assert_eq!(game.state.players[1].inventory, before[1].inventory);
        assert!(game.state.lifecycle_trace.iter().any(|e| matches!(&e.result,Some(LifecycleResult::AbilityReceipt{from:GoodsSource::PlayerStock{player:0},source,..}) if source.card()==CardId::CornProfiteer)));
        assert!(
            !game
                .state
                .lifecycle_trace
                .iter()
                .any(|e| matches!(e.result, Some(LifecycleResult::AbilityConversion { .. })))
        );
    }
    #[test]
    fn i_corn_profiteer_declines_convert_three_not_baking_and_new_attempt_rejects_old_ref() {
        let mut game = fixture();
        let reference = open(&mut game);
        for player in 1..=4 {
            offer(&mut game, reference, player, false);
        }
        let food = game.state.players[0].inventory[&Good::Food];
        game.apply(
            "convert",
            Command::SelectGrainBuyer {
                player: 0,
                sale: reference,
                buyer: None,
            },
        )
        .unwrap();
        finish(&mut game);
        assert_eq!(game.state.players[0].inventory[&Good::Food], food + 3);
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .any(|e| matches!(e.result, Some(LifecycleResult::AbilityConversion { .. })))
        );
        assert!(
            !game
                .state
                .lifecycle_trace
                .iter()
                .any(|e| e.operation.target == "baking")
        );
        // Close the optional ongoing window; a repeated sale is a distinct operation.
        if let Some(Command::FinishTiming { player }) = game
            .legal_actions()
            .into_iter()
            .find(|c| matches!(c, Command::FinishTiming { .. }))
        {
            game.apply("close", Command::FinishTiming { player })
                .unwrap();
            finish(&mut game);
        }
        let next = open(&mut game);
        assert_ne!(next, reference);
        let before = game.clone();
        assert!(
            game.apply(
                "stale",
                Command::OfferGrain {
                    player: 1,
                    sale: reference,
                    buy: true
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
    }
    #[test]
    fn i_corn_profiteer_source_and_live_payment_rechecks_are_atomic() {
        let mut game = fixture();
        let reference = open(&mut game);
        game.state.players[1].inventory.remove(&Good::Food);
        let before = game.clone();
        assert!(
            game.apply(
                "poor",
                Command::OfferGrain {
                    player: 1,
                    sale: reference,
                    buy: true
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        offer(&mut game, reference, 1, false);
        offer(&mut game, reference, 2, true);
        offer(&mut game, reference, 3, false);
        offer(&mut game, reference, 4, false);
        game.apply(
            "select",
            Command::SelectGrainBuyer {
                player: 0,
                sale: reference,
                buyer: Some(2),
            },
        )
        .unwrap();
        game.state.players[2].inventory.remove(&Good::Food);
        game.apply("before", Command::Advance).unwrap();
        let before = game.clone();
        assert!(game.apply("debit", Command::Advance).is_err());
        assert_eq!(game, before);
        game.state.players[2].inventory.insert(Good::Food, 2);
        game.state.card_table =
            card_table::CardTable::new([vec![], vec![], vec![], vec![], vec![]]).unwrap();
        let before = game.clone();
        assert!(game.apply("lost-source", Command::Advance).is_err());
        assert_eq!(game, before);
    }
}
