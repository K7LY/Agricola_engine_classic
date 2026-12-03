//! Perpetual Student selects a physical occupation at the revealing draw Body.
use super::*;
use crate::occupation_sources::RuleSource;
use crate::rounds::{LifecycleEffect, LifecycleResult, LifecycleSubject};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RandomOccupationSelection {
    pub(crate) student_source: RuleSource,
    pub(crate) drawn: CardId,
}

impl Game {
    pub(crate) fn random_occupation_candidates(&self, player: usize) -> Option<Vec<CardId>> {
        let owned = self.state.card_table.rule_cards(player).ok()?;
        if !owned.contains(&CardId::PerpetualStudent) {
            return None;
        }
        let candidates: Vec<_> = self
            .state
            .card_table
            .hand(player)
            .ok()?
            .iter()
            .copied()
            .filter(|&card| cards::metadata(card).kind == cards::CardKind::Occupation)
            .collect();
        // Omitting unsupported or structurally unplayable cards would bias the
        // draw. Affordability is irrelevant because a forced food deficit begs.
        (!candidates.is_empty()
            && candidates.iter().all(|&card| {
                Self::supported_card(card)
                    && self
                        .state
                        .card_table
                        .plan_play_with_conditions(
                            player,
                            card,
                            CostChoice::Resources,
                            self.card_play_conditions(player, Some(0)),
                            self.state.round,
                        )
                        .is_ok()
            }))
        .then_some(candidates)
    }

