//! Player-scoped choices over the trusted engine's active decision.
//!
//! These methods redact foreign choices; they do not authenticate a transport
//! or authorize commands. The caller binds a player session to its own viewer.
use crate::cards::CardId;
use crate::{Command, Game, Observation, Pending, RuleError, check_player};

// Exhaustive matching makes every future command declare its decision owner.
pub fn command_player(command: &Command) -> Option<usize> {
    match command {
        Command::Advance => None,
        Command::ChooseLateSleep { player, .. }
        | Command::ActivateTemporaryGuest { player, .. }
        | Command::CommitTemporaryGuest { player, .. }
        | Command::PassOptionalGuestTurn { player }
        | Command::ChooseBakingMarker { player, .. }
        | Command::ChooseMarkedAction { player, .. }
        | Command::GrowAdultFamily { player, .. }
        | Command::ReturnPersonalGood { player, .. }
        | Command::ReturnChoirBoyResource { player, .. }
        | Command::UseStoredGood { player, .. }
        | Command::VegetableSellerLoan { player, .. }
        | Command::SkipOysterTurn { player }
        | Command::SkipWorkTurn { player, .. }
        | Command::PlacePersonOnCard { player, .. }
        | Command::Place { player, .. }
        | Command::PlaceBetweenRounds { player, .. }
        | Command::ChooseTableConversion { player, .. }
        | Command::MoveFamily { player, .. }
        | Command::MovePerson { player, .. }
        | Command::FinishWorkMovements { player }
        | Command::DeclineCoffeePriority { player }
        | Command::PlaceGuest { player, .. }
        | Command::ChooseDelayedGuest { player, .. }
        | Command::PlaceReedHut { player, .. }
        | Command::PayPitchforkReed { player, .. }
        | Command::ChooseFamilyGrowthDestination { player, .. }
        | Command::ChooseFarm { player, .. }
        | Command::FeedWithClay { player, .. }
        | Command::Feed { player, .. }
        | Command::ChooseHarvest { player, .. }
        | Command::ConvertRaw { player, .. }
        | Command::InspectFutureRounds { player, .. }
        | Command::ReorderFutureRounds { player, .. }
        | Command::ChooseFutureRoundOrder { player, .. }
        | Command::UseSchoolhouse { player }
        | Command::ChooseRandomOccupation { player, .. }
        | Command::ChooseImprovementReplacement { player, .. }
        | Command::ChooseGovernor { player, .. }
        | Command::ChooseCard { player, .. }
        | Command::ChooseFenceMarker { player, .. }
        | Command::ChooseImmediateCardEffect { player, .. }
        | Command::ChooseImmediateRemodel { player, .. }
        | Command::ChooseImmediateAnimalPurchase { player, .. }
        | Command::ChooseCropWithdrawal { player, .. }
        | Command::ConvertCard { player, .. }
        | Command::BeginBakeBatch { player, .. }
        | Command::ConvertCardBatch { player, .. }
        | Command::ChooseAnimal { player, .. }
        | Command::ChooseHousing { player, .. }
        | Command::BeginBake { player, .. }
        | Command::FinishBake { player }
        | Command::ConvertForcedGrain { player, .. }
        | Command::FinishAction { player }
        | Command::ChooseCardActionSpace { player, .. }
        | Command::ChooseTravelingPlayers { player }
        | Command::ChooseFamilyGrowth { player }
        | Command::BidAuction { player, .. }
        | Command::OfferGrain { player, .. }
        | Command::SelectGrainBuyer { player, .. }
        | Command::ChooseEffect { player, .. }
        | Command::ChooseEffectOption { player, .. }
        | Command::FinishTiming { player }
        | Command::ChooseEarlyBreeding { player, .. }
        | Command::ChooseBreeding { player, .. }
        | Command::Undo { player } => Some(*player),
    }
}

fn visible_actions(
    viewer: usize,
    actions: Vec<Command>,
    continuation_player: Option<usize>,
) -> Vec<Command> {
    actions
        .into_iter()
        .filter(|command| {
            if matches!(command, Command::Advance) {
                continuation_player.is_none_or(|player| player == viewer)
            } else {
                command_player(command) == Some(viewer)
            }
        })
        .collect()
}

impl Game {
    /// Only the viewer's choices and continuations, plus automatic Advance.
    /// Inactive viewers cannot infer private cards from foreign placement or
    /// card-choice availability. The unrestricted legal_actions is administrative.
    pub fn legal_actions_for(&self, viewer: usize) -> Result<Vec<Command>, RuleError> {
        check_player(viewer)?;
        Ok(self.observation_actions(viewer).1)
    }

