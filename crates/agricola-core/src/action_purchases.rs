//! A buyer redirects an unreceived pending or held good while preserving the
//! original action's take facts.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionPurchaseTerms {
    pub good: Good,
    pub first_in_round: bool,
    pub supply_food: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionGoodPurchase {
    pub seller: usize,
    pub bundle_id: u64,
    pub take_event_id: u64,
    pub receive_event_id: u64,
    pub from: GoodsSource,
    pub terms: ActionPurchaseTerms,
}

enum ActionGoodReceiptTarget {
    Pending {
        player: usize,
        bundle: GoodsFact,
    },
    Deferred {
        receipt: mail_coach::DeferredActionReceipt,
        bundle: GoodsFact,
    },
}

impl ActionGoodReceiptTarget {
    fn player(&self) -> usize {
        match self {
            Self::Pending { player, .. } => *player,
            Self::Deferred { receipt, .. } => receipt.player,
        }
    }

    fn bundle(&self) -> &GoodsFact {
        match self {
            Self::Pending { bundle, .. } | Self::Deferred { bundle, .. } => bundle,
        }
    }
}

impl Game {
    fn action_good_receipt_target(
        &self,
        trigger_id: u64,
        terms: ActionPurchaseTerms,
    ) -> Option<ActionGoodReceiptTarget> {
        if let Some(pending) = self.state.pending.as_ref()
            && pending.stage == Stage::GoodsReceiveBody
            && pending.taken
            && pending
                .action_cause
                .is_some_and(|cause| cause.player == pending.player)
            && let Some(bundle) = pending.bundles.get(pending.receive_index)
            && bundle.base
            && bundle.receive_event_id == trigger_id
            && bundle.goods.get(&terms.good).copied().unwrap_or(0) > 0
        {
            return Some(ActionGoodReceiptTarget::Pending {
                player: pending.player,
                bundle: bundle.clone(),
            });
        }
        self.deferred_action_purchase_target(trigger_id, terms)
            .map(|(receipt, bundle)| ActionGoodReceiptTarget::Deferred { receipt, bundle })
    }

    pub(crate) fn quote_action_good_purchase(
        &self,
        buyer: usize,
        card: CardId,
        activation: u64,
        trigger_id: u64,
        terms: ActionPurchaseTerms,
    ) -> Option<ActionGoodPurchase> {
        let definition = cards::card(card).ok()?;
        if !definition.abilities.iter().any(|ability| {
            matches!(ability.effect,
            cards::AbilityEffect::BuyActionGood { terms: printed } if printed == terms)
        }) || !self
            .state
            .card_table
            .rule_cards(buyer)
            .is_ok_and(|owned| owned.contains(&card))
            || self.state.card_table.activation(card)?.event_id != activation
            || !self.action_food_ability_payment_available(buyer, &goods(&[(Good::Food, 1)]))
        {
            return None;
        }
        let target = self.action_good_receipt_target(trigger_id, terms)?;
        let seller = target.player();
        let bundle = target.bundle();
        if seller == buyer {
            return None;
        }
        let take_trace = self
            .state
            .trace
            .get(self.state.round_context.work_trace_start..)?;
        if !take_trace.iter().any(|entry| {
            entry.stage == Stage::GoodsTakeBody
                && entry.actor == seller
                && entry
                    .operation
                    .as_ref()
                    .is_some_and(|op| op.event_id == bundle.take_event_id)
                && entry.goods.iter().any(|taken| {
                    taken.base && taken.goods.get(&terms.good).copied().unwrap_or(0) > 0
                })
        }) {
            return None;
        }
        let first_take = take_trace.iter().find(|entry| {
            entry.stage == Stage::GoodsTakeBody
                && entry
                    .action_cause
                    .is_some_and(|cause| cause.player == entry.actor)
                && entry.goods.iter().any(|bundle| {
                    bundle.base && bundle.goods.get(&terms.good).copied().unwrap_or(0) > 0
                })
        });
        if terms.first_in_round
            && !first_take.is_some_and(|entry| {
                entry
                    .operation
                    .as_ref()
                    .is_some_and(|op| op.event_id == bundle.take_event_id)
            })
        {
            return None;
        }
        self.state.players[buyer]
            .inventory
            .get(&terms.good)
            .copied()
            .unwrap_or(0)
            .checked_add(1)?;
        self.state.players[seller]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            .checked_add(1 + terms.supply_food)?;
        Some(ActionGoodPurchase {
            seller,
            bundle_id: bundle.bundle_id,
            take_event_id: bundle.take_event_id,
            receive_event_id: bundle.receive_event_id,
            from: bundle.from.clone(),
            terms,
        })
    }

