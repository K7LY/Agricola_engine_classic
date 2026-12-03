//! Actual worker-action receipts and a bounded, conditionally paid advance.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionUseCause {
    pub player: usize,
    pub work_turn_event_id: u64,
    pub action_event_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdvanceBacking {
    HeldStone,
    EscrowedFood,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActionAdvanceStatus {
    Provisional { backing: AdvanceBacking },
    FeeDue { backing: AdvanceBacking },
    Paid,
    Returned,
    Free,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionReceiptAdvance {
    pub source: AbilityReceiptSource,
    pub status: ActionAdvanceStatus,
}
impl ActionReceiptAdvance {
    pub fn escrowed_food(&self) -> u32 {
        u32::from(matches!(
            self.status,
            ActionAdvanceStatus::Provisional {
                backing: AdvanceBacking::EscrowedFood
            } | ActionAdvanceStatus::FeeDue {
                backing: AdvanceBacking::EscrowedFood
            }
        ))
    }
    pub fn fee_due(&self) -> bool {
        matches!(self.status, ActionAdvanceStatus::FeeDue { .. })
    }
}

#[derive(Clone, Copy)]
pub struct ActionReceiptFacts<'a> {
    pub cause: ActionUseCause,
    pub goods: &'a ActionUseFact,
    pub advance: Option<&'a ActionReceiptAdvance>,
}

impl Pending {
    pub(crate) fn worker_action(&self) -> Option<&Pending> {
        if self.completion.is_work_turn() {
            Some(self)
        } else {
            self.suspended_pending.as_deref()?.worker_action()
        }
    }
    pub(crate) fn worker_action_mut(&mut self) -> Option<&mut Pending> {
        if self.completion.is_work_turn() {
            Some(self)
        } else {
            self.suspended_pending.as_deref_mut()?.worker_action_mut()
        }
    }
    pub(crate) fn action_cause(&self) -> Option<ActionUseCause> {
        self.action_cause
    }
    pub(crate) fn receipt_facts(&self) -> Option<ActionReceiptFacts<'_>> {
        let root = self.worker_action()?;
        Some(ActionReceiptFacts {
            cause: root.action_cause()?,
            goods: &root.action_use,
            advance: root.receipt_advance.as_ref(),
        })
    }
    pub(crate) fn record_receipt(
        &mut self,
        cause: ActionUseCause,
        player: usize,
        goods: &Inventory,
    ) {
        let Some(root) = self
            .worker_action_mut()
            .filter(|root| root.player == player && root.action_cause() == Some(cause))
        else {
            return;
        };
        add_goods(&mut root.action_use.received, goods);
        if [Good::Wood, Good::Clay, Good::Reed]
            .iter()
            .any(|good| goods.get(good).copied().unwrap_or(0) > 0)
            && let Some(advance) = &mut root.receipt_advance
            && let ActionAdvanceStatus::Provisional { backing } = advance.status
        {
            advance.status = ActionAdvanceStatus::FeeDue { backing };
        }
    }
}