    pub(crate) fn observation_actions(&self, viewer: usize) -> (Option<usize>, Vec<Command>) {
        let all_actions = self.legal_actions();
        let optional = self.optional_continuation_for(&all_actions);
        let decision = optional.or_else(|| all_actions.iter().find_map(command_player));
        let mut actions = visible_actions(viewer, all_actions, optional);
        if self.secret_auction_waiting() {
            return (decision, actions);
        }
        if self.private_round_order_waiting().is_none() {
            actions.extend(self.private_round_choices(viewer));
        }
        for action in self.stored_good_choices(viewer) {
            if !actions.contains(&action) {
                actions.push(action);
            }
        }
        (decision, actions)
    }

    /// The current decision owner, following the engine's actual choice order.
    /// During automatic progression there is no player decision to request.
    /// Deriving this from legal commands also covers non-work-phase decisions.
    pub fn decision_player(&self) -> Option<usize> {
        let actions = self.legal_actions();
        self.optional_continuation_for(&actions)
            .or_else(|| actions.iter().find_map(command_player))
    }

    /// Owner of a deliberate Advance that passes an optional live opportunity.
    /// Parameterized conversion drafts can remain open when concrete commands
    /// contain only Advance; draft inspection never changes the core game.
    pub fn optional_continuation_player(&self) -> Option<usize> {
        self.optional_continuation_for(&self.legal_actions())
    }

    /// Advance with no deliberate optional choice to preserve in a record.
    /// Required settlement aliases at ActionUseEnd open the same mandatory
    /// frame as Advance; replay and policy use this single classification.
    pub fn automatic_advance_available(&self) -> bool {
        let actions = self.legal_actions();
        actions.contains(&Command::Advance) && self.optional_continuation_for(&actions).is_none()
    }