    pub(crate) fn pay_action_good_purchase(
        &mut self,
        buyer: usize,
        source: &AbilityReceiptSource,
        purchase: &ActionGoodPurchase,
    ) -> Result<(), RuleError> {
        if source.source.user() != buyer
            || !self.state.card_table.rule_source_live(source.source)
            || !self.ability_payment_active(buyer, source)
            || self
                .quote_action_good_purchase(
                    buyer,
                    source.card(),
                    source.activation_event_id(),
                    source.trigger_event_id,
                    purchase.terms,
                )
                .as_ref()
                != Some(purchase)
        {
            return Err(RuleError::InvalidDecision(
                "action purchase contract changed".into(),
            ));
        }
        let target = self
            .action_good_receipt_target(source.trigger_event_id, purchase.terms)
            .expect("purchase target was validated");
        farm_actions::pay_inventory(
            &mut self.state.players[buyer].inventory,
            &goods(&[(Good::Food, 1)]),
        )?;
        add_goods(
            &mut self.state.players[purchase.seller].inventory,
            &goods(&[(Good::Food, 1)]),
        );
        if let ActionGoodReceiptTarget::Pending { .. } = target {
            let pending = self
                .state
                .pending
                .as_mut()
                .expect("validated action receipt");
            farm_actions::pay_inventory(
                &mut pending.bundles[pending.receive_index].goods,
                &goods(&[(purchase.terms.good, 1)]),
            )?;
        }
        // Held quantities stay frozen; this committed transfer Body is their
        // single debit fact, so its Before/After copies cannot spend again.
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(game: &mut Game, command: Command) {
        game.apply(&format!("buyer-test-{}", game.ledger.len()), command)
            .unwrap();
    }
    fn activate(game: &mut Game, player: usize, card: CardId) {
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                player,
                card,
                &game.state.players[player].inventory,
                CostChoice::Resources,
                game.card_play_conditions(player, Some(0)),
                game.state.round,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    fn fixture(card: CardId, extras: &[CardId]) -> Game {
        let mut game = Game::new(734, 1).unwrap();
        game.state.card_table =
            CardTable::new([vec![card], extras.to_vec(), vec![], vec![], vec![]]).unwrap();
        for player in &mut game.state.players {
            player.inventory = goods(&[(Good::Food, 20)]);
        }
        game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
        activate(&mut game, 0, card);
        for &extra in extras {
            activate(&mut game, 1, extra);
        }
        game.state.round = 2;
        game
    }
    fn start(game: &mut Game, player: usize, space: &str) {
        game.state.current_player = Some(player);
        apply(
            game,
            Command::Place {
                player,
                worker: 0,
                space: space.into(),
            },
        );
    }
    fn purchase_choice(game: &mut Game, card: CardId) -> Option<TimingChoice> {
        for _ in 0..200 {
            if let Some(choice) = game
                .timing_observation()
                .and_then(|timing| timing.choices.into_iter().find(|c| c.source_card == card))
            {
                return Some(choice);
            }
            if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
                return None;
            }
            let actions = game.legal_actions();
            let command = actions
                .iter()
                .find(|a| matches!(a, Command::ChooseEffect { .. }))
                .or_else(|| {
                    actions
                        .iter()
                        .find(|a| matches!(a, Command::FinishTiming { .. } | Command::Advance))
                })
                .cloned()
                .or_else(|| game.housing_observation().and_then(|_| game.recommend()))
                .unwrap();
            apply(game, command);
        }
        panic!("buyer receipt did not settle");
    }
    fn finish(game: &mut Game) {
        for _ in 0..200 {
            if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
                return;
            }
            let actions = game.legal_actions();
            let command = actions
                .iter()
                .find(|a| matches!(a, Command::FinishTiming { .. }))
                .or_else(|| {
                    actions
                        .iter()
                        .find(|a| matches!(a, Command::ChooseEffect { .. } | Command::Advance))
                })
                .cloned()
                .or_else(|| game.housing_observation().and_then(|_| game.recommend()))
                .unwrap();
            apply(game, command);
        }
        panic!("buyer child did not settle");
    }