    fn random_occupation_fee(&self, pending: &Pending) -> Option<u32> {
        if pending.school_replacement.is_some() {
            return self.school_occupation_fee(pending);
        }
        if self
            .additional_space_occupation_fee(&pending.space)
            .is_some()
        {
            return self.occupation_fee(pending.player, &pending.space);
        }
        match pending.space.as_str() {
            "occupation" | "p5_occupation_or_family_growth" => {
                self.occupation_fee(pending.player, &pending.space)
            }
            "card_grant" => {
                if let PendingCompletion::TimingEffect { frame_id, key } = pending.completion
                    && !self.granted_timing_source_owned(pending.player, frame_id, key)
                {
                    return None;
                }
                match pending.granted_action.as_ref()?.base_action() {
                    cards::GrantedAction::PlayCard {
                        occupation_food_cost,
                        allow_occupation: true,
                        ..
                    } => Some(*occupation_food_cost),
                    cards::GrantedAction::SundaySchoolLessons { .. } => Some(0),
                    // PlayHandCard is a named-card instruction, not a choice of occupation.
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn random_occupation_opportunity(
        &self,
        player: usize,
    ) -> Option<(RuleSource, u32, Vec<CardId>)> {
        let pending = self.state.pending.as_ref()?;
        if pending.player != player
            || pending.stage != Stage::ActionChoice
            || pending.random_occupation.is_some()
        {
            return None;
        }
        let fee = self.random_occupation_fee(pending)?;
        let candidates = self.random_occupation_candidates(player)?;
        for &card in &candidates {
            self.state
                .card_table
                .plan_play_with_conditions(
                    player,
                    card,
                    CostChoice::Resources,
                    self.card_play_conditions(player, Some(fee)),
                    self.state.round,
                )
                .ok()?;
        }
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::PerpetualStudent)?;
        Some((source, fee, candidates))
    }

    pub(crate) fn choose_random_occupation(
        &mut self,
        player: usize,
        cost: CostChoice,
    ) -> Result<(), RuleError> {
        if self.occupation_replacement_waiting().is_some() {
            return self.choose_occupation_replacement(player, None, cost.clone());
        }
        check_player(player)?;
        if !self.state.lifecycle.is_empty() {
            return Err(RuleError::DecisionRequired);
        }
        let (student_source, occupation_food_cost, candidates) =
            self.random_occupation_opportunity(player).ok_or_else(|| {
                RuleError::InvalidDecision("no random occupation choice is available".into())
            })?;
        if !self
            .random_occupation_cost_choices(player, occupation_food_cost)
            .contains(&cost)
        {
            return Err(RuleError::InvalidDecision(
                "invalid random occupation fee choice".into(),
            ));
        }
        let pending = self.state.pending.as_ref().expect("occupation opportunity");
        let cause = pending.action_cause();
        let parent = pending.action_event_id;
        let operation = self.operation("card-random-draw", Some(parent))?;
        let mut steps = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::DrawRandomOccupation {
                player,
                action_event_id: parent,
                student_source,
                occupation_food_cost,
                cost,
                candidates,
            },
        );
        for step in &mut steps {
            step.event.action_cause = cause;
            step.event.subject = Some(LifecycleSubject::RandomOccupation { student_source });
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn commit_random_occupation(
        &mut self,
        player: usize,
        student_source: RuleSource,
        occupation_food_cost: u32,
        cost: CostChoice,
        candidates: &[CardId],
        draw_event_id: u64,
        action_event_id: u64,
    ) -> Result<LifecycleResult, RuleError> {
        check_player(player)?;
        let current = self.random_occupation_opportunity(player).ok_or_else(|| {
            RuleError::InvalidDecision("random occupation source changed before draw".into())
        })?;
        if current.0 != student_source
            || current.1 != occupation_food_cost
            || current.2 != candidates
            || !self
                .random_occupation_cost_choices(player, occupation_food_cost)
                .contains(&cost)
            || self
                .state
                .pending
                .as_ref()
                .is_none_or(|pending| pending.action_event_id != action_event_id)
        {
            return Err(RuleError::InvalidDecision(
                "random occupation source, opportunity, fee, or physical hand changed".into(),
            ));
        }
        self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            .checked_add(3)
            .ok_or_else(|| RuleError::InvalidDecision("student food receipt overflows".into()))?;
        self.state
            .card_table
            .validate_occupation_fee_discount(&cost)
            .map_err(card_actions::card_error)?;
        let mut stream = self.state.card_random;
        let drawn = candidates[stream.draw_indices(candidates.len() as u32, 1)?[0] as usize];
        let drawn = self.golem_projection_occupation_outcome(candidates, drawn)?;
        let prepared = self
            .state
            .card_table
            .plan_play_with_conditions(
                player,
                drawn,
                cost,
                self.card_play_conditions(player, Some(occupation_food_cost)),
                self.state.round,
            )
            .map_err(card_actions::card_error)?;
        let card_event_id = self.allocate_id()?;
        let payment_event_id =
            if prepared.quote().pay.is_empty() && prepared.quote().card_food.is_none() {
                None
            } else {
                Some(self.allocate_id()?)
            };
        let pending = self.state.pending.as_mut().expect("validated opportunity");
        let cause = pending.action_cause();
        pending.card_event_id = Some(card_event_id);
        pending.card_payment_event_id = payment_event_id;
        pending.card_play = Some(prepared);
        pending.random_occupation = Some(RandomOccupationSelection {
            student_source,
            drawn,
        });
        pending.stage = Stage::CardBefore;
        self.queue_rule_card_receipts(
            student_source,
            draw_event_id,
            vec![(player, goods(&[(Good::Food, 3)]))],
            cause,
        )?;
        self.state.card_random = stream;
        self.undo = None;
        Ok(LifecycleResult::RandomOccupation {
            player,
            student_source,
            drawn,
        })
    }

    pub(crate) fn validate_random_occupation(&self, pending: &Pending) -> Result<(), RuleError> {
        let Some(selection) = pending.random_occupation.as_ref() else {
            return Ok(());
        };
        let current_fee = self.random_occupation_fee(pending);
        if current_fee.is_none()
            || pending
                .card_play
                .as_ref()
                .is_none_or(|prepared| prepared.occupation_food_cost() != current_fee)
        {
            return Err(RuleError::InvalidDecision(
                "forced occupation opportunity or fee changed".into(),
            ));
        }
        if selection.student_source.user() != pending.player
            || selection.student_source.card() != CardId::PerpetualStudent
            || !self
                .state
                .card_table
                .rule_source_live(selection.student_source)
            || pending
                .card_play
                .as_ref()
                .is_none_or(|prepared| prepared.card() != selection.drawn)
            || !self
                .state
                .card_table
                .hand(pending.player)
                .map_err(card_actions::card_error)?
                .contains(&selection.drawn)
        {
            return Err(RuleError::InvalidDecision(
                "forced occupation source or selected physical card changed".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn pay_forced_occupation(&mut self, pending: &mut Pending) -> Result<(), RuleError> {
        self.validate_random_occupation(pending)?;
        let prior = pending.card_play.as_ref().expect("drawn occupation");
        let prepared = self
            .state
            .card_table
            .plan_play_with_conditions_and_cost(
                pending.player,
                prior.card(),
                prior.cost_choice().clone(),
                self.card_play_conditions(pending.player, prior.occupation_food_cost()),
                prior.contextual_play_cost().clone(),
                self.state.round,
            )
            .map_err(card_actions::card_error)?;
        let required_food = prepared.quote().pay.get(&Good::Food).copied().unwrap_or(0);
        let available_food = self.state.players[pending.player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        if pending.occupation_replacement.is_some() {
            let extra = cards::card(prepared.card())
                .map_err(card_actions::card_error)?
                .additional_play_cost
                .get(&Good::Food)
                .copied()
                .unwrap_or(0);
            if available_food < required_food.saturating_sub(extra) {
                return Err(RuleError::InvalidDecision(
                    "replacement cannot pay ordinary occupation fee".into(),
                ));
            }
        }
        let begging = required_food.saturating_sub(available_food);
        let mut payment = prepared.quote().pay.clone();
        payment.remove(&Good::Food);
        let food = required_food.min(available_food);
        if food > 0 {
            payment.insert(Good::Food, food);
        }
        let mut remaining = self.state.players[pending.player].inventory.clone();
        farm_actions::pay_inventory(&mut remaining, &payment)?;
        for card_food in prepared.quote().card_food_payments() {
            self.validate_card_food_payment(pending.player, card_food)?;
        }
        for card_food in prepared.quote().card_food_payments() {
            self.pay_card_food(pending.player, card_food)?;
            *payment.entry(Good::Food).or_default() += card_food.amount.get();
        }
        self.state.players[pending.player].inventory = remaining;
        self.pay_meeting_post(pending, &prepared, food)?;
        self.receive_begging(pending.player, BeggingOrigin::Other, begging)?;
        pending.forced_occupation_payment = Some(card_actions::OccupationPayment {
            goods: payment,
            begging,
        });
        pending.card_play = Some(prepared);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn advance_until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
        for _ in 0..100 {
            if condition(game) {
                return;
            }
            game.apply(
                &format!("student-fixture-{}", game.ledger.len()),
                Command::Advance,
            )
            .unwrap();
        }
        panic!("student fixture did not reach boundary");
    }

    fn student_hand(hand: &[CardId], additional_owned: &[CardId]) -> Game {
        student_hand_with_food(hand, additional_owned, 0)
    }

    fn student_hand_with_food(hand: &[CardId], additional_owned: &[CardId], food: u32) -> Game {
        let mut game = Game::new(7, 0).unwrap();
        let owned: Vec<_> = [CardId::PerpetualStudent, CardId::Cook]
            .into_iter()
            .chain(additional_owned.iter().copied())
            .collect();
        game.state.card_table = CardTable::new([
            owned.iter().chain(hand).copied().collect(),
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in owned {
            let prepared = game
                .state
                .card_table
                .plan_play(0, card, CostChoice::Resources, Some(0), 1)
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, event).unwrap();
        }
        game.state.players[0].inventory.clear();
        if food > 0 {
            game.state.players[0].inventory.insert(Good::Food, food);
        }
        game.apply(
            "student-fixture-place",
            Command::Place {
                player: 0,
                worker: 0,
                space: "p5_occupation_or_family_growth".into(),
            },
        )
        .unwrap();
        advance_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        game
    }

    fn chief_only() -> Game {
        student_hand(&[CardId::Chief], &[])
    }

    #[test]
    fn k_perpetual_student_one_card_is_forced_and_shortfall_is_real_begging() {
        let mut game = chief_only();
        assert!(
            game.legal_actions()
                .contains(&Command::ChooseRandomOccupation {
                    player: 0,
                    cost: cards::CostChoice::Resources
                })
        );
        assert!(
            !game
                .legal_actions()
                .iter()
                .any(|command| matches!(command, Command::ChooseCard { .. }))
        );
        game.apply(
            "choose-student",
            Command::ChooseRandomOccupation {
                player: 0,
                cost: cards::CostChoice::Resources,
            },
        )
        .unwrap();
        advance_until(&mut game, |game| {
            game.state.lifecycle.front().is_some_and(|step| {
                step.event.operation.target == "card-random-draw" && step.event.boundary.is_none()
            })
        });
        assert!(game.undo.is_some());
        assert!(game.undo_barrier_warning().is_some());
        let before_food = game.state.players[0].inventory.clone();
        let accepted = game.apply("student-draw", Command::Advance).unwrap();
        let once = game.clone();
        assert_eq!(
            game.apply("student-draw", Command::Advance).unwrap(),
            accepted
        );
        assert_eq!(game, once);
        assert_eq!(
            game.state.players[0].inventory, before_food,
            "draw queues receipt rather than inventing food"
        );
        assert!(game.undo.is_none());
        assert!(!game.legal_actions().iter().any(|command| matches!(
            command,
            Command::ChooseCard { .. }
                | Command::ChooseRandomOccupation { .. }
                | Command::FinishAction { .. }
        )));
        advance_until(&mut game, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::CardPaymentBody)
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
        let received = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && matches!(&event.result,
            Some(LifecycleResult::ImmediateCardReceipt { card: CardId::PerpetualStudent, goods, from: GoodsSource::GeneralStock, .. }) if goods == &crate::goods(&[(Good::Food, 3)]))).count();
        assert_eq!(received, 1);
        game.apply("student-pay", Command::Advance).unwrap();
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            0
        );
        assert_eq!(game.state.players[0].begging, 1);
        let fact = game.state.trace.last().unwrap().card.as_ref().unwrap();
        assert_eq!(fact.payment, goods(&[(Good::Food, 3)]));
        assert_eq!(fact.begging, 1);
        advance_until(&mut game, |game| {
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Chief)
        });
        assert!(
            !game
                .state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Chief)
        );
        let saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        assert_eq!(saved, game);
        let before = game.clone();
        assert_eq!(
            game.apply("student-undo-after-draw", Command::Undo { player: 0 }),
            Err(RuleError::UndoUnavailable)
        );
        assert_eq!(game, before);
    }

    #[test]
    fn k_perpetual_student_stale_source_fee_hand_and_bound_opportunity_do_not_draw() {
        let mut game = chief_only();
        let (activation, fee, candidates) = game.random_occupation_opportunity(0).unwrap();
        let action = game.state.pending.as_ref().unwrap().action_event_id;
        for (player, activation, fee, hand) in [
            (1, activation, fee, candidates.clone()),
            (
                0,
                RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        activation_event_id: activation.activation_event_id() + 1,
                        ..activation.physical()
                    },
                },
                fee,
                candidates.clone(),
            ),
            (0, activation, fee + 1, candidates.clone()),
            (0, activation, fee, vec![]),
        ] {
            let before = game.clone();
            assert!(
                game.commit_random_occupation(
                    player,
                    activation,
                    fee,
                    CostChoice::Resources,
                    &hand,
                    200,
                    action
                )
                .is_err()
            );
            assert_eq!(game, before);
        }
        for action in [
            cards::GrantedAction::PlayHandCard {
                card: CardId::Chief,
                occupation_food_cost: 0,
            },
            cards::GrantedAction::PlayCard {
                occupation_food_cost: 0,
                allow_occupation: false,
                allow_minor: true,
            },
        ] {
            let pending = game.state.pending.as_mut().unwrap();
            pending.space = "card_grant".into();
            pending.granted_action = Some(action);
            assert!(game.random_occupation_opportunity(0).is_none());
            assert!(
                !game
                    .legal_actions()
                    .contains(&Command::ChooseRandomOccupation {
                        player: 0,
                        cost: cards::CostChoice::Resources
                    })
            );
        }
        game.state.pending.as_mut().unwrap().granted_action =
            Some(cards::GrantedAction::PlayCard {
                occupation_food_cost: 0,
                allow_occupation: true,
                allow_minor: true,
            });
        assert!(
            game.legal_actions()
                .contains(&Command::ChooseRandomOccupation {
                    player: 0,
                    cost: cards::CostChoice::Resources
                })
        );
        assert_eq!(game.random_occupation_opportunity(0).unwrap().1, 0);
    }

    #[test]
    fn k_perpetual_student_population_is_the_sorted_whole_occupation_hand() {
        let occupation = CardId::BranchCollector;
        let expected = [CardId::Chief, CardId::Lover, occupation];
        let seed = (0..100)
            .find(|&seed| {
                let mut stream = card_random::CardRandomStream::new(seed);
                expected[stream.draw_indices(expected.len() as u32, 1).unwrap()[0] as usize]
                    == occupation
            })
            .unwrap();
        for hand in [
            [occupation, CardId::Lover, CardId::LandingNet, CardId::Chief],
            [CardId::Chief, CardId::LandingNet, CardId::Lover, occupation],
        ] {
            let mut game = student_hand(&hand, &[]);
            assert_eq!(
                game.random_occupation_candidates(0),
                Some(expected.to_vec())
            );
            game.state.card_random = card_random::CardRandomStream::new(seed);
            let choice = Command::ChooseRandomOccupation {
                player: 0,
                cost: CostChoice::Resources,
            };
            assert!(game.legal_actions().contains(&choice));
            game.apply("student-whole-hand-choice", choice).unwrap();
            advance_until(&mut game, |game| game.state.pending.is_none());
            assert!(
                game.state
                    .card_table
                    .owned(0)
                    .unwrap()
                    .contains(&occupation)
            );
        }
    }

    #[test]
    fn k_perpetual_student_same_fee_replacement_opportunity_does_not_draw() {
        let mut game = chief_only();
        game.apply(
            "student-replaced-opportunity-choice",
            Command::ChooseRandomOccupation {
                player: 0,
                cost: cards::CostChoice::Resources,
            },
        )
        .unwrap();
        advance_until(&mut game, |game| {
            game.state.lifecycle.front().is_some_and(|step| {
                step.event.operation.target == "card-random-draw" && step.event.boundary.is_none()
            })
        });
        let prior_fee = game.random_occupation_opportunity(0).unwrap().1;
        game.state.pending.as_mut().unwrap().action_event_id += 1;
        assert_eq!(game.random_occupation_opportunity(0).unwrap().1, prior_fee);
        let before = game.clone();
        assert!(matches!(
            game.apply("student-replaced-opportunity-draw", Command::Advance),
            Err(RuleError::InvalidDecision(_))
        ));
        assert_eq!(game, before);
        assert!(game.undo.is_some());
    }

    #[test]
    fn k_perpetual_student_round_limited_occupation_blocks_the_whole_random_choice() {
        let mut game = student_hand(&[CardId::Chief, CardId::Ratcatcher], &[]);
        game.state.round = 9;
        assert_eq!(game.random_occupation_candidates(0).unwrap().len(), 2);
        assert!(
            game.legal_actions()
                .contains(&Command::ChooseRandomOccupation {
                    player: 0,
                    cost: cards::CostChoice::Resources
                })
        );
        let mut expired = game.clone();
        expired.state.round = 10;
        assert!(expired.random_occupation_candidates(0).is_none());
        assert!(
            !expired
                .legal_actions()
                .contains(&Command::ChooseRandomOccupation {
                    player: 0,
                    cost: cards::CostChoice::Resources
                })
        );
        let before = expired.clone();
        assert!(
            expired
                .apply(
                    "student-expired-choice",
                    Command::ChooseRandomOccupation {
                        player: 0,
                        cost: cards::CostChoice::Resources
                    }
                )
                .is_err()
        );
        assert_eq!(expired, before);

        game.apply(
            "student-round-nine-choice",
            Command::ChooseRandomOccupation {
                player: 0,
                cost: cards::CostChoice::Resources,
            },
        )
        .unwrap();
        advance_until(&mut game, |game| {
            game.state.lifecycle.front().is_some_and(|step| {
                step.event.operation.target == "card-random-draw" && step.event.boundary.is_none()
            })
        });
        game.state.round = 10;
        let before = game.clone();
        assert!(
            game.apply("student-expired-draw", Command::Advance)
                .is_err()
        );
        assert_eq!(game, before);
        assert!(game.undo.is_some());
    }

    #[test]
    fn k_perpetual_student_lifecycle_exposes_only_the_selected_occupation() {
        let mut game = student_hand(&[CardId::Chief, CardId::Lover], &[]);
        game.apply(
            "student-visible-choice",
            Command::ChooseRandomOccupation {
                player: 0,
                cost: cards::CostChoice::Resources,
            },
        )
        .unwrap();
        advance_until(&mut game, |game| {
            game.state.lifecycle.front().is_some_and(|step| {
                step.event.operation.target == "card-random-draw" && step.event.boundary.is_none()
            })
        });
        for viewer in 0..PLAYER_COUNT {
            let observation = game.observe(viewer).unwrap();
            let state_only = game.observe_state_only(viewer).unwrap();
            assert_eq!(observation.lifecycle, state_only.lifecycle);
            assert_eq!(observation.lifecycle_trace, state_only.lifecycle_trace);
            let visible = serde_json::to_string(&(
                observation.lifecycle,
                observation.lifecycle_trace,
                observation.pending,
            ))
            .unwrap();
            assert!(!visible.contains("candidates"));
            for card in [CardId::Chief, CardId::Lover] {
                assert!(!visible.contains(card.source_id()));
            }
        }
        let trusted = game
            .apply("student-visible-draw", Command::Advance)
            .unwrap();
        let drawn = game
            .state
            .pending
            .as_ref()
            .unwrap()
            .random_occupation
            .as_ref()
            .unwrap()
            .drawn;
        let concealed = if drawn == CardId::Chief {
            CardId::Lover
        } else {
            CardId::Chief
        };
        for viewer in 0..PLAYER_COUNT {
            let observation = game.observe(viewer).unwrap();
            let state_only = game.observe_state_only(viewer).unwrap();
            assert_eq!(observation.lifecycle, state_only.lifecycle);
            assert_eq!(observation.lifecycle_trace, state_only.lifecycle_trace);
            assert_eq!(trusted.clone().for_viewer(viewer).unwrap(), trusted);
            let visible = serde_json::to_string(&(
                observation.lifecycle,
                observation.lifecycle_trace,
                observation.pending,
            ))
            .unwrap();
            assert!(visible.contains(drawn.source_id()));
            assert!(!visible.contains(concealed.source_id()));
            assert!(!visible.contains("candidates"));
        }
    }

    #[test]
    fn k_perpetual_student_lovers_printed_cost_creates_begging_and_still_grows_family() {
        let mut game = student_hand(&[CardId::Lover], &[]);
        game.apply(
            "student-lover-choice",
            Command::ChooseRandomOccupation {
                player: 0,
                cost: cards::CostChoice::Resources,
            },
        )
        .unwrap();
        advance_until(&mut game, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::CardPaymentBody)
        });
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 3)]));
        assert_eq!(
            game.state
                .pending
                .as_ref()
                .unwrap()
                .card_play
                .as_ref()
                .unwrap()
                .quote()
                .pay,
            goods(&[(Good::Food, 6)])
        );
        game.apply("student-lover-payment", Command::Advance)
            .unwrap();
        let fact = game.state.trace.last().unwrap().card.as_ref().unwrap();
        assert_eq!(fact.payment, goods(&[(Good::Food, 3)]));
        assert_eq!(fact.begging, 3);
        assert_eq!(game.state.players[0].begging, 3);
        assert!(game.state.players[0].inventory.is_empty());
        advance_until(&mut game, |game| game.state.pending.is_none());
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Lover)
        );
        assert_eq!(game.state.players[0].workers.len(), 3);
        assert!(game.state.players[0].newborns.contains(&2));
    }

    #[test]
    fn k_perpetual_student_lover_at_five_still_pays_full_cost_without_growth() {
        for starting_food in [0, 3] {
            let mut game = student_hand_with_food(&[CardId::Lover], &[], starting_food);
            game.state.players[0].workers.resize(5, None);
            game.apply(
                "student-lover-at-five-choice",
                Command::ChooseRandomOccupation {
                    player: 0,
                    cost: cards::CostChoice::Resources,
                },
            )
            .unwrap();
            advance_until(&mut game, |game| {
                game.state.lifecycle.is_empty()
                    && game
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == Stage::CardPaymentBody)
            });
            assert_eq!(
                game.state.players[0].inventory,
                goods(&[(Good::Food, starting_food + 3)])
            );
            game.apply("student-lover-at-five-payment", Command::Advance)
                .unwrap();
            let paid = starting_food + 3;
            let fact = game.state.trace.last().unwrap().card.as_ref().unwrap();
            assert_eq!(fact.payment, goods(&[(Good::Food, paid)]));
            assert_eq!(fact.begging, 6 - paid);
            advance_until(&mut game, |game| game.state.pending.is_none());
            assert!(
                game.state
                    .card_table
                    .owned(0)
                    .unwrap()
                    .contains(&CardId::Lover)
            );
            assert_eq!(game.state.players[0].workers.len(), 5);
            assert!(game.state.players[0].newborns.is_empty());
            assert!(game.state.players[0].inventory.is_empty());
            assert_eq!(game.state.players[0].begging, 6 - paid);
            assert!(!game.state.trace.iter().any(|entry| entry.family.is_some()));
        }
    }

    #[test]
    fn k_perpetual_student_nested_writing_desk_grant_keeps_each_forced_occupation() {
        let mut game = student_hand(&[CardId::Chief, CardId::Lover], &[CardId::WritingDesk]);
        let candidates = game.random_occupation_candidates(0).unwrap();
        let seed = (0..100)
            .find(|&seed| {
                let mut stream = card_random::CardRandomStream::new(seed);
                candidates[stream.draw_indices(candidates.len() as u32, 1).unwrap()[0] as usize]
                    == CardId::Chief
            })
            .unwrap();
        game.state.card_random = card_random::CardRandomStream::new(seed);
        game.apply(
            "student-desk-first",
            Command::ChooseRandomOccupation {
                player: 0,
                cost: cards::CostChoice::Resources,
            },
        )
        .unwrap();
        advance_until(&mut game, |game| {
            game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::WritingDesk)
            })
        });
        assert_eq!(game.state.players[0].begging, 1);
        let timing = game.timing_observation().unwrap();
        let key = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::WritingDesk)
            .unwrap()
            .key;
        game.apply(
            "student-desk-grant",
            Command::ChooseEffect { player: 0, key },
        )
        .unwrap();
        advance_until(&mut game, |game| {
            game.state.lifecycle.is_empty()
                && game.state.pending.as_ref().is_some_and(|pending| {
                    pending.space == "card_grant" && pending.stage == Stage::ActionChoice
                })
        });
        let child = game.state.pending.as_ref().unwrap();
        assert_eq!(
            child
                .suspended_pending
                .as_ref()
                .unwrap()
                .random_occupation
                .as_ref()
                .unwrap()
                .drawn,
            CardId::Chief
        );
        assert_eq!(game.random_occupation_opportunity(0).unwrap().1, 2);
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        for current in [&mut game, &mut saved] {
            current
                .apply(
                    "student-desk-second",
                    Command::ChooseRandomOccupation {
                        player: 0,
                        cost: cards::CostChoice::Resources,
                    },
                )
                .unwrap();
            advance_until(current, |game| game.state.pending.is_none());
            let owned = current.state.card_table.owned(0).unwrap();
            assert!(owned.contains(&CardId::Chief) && owned.contains(&CardId::Lover));
            assert_eq!(current.state.players[0].begging, 4);
            assert_eq!(current.state.players[0].workers.len(), 3);
            assert!(current.state.players[0].inventory.is_empty());
            assert!(current.undo.is_none());
        }
        assert_eq!(game, saved);
        let drawn: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none())
            .filter_map(|event| match event.result {
                Some(LifecycleResult::RandomOccupation { drawn, .. }) => Some(drawn),
                _ => None,
            })
            .collect();
        assert_eq!(drawn, vec![CardId::Chief, CardId::Lover]);
    }

    #[test]
    fn student_clay_starter_uses_remaining_food_for_mandatory_renovation() {
        let mut game = student_hand(&[CardId::ClayStarter], &[]);
        assert_eq!(game.random_occupation_opportunity(0).unwrap().1, 2);
        game.apply(
            "student-clay-draw",
            Command::ChooseRandomOccupation {
                player: 0,
                cost: CostChoice::Resources,
            },
        )
        .unwrap();
        advance_until(&mut game, |game| {
            game.legal_actions().iter().any(|command| {
                matches!(
                    command,
                    Command::ChooseFarm {
                        plan: farm::FarmPlan::Renovate { .. },
                        ..
                    }
                )
            })
        });
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
        let renovation = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(
                    command,
                    Command::ChooseFarm {
                        plan: farm::FarmPlan::Renovate { .. },
                        ..
                    }
                )
            })
            .unwrap();
        game.apply("student-clay-renovate", renovation).unwrap();
        advance_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(
            game.state.players[0].farm.material(),
            farm::HouseMaterial::Clay
        );
        assert!(game.state.players[0].inventory.is_empty());
        assert_eq!(game.state.players[0].begging, 0);
    }
}