impl Game {
    pub(crate) fn action_advance_settlement_source(
        &self,
    ) -> Option<(usize, CardId, crate::abilities::BoundaryKey)> {
        let Command::ChooseEffectOption { player, key, .. } = self
            .action_advance_settlement_choices()
            .into_iter()
            .next()?
        else {
            return None;
        };
        Some((
            player,
            self.action_receipt_facts()?.advance?.source.card(),
            key,
        ))
    }
    pub(crate) fn action_advance_settlement_choices(&self) -> Vec<Command> {
        if !self.state.lifecycle.is_empty() && self.timing_observation().is_none() {
            return vec![];
        }
        let Some(facts) = self.action_receipt_facts() else {
            return vec![];
        };
        let Some(advance) = facts.advance.filter(|advance| advance.fee_due()) else {
            return vec![];
        };
        let player = facts.cause.player;
        if advance.source.source.user() != player
            || !self
                .state
                .card_table
                .rule_source_live(advance.source.source)
        {
            return vec![];
        }
        let key = advance.source.source.boundary_key(1);
        let inventory = &self.state.players[player].inventory;
        let mut choices = vec![];
        for (pay_fee, available) in [
            (
                true,
                advance.escrowed_food() > 0 || inventory.get(&Good::Food).copied().unwrap_or(0) > 0,
            ),
            (false, inventory.get(&Good::Stone).copied().unwrap_or(0) > 0),
        ] {
            if available {
                choices.push(Command::ChooseEffectOption {
                    player,
                    key,
                    option: EffectOption::SettleActionAdvance { pay_fee },
                });
            }
        }
        choices
    }
    pub(crate) fn quote_action_advance_conversion(
        &self,
        player: usize,
        input: &Inventory,
        output: &Inventory,
    ) -> Result<(), RuleError> {
        let Some(facts) = self
            .action_receipt_facts()
            .filter(|facts| facts.cause.player == player)
        else {
            return Ok(());
        };
        if facts.advance.is_some_and(|advance| {
            matches!(
                advance.status,
                ActionAdvanceStatus::Provisional {
                    backing: AdvanceBacking::HeldStone
                } | ActionAdvanceStatus::FeeDue {
                    backing: AdvanceBacking::HeldStone
                }
            )
        }) {
            let inventory = &self.state.players[player].inventory;
            let after = |good| {
                inventory
                    .get(&good)
                    .copied()
                    .unwrap_or(0)
                    .saturating_sub(input.get(&good).copied().unwrap_or(0))
                    .saturating_add(output.get(&good).copied().unwrap_or(0))
            };
            if after(Good::Stone) == 0 && after(Good::Food) == 0 {
                return Err(RuleError::InvalidDecision(
                    "conversion would consume an unbacked action advance".into(),
                ));
            }
        }
        Ok(())
    }
    pub(crate) fn action_receipt_facts(&self) -> Option<ActionReceiptFacts<'_>> {
        self.state.pending.as_ref()?.receipt_facts()
    }
    pub(crate) fn record_action_receipt(
        &mut self,
        cause: Option<ActionUseCause>,
        player: usize,
        goods: &Inventory,
    ) {
        if let Some(cause) = cause
            && let Some(pending) = self.state.pending.as_mut()
        {
            pending.record_receipt(cause, player, goods);
        }
    }
    pub(crate) fn receive_action_advance(
        &mut self,
        player: usize,
        source: AbilityReceiptSource,
        cause: ActionUseCause,
    ) -> Result<(), RuleError> {
        if source.key != source.source.boundary_key(0)
            || source.source.user() != player
            || !self.state.card_table.rule_source_live(source.source)
        {
            return Err(RuleError::InvalidDecision(
                "action advance source changed".into(),
            ));
        }
        let root = self
            .state
            .pending
            .as_mut()
            .and_then(Pending::worker_action_mut)
            .filter(|root| root.player == player && root.action_cause() == Some(cause))
            .ok_or_else(|| {
                RuleError::InvalidDecision("advance requires its worker action".into())
            })?;
        if source.card() != CardId::ClassicStoneCarrier
            || root.receipt_advance.is_some()
            || root
                .action_use
                .taken
                .get(&Good::Stone)
                .copied()
                .unwrap_or(0)
                == 0
        {
            return Err(RuleError::InvalidDecision(
                "action advance is no longer available".into(),
            ));
        }
        let mixed = [Good::Wood, Good::Clay, Good::Reed]
            .iter()
            .any(|good| root.action_use.received.get(good).copied().unwrap_or(0) > 0);
        root.receipt_advance = Some(ActionReceiptAdvance {
            source,
            status: if mixed {
                ActionAdvanceStatus::FeeDue {
                    backing: AdvanceBacking::HeldStone,
                }
            } else {
                ActionAdvanceStatus::Provisional {
                    backing: AdvanceBacking::HeldStone,
                }
            },
        });
        Ok(())
    }
    /// Food held here is absent from spendable inventory for every ordinary
    /// payment and conversion. A remaining Stone is a fungible returnable unit.
    pub(crate) fn preserve_action_advance_backing(&mut self) -> Result<(), RuleError> {
        let Some(root) = self
            .state
            .pending
            .as_mut()
            .and_then(Pending::worker_action_mut)
        else {
            return Ok(());
        };
        let Some(advance) = &mut root.receipt_advance else {
            return Ok(());
        };
        let due = advance.fee_due();
        if matches!(
            advance.status,
            ActionAdvanceStatus::Provisional {
                backing: AdvanceBacking::HeldStone
            } | ActionAdvanceStatus::FeeDue {
                backing: AdvanceBacking::HeldStone
            }
        ) && self.state.players[root.player]
            .inventory
            .get(&Good::Stone)
            .copied()
            .unwrap_or(0)
            == 0
        {
            farm_actions::pay_inventory(
                &mut self.state.players[root.player].inventory,
                &goods(&[(Good::Food, 1)]),
            )
            .map_err(|_| {
                RuleError::InvalidDecision(
                    "consuming the advance must preserve its conditional Food1 fee".into(),
                )
            })?;
            advance.status = if due {
                ActionAdvanceStatus::FeeDue {
                    backing: AdvanceBacking::EscrowedFood,
                }
            } else {
                ActionAdvanceStatus::Provisional {
                    backing: AdvanceBacking::EscrowedFood,
                }
            };
        }
        Ok(())
    }
    pub(crate) fn settle_action_advance(
        &mut self,
        player: usize,
        source: &AbilityReceiptSource,
        pay_fee: bool,
    ) -> Result<Inventory, RuleError> {
        if source.source.user() != player || !self.state.card_table.rule_source_live(source.source)
        {
            return Err(RuleError::InvalidDecision(
                "action advance source changed".into(),
            ));
        }
        let root = self
            .state
            .pending
            .as_mut()
            .and_then(Pending::worker_action_mut)
            .filter(|root| root.player == player)
            .ok_or_else(|| {
                RuleError::InvalidDecision("settlement requires its worker action".into())
            })?;
        let advance = root
            .receipt_advance
            .as_mut()
            .filter(|advance| {
                advance.source.source == source.source
                    && advance.source.trigger_event_id == source.trigger_event_id
                    && source.key == source.source.boundary_key(1)
                    && advance.fee_due()
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("advance settlement is no longer due".into())
            })?;
        let debit = goods(&[(if pay_fee { Good::Food } else { Good::Stone }, 1)]);
        if pay_fee {
            if advance.escrowed_food() == 0 {
                farm_actions::pay_inventory(&mut self.state.players[player].inventory, &debit)?;
            }
            advance.status = ActionAdvanceStatus::Paid;
        } else {
            farm_actions::pay_inventory(&mut self.state.players[player].inventory, &debit)?;
            if advance.escrowed_food() > 0 {
                add_goods(
                    &mut self.state.players[player].inventory,
                    &goods(&[(Good::Food, 1)]),
                );
            }
            advance.status = ActionAdvanceStatus::Returned;
        }
        Ok(debit)
    }
    pub(crate) fn close_action_advance(&mut self, pending: &mut Pending) -> Result<(), RuleError> {
        let action_cause = pending.action_cause();
        let Some(advance) = &mut pending.receipt_advance else {
            return Ok(());
        };
        if advance.fee_due() {
            return Err(RuleError::DecisionRequired);
        }
        if let ActionAdvanceStatus::Provisional { .. } = advance.status {
            if advance.escrowed_food() > 0 {
                let operation = self.operation("goods-receive", Some(pending.action_event_id))?;
                let bundle_id = self.allocate_id()?;
                let mut queue = std::collections::VecDeque::new();
                Self::queue_operation(
                    &mut queue,
                    self.state.phase,
                    self.state.round,
                    &operation,
                    Some(pending.player),
                    rounds::LifecycleEffect::ReceiveAbility {
                        from: GoodsSource::GeneralStock,
                        player: pending.player,
                        bundle_id,
                        source: advance.source.clone(),
                        goods: goods(&[(Good::Food, 1)]),
                    },
                );
                for step in &mut queue {
                    step.event.action_cause = action_cause;
                }
                queue.append(&mut self.state.lifecycle);
                self.state.lifecycle = queue;
            }
            advance.status = ActionAdvanceStatus::Free;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abilities::{BoundaryKey, Execution};
    use crate::card_table::CardTable;

    fn apply(game: &mut Game, command: Command) {
        game.apply(&format!("stone-{}", game.ledger.len()), command)
            .unwrap();
    }
    fn key(game: &Game, card: CardId, index: u16) -> BoundaryKey {
        BoundaryKey::Ability {
            instance_id: game.state.card_table.activation(card).unwrap().event_id,
            ability_index: index,
        }
    }
    fn fixture(cards: &[CardId], stone: u32) -> Game {
        fixture_with_stock(cards, stone, Inventory::new())
    }
    fn fixture_with_stock(cards: &[CardId], stone: u32, immediate: Inventory) -> Game {
        fixture_with_owned_hands(
            [cards.to_vec(), vec![], vec![], vec![], vec![]],
            stone,
            immediate,
            Inventory::new(),
        )
    }
    fn fixture_with_owned_hands(
        hands: [Vec<CardId>; PLAYER_COUNT],
        stone: u32,
        immediate: Inventory,
        initial_stock: Inventory,
    ) -> Game {
        let mut game = Game::new(9137, 0).unwrap();
        game.state.card_table = CardTable::new(hands.clone().map(|cards| {
            cards
                .into_iter()
                .filter(|&card| cards::metadata(card).kind != cards::CardKind::MajorImprovement)
                .collect()
        }))
        .unwrap();
        for (player, cards) in hands.iter().enumerate() {
            if cards.is_empty() {
                continue;
            }
            game.state.players[player].inventory = goods(&[
                (Good::Food, 20),
                (Good::Wood, 20),
                (Good::Clay, 20),
                (Good::Reed, 20),
                (Good::Stone, 20),
            ]);
            for &card in cards {
                let prepared = game
                    .state
                    .card_table
                    .prepare_play_with_conditions(
                        player,
                        card,
                        &game.state.players[player].inventory,
                        CostChoice::Resources,
                        game.card_play_conditions(player, Some(0)),
                        1,
                    )
                    .unwrap();
                let id = game.allocate_id().unwrap();
                game.state.card_table.commit_play(prepared, id).unwrap();
            }
            game.state.players[player].inventory.clear();
        }
        game.state.players[0].inventory = initial_stock;
        crate::schedule_round_space_for_test(&mut game, "stone_1");
        let mut space = crate::space(
            "stone_1",
            "Gather stone",
            &[(Good::Stone, stone)],
            &[],
            ImplementationStatus::Supported,
        );
        space.immediate = immediate;
        game.state.spaces.push(space);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "stone_1".into(),
            },
        );
        for _ in 0..50 {
            if game
                .state
                .pending
                .as_ref()
                .is_none_or(|pending| pending.taken)
            {
                return game;
            }
            apply(&mut game, Command::Advance);
        }
        panic!("Stone take did not complete");
    }
    fn automatic(game: &mut Game) {
        for _ in 0..100 {
            if !game.legal_actions().contains(&Command::Advance) {
                return;
            }
            if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
                return;
            }
            apply(game, Command::Advance);
        }
        panic!("automatic Stone continuation did not settle");
    }
    fn claim(game: &mut Game) {
        let command = Command::ChooseEffect {
            player: 0,
            key: key(game, CardId::ClassicStoneCarrier, 0),
        };
        assert!(game.legal_actions().contains(&command));
        apply(game, command);
        for _ in 0..100 {
            if game.action_receipt_facts().unwrap().advance.is_some()
                && (game.timing_observation().is_some() || game.state.lifecycle.is_empty())
            {
                return;
            }
            apply(game, Command::Advance);
        }
        panic!("advance did not reach its parent");
    }
    fn choose(game: &mut Game, card: CardId, index: u16) {
        automatic(game);
        let command = Command::ChooseEffect {
            player: 0,
            key: key(game, card, index),
        };
        assert!(game.legal_actions().contains(&command));
        apply(game, command);
        automatic(game);
    }
    fn settle(game: &mut Game, pay_fee: bool) {
        let command = Command::ChooseEffectOption {
            player: 0,
            key: key(game, CardId::ClassicStoneCarrier, 1),
            option: EffectOption::SettleActionAdvance { pay_fee },
        };
        assert!(game.legal_actions().contains(&command));
        apply(game, command);
        automatic(game);
    }
    fn finish(game: &mut Game) {
        for _ in 0..150 {
            if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
                return;
            }
            if let Some(timing) = game.timing_observation() {
                let command = if timing
                    .choices
                    .iter()
                    .any(|choice| choice.execution == Execution::Mandatory)
                {
                    game.legal_actions()
                        .into_iter()
                        .find(|command| {
                            matches!(
                                command,
                                Command::ChooseEffectOption { .. } | Command::ChooseEffect { .. }
                            )
                        })
                        .unwrap()
                } else {
                    Command::FinishTiming {
                        player: timing.player,
                    }
                };
                apply(game, command);
            } else {
                apply(game, Command::Advance);
            }
        }
        panic!("Stone action did not finish");
    }

    #[test]
    fn stone_carrier_shared_claim_window_excludes_independent_pastor_materials() {
        let mut game = fixture(&[CardId::ClassicStoneCarrier, CardId::Pastor], 1);
        for player in game.state.players.iter_mut().skip(1) {
            player.farm = player
                .farm
                .plan(farm::FarmPlan::Build {
                    rooms: vec![farm::CellId::new(2, 0).unwrap()],
                    stables: vec![],
                })
                .unwrap()
                .0;
        }
        claim(&mut game);
        assert!(
            game.timing_observation()
                .unwrap()
                .choices
                .iter()
                .any(|choice| { choice.source_card == CardId::Pastor })
        );
        choose(&mut game, CardId::Pastor, 0);
        assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&3));
        assert!(game.state.lifecycle_trace.iter().filter(|event| {
            matches!(&event.result, Some(rounds::LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::Pastor)
        }).all(|event| event.action_cause.is_none()));
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[
                (Good::Wood, 3),
                (Good::Clay, 2),
                (Good::Reed, 1),
                (Good::Stone, 3)
            ])
        );
    }

    #[test]
    fn stone_carrier_independent_room_conversion_keeps_its_own_receipt_cause() {
        let mut game = fixture(
            &[
                CardId::ClassicStoneCarrier,
                CardId::MasterBuilder,
                CardId::WoodenCrane,
                CardId::Butcher,
                CardId::SausageGrinder,
            ],
            1,
        );
        claim(&mut game);
        for (col, row) in [(2, 0), (3, 0), (4, 0)] {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(farm::FarmPlan::Build {
                    rooms: vec![farm::CellId::new(col, row).unwrap()],
                    stables: vec![],
                })
                .unwrap()
                .0;
        }
        game.state.players[0].inventory.insert(Good::Sheep, 1);
        automatic(&mut game);
        // Wooden Crane keeps an ordinary parent choice open. The independent
        // Master Builder claim then suspends that worker-action context.
        choose(&mut game, CardId::MasterBuilder, 0);
        assert_eq!(game.state.pending.as_ref().unwrap().action_cause(), None);
        let received_before = game.action_receipt_facts().unwrap().goods.received.clone();
        game.state.players[0].inventory.insert(Good::Grain, 1);
        apply(
            &mut game,
            Command::ConvertRaw {
                player: 0,
                good: Good::Grain,
                amount: 1,
            },
        );
        automatic(&mut game);

        let conversion = Command::ConvertCard {
            player: 0,
            card: CardId::Butcher,
            recipe_index: 0,
            units: 1,
        };
        assert!(game.legal_actions().contains(&conversion));
        apply(&mut game, conversion);
        automatic(&mut game);
        choose(&mut game, CardId::SausageGrinder, 0);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
        assert_eq!(
            game.action_receipt_facts().unwrap().goods.received,
            received_before
        );
        assert!(game.state.lifecycle_trace.iter().filter(|event| {
            event.operation.target == "goods-convert"
                || matches!(&event.result, Some(rounds::LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::SausageGrinder)
        }).all(|event| event.action_cause.is_none()));
    }

    #[test]
    fn stone_carrier_foreign_independent_room_does_not_expose_root_conversions() {
        let mut game = fixture_with_owned_hands(
            [
                vec![
                    CardId::ClassicStoneCarrier,
                    CardId::WoodenCrane,
                    CardId::DockWorker,
                ],
                vec![CardId::MasterBuilder],
                vec![],
                vec![],
                vec![],
            ],
            1,
            Inventory::new(),
            Inventory::new(),
        );
        claim(&mut game);
        for (col, row) in [(2, 0), (3, 0), (4, 0)] {
            game.state.players[1].farm = game.state.players[1]
                .farm
                .plan(farm::FarmPlan::Build {
                    rooms: vec![farm::CellId::new(col, row).unwrap()],
                    stables: vec![],
                })
                .unwrap()
                .0;
        }
        automatic(&mut game);
        let command = Command::ChooseEffect {
            player: 1,
            key: key(&game, CardId::MasterBuilder, 0),
        };
        assert!(game.legal_actions().contains(&command));
        apply(&mut game, command);
        automatic(&mut game);
        let command = game
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command, Command::ChooseFarm { player: 1, .. }))
            .unwrap();
        apply(&mut game, command);
        assert!(game.state.lifecycle.is_empty());
        assert_eq!(game.state.current_player, Some(1));
        assert_eq!(game.state.pending.as_ref().unwrap().action_cause(), None);
        assert_eq!(game.action_receipt_facts().unwrap().cause.player, 0);
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Stone, 2)]));
        let before = game.clone();
        assert!(
            !game.raw_conversion_allowed(0),
            "a suspended root cannot convert during a foreign child"
        );
        assert!(!game.has_conversion_draft_opportunity(0));
        assert!(
            game.conversion_draft(0, ConversionDraftMode::Convert, &[])
                .is_err()
        );
        assert!(game.conversion_draft_observations(0).is_empty());
        assert!(
            !game
                .legal_actions_for(0)
                .unwrap()
                .iter()
                .any(|command| matches!(
                    command,
                    Command::ConvertRaw { .. }
                        | Command::ConvertCard { .. }
                        | Command::ConvertCardBatch { .. }
                ))
        );
        assert!(game.automatic_advance_available());
        assert_eq!(game.optional_continuation_player(), None);
        assert_eq!(game, before);
        game.state.players[0].inventory.insert(Good::Grain, 1);
        let before = game.clone();
        assert!(
            game.apply(
                "foreign-suspended-raw",
                Command::ConvertRaw {
                    player: 0,
                    good: Good::Grain,
                    amount: 1
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
    }

    #[test]
    fn worker_conversion_lineage_raw_conversion_is_causal() {
        let mut game = fixture(&[CardId::ClassicStoneCarrier], 1);
        claim(&mut game);
        game.state.players[0].inventory.insert(Good::Grain, 1);
        let cause = game.state.pending.as_ref().unwrap().action_cause();
        apply(
            &mut game,
            Command::ConvertRaw {
                player: 0,
                good: Good::Grain,
                amount: 1,
            },
        );
        assert!(
            game.state
                .lifecycle
                .iter()
                .all(|step| step.event.action_cause == cause)
        );
        while !game.state.lifecycle.is_empty() {
            apply(&mut game, Command::Advance);
        }
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .filter(|event| event.operation.target == "goods-convert")
                .all(|event| event.action_cause == cause)
        );
    }

    #[test]
    fn worker_conversion_lineage_housing_retains_actual_slaughter_receipts() {
        for batch in [false, true] {
            let mut game = fixture_with_stock(
                &[CardId::Fireplace2, CardId::SausageGrinder],
                1,
                goods(&[(Good::Sheep, 3)]),
            );
            automatic(&mut game);
            assert!(game.housing_observation().is_some());
            let cause = game.state.pending.as_ref().unwrap().action_cause().unwrap();
            assert_eq!(
                game.state.lifecycle.front().unwrap().event.action_cause,
                Some(cause)
            );
            let received = game.action_receipt_facts().unwrap().goods.received.clone();
            let command = if batch {
                Command::ConvertCardBatch {
                    player: 0,
                    selections: vec![CardConversionSelection {
                        card: CardId::Fireplace2,
                        recipe_index: 1,
                        units: 2,
                    }],
                }
            } else {
                Command::ConvertCard {
                    player: 0,
                    card: CardId::Fireplace2,
                    recipe_index: 1,
                    units: 2,
                }
            };
            apply(&mut game, command);
            automatic(&mut game);
            choose(&mut game, CardId::SausageGrinder, 0);
            let mut expected = received;
            add_goods(&mut expected, &goods(&[(Good::Food, 2)]));
            assert_eq!(
                game.action_receipt_facts().unwrap().goods.received,
                expected
            );
            assert!(game.state.lifecycle_trace.iter().filter(|event| event.operation.target == "goods-convert" || matches!(&event.result, Some(rounds::LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::SausageGrinder)).all(|event| event.action_cause == Some(cause)));
        }
    }

    #[test]
    fn stone_carrier_advance_can_be_converted_before_later_mandatory_wood() {
        let mut game = fixture(
            &[
                CardId::ClassicStoneCarrier,
                CardId::Quarryman,
                CardId::WoodCutter,
            ],
            3,
        );
        claim(&mut game);
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Stone, 1)]));
        let conversion = Command::ConvertCard {
            player: 0,
            card: CardId::Quarryman,
            recipe_index: 0,
            units: 1,
        };
        assert!(game.legal_actions().contains(&conversion));
        apply(&mut game, conversion);
        for _ in 0..20 {
            if game.state.lifecycle_trace.iter().any(|event| {
                event.boundary.is_none()
                    && matches!(
                        &event.result,
                        Some(crate::rounds::LifecycleResult::CardConversion {
                            source_card: CardId::Quarryman,
                            ..
                        })
                    )
            }) {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        assert_eq!(game.state.pending.as_ref().unwrap().received_count, 0);
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
        assert_eq!(
            game.action_receipt_facts()
                .unwrap()
                .advance
                .unwrap()
                .escrowed_food(),
            1
        );
        automatic(&mut game);
        assert_eq!(game.state.pending.as_ref().unwrap().received_count, 1);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Stone, 3), (Good::Food, 1)])
        );
        choose(&mut game, CardId::WoodCutter, 0);
        assert!(
            game.action_receipt_facts()
                .unwrap()
                .advance
                .unwrap()
                .fee_due()
        );
        settle(&mut game, true);
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Stone, 3), (Good::Wood, 1), (Good::Food, 1)])
        );
    }

    #[test]
    fn stone_carrier_unused_fee_reservation_returns_at_action_closure() {
        let mut game = fixture(&[CardId::ClassicStoneCarrier, CardId::Quarryman], 1);
        claim(&mut game);
        // Conversion also coexists with an ordinary automatic continuation.
        let conversion = Command::ConvertCard {
            player: 0,
            card: CardId::Quarryman,
            recipe_index: 0,
            units: 1,
        };
        assert!(game.legal_actions().contains(&conversion));
        apply(&mut game, conversion);
        automatic(&mut game);
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Food, 2), (Good::Stone, 1)])
        );
        assert!(
            game.state
                .trace
                .iter()
                .any(|event| event.stage == Stage::ActionUseEnd)
        );
    }

    #[test]
    fn stone_carrier_unspent_advance_can_be_returned_for_mandatory_wood() {
        let mut game = fixture(&[CardId::ClassicStoneCarrier, CardId::WoodCutter], 3);
        claim(&mut game);
        choose(&mut game, CardId::WoodCutter, 0);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
        assert!(
            !game
                .legal_actions()
                .contains(&Command::FinishTiming { player: 0 })
        );
        settle(&mut game, false);
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Stone, 3), (Good::Wood, 1)])
        );
    }

    #[test]
    fn stone_carrier_later_food_pays_fee_and_claim_after_wood_matches_early_claim() {
        for early in [true, false] {
            let mut game = fixture(
                &[
                    CardId::ClassicStoneCarrier,
                    CardId::WoodCutter,
                    CardId::Porter,
                ],
                4,
            );
            if early {
                claim(&mut game);
            }
            choose(&mut game, CardId::Porter, 3);
            assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
            if early {
                choose(&mut game, CardId::WoodCutter, 0);
            } else {
                let command = Command::ChooseEffect {
                    player: 0,
                    key: key(&game, CardId::WoodCutter, 0),
                };
                apply(&mut game, command);
                for _ in 0..30 {
                    if game
                        .action_receipt_facts()
                        .unwrap()
                        .goods
                        .received
                        .get(&Good::Wood)
                        == Some(&1)
                        && game.legal_actions().contains(&Command::ChooseEffect {
                            player: 0,
                            key: key(&game, CardId::ClassicStoneCarrier, 0),
                        })
                    {
                        break;
                    }
                    apply(&mut game, Command::Advance);
                }
                claim(&mut game);
            }
            settle(&mut game, true);
            finish(&mut game);
            assert_eq!(
                game.state.players[0].inventory,
                goods(&[(Good::Stone, 6), (Good::Wood, 1)])
            );
        }
    }

    #[test]
    fn stone_carrier_wood_first_keeps_later_porter_food_choice_visible() {
        let mut game = fixture(
            &[
                CardId::ClassicStoneCarrier,
                CardId::WoodCutter,
                CardId::Porter,
            ],
            4,
        );
        claim(&mut game);
        choose(&mut game, CardId::WoodCutter, 0);
        assert!(
            game.action_receipt_facts()
                .unwrap()
                .advance
                .unwrap()
                .fee_due()
        );
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
        let porter = Command::ChooseEffect {
            player: 0,
            key: key(&game, CardId::Porter, 3),
        };
        assert!(
            game.legal_actions().contains(&porter),
            "the parent receipt choice must remain available while the fee is due"
        );
        apply(&mut game, porter);
        automatic(&mut game);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
        settle(&mut game, true);
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Stone, 6), (Good::Wood, 1)])
        );
    }

    #[test]
    fn stone_carrier_settlement_can_resume_a_still_open_parent_choice() {
        let mut game = fixture(
            &[
                CardId::ClassicStoneCarrier,
                CardId::Quarryman,
                CardId::WoodCutter,
                CardId::Porter,
            ],
            4,
        );
        claim(&mut game);
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::Quarryman,
                recipe_index: 0,
                units: 1,
            },
        );
        automatic(&mut game);
        choose(&mut game, CardId::WoodCutter, 0);
        settle(&mut game, true);
        choose(&mut game, CardId::Porter, 3);
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Stone, 5), (Good::Wood, 1), (Good::Food, 2)])
        );
    }

    fn receipt(game: &mut Game, player: usize, cause: Option<ActionUseCause>, goods: Inventory) {
        let operation = game
            .operation("goods-receive", cause.map(|cause| cause.action_event_id))
            .unwrap();
        let bundle_id = game.allocate_id().unwrap();
        let source = AbilityReceiptSource {
            key: key(game, CardId::ClassicStoneCarrier, 0),
            source: crate::occupation_sources::RuleSource::Physical {
                source: crate::occupation_sources::PhysicalRuleSource {
                    card: CardId::ClassicStoneCarrier,
                    owner: 0,
                    activation_event_id: game
                        .state
                        .card_table
                        .activation(CardId::ClassicStoneCarrier)
                        .unwrap()
                        .event_id,
                },
            },
            trigger_event_id: operation.parent_event_id.unwrap_or(operation.event_id),
        };
        let mut steps = std::collections::VecDeque::new();
        Game::queue_operation(
            &mut steps,
            game.state.phase,
            game.state.round,
            &operation,
            Some(player),
            rounds::LifecycleEffect::ReceiveAbility {
                from: GoodsSource::GeneralStock,
                player,
                bundle_id,
                source,
                goods,
            },
        );
        for step in &mut steps {
            step.event.action_cause = cause;
        }
        steps.append(&mut game.state.lifecycle);
        game.state.lifecycle = steps;
        for _ in 0..3 {
            apply(game, Command::Advance);
        }
    }

    #[test]
    fn stone_carrier_actual_receipt_cause_excludes_other_players_and_unrelated_claims() {
        let mut game = fixture(&[CardId::ClassicStoneCarrier], 1);
        claim(&mut game);
        let cause = game.action_receipt_facts().unwrap().cause;
        receipt(&mut game, 1, Some(cause), goods(&[(Good::Wood, 2)]));
        receipt(&mut game, 0, None, goods(&[(Good::Reed, 1)]));
        assert!(
            !game
                .action_receipt_facts()
                .unwrap()
                .advance
                .unwrap()
                .fee_due()
        );
        let mut unrelated = cause;
        unrelated.action_event_id += 100;
        receipt(&mut game, 0, Some(unrelated), goods(&[(Good::Clay, 2)]));
        assert!(
            !game
                .action_receipt_facts()
                .unwrap()
                .advance
                .unwrap()
                .fee_due()
        );
        receipt(&mut game, 0, Some(cause), goods(&[(Good::Wood, 1)]));
        assert_eq!(
            game.action_receipt_facts()
                .unwrap()
                .goods
                .received
                .get(&Good::Wood),
            Some(&1)
        );
        assert!(
            game.action_receipt_facts()
                .unwrap()
                .advance
                .unwrap()
                .fee_due()
        );
        // The receipt's after result is also public, but is never credited twice.
        assert_eq!(
            game.state
                .lifecycle_trace
                .iter()
                .filter(|event| event.operation.target == "goods-receive"
                    && matches!(event.result, Some(LifecycleResult::AbilityReceipt { .. })))
                .count(),
            10
        );
        settle(&mut game, false);
        finish(&mut game);
    }

    #[test]
    fn stone_carrier_current_round_action_wood_is_charged_once() {
        let mut game = fixture_with_owned_hands(
            [
                vec![CardId::ClassicStoneCarrier, CardId::ClutchDrive],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            1,
            Inventory::new(),
            goods(&[(Good::Wood, 1)]),
        );
        claim(&mut game);
        choose(&mut game, CardId::ClutchDrive, 0);
        assert!(
            game.action_receipt_facts()
                .unwrap()
                .advance
                .unwrap()
                .fee_due()
        );
        settle(&mut game, false);
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Stone, 1), (Good::Wood, 2)])
        );
    }

    #[test]
    fn stone_carrier_take_survives_removal_of_the_taken_stone_before_receipt() {
        let mut game = fixture(&[CardId::ClassicStoneCarrier], 1);
        // A sold take stays eligible; the unregistered buyer is not represented
        // as a new card. Only the existing immutable take/receipt contract is tested.
        game.state.pending.as_mut().unwrap().bundles[0]
            .goods
            .clear();
        assert_eq!(
            game.action_receipt_facts()
                .unwrap()
                .goods
                .taken
                .get(&Good::Stone),
            Some(&1)
        );
        claim(&mut game);
        finish(&mut game);
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Stone, 1)]));
    }

    #[test]
    fn stone_carrier_unbacked_last_stone_quote_and_stale_payment_are_atomic() {
        let mut game = fixture(&[CardId::ClassicStoneCarrier], 1);
        claim(&mut game);
        assert!(
            game.quote_action_advance_conversion(
                0,
                &goods(&[(Good::Stone, 1)]),
                &goods(&[(Good::Wood, 1)])
            )
            .is_err()
        );
        let before = game.clone();
        let payment = Command::ChooseEffectOption {
            player: 0,
            key: key(&game, CardId::ClassicStoneCarrier, 1),
            option: EffectOption::SettleActionAdvance { pay_fee: true },
        };
        assert!(game.apply("stale-stone-fee", payment).is_err());
        assert_eq!(game, before);
        finish(&mut game);
    }

    #[test]
    fn stone_carrier_fixed_stock_stone_and_mixed_material_takes_use_actual_goods() {
        for (immediate, fee) in [
            (goods(&[(Good::Stone, 1)]), false),
            (
                goods(&[(Good::Stone, 1), (Good::Reed, 1), (Good::Food, 1)]),
                true,
            ),
        ] {
            let mut game = fixture_with_stock(&[CardId::ClassicStoneCarrier], 0, immediate.clone());
            claim(&mut game);
            automatic(&mut game);
            if fee {
                settle(&mut game, true);
            }
            finish(&mut game);
            let mut expected = immediate;
            expected.insert(Good::Stone, 2);
            if fee {
                expected.remove(&Good::Food);
            }
            assert_eq!(game.state.players[0].inventory, expected);
        }
    }

    #[test]
    fn stone_carrier_reserved_fee_preserves_paid_wooden_crane_choice() {
        let mut game = fixture(
            &[
                CardId::ClassicStoneCarrier,
                CardId::Quarryman,
                CardId::WoodenCrane,
            ],
            1,
        );
        claim(&mut game);
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::Quarryman,
                recipe_index: 0,
                units: 1,
            },
        );
        automatic(&mut game);
        let paid = Command::ChooseEffectOption {
            player: 0,
            key: key(&game, CardId::WoodenCrane, 0),
            option: EffectOption::PayThenReceive {
                cost: goods(&[(Good::Food, 1)]),
                goods: goods(&[(Good::Stone, 2)]),
            },
        };
        assert!(game.legal_actions().contains(&paid));
        apply(&mut game, paid);
        automatic(&mut game);
        finish(&mut game);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Stone, 3), (Good::Food, 1)])
        );
    }

    #[test]
    fn stone_carrier_free_decline_empty_and_card_only_stone_do_not_claim() {
        let mut declined = fixture(&[CardId::ClassicStoneCarrier], 1);
        finish(&mut declined);
        assert_eq!(
            declined.state.players[0].inventory,
            goods(&[(Good::Stone, 1)])
        );
        let mut empty = fixture(&[CardId::ClassicStoneCarrier], 0);
        assert!(
            !empty
                .legal_actions()
                .iter()
                .any(|command| matches!(command, Command::ChooseEffect { .. }))
        );

        empty.state.players[0].inventory = goods(&[(Good::Stone, 9)]);
        assert!(
            !empty
                .legal_actions()
                .iter()
                .any(|command| matches!(command, Command::ChooseEffect { .. }))
        );
    }

    #[test]
    fn stone_carrier_fee_choice_save_retry_undo_and_reserved_food_are_consistent() {
        let mut game = fixture(
            &[
                CardId::ClassicStoneCarrier,
                CardId::Quarryman,
                CardId::WoodCutter,
            ],
            3,
        );
        claim(&mut game);
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::Quarryman,
                recipe_index: 0,
                units: 1,
            },
        );
        automatic(&mut game);
        choose(&mut game, CardId::WoodCutter, 0);
        let saved = serde_json::to_string(&game).unwrap();
        let mut restored: Game = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored, game);
        let command = Command::ChooseEffectOption {
            player: 0,
            key: key(&game, CardId::ClassicStoneCarrier, 1),
            option: EffectOption::SettleActionAdvance { pay_fee: true },
        };
        game.apply("stone-fee-retry", command.clone()).unwrap();
        let once = game.clone();
        game.apply("stone-fee-retry", command.clone()).unwrap();
        assert_eq!(game, once);
        restored.apply("stone-fee-retry", command).unwrap();
        finish(&mut game);
        finish(&mut restored);
        assert_eq!(game, restored);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
        apply(&mut game, Command::Undo { player: 0 });
        assert!(game.state.players[0].workers[0].is_none());
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::ClassicStoneCarrier)
        );
    }
}