    #[test]
    fn i_resource_buyers_wood_preserves_take_and_woodcutter_bonus_with_partial_save_retry_undo() {
        let mut game = fixture(CardId::WoodBuyer, &[CardId::Woodcutter]);
        game.state
            .spaces
            .iter_mut()
            .find(|s| s.id == "forest")
            .unwrap()
            .accumulation = goods(&[(Good::Wood, 1)]);
        start(&mut game, 1, "forest");
        let choice = purchase_choice(&mut game, CardId::WoodBuyer).unwrap();
        assert_eq!(
            game.state.players[1].inventory.get(&Good::Wood),
            None,
            "the original receipt is bought before Woodcutter's separate reward"
        );
        let before = game.state.clone();
        let command = Command::ChooseEffect {
            player: 0,
            key: choice.key,
        };
        let accepted = game.apply("wood-buy", command.clone()).unwrap();
        let once = game.clone();
        assert_eq!(game.apply("wood-buy", command).unwrap(), accepted);
        assert_eq!(game, once);
        for _ in 0..20 {
            if game.state.players[0].inventory[&Good::Food] == 1 {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Wood),
            None,
            "removed resource is still in the queued receipt"
        );
        let mut saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        let mut undoable = saved.clone();
        apply(&mut undoable, Command::Undo { player: 0 });
        assert_eq!(undoable.state, before);
        finish(&mut game);
        finish(&mut saved);
        assert_eq!(saved, game);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Food, 1), (Good::Wood, 1)])
        );
        assert_eq!(
            game.state.players[1].inventory,
            goods(&[(Good::Food, 21), (Good::Wood, 1)])
        );
        assert!(game.state.trace.iter().any(|entry| {
            entry.stage == Stage::GoodsTakeBody
                && entry
                    .goods
                    .iter()
                    .any(|bundle| bundle.goods.get(&Good::Wood) == Some(&1))
        }));
        assert!(game.state.lifecycle_trace.iter().any(|event| matches!(&event.result,
            Some(LifecycleResult::AbilityReceipt { source, from: GoodsSource::ActionSpace { space }, goods, .. })
            if source.card()==CardId::WoodBuyer && space=="forest" && goods==&crate::goods(&[(Good::Wood,1)]))));
        let completed = game.clone();
        assert_eq!(
            game.apply("late-buyer-undo", Command::Undo { player: 0 }),
            Err(RuleError::UndoUnavailable)
        );
        assert_eq!(game, completed);
    }

    #[test]
    fn i_resource_buyers_first_reed_and_immediate_stone_compensate_and_keep_take_hooks() {
        for (card, good, space) in [
            (CardId::ReedBuyer, Good::Reed, "reed_bank"),
            (CardId::StoneBuyer, Good::Stone, "p5_reed_stone_wood"),
        ] {
            let mut game = fixture(card, &[CardId::NetFisherman]);
            start(&mut game, 1, space);
            let choice = purchase_choice(&mut game, card).unwrap();
            assert_eq!(
                choice.effect,
                TimingEffect::BuyActionGood {
                    seller: 1,
                    good,
                    supply_food: 1
                }
            );
            apply(
                &mut game,
                Command::ChooseEffect {
                    player: 0,
                    key: choice.key,
                },
            );
            finish(&mut game);
            assert_eq!(game.state.players[0].inventory.get(&good), Some(&1));
            assert_eq!(game.state.players[1].inventory.get(&good), None);
            assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
            assert_eq!(game.state.players[1].inventory[&Good::Food], 22);
            let activation = game
                .state
                .card_table
                .activation(CardId::NetFisherman)
                .unwrap();
            assert_eq!(
                game.fishing_claim_food(1, CardId::NetFisherman, Some(activation.event_id)),
                Some(1),
                "buying the only Reed leaves the completed take eligible"
            );
        }
    }
    #[test]
    fn i_resource_buyers_first_take_is_consumed_by_owner_decline_or_no_food() {
        for scenario in 0..3 {
            let mut game = fixture(CardId::ReedBuyer, &[]);
            if scenario == 2 {
                game.state.players[0].inventory.clear();
            }
            start(&mut game, if scenario == 0 { 0 } else { 1 }, "reed_bank");
            let offered = purchase_choice(&mut game, CardId::ReedBuyer);
            if scenario == 1 {
                assert!(offered.is_some());
                apply(&mut game, Command::FinishTiming { player: 0 });
            } else {
                assert!(offered.is_none());
            }
            finish(&mut game);
            game.state.players[0].inventory.insert(Good::Food, 2);
            start(&mut game, 2, "p5_reed_stone_wood");
            assert!(
                purchase_choice(&mut game, CardId::ReedBuyer).is_none(),
                "second take stays ineligible in scenario {scenario}"
            );
        }
    }

    #[test]
    fn i_resource_buyers_wood_once_per_work_turn_across_two_base_bundles() {
        let mut game = fixture(CardId::WoodBuyer, &[]);
        game.state
            .spaces
            .iter_mut()
            .find(|s| s.id == "p5_reed_stone_wood")
            .unwrap()
            .accumulation
            .insert(Good::Wood, 1);
        start(&mut game, 1, "p5_reed_stone_wood");
        let choice = purchase_choice(&mut game, CardId::WoodBuyer).unwrap();
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: choice.key,
            },
        );
        assert!(purchase_choice(&mut game, CardId::WoodBuyer).is_none());
        assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
        assert_eq!(game.state.players[1].inventory.get(&Good::Wood), Some(&1));
    }

    #[test]
    fn i_resource_buyers_body_rechecks_original_receipt_source_food_and_quantity_atomically() {
        let mut game = fixture(CardId::StoneBuyer, &[]);
        start(&mut game, 1, "p5_reed_stone_wood");
        let choice = purchase_choice(&mut game, CardId::StoneBuyer).unwrap();
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: choice.key,
            },
        );
        for _ in 0..20 {
            if game.state.lifecycle.front().is_some_and(|step| {
                matches!(
                    step.effect,
                    rounds::LifecycleEffect::PayActionPurchase { .. }
                )
            }) {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        for fault in 0..3 {
            let mut stale = game.clone();
            match fault {
                0 => {
                    stale.state.card_table =
                        CardTable::new(std::array::from_fn(|_| vec![])).unwrap()
                }
                1 => {
                    stale.state.players[0].inventory.remove(&Good::Food);
                }
                _ => {
                    let pending = stale.state.pending.as_mut().unwrap();
                    pending.bundles[pending.receive_index]
                        .goods
                        .remove(&Good::Stone);
                }
            }
            let before = stale.clone();
            assert!(stale.apply("stale-purchase", Command::Advance).is_err());
            assert_eq!(
                stale, before,
                "failed payment must keep stock, bundle, queue and retry ID"
            );
        }
    }

    #[test]
    fn i_resource_buyers_card_bonus_or_all_retained_wood_has_no_offer() {
        let mut game = fixture(CardId::WoodBuyer, &[]);
        start(&mut game, 1, "forest");
        let choice = purchase_choice(&mut game, CardId::WoodBuyer).unwrap();
        let mut bonus = game.clone();
        let pending = bonus.state.pending.as_mut().unwrap();
        pending.bundles[pending.receive_index].base = false;
        assert!(!bonus.legal_actions().contains(&Command::ChooseEffect {
            player: 0,
            key: choice.key
        }));
        assert!(
            bonus
                .apply(
                    "not-base",
                    Command::ChooseEffect {
                        player: 0,
                        key: choice.key
                    }
                )
                .is_err()
        );
        let mut empty = game;
        let pending = empty.state.pending.as_mut().unwrap();
        pending.bundles[pending.receive_index]
            .goods
            .remove(&Good::Wood);
        assert!(!empty.legal_actions().contains(&Command::ChooseEffect {
            player: 0,
            key: choice.key
        }));
    }
    #[test]
    fn i_resource_buyers_first_take_resets_at_the_next_work_phase() {
        let mut game = fixture(CardId::ReedBuyer, &[]);
        start(&mut game, 1, "reed_bank");
        let choice = purchase_choice(&mut game, CardId::ReedBuyer).unwrap();
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: choice.key,
            },
        );
        finish(&mut game);
        game.state.round = 3;
        for player in &mut game.state.players {
            player.workers.fill(None);
        }
        game.capture_work_phase_start();
        game.state.players[0].inventory.insert(Good::Food, 1);
        game.state
            .spaces
            .iter_mut()
            .find(|s| s.id == "reed_bank")
            .unwrap()
            .accumulation
            .insert(Good::Reed, 1);
        start(&mut game, 2, "reed_bank");
        assert!(purchase_choice(&mut game, CardId::ReedBuyer).is_some());
    }
    #[test]
    fn i_resource_buyers_interaction_spinney_precedes_retention_and_only_remaining_take_is_bought()
    {
        for (retention, left, purchased, reward) in [
            (None, 0, true, Inventory::new()),
            (
                Some(CardId::MushroomCollector),
                1,
                true,
                goods(&[(Good::Food, 2)]),
            ),
            (Some(CardId::Basket), 2, false, goods(&[(Good::Food, 3)])),
            (
                Some(CardId::PigCatcher),
                2,
                false,
                goods(&[(Good::Boar, 1)]),
            ),
        ] {
            let mut game = fixture(CardId::WoodBuyer, &[]);
            game.state.card_table = CardTable::new([
                vec![CardId::WoodBuyer],
                retention.into_iter().collect(),
                vec![
                    CardId::Academic,
                    CardId::Fieldsman,
                    CardId::Woodcutter,
                    CardId::Spinney,
                ],
                vec![],
                vec![],
            ])
            .unwrap();
            for player in &mut game.state.players {
                player.inventory = goods(&[(Good::Food, 20), (Good::Wood, 2), (Good::Reed, 1)]);
            }
            activate(&mut game, 0, CardId::WoodBuyer);
            for card in [
                CardId::Academic,
                CardId::Fieldsman,
                CardId::Woodcutter,
                CardId::Spinney,
            ] {
                activate(&mut game, 2, card);
            }
            if let Some(card) = retention {
                activate(&mut game, 1, card);
            }
            for player in &mut game.state.players {
                player.inventory = goods(&[(Good::Food, 20)]);
            }
            game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
            assert_eq!(
                game.state
                    .spaces
                    .iter()
                    .find(|space| space.id == "forest")
                    .unwrap()
                    .accumulation[&Good::Wood],
                3
            );
            start(&mut game, 1, "forest");
            let offered = purchase_choice(&mut game, CardId::WoodBuyer);
            assert_eq!(offered.is_some(), purchased, "retention {retention:?}");
            if let Some(choice) = offered {
                let before = game.state.clone();
                let record_before = game.record();
                let choose = Command::ChooseEffect {
                    player: 0,
                    key: choice.key,
                };
                assert!(game.legal_actions().contains(&choose));
                let accepted = game
                    .apply("spinney-remaining-purchase", choose.clone())
                    .unwrap();
                let mut saved: Game =
                    serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
                assert_eq!(
                    saved.apply("spinney-remaining-purchase", choose).unwrap(),
                    accepted
                );
                assert_eq!(saved, game);
                finish(&mut game);
                finish(&mut saved);
                assert_eq!(saved, game);
                apply(&mut saved, Command::Undo { player: 0 });
                assert_eq!(saved.state, before);
                assert_eq!(saved.record(), record_before);
            } else {
                finish(&mut game);
            }
            assert_eq!(
                game.state.players[2].inventory.get(&Good::Wood),
                Some(&1),
                "Spinney's receipt belongs to its owner"
            );
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&Good::Wood)
                    .copied()
                    .unwrap_or(0),
                u32::from(purchased)
            );
            assert_eq!(
                game.state.players[1]
                    .inventory
                    .get(&Good::Wood)
                    .copied()
                    .unwrap_or(0),
                2 - left - u32::from(purchased)
            );
            assert_eq!(
                game.state.players[1].inventory[&Good::Food],
                20 + reward.get(&Good::Food).copied().unwrap_or(0) + u32::from(purchased)
            );
            if retention == Some(CardId::PigCatcher) {
                assert_eq!(game.state.players[1].inventory.get(&Good::Boar), Some(&1));
            }
            assert_eq!(
                game.state
                    .spaces
                    .iter()
                    .find(|space| space.id == "forest")
                    .unwrap()
                    .accumulation
                    .get(&Good::Wood)
                    .copied()
                    .unwrap_or(0),
                left
            );
            let take = game
                .state
                .trace
                .iter()
                .find(|event| event.actor == 1 && event.stage == Stage::GoodsTakeBody)
                .unwrap();
            assert_eq!(
                take.goods
                    .iter()
                    .filter(|bundle| bundle.base)
                    .map(|bundle| bundle.goods.get(&Good::Wood).copied().unwrap_or(0))
                    .sum::<u32>(),
                2 - left
            );
            assert!(
                game.state
                    .lifecycle_trace
                    .iter()
                    .filter(|event| event.boundary.is_none())
                    .filter_map(|event| match &event.result {
                        Some(LifecycleResult::AbilityReceipt {
                            source,
                            from,
                            goods,
                            ..
                        }) if source.card() == CardId::WoodBuyer =>
                            Some((event.actor, from, goods)),
                        _ => None,
                    })
                    .all(|(actor, from, received)| actor == Some(0)
                        && from
                            == &GoodsSource::ActionSpace {
                                space: "forest".into()
                            }
                        && received == &goods(&[(Good::Wood, 1)]))
            );
        }
    }

    #[test]
    fn i_resource_buyers_two_goods_share_one_receipt_without_using_future_food() {
        let mut game = fixture(CardId::WoodBuyer, &[]);
        game.state.card_table = CardTable::new([
            vec![CardId::WoodBuyer, CardId::StoneBuyer],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        activate(&mut game, 0, CardId::WoodBuyer);
        activate(&mut game, 0, CardId::StoneBuyer);
        start(&mut game, 1, "p5_reed_stone_wood");
        let choice = purchase_choice(&mut game, CardId::WoodBuyer).unwrap();
        let mut one_food = game.clone();
        one_food.state.players[0].inventory.insert(Good::Food, 1);
        apply(
            &mut one_food,
            Command::ChooseEffect {
                player: 0,
                key: choice.key,
            },
        );
        assert!(
            purchase_choice(&mut one_food, CardId::StoneBuyer).is_none(),
            "a second purchase needs actual unspent Food"
        );
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: choice.key,
            },
        );
        let second = purchase_choice(&mut game, CardId::StoneBuyer).unwrap();
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: second.key,
            },
        );
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Wood, 1), (Good::Stone, 1)])
        );
        assert_eq!(
            game.state.players[1].inventory,
            goods(&[(Good::Food, 23), (Good::Reed, 1)])
        );
    }
}
