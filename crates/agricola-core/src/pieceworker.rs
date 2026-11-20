//! One simultaneous purchase funded by stock held before card bonuses.
use super::*;
use crate::rounds::{LifecycleEffect, LifecycleSubject};
use std::collections::VecDeque;

const GOODS: [Good; 6] = [
    Good::Wood,
    Good::Clay,
    Good::Reed,
    Good::Stone,
    Good::Grain,
    Good::Vegetable,
];

pub(crate) fn available(taken: &Inventory, retained: &Inventory) -> Inventory {
    GOODS
        .into_iter()
        .filter(|good| {
            taken.get(good).copied().unwrap_or(0) > 0
                || retained.get(good).copied().unwrap_or(0) > 0
        })
        .map(|good| (good, 1))
        .collect()
}

pub(crate) fn choices(available: &Inventory) -> Vec<(Inventory, Inventory)> {
    let goods: Vec<_> = GOODS
        .into_iter()
        .filter(|good| available.get(good) == Some(&1))
        .collect();
    (1..(1usize << goods.len()))
        .map(|mask| {
            let selected: Inventory = goods
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, &good)| (good, 1))
                .collect();
            let food = selected
                .keys()
                .map(|good| if *good == Good::Vegetable { 2 } else { 1 })
                .sum();
            (crate::goods(&[(Good::Food, food)]), selected)
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Purchase {
    pub(crate) source: AbilityReceiptSource,
    pub(crate) goods: Inventory,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Opportunity {
    pub(crate) source: crate::occupation_sources::RuleSource,
    /// Actual pre-action stock plus actual original receipts, excluding card benefits.
    pub(crate) funding: Inventory,
    pub(crate) purchase: Option<Purchase>,
}

impl Pending {
    fn unpaid_pieceworker(&self) -> bool {
        matches!(
            self.stage,
            Stage::GoodsReceiptReactions
                | Stage::GoodsReceiveBefore
                | Stage::GoodsReceiveBody
                | Stage::GoodsTakeDuring
        ) && self
            .pieceworker
            .as_ref()
            .is_some_and(|opportunity| opportunity.purchase.is_none())
    }

    pub(crate) fn unpaid_pieceworker_for(&self, player: usize) -> Option<&Opportunity> {
        if self.player == player && self.unpaid_pieceworker() {
            self.pieceworker.as_ref()
        } else {
            self.suspended_pending
                .as_deref()?
                .unpaid_pieceworker_for(player)
        }
    }

    fn unpaid_pieceworker_for_mut(&mut self, player: usize) -> Option<&mut Opportunity> {
        if self.player == player && self.unpaid_pieceworker() {
            self.pieceworker.as_mut()
        } else {
            self.suspended_pending
                .as_deref_mut()?
                .unpaid_pieceworker_for_mut(player)
        }
    }
}

impl Game {
    pub(crate) fn cap_pieceworker_funding(&mut self) {
        let Some(pending) = self.state.pending.as_mut() else {
            return;
        };
        for (player, state) in self.state.players.iter().enumerate() {
            if let Some(opportunity) = pending.unpaid_pieceworker_for_mut(player) {
                // Excluded card goods can fund a payment first; subtracting its full
                // price would unnecessarily consume eligible fungible stock.
                opportunity.funding.retain(|good, eligible| {
                    *eligible = (*eligible).min(state.inventory.get(good).copied().unwrap_or(0));
                    *eligible > 0
                });
            }
        }
    }

    pub(crate) fn pieceworker_payment_available(&self, player: usize, cost: &Inventory) -> bool {
        self.state
            .pending
            .as_ref()
            .and_then(|pending| pending.unpaid_pieceworker_for(player))
            .is_some_and(|opportunity| {
                cost.iter().all(|(good, amount)| {
                    opportunity.funding.get(good).copied().unwrap_or(0) >= *amount
                })
            })
            && self.action_food_ability_payment_available(player, cost)
    }

    pub(crate) fn quote_pieceworker_conversion(
        &self,
        player: usize,
        input: &Inventory,
    ) -> Result<(), RuleError> {
        if let Some(opportunity) = self
            .state
            .pending
            .as_ref()
            .and_then(|pending| pending.unpaid_pieceworker_for(player))
            && !input.iter().all(|(good, amount)| {
                opportunity.funding.get(good).copied().unwrap_or(0) >= *amount
            })
        {
            return Err(RuleError::InvalidDecision(
                "Pieceworker cannot be funded with card benefits".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn record_pieceworker_conversion(
        &mut self,
        player: usize,
        input: &Inventory,
        output: &Inventory,
    ) -> Result<(), RuleError> {
        if let Some(opportunity) = self
            .state
            .pending
            .as_mut()
            .and_then(|pending| pending.unpaid_pieceworker_for_mut(player))
        {
            farm_actions::pay_inventory(&mut opportunity.funding, input)?;
            add_goods(&mut opportunity.funding, output);
        }
        Ok(())
    }

    pub(crate) fn commit_pieceworker_purchase(
        &mut self,
        player: usize,
        source: &AbilityReceiptSource,
        cost: &Inventory,
        selected: &Inventory,
    ) -> Result<(), RuleError> {
        let pending = self
            .state
            .pending
            .as_ref()
            .filter(|pending| {
                pending.player == player
                    && pending.take_event_id == Some(source.trigger_event_id)
                    && pending.stage == Stage::GoodsReceiptReactions
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("Pieceworker lost its original action".into())
            })?;
        pending
            .pieceworker
            .as_ref()
            .filter(|opportunity| {
                opportunity.source == source.source && opportunity.purchase.is_none()
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("Pieceworker purchase is no longer available".into())
            })?;
        if source.source.user() != player
            || !self.state.card_table.rule_source_live(source.source)
            || !self.ability_payment_active(player, source)
            || source.card() != CardId::Pieceworker
        {
            return Err(RuleError::InvalidDecision(
                "Pieceworker source changed".into(),
            ));
        }
        let mut taken = Inventory::new();
        for bundle in pending
            .original_take_snapshot
            .as_ref()
            .ok_or_else(|| RuleError::InvalidDecision("original take is missing".into()))?
        {
            add_goods(&mut taken, &bundle.goods);
        }
        let mut retained = Inventory::new();
        for retention in &pending.take_retentions {
            add_goods(&mut retained, &retention.left);
        }
        if !choices(&available(&taken, &retained)).contains(&(cost.clone(), selected.clone())) {
            return Err(RuleError::InvalidDecision(
                "invalid simultaneous Pieceworker purchase".into(),
            ));
        }
        if !self.pieceworker_payment_available(player, cost) {
            return Err(RuleError::InsufficientGoods);
        }
        farm_actions::pay_inventory(&mut self.state.players[player].inventory, cost)?;
        self.state
            .pending
            .as_mut()
            .unwrap()
            .pieceworker
            .as_mut()
            .unwrap()
            .purchase = Some(Purchase {
            source: source.clone(),
            goods: selected.clone(),
        });
        Ok(())
    }

    pub(crate) fn validate_pieceworker_receipt(
        &self,
        player: usize,
        source: &AbilityReceiptSource,
        event: &crate::rounds::LifecycleEvent,
    ) -> Result<(), RuleError> {
        let original_action = self.state.pending.as_ref().is_some_and(|pending| {
            pending.player == player
                && pending.take_event_id == Some(source.trigger_event_id)
                && pending.taken
                && pending.original_take_snapshot.is_some()
                && pending.action_cause().is_some_and(|cause| {
                    cause.player == player
                        && cause.action_event_id == pending.action_event_id
                        && Some(cause) == event.action_cause
                })
        });
        if !source.key_matches_source()
            || source.source.user() != player
            || !self.state.card_table.rule_source_live(source.source)
            || !original_action
            || event.actor != Some(player)
            || event.operation.parent_event_id != Some(source.trigger_event_id)
        {
            return Err(RuleError::InvalidDecision(
                "paid Pieceworker source changed".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn queue_pieceworker_receipt(
        &mut self,
        pending: &mut Pending,
    ) -> Result<(), RuleError> {
        let Some(opportunity) = pending.pieceworker.take() else {
            return Ok(());
        };
        let Some(purchase) = opportunity.purchase else {
            return Ok(());
        };
        if opportunity.source.user() != pending.player
            || !self.state.card_table.rule_source_live(opportunity.source)
            || opportunity.source != purchase.source.source
        {
            return Err(RuleError::InvalidDecision(
                "paid Pieceworker source changed".into(),
            ));
        }
        let operation = self.operation("goods-receive", Some(purchase.source.trigger_event_id))?;
        let bundle_id = self.allocate_id()?;
        let mut steps = VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(pending.player),
            LifecycleEffect::ReceiveAbility {
                from: GoodsSource::GeneralStock,
                player: pending.player,
                bundle_id,
                source: purchase.source.clone(),
                goods: purchase.goods.clone(),
            },
        );
        for step in &mut steps {
            step.event.action_cause = pending.action_cause();
            step.event.subject = Some(LifecycleSubject::AbilityReceipt {
                bundle_id,
                source: purchase.source.clone(),
                from: GoodsSource::GeneralStock,
                goods: purchase.goods.clone(),
            });
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[track_caller]
    fn apply(game: &mut Game, command: Command) {
        game.apply(&format!("piece-{}", game.ledger.len()), command)
            .unwrap();
    }

    fn fixture(
        own: &[CardId],
        other: &[CardId],
        space: &str,
        original: Inventory,
        stock: Inventory,
    ) -> Game {
        let mut game = Game::new(401, 0).unwrap();
        game.state.card_table = card_table::CardTable::new([
            own.iter()
                .copied()
                .filter(|id| cards::metadata(*id).kind != cards::CardKind::MajorImprovement)
                .collect(),
            other.to_vec(),
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for player in &mut game.state.players {
            player.inventory = crate::goods(&[
                (Good::Food, 20),
                (Good::Wood, 20),
                (Good::Clay, 20),
                (Good::Reed, 20),
                (Good::Stone, 20),
            ]);
        }
        for (owner, cards) in [(0, own), (1, other)] {
            for &card in cards {
                let prepared = game
                    .state
                    .card_table
                    .prepare_play_with_conditions(
                        owner,
                        card,
                        &game.state.players[owner].inventory,
                        cards::CostChoice::Resources,
                        game.card_play_conditions(owner, Some(0)),
                        1,
                    )
                    .unwrap();
                let activation = game.allocate_id().unwrap();
                game.state
                    .card_table
                    .commit_play(prepared, activation)
                    .unwrap();
            }
        }
        game.state.players[0].inventory = stock;
        if !game.state.spaces.iter().any(|action| action.id == space) {
            crate::set_current_round_space_for_test(&mut game, space);
        }
        let action = game
            .state
            .spaces
            .iter_mut()
            .find(|action| action.id == space)
            .unwrap();
        action.accumulation = original;
        action.immediate.clear();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: space.into(),
            },
        );
        game
    }

    fn until_piece(game: &mut Game) -> BoundaryKey {
        for _ in 0..200 {
            if let Some(choice) = game.timing_observation().and_then(|timing| {
                timing
                    .choices
                    .into_iter()
                    .find(|choice| choice.source_card == CardId::Pieceworker)
            }) {
                return choice.key;
            }
            apply(game, Command::Advance);
        }
        panic!("Pieceworker window is missing");
    }

    fn finish(game: &mut Game) {
        for _ in 0..200 {
            if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
                return;
            }
            if let Some(housing) = game.housing_observation() {
                apply(
                    game,
                    Command::ChooseHousing {
                        player: housing.player,
                        plan: housing.recommended,
                    },
                );
                continue;
            }
            let actions = game.legal_actions();
            let command = actions
                .iter()
                .find(|command| matches!(command, Command::ChooseEffect { .. }))
                .or_else(|| {
                    actions.iter().find(|command| {
                        matches!(command, Command::FinishTiming { .. } | Command::Advance)
                    })
                })
                .cloned()
                .unwrap_or_else(|| panic!("unexpected continuation {actions:?}"));
            apply(game, command);
        }
        panic!("Pieceworker action did not complete");
    }

    fn purchase(key: BoundaryKey, food: u32, selected: Inventory) -> Command {
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: crate::rule_actions::EffectOption::PayThenReceive {
                cost: crate::goods(&[(Good::Food, food)]),
                goods: selected,
            },
        }
    }

    #[test]
    fn k_pieceworker_original_grain_is_real_stock_and_raw_conversion_funds_one_purchase() {
        let mut game = fixture(
            &[CardId::Pieceworker],
            &[],
            "grain_seeds",
            crate::goods(&[(Good::Grain, 1)]),
            Inventory::new(),
        );
        let key = until_piece(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            crate::goods(&[(Good::Grain, 1)])
        );
        let buy = purchase(key, 1, crate::goods(&[(Good::Grain, 1)]));
        assert!(!game.legal_actions().contains(&buy));
        let conversion = Command::ConvertRaw {
            player: 0,
            good: Good::Grain,
            amount: 1,
        };
        assert!(game.legal_actions().contains(&conversion));
        apply(&mut game, conversion);
        for _ in 0..50 {
            if game.timing_observation().is_some() {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        assert_eq!(
            game.state.players[0].inventory,
            crate::goods(&[(Good::Food, 1)])
        );
        assert!(game.legal_actions().contains(&buy));
        apply(&mut game, buy.clone());
        for _ in 0..50 {
            if game
                .state
                .pending
                .as_ref()
                .unwrap()
                .pieceworker
                .as_ref()
                .unwrap()
                .purchase
                .is_some()
            {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        assert!(
            game.state.players[0].inventory.is_empty(),
            "payment completes before extra grain exists"
        );
        assert!(!game.legal_actions().contains(&buy));
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        finish(&mut game);
        finish(&mut saved);
        assert_eq!(saved, game);
        assert_eq!(
            game.state.players[0].inventory,
            crate::goods(&[(Good::Grain, 1)])
        );
        assert_eq!(game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none()
            && matches!(&event.result, Some(crate::rounds::LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::Pieceworker)).count(), 1);
    }

    #[test]
    fn k_pieceworker_actual_original_vegetable_cooking_funds_scalar_and_batch_purchase() {
        for batch in [false, true] {
            let mut game = fixture(
                &[CardId::Pieceworker, CardId::Fireplace2],
                &[],
                "forest",
                crate::goods(&[(Good::Vegetable, 1)]),
                Inventory::new(),
            );
            let key = until_piece(&mut game);
            let conversion = if batch {
                Command::ConvertCardBatch {
                    player: 0,
                    selections: vec![crate::CardConversionSelection {
                        card: CardId::Fireplace2,
                        recipe_index: 0,
                        units: 1,
                    }],
                }
            } else {
                Command::ConvertCard {
                    player: 0,
                    card: CardId::Fireplace2,
                    recipe_index: 0,
                    units: 1,
                }
            };
            if batch {
                game.validate_conversion_batch_command(&conversion).unwrap();
            } else {
                assert!(game.legal_actions().contains(&conversion));
            }
            apply(&mut game, conversion);
            for _ in 0..50 {
                if game.timing_observation().is_some() {
                    break;
                }
                apply(&mut game, Command::Advance);
            }
            let buy = purchase(key, 2, crate::goods(&[(Good::Vegetable, 1)]));
            assert_eq!(
                game.state.players[0].inventory,
                crate::goods(&[(Good::Food, 2)])
            );
            assert!(game.legal_actions().contains(&buy));
            apply(&mut game, buy);
            finish(&mut game);
            assert_eq!(
                game.state.players[0].inventory,
                crate::goods(&[(Good::Vegetable, 1)])
            );
        }
    }

    #[test]
    fn k_pieceworker_mixed_purchase_is_exact_once_and_paid_together() {
        let original = crate::goods(&[
            (Good::Wood, 3),
            (Good::Clay, 2),
            (Good::Reed, 1),
            (Good::Vegetable, 1),
        ]);
        let mut game = fixture(
            &[CardId::Pieceworker],
            &[],
            "forest",
            original.clone(),
            crate::goods(&[(Good::Food, 5)]),
        );
        let key = until_piece(&mut game);
        let selected = crate::goods(&[
            (Good::Wood, 1),
            (Good::Clay, 1),
            (Good::Reed, 1),
            (Good::Vegetable, 1),
        ]);
        let command = purchase(key, 5, selected.clone());
        assert!(game.legal_actions().contains(&command));
        for invalid in [
            purchase(key, 4, selected.clone()),
            purchase(key, 5, crate::goods(&[(Good::Wood, 2)])),
            purchase(key, 1, crate::goods(&[(Good::Stone, 1)])),
            purchase(key, 1, Inventory::new()),
        ] {
            let before = game.clone();
            assert!(game.apply("piece-invalid-subset", invalid).is_err());
            assert_eq!(game, before);
        }
        let accepted = game.apply("piece-mixed-purchase", command.clone()).unwrap();
        let once = game.clone();
        assert_eq!(
            game.apply("piece-mixed-purchase", command).unwrap(),
            accepted
        );
        assert_eq!(game, once);
        finish(&mut game);
        let mut expected = original;
        add_goods(&mut expected, &selected);
        assert_eq!(game.state.players[0].inventory, expected);
        let payments: Vec<_> = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none()
            && matches!(&event.subject, Some(crate::rounds::LifecycleSubject::AbilityPayment { source, .. }) if source.card() == CardId::Pieceworker)).collect();
        assert_eq!(payments.len(), 1);
        assert_eq!(
            payments[0].result,
            Some(crate::rounds::LifecycleResult::Payment {
                goods: crate::goods(&[(Good::Food, 5)])
            })
        );
    }

    #[test]
    fn k_pieceworker_all_retained_wood_remains_eligible_basket_food_arrives_after_payment() {
        for food in [0, 1] {
            let mut game = fixture(
                &[CardId::Pieceworker, CardId::Basket],
                &[],
                "forest",
                crate::goods(&[(Good::Wood, 2)]),
                crate::goods(&[(Good::Food, food)]),
            );
            for _ in 0..50 {
                if game.timing_observation().is_some() {
                    break;
                }
                apply(&mut game, Command::Advance);
            }
            let key = game
                .timing_observation()
                .unwrap()
                .choices
                .iter()
                .find(|choice| choice.source_card == CardId::Basket)
                .unwrap()
                .key;
            apply(&mut game, Command::ChooseEffect { player: 0, key });
            let key = until_piece(&mut game);
            assert_eq!(
                game.state.players[0].inventory,
                crate::goods(&[(Good::Food, food)])
            );
            let buy = purchase(key, 1, crate::goods(&[(Good::Wood, 1)]));
            assert_eq!(game.legal_actions().contains(&buy), food == 1);
            if food == 1 {
                apply(&mut game, buy);
            } else {
                apply(&mut game, Command::FinishTiming { player: 0 });
            }
            finish(&mut game);
            assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&Good::Wood)
                    .copied()
                    .unwrap_or(0),
                food
            );
            assert_eq!(
                game.state
                    .spaces
                    .iter()
                    .find(|space| space.id == "forest")
                    .unwrap()
                    .accumulation[&Good::Wood],
                2
            );
        }
    }

    #[test]
    fn k_pieceworker_buyer_food_cannot_fund_purchase_and_take_hooks_keep_original_goods() {
        let mut game = fixture(
            &[CardId::Pieceworker, CardId::Woodcutter],
            &[CardId::WoodBuyer],
            "forest",
            crate::goods(&[(Good::Wood, 1)]),
            Inventory::new(),
        );
        for _ in 0..100 {
            if game.timing_observation().is_some() {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.player, 1);
        let key = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::WoodBuyer)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 1, key });
        let key = until_piece(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            crate::goods(&[(Good::Food, 1)])
        );
        let buy = purchase(key, 1, crate::goods(&[(Good::Wood, 1)]));
        assert!(!game.legal_actions().contains(&buy));
        let before = game.clone();
        assert!(game.apply("piece-buyer-funding", buy).is_err());
        assert_eq!(game, before);
        apply(&mut game, Command::FinishTiming { player: 0 });
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            crate::goods(&[(Good::Food, 1), (Good::Wood, 1)])
        );
        let after = game
            .state
            .trace
            .iter()
            .find(|event| event.stage == Stage::GoodsTakeAfter)
            .unwrap();
        assert_eq!(
            after
                .goods
                .iter()
                .map(|bundle| bundle.goods.get(&Good::Wood).copied().unwrap_or(0))
                .sum::<u32>(),
            1
        );
    }

    #[test]
    fn k_pieceworker_foreign_buyer_keeps_its_ongoing_grocer_opportunity() {
        let mut game = fixture(
            &[CardId::Pieceworker],
            &[CardId::WoodBuyer, CardId::Grocer],
            "forest",
            crate::goods(&[(Good::Wood, 1)]),
            Inventory::new(),
        );
        game.state.players[1].inventory = crate::goods(&[(Good::Food, 2)]);
        for _ in 0..100 {
            if game.timing_observation().is_some() {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        let buyer = game.timing_observation().unwrap();
        assert_eq!(buyer.player, 1);
        let buyer_key = buyer
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::WoodBuyer)
            .unwrap()
            .key;
        let grocer_key = BoundaryKey::Ability {
            instance_id: game
                .state
                .card_table
                .activation(CardId::Grocer)
                .unwrap()
                .event_id,
            ability_index: 0,
        };
        let grocery = Command::ChooseEffect {
            player: 1,
            key: grocer_key,
        };
        assert!(game.legal_actions().contains(&grocery));
        apply(&mut game, grocery);
        for _ in 0..100 {
            if game
                .timing_observation()
                .is_some_and(|timing| timing.choices.iter().any(|choice| choice.key == buyer_key))
            {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        assert_eq!(
            game.state.players[1].inventory,
            crate::goods(&[(Good::Food, 1), (Good::Reed, 1)])
        );
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 1,
                key: buyer_key,
            },
        );
        let key = until_piece(&mut game);
        let buy = purchase(key, 1, crate::goods(&[(Good::Wood, 1)]));
        assert!(!game.legal_actions().contains(&buy));
        let before = game.clone();
        assert!(game.apply("piece-foreign-grocer-funding", buy).is_err());
        assert_eq!(game, before);
        apply(&mut game, Command::FinishTiming { player: 0 });
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            crate::goods(&[(Good::Food, 1)])
        );
        assert_eq!(
            game.state.players[1].inventory,
            crate::goods(&[(Good::Wood, 1), (Good::Reed, 1)])
        );
    }

    #[test]
    fn k_pieceworker_original_owner_stays_restricted_inside_foreign_room_grant() {
        let mut game = fixture(
            &[CardId::Pieceworker, CardId::Grocer],
            &[CardId::WoodBuyer, CardId::MasterBuilder],
            "forest",
            crate::goods(&[(Good::Wood, 1)]),
            crate::goods(&[(Good::Food, 1)]),
        );
        game.state.players[1].inventory = crate::goods(&[(Good::Food, 2)]);
        for x in 2..5 {
            game.state.players[1].farm = game.state.players[1]
                .farm
                .plan(crate::farm::FarmPlan::Build {
                    rooms: vec![crate::farm::CellId::new(x, 0).unwrap()],
                    stables: vec![],
                })
                .unwrap()
                .0;
        }
        for _ in 0..100 {
            if game.timing_observation().is_some() {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        let buyer_key = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::WoodBuyer)
            .unwrap()
            .key;
        let builder = Command::ChooseEffect {
            player: 1,
            key: BoundaryKey::Ability {
                instance_id: game
                    .state
                    .card_table
                    .activation(CardId::MasterBuilder)
                    .unwrap()
                    .event_id,
                ability_index: 0,
            },
        };
        assert!(game.legal_actions().contains(&builder));
        apply(&mut game, builder);
        let pending = game.state.pending.as_ref().unwrap();
        assert_eq!(pending.player, 1);
        assert_eq!(pending.suspended_pending.as_ref().unwrap().player, 0);
        let grocery = Command::ChooseEffect {
            player: 0,
            key: BoundaryKey::Ability {
                instance_id: game
                    .state
                    .card_table
                    .activation(CardId::Grocer)
                    .unwrap()
                    .event_id,
                ability_index: 0,
            },
        };
        assert!(!game.legal_actions().contains(&grocery));
        let before = game.clone();
        assert!(game.apply("piece-suspended-owner-grocer", grocery).is_err());
        assert_eq!(game, before);
        let room = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(command,
            Command::ChooseFarm { player: 1, plan: crate::farm::FarmPlan::Build { rooms, stables }, .. }
                if rooms.len() == 1 && stables.is_empty())
            })
            .unwrap();
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        for branch in [&mut game, &mut restored] {
            apply(branch, room.clone());
            crate::e_crop_tests::drive(branch, |game| {
                game.timing_observation().is_some_and(|timing| {
                    timing.choices.iter().any(|choice| choice.key == buyer_key)
                })
            });
            apply(
                branch,
                Command::ChooseEffect {
                    player: 1,
                    key: buyer_key,
                },
            );
            let key = until_piece(branch);
            apply(branch, purchase(key, 1, crate::goods(&[(Good::Wood, 1)])));
            finish(branch);
        }
        assert_eq!(restored, game);
        assert_eq!(
            game.state.players[0].inventory,
            crate::goods(&[(Good::Food, 1), (Good::Wood, 1)])
        );
        assert_eq!(game.state.players[1].farm.room_count(), 6);
    }

    #[test]
    fn k_pieceworker_payment_body_rechecks_source_and_stock_atomically() {
        let mut game = fixture(
            &[CardId::Pieceworker],
            &[],
            "forest",
            crate::goods(&[(Good::Wood, 1)]),
            crate::goods(&[(Good::Food, 1)]),
        );
        let key = until_piece(&mut game);
        let request = purchase(key, 1, crate::goods(&[(Good::Wood, 1)]));
        let mut wrong = request.clone();
        if let Command::ChooseEffectOption { player, .. } = &mut wrong {
            *player = 1;
        }
        let before = game.clone();
        assert!(game.apply("piece-wrong-owner", wrong).is_err());
        assert_eq!(game, before);
        apply(&mut game, request);
        for _ in 0..30 {
            if game
                .state
                .lifecycle
                .front()
                .is_some_and(|step| matches!(step.effect, LifecycleEffect::BuyActionGoods { .. }))
            {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        let body = game.clone();
        game.state.players[0].inventory.remove(&Good::Food);
        let before = game.clone();
        assert!(game.apply("piece-no-food", Command::Advance).is_err());
        assert_eq!(game, before);
        game = body.clone();
        game.state.card_table =
            card_table::CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
        let before = game.clone();
        assert!(game.apply("piece-lost-source", Command::Advance).is_err());
        assert_eq!(game, before);
        game = body;
        game.state.card_table =
            card_table::CardTable::new([vec![CardId::Pieceworker], vec![], vec![], vec![], vec![]])
                .unwrap();
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                CardId::Pieceworker,
                &game.state.players[0].inventory,
                cards::CostChoice::Resources,
                game.card_play_conditions(0, Some(0)),
                game.state.round,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
        let before = game.clone();
        assert!(
            game.apply("piece-reactivated-source", Command::Advance)
                .is_err()
        );
        assert_eq!(game, before);
    }

    #[test]
    fn k_pieceworker_retention_rewards_wait_for_payment_and_pig_precedes_truffles() {
        for (retention, retained, reward) in [
            (CardId::MushroomCollector, 1, Good::Food),
            (CardId::PigCatcher, 2, Good::Boar),
        ] {
            let mut own = vec![CardId::Pieceworker, retention];
            if retention == CardId::PigCatcher {
                own.push(CardId::TruffleDigger);
            }
            let mut game = fixture(
                &own,
                &[],
                "forest",
                crate::goods(&[(Good::Wood, retained)]),
                crate::goods(&[(Good::Food, 1)]),
            );
            for _ in 0..100 {
                if game.timing_observation().is_some() {
                    break;
                }
                apply(&mut game, Command::Advance);
            }
            let key = game
                .timing_observation()
                .unwrap()
                .choices
                .iter()
                .find(|choice| choice.source_card == retention)
                .unwrap()
                .key;
            apply(&mut game, Command::ChooseEffect { player: 0, key });
            let key = until_piece(&mut game);
            assert_eq!(
                game.state.players[0].inventory,
                crate::goods(&[(Good::Food, 1)])
            );
            apply(
                &mut game,
                purchase(key, 1, crate::goods(&[(Good::Wood, 1)])),
            );
            finish(&mut game);
            assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
            assert_eq!(
                game.state.players[0].inventory.get(&reward),
                Some(&if reward == Good::Food { 2 } else { 1 })
            );
            if retention == CardId::PigCatcher {
                assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
                let receipt_cards: Vec<_> = game
                    .state
                    .lifecycle_trace
                    .iter()
                    .filter_map(|event| {
                        if event.boundary.is_none()
                            && let Some(crate::rounds::LifecycleResult::AbilityReceipt {
                                source,
                                ..
                            }) = &event.result
                        {
                            return Some(source.card());
                        }
                        None
                    })
                    .collect();
                assert!(
                    receipt_cards
                        .iter()
                        .position(|card| *card == CardId::PigCatcher)
                        .unwrap()
                        < receipt_cards
                            .iter()
                            .position(|card| *card == CardId::TruffleDigger)
                            .unwrap()
                );
            }
        }
    }

    #[test]
    fn k_pieceworker_real_lasso_second_take_is_an_original_action() {
        let mut game = fixture(
            &[CardId::Pieceworker, CardId::Lasso],
            &[],
            "sheep",
            crate::goods(&[(Good::Sheep, 1)]),
            crate::goods(&[(Good::Food, 1)]),
        );
        crate::e_crop_tests::drive(&mut game, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::Handoff)
        });
        let second = Command::Place {
            player: 0,
            worker: 1,
            space: "forest".into(),
        };
        assert!(game.legal_actions().contains(&second));
        apply(&mut game, second);
        let key = until_piece(&mut game);
        assert!(matches!(
            game.state.pending.as_ref().unwrap().completion,
            PendingCompletion::PersonPairSecond { .. }
        ));
        apply(
            &mut game,
            purchase(key, 1, crate::goods(&[(Good::Wood, 1)])),
        );
        finish(&mut game);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
        assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&4));
    }

    #[test]
    fn k_pieceworker_paid_receipt_rechecks_its_original_source() {
        let mut game = fixture(
            &[CardId::Pieceworker],
            &[],
            "forest",
            crate::goods(&[(Good::Wood, 1)]),
            crate::goods(&[(Good::Food, 1)]),
        );
        let key = until_piece(&mut game);
        apply(
            &mut game,
            purchase(key, 1, crate::goods(&[(Good::Wood, 1)])),
        );
        for _ in 0..100 {
            if game.state.lifecycle.front().is_some_and(|step| {
                matches!(&step.effect, LifecycleEffect::ReceiveAbility { source, .. }
                    if source.card() == CardId::Pieceworker)
            }) {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        assert!(game.state.lifecycle.front().is_some_and(|step| {
            matches!(&step.effect, LifecycleEffect::ReceiveAbility { source, .. }
                if source.card() == CardId::Pieceworker)
        }));
        assert_eq!(
            game.state.players[0].inventory,
            crate::goods(&[(Good::Wood, 1)])
        );
        for reactivate in [false, true] {
            let mut stale = game.clone();
            stale.state.card_table = card_table::CardTable::new([
                if reactivate {
                    vec![CardId::Pieceworker]
                } else {
                    vec![]
                },
                vec![],
                vec![],
                vec![],
                vec![],
            ])
            .unwrap();
            if reactivate {
                let prepared = stale
                    .state
                    .card_table
                    .prepare_play_with_conditions(
                        0,
                        CardId::Pieceworker,
                        &stale.state.players[0].inventory,
                        cards::CostChoice::Resources,
                        stale.card_play_conditions(0, Some(0)),
                        stale.state.round,
                    )
                    .unwrap();
                let activation = stale.allocate_id().unwrap();
                stale
                    .state
                    .card_table
                    .commit_play(prepared, activation)
                    .unwrap();
            }
            let before = stale.clone();
            assert!(
                stale
                    .apply("piece-paid-stale-source", Command::Advance)
                    .is_err()
            );
            assert_eq!(stale, before);
        }
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            crate::goods(&[(Good::Wood, 2)])
        );
    }

    #[test]
    fn k_pieceworker_pelts_payment_cannot_restore_spent_funding_with_crock_bonus() {
        let mut game = fixture(
            &[
                CardId::Pieceworker,
                CardId::Academic,
                CardId::Manufacturer,
                CardId::Fireplace2,
                CardId::Pelts,
                CardId::GypsyCrock,
            ],
            &[],
            "p5_reed_stone_wood",
            crate::goods(&[(Good::Reed, 1), (Good::Stone, 1), (Good::Wood, 1)]),
            crate::goods(&[(Good::Sheep, 2)]),
        );
        let piece = until_piece(&mut game);
        let sheep_recipe = cards::card(CardId::Fireplace2)
            .unwrap()
            .conversions
            .iter()
            .position(|recipe| recipe.input_per_unit.contains_key(&Good::Sheep))
            .unwrap();
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::Fireplace2,
                recipe_index: sheep_recipe,
                units: 2,
            },
        );
        for _ in 0..100 {
            if game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Pelts)
            }) {
                break;
            }
            if let Some(housing) = game.housing_observation() {
                apply(
                    &mut game,
                    Command::ChooseHousing {
                        player: housing.player,
                        plan: housing.recommended,
                    },
                );
            } else {
                apply(&mut game, Command::Advance);
            }
        }
        let pelts = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::Pelts)
            .unwrap()
            .key;
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key: pelts,
                option: crate::rule_actions::EffectOption::StoreConversionGoods { amount: 2 },
            },
        );
        for _ in 0..100 {
            if game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::GypsyCrock)
            }) {
                break;
            }
            if let Some(housing) = game.housing_observation() {
                apply(
                    &mut game,
                    Command::ChooseHousing {
                        player: housing.player,
                        plan: housing.recommended,
                    },
                );
            } else {
                apply(&mut game, Command::Advance);
            }
        }
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
        let crock = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::GypsyCrock)
            .unwrap()
            .key;
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: crock,
            },
        );
        for _ in 0..100 {
            if game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Pieceworker)
            }) {
                break;
            }
            if let Some(housing) = game.housing_observation() {
                apply(
                    &mut game,
                    Command::ChooseHousing {
                        player: housing.player,
                        plan: housing.recommended,
                    },
                );
            } else {
                apply(&mut game, Command::Advance);
            }
        }
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
        let all = purchase(
            piece,
            3,
            crate::goods(&[(Good::Reed, 1), (Good::Stone, 1), (Good::Wood, 1)]),
        );
        assert!(!game.legal_actions().contains(&all));
        let before = game.clone();
        assert!(game.apply("piece-pelts-crock-unfunded", all).is_err());
        assert_eq!(game, before);
        let funded = purchase(piece, 2, crate::goods(&[(Good::Reed, 1), (Good::Wood, 1)]));
        assert!(game.legal_actions().contains(&funded));
        apply(&mut game, funded);
        finish(&mut game);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
        assert_eq!(game.state.players[0].inventory.get(&Good::Reed), Some(&2));
        assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&2));
    }

    #[test]
    fn k_pieceworker_conversion_rewards_do_not_expand_original_funding() {
        let mut game = fixture(
            &[CardId::Pieceworker, CardId::Fireplace2, CardId::Spices],
            &[],
            "forest",
            crate::goods(&[(Good::Wood, 1), (Good::Vegetable, 1)]),
            Inventory::new(),
        );
        let key = until_piece(&mut game);
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::Fireplace2,
                recipe_index: 0,
                units: 1,
            },
        );
        for _ in 0..100 {
            if game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Pieceworker)
            }) {
                break;
            }
            let command = game
                .legal_actions()
                .into_iter()
                .find(|command| matches!(command, Command::ChooseEffect { .. } | Command::Advance))
                .unwrap();
            apply(&mut game, command);
        }
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
        let mixed = purchase(
            key,
            3,
            crate::goods(&[(Good::Wood, 1), (Good::Vegetable, 1)]),
        );
        assert!(!game.legal_actions().contains(&mixed));
        let before = game.clone();
        assert!(game.apply("piece-cooking-reward-funding", mixed).is_err());
        assert_eq!(game, before);
        apply(&mut game, Command::FinishTiming { player: 0 });
        finish(&mut game);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
        assert!(
            game.quote_pieceworker_conversion(0, &crate::goods(&[(Good::Food, 3)]))
                .is_ok()
        );
    }

    #[test]
    fn k_pieceworker_finite_exact_subsets_and_simultaneous_food_cost() {
        let taken = crate::goods(&[
            (Good::Wood, 4),
            (Good::Clay, 2),
            (Good::Grain, 1),
            (Good::Vegetable, 3),
            (Good::Food, 9),
            (Good::Sheep, 2),
        ]);
        let eligible = available(&taken, &crate::goods(&[(Good::Reed, 1)]));
        let options = choices(&eligible);
        assert_eq!(options.len(), 31);
        assert!(options.contains(&(
            crate::goods(&[(Good::Food, 6)]),
            crate::goods(&[
                (Good::Wood, 1),
                (Good::Clay, 1),
                (Good::Reed, 1),
                (Good::Grain, 1),
                (Good::Vegetable, 1)
            ])
        )));
        assert!(
            options
                .iter()
                .all(|(_, goods)| goods.values().all(|&amount| amount == 1))
        );
        assert!(choices(&Inventory::new()).is_empty());
    }
}