    fn optional_continuation_for(&self, actions: &[Command]) -> Option<usize> {
        if !actions.contains(&Command::Advance) {
            return None;
        }
        let player = self
            .card_food_funding_player()
            .or(self.state.current_player)
            .or_else(|| {
                actions.iter().find_map(|command| match command {
                    Command::GrowAdultFamily { player, .. } => Some(*player),
                    _ => None,
                })
            })?;
        let mechanical_settlement_setup = self.state.lifecycle.is_empty()
            && self
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == crate::Stage::ActionUseEnd)
            && self
                .action_receipt_facts()
                .and_then(|facts| facts.advance)
                .is_some_and(crate::ActionReceiptAdvance::fee_due);
        let optional_command = actions.iter().any(|action| match action {
            Command::Advance
            | Command::ReturnPersonalGood { .. }
            | Command::ReturnChoirBoyResource { .. } => false,
            Command::ChooseEffectOption {
                option: crate::EffectOption::SettleActionAdvance { .. },
                ..
            } if mechanical_settlement_setup => false,
            _ => true,
        });
        (optional_command || self.has_conversion_draft_opportunity(player)).then_some(player)
    }

    /// State-only observation for model/replay infrastructure that already owns
    /// the decision/action context. This deliberately does not enumerate legal
    /// actions and leaves `decision_player` unset; callers must supply that from
    /// their authoritative cached decision context when needed.
    ///
    /// Private card visibility is otherwise identical to [`Game::observe`].
    pub fn observe_state_only(&self, viewer: usize) -> Result<Observation, RuleError> {
        check_player(viewer)?;
        Ok(Observation {
            late_sleep: self.late_sleep_observation(),
            action_space_claim: self.public_action_space_claim(),
            viewer,
            decision_player: None,
            decks: self.decks.clone(),
            ruleset: "agricola-original-2007/normal-5-player".into(),
            implementation_scope: "fourteen_rounds_with_farm_livestock_baking_and_supported_cards"
                .into(),
            round: self.state.round,
            phase: self.state.phase,
            starting_player: self.state.starting_player,
            round_starting_player: self.state.round_starting_player,
            current_player: self.state.current_player,
            players: self.state.players.clone(),
            worker_availability: self.worker_availability_observations(),
            spaces: self.action_space_observations(),
            unicycle_roads: self.unicycle_road_observations(),
            pending: self.state.pending.as_ref().map(Pending::observation),
            deferred_action_receipts: self.deferred_action_receipts(),
            trace: self.state.trace.clone(),
            legal_actions: vec![],
            undo_available_for: self.undo.as_ref().map(|checkpoint| checkpoint.actor),
            lifecycle: self.lifecycle_observation(),
            lifecycle_trace: self.visible_lifecycle_trace(viewer),
            feeding: self.feeding_observation(),
            harvest: self.harvest_observation(),
            outcome: self.state.outcome.clone(),
            cards: self.card_observation(viewer),
            governor: self.governor_observation(viewer),
            private_rounds: self.private_round_observation(viewer),
            future_round_order: self.future_round_order_observation(),
            ground_pickaxe_wood: self.state.ground_pickaxe_wood.clone(),
            immediate_card_choice: self.immediate_card_choice_for(viewer),
            auction: self.auction_observation(viewer),
            immediate_remodel: self.immediate_remodel_observation(),
            immediate_animal_purchase: self.immediate_animal_purchase_observation(),
            crop_withdrawal: self.crop_withdrawal_observation(),
            table_conversion: self.table_conversion_observation(),
            fence_marker_choice: self.fence_marker_choice_observation(),
            baking_marker_choice: self.baking_marker_observation(),
            marked_action_choice: self
                .marked_action_observation()
                .filter(|choice| choice.player == viewer),
            housing: self.housing_observation(),
            housing_domain: self.housing_domain(viewer),
            farm_payment_domain: self.farm_payment_domain(viewer),
            sow_domain: self.sow_domain(viewer),
            personal_return_domain: None,
            breeding: self.breeding_observation(),
            baking: self.baking_observation(),
            conversion_drafts: vec![],
            timing: self.timing_observation_for(viewer),
            undo_barrier_warning: self.undo_barrier_warning(),
        })
    }

    /// Trusted current private hand for centralized critics/replay tooling.
    /// This must never be exposed to another player's policy observation.
    pub fn trusted_private_hand(&self, player: usize) -> Result<Vec<CardId>, RuleError> {
        check_player(player)?;
        let hand = self
            .state
            .card_table
            .hand(player)
            .expect("validated player has a card-table hand");
        Ok(hand.iter().copied().collect())
    }

    /// A hint drawn only from the player's available choices. An inactive
    /// viewer never invokes the administrative recommender for another player.
    pub fn recommend_for(&self, viewer: usize) -> Result<Option<Command>, RuleError> {
        let available = self.legal_actions_for(viewer)?;
        if available.is_empty() {
            return Ok(None);
        }
        Ok(self
            .recommend()
            .filter(|hint| available.contains(hint))
            .or_else(|| {
                self.during_ability_choices()
                    .into_iter()
                    .find(|command| command_player(command) == Some(viewer))
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::{CardId, CostChoice};
    use crate::rounds::{LifecycleEffect, LifecycleStep};
    use crate::rule_actions::TimingContext;
    use crate::{Boundary, Good, LifecycleEvent, Phase};

    fn assert_only_owner(game: &Game, owner: usize) {
        assert_eq!(game.decision_player(), Some(owner));
        let choices = game.legal_actions_for(owner).unwrap();
        assert!(!choices.is_empty());
        assert!(
            choices
                .iter()
                .all(|command| command_player(command) == Some(owner))
        );
        let recommendation = game.recommend_for(owner).unwrap().unwrap();
        assert!(choices.contains(&recommendation));
        for viewer in 0..crate::PLAYER_COUNT {
            if viewer != owner {
                assert!(game.legal_actions_for(viewer).unwrap().is_empty());
                assert_eq!(game.recommend_for(viewer).unwrap(), None);
            }
        }
    }

    #[test]
    fn work_choices_are_owned_and_invalid_viewers_are_rejected() {
        let game = Game::new(47, 3).unwrap();
        assert_only_owner(&game, 3);
        assert_eq!(game.legal_actions_for(5), Err(RuleError::InvalidPlayer(5)));
        assert_eq!(game.recommend_for(5), Err(RuleError::InvalidPlayer(5)));
        assert_eq!(game.observe_state_only(5), Err(RuleError::InvalidPlayer(5)));
        assert_eq!(
            game.trusted_private_hand(5),
            Err(RuleError::InvalidPlayer(5))
        );
    }

    #[test]
    fn state_only_observation_matches_normal_observation_without_choice_fields() {
        let game = Game::new(47, 3).unwrap();
        let mut expected = game.observe(0).unwrap();
        expected.decision_player = None;
        expected.legal_actions.clear();
        assert_eq!(game.observe_state_only(0).unwrap(), expected);
    }

    #[test]
    fn private_card_ids_and_private_dependent_placements_are_both_filtered() {
        let card = Command::ChooseCard {
            player: 1,
            card: CardId::FishingRod,
            cost: CostChoice::Resources,
        };
        let occupation = Command::Place {
            player: 1,
            worker: 0,
            space: "occupation".into(),
        };
        let alternate_card = Command::ChooseCard {
            player: 1,
            card: CardId::Canoe,
            cost: CostChoice::Resources,
        };
        assert!(visible_actions(0, vec![card.clone(), occupation.clone()], None).is_empty());
        assert_eq!(
            visible_actions(0, vec![alternate_card], None),
            visible_actions(0, vec![occupation.clone()], None)
        );
        assert_eq!(
            visible_actions(1, vec![card.clone(), occupation.clone()], None),
            vec![card, occupation]
        );
    }

    #[test]
    fn foreign_hand_changes_do_not_change_player_observation_or_hint() {
        fn pending_minor(card: CardId) -> Game {
            let mut game = Game::new(47, 1).unwrap();
            let mut hands = std::array::from_fn(|_| vec![]);
            hands[1].push(card);
            game.state.card_table = crate::card_table::CardTable::new(hands).unwrap();
            game.state.players[1].inventory.insert(Good::Wood, 5);
            game.apply(
                "start",
                Command::Place {
                    player: 1,
                    worker: 0,
                    space: "starting_player".into(),
                },
            )
            .unwrap();
            for step in 0..20 {
                if !game.legal_actions().contains(&Command::Advance) {
                    break;
                }
                game.apply(&format!("advance-{step}"), Command::Advance)
                    .unwrap();
            }
            assert!(game.legal_actions().iter().any(|choice| matches!(
                choice,
                Command::ChooseCard { player: 1, card: candidate, .. } if *candidate == card
            )));
            game
        }

        let fishing = pending_minor(CardId::FishingRod);
        let scoop = pending_minor(CardId::CornScoop);
        assert_ne!(fishing.legal_actions(), scoop.legal_actions());
        assert_only_owner(&fishing, 1);
        assert_only_owner(&scoop, 1);
        assert_eq!(
            serde_json::to_value(fishing.observe(0).unwrap()).unwrap(),
            serde_json::to_value(scoop.observe(0).unwrap()).unwrap()
        );
        assert_eq!(fishing.recommend_for(0).unwrap(), None);
        assert_eq!(scoop.recommend_for(0).unwrap(), None);
        assert!(fishing.observe(0).unwrap().cards.hand.is_empty());
        assert_eq!(
            fishing.observe(1).unwrap().cards.hand,
            vec![CardId::FishingRod]
        );
        assert_eq!(
            fishing.trusted_private_hand(1).unwrap(),
            vec![CardId::FishingRod]
        );
    }

    #[test]
    fn automatic_progress_is_public_without_exposing_a_foreign_decision() {
        let mut game = Game::new(47, 0).unwrap();
        game.apply(
            "place",
            Command::Place {
                player: 0,
                worker: 0,
                space: "forest".into(),
            },
        )
        .unwrap();
        assert_eq!(game.decision_player(), None);
        for viewer in 0..crate::PLAYER_COUNT {
            assert_eq!(
                game.legal_actions_for(viewer).unwrap(),
                vec![Command::Advance]
            );
            assert_eq!(game.recommend_for(viewer).unwrap(), Some(Command::Advance));
        }
    }

    #[test]
    fn feeding_and_housing_use_the_lifecycle_decision_owner() {
        for housing in [false, true] {
            let mut game = Game::new(47, 0).unwrap();
            let operation = game
                .operation(
                    if housing {
                        "goods-receive"
                    } else {
                        "family-feed"
                    },
                    None,
                )
                .unwrap();
            let effect = if housing {
                game.state.players[3].inventory.insert(Good::Sheep, 2);
                game.state.players[3].housing_pending = true;
                LifecycleEffect::AwaitHousing {
                    player: 3,
                    placement: None,
                }
            } else {
                LifecycleEffect::AwaitFeed { player: 3 }
            };
            game.state.lifecycle.push_back(LifecycleStep::new(
                Phase::Feeding,
                4,
                &operation,
                None,
                Some(3),
                effect,
            ));
            // The work-turn slot is deliberately different from the decision.
            assert_eq!(game.state.current_player, Some(0));
            assert_only_owner(&game, 3);
        }
    }

    #[test]
    fn round_start_reservation_choices_belong_to_the_timing_owner() {
        let mut game = Game::new(47, 0).unwrap();
        let plan = game
            .state
            .card_table
            .plan_play(2, CardId::Well, CostChoice::Resources, None, 1)
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state.card_table.commit_play(plan, activation).unwrap();
        game.state.phase = Phase::RoundStart;
        game.state.round = 2;
        let event = LifecycleEvent {
            action_cause: None,
            operation: game.operation("round", None).unwrap(),
            boundary: Some(Boundary::Start),
            round: 2,
            actor: None,
            subject: None,
            result: None,
        };
        game.enter_timing(TimingContext::from_lifecycle(&event).unwrap())
            .unwrap();
        assert!(game.timing_observation().is_some());
        assert_only_owner(&game, 2);
    }
}
