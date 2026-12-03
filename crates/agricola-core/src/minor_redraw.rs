//! Private hand replacements at their information-revealing draw operation.
use super::*;
use crate::rounds::{LifecycleEffect, LifecycleEvent, LifecycleResult, LifecycleSubject};

fn redact_private_lifecycle_results(events: &mut [LifecycleEvent], viewer: usize) {
    for event in events {
        if matches!(&event.result, Some(LifecycleResult::GeodeDraw {source,..}) if source.owner != viewer)
            || matches!(&event.result, Some(LifecycleResult::MinorHandRedraw { player, .. }) if *player != viewer)
        {
            event.result = None;
        }
    }
}

impl Transition {
    /// Project a trusted engine response into the requesting player's view.
    /// The engine's accepted transition remains intact for retries and replay.
    pub fn for_viewer(mut self, viewer: usize) -> Result<Self, RuleError> {
        check_player(viewer)?;
        redact_private_lifecycle_results(&mut self.lifecycle_events, viewer);
        Ok(self)
    }
}

impl Game {
    pub(crate) fn queue_hand_redraw(
        &mut self,
        player: usize,
        card: CardId,
        activation_event_id: u64,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let (effect, subject) = if card == CardId::Professor {
            let source = crate::occupation_sources::PhysicalRuleSource {
                card,
                owner: player,
                activation_event_id,
            };
            (
                LifecycleEffect::RedrawOccupationHand { source },
                LifecycleSubject::OccupationHandRedraw { source },
            )
        } else {
            let candidates = self.state.card_table.undealt_minors(&self.decks);
            if card == CardId::Broom && candidates.len() < 7 {
                return Err(RuleError::InvalidDecision(
                    "fewer than seven undealt minor improvements".into(),
                ));
            }
            let count = if card == CardId::Geode {
                candidates.len().min(3) as u8
            } else {
                7
            };
            (
                LifecycleEffect::RedrawMinorHand {
                    player,
                    card,
                    activation_event_id,
                    candidates,
                },
                LifecycleSubject::MinorHandRedraw {
                    card,
                    activation_event_id,
                    count,
                },
            )
        };
        let operation = self.operation("card-random-draw", Some(activation_event_id))?;
        let mut steps = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            effect,
        );
        for step in &mut steps {
            step.event.action_cause = cause;
            step.event.subject = Some(subject.clone());
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }

    pub(crate) fn draw_geode_minors(
        &mut self,
        player: usize,
        activation: u64,
        candidates: &[CardId],
        cause: Option<ActionUseCause>,
    ) -> Result<LifecycleResult, RuleError> {
        let invalid =
            || RuleError::InvalidDecision("Geode draw lost its current play or deck".into());
        let pending = self
            .state
            .pending
            .as_ref()
            .filter(|pending| {
                pending.player == player
                    && pending.card_event_id == Some(activation)
                    && pending
                        .card_result
                        .as_ref()
                        .is_some_and(|result| result.card == CardId::Geode)
            })
            .ok_or_else(invalid)?;
        let parent = pending.action_event_id;
        let source = self
            .state
            .card_table
            .successful_plays()
            .find(|play| {
                play.card == CardId::Geode && play.owner == player && play.event_id == activation
            })
            .ok_or_else(invalid)?;
        if self.state.card_table.rule_source(player, CardId::Geode).is_none_or(|s| s.activation_event_id() != activation)
            || self.state.card_table.undealt_minors(&self.decks) != candidates
            || self.state.lifecycle_trace.iter().any(|e| matches!(&e.result,Some(LifecycleResult::GeodeDraw {source:s,..}) if *s == source)) {
            return Err(invalid());
        }
        let count = candidates.len().min(3) as u8;
        let mut drawn = Vec::new();
        if count > 0 {
            for index in self
                .state
                .card_random
                .draw_indices(candidates.len() as u32, count)?
            {
                drawn.push(candidates[index as usize]);
            }
            self.state
                .card_table
                .reserve_geode_draw(&drawn)
                .map_err(card_actions::card_error)?;
            let choices = (0..count)
                .map(|position| ImmediateCardOption::KeepGeodeMinor { position })
                .collect();
            self.queue_immediate_card_choice(
                player,
                CardId::Geode,
                activation,
                choices,
                parent,
                cause,
            );
            self.undo = None;
        }
        Ok(LifecycleResult::GeodeDraw {
            source,
            cards: drawn,
        })
    }

    fn geode_draw_for_play(&self, player: usize, activation: u64) -> Option<&[CardId]> {
        self.state.lifecycle_trace.iter().rev().find_map(|event| {
            if event.boundary.is_some()
                || event.actor != Some(player)
                || event.operation.parent_event_id != Some(activation)
            {
                return None;
            }
            match &event.result {
                Some(LifecycleResult::GeodeDraw { source, cards })
                    if source.event_id == activation
                        && source.card == CardId::Geode
                        && source.owner == player =>
                {
                    Some(cards.as_slice())
                }
                _ => None,
            }
        })
    }

    pub(crate) fn keep_geode_minor(
        &mut self,
        player: usize,
        activation: u64,
        position: u8,
    ) -> Result<(), RuleError> {
        let invalid =
            || RuleError::InvalidDecision("the selected Geode minor is unavailable".into());
        if self
            .state
            .card_table
            .rule_source(player, CardId::Geode)
            .is_none_or(|s| s.activation_event_id() != activation)
        {
            return Err(invalid());
        }
        let drawn = self
            .geode_draw_for_play(player, activation)
            .ok_or_else(invalid)?
            .to_vec();
        self.state
            .card_table
            .keep_geode_draw(player, &drawn, position)
            .map_err(card_actions::card_error)?;
        self.begin_immediate_granted_action(
            player,
            activation,
            cards::GrantedAction::PlayGeodeMinor {
                activation_event_id: activation,
                position,
            },
            true,
        )
    }

    pub(crate) fn visible_immediate_card_choice(
        &self,
        viewer: usize,
    ) -> Option<ImmediateCardChoiceObservation> {
        let mut choice = self.immediate_card_choice_observation()?;
        if choice.source_card == CardId::Geode && choice.player == viewer {
            let activation = self.state.card_table.activation(CardId::Geode)?;
            choice.drawn_minors = self
                .geode_draw_for_play(viewer, activation.event_id)
                .map(<[CardId]>::to_vec);
        }
        Some(choice)
    }

    pub(crate) fn geode_kept_minor(
        &self,
        player: usize,
        activation: u64,
        position: u8,
    ) -> Option<CardId> {
        if self.state.card_table.rule_source(player,CardId::Geode)?.activation_event_id() != activation
            || !self.state.lifecycle_trace.iter().rev().any(|event| event.operation.event_id == activation
                && event.actor == Some(player) && matches!(&event.result,
                    Some(LifecycleResult::ImmediateCardChoice {source_card:CardId::Geode, option:ImmediateCardOption::KeepGeodeMinor {position:p}}) if *p == position)) {
            return None;
        }
        self.geode_draw_for_play(player, activation)?
            .get(usize::from(position))
            .copied()
    }

    pub(crate) fn commit_minor_redraw(
        &mut self,
        player: usize,
        card: CardId,
        activation_event_id: u64,
        candidates: &[CardId],
    ) -> Result<LifecycleResult, RuleError> {
        check_player(player)?;
        if card != CardId::Broom
            || !self
                .state
                .card_table
                .active_owned(player)
                .map_err(|error| RuleError::InvalidDecision(error.to_string()))?
                .contains(&card)
            || self
                .state
                .card_table
                .activation(card)
                .is_none_or(|activation| activation.event_id != activation_event_id)
            || self.state.card_table.undealt_minors(&self.decks) != candidates
        {
            return Err(RuleError::InvalidDecision(
                "minor redraw source or initial undealt pool changed".into(),
            ));
        }
        let indices = self
            .state
            .card_random
            .draw_indices(candidates.len() as u32, 7)?;
        let drawn: Vec<_> = indices
            .into_iter()
            .map(|index| candidates[index as usize])
            .collect();
        let discarded = self
            .state
            .card_table
            .replace_minor_hand(player, &drawn)
            .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
        self.undo = None;
        Ok(LifecycleResult::MinorHandRedraw {
            player,
            card,
            activation_event_id,
            discarded,
            drawn,
        })
    }

    pub(crate) fn visible_lifecycle_trace(&self, viewer: usize) -> Vec<LifecycleEvent> {
        let mut events = self.state.lifecycle_trace.clone();
        redact_private_lifecycle_results(&mut events, viewer);
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dealt_broom_at_draw_body() -> Game {
        let seed = (0..1000)
            .find(|&seed| {
                Game::with_decks(seed, 0, vec![Deck::K])
                    .unwrap()
                    .trusted_private_hand(0)
                    .unwrap()
                    .contains(&CardId::Broom)
            })
            .unwrap();
        let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
        for _ in 0..1000 {
            let actions = game.legal_actions();
            let play_broom = actions.iter().find(|command| {
                matches!(
                    command,
                    Command::ChooseCard {
                        player: 0,
                        card: CardId::Broom,
                        ..
                    }
                )
            });
            let command = play_broom
                .or_else(|| actions.iter().find(|command| matches!(command, Command::Advance)))
                .or_else(|| {
                    actions.iter().find(|command| {
                        matches!(command, Command::FinishAction { .. } | Command::FinishTiming { .. })
                    })
                })
                .or_else(|| {
                    actions.iter().find(|command| {
                        matches!(command, Command::Place { player: 0, worker, space }
                            if space == if *worker == 0 { "forest" } else { "starting_player" })
                    })
                })
                .or_else(|| {
                    actions.iter().find(|command| {
                        matches!(command, Command::Place { player, space, .. }
                            if *player != 0 && ["p5_wood_4", "p5_clay_3", "reed_bank", "clay_pit", "fishing", "day_laborer", "grain_seeds", "p5_reed_stone_wood"].contains(&space.as_str()))
                    })
                })
                .unwrap_or_else(|| panic!("Broom route has no supported action: {actions:?}"))
                .clone();
            game.apply(
                &format!("broom-privacy-route-{}", game.ledger.len()),
                command,
            )
            .unwrap();
            if play_broom.is_some() {
                break;
            }
        }
        for _ in 0..100 {
            if game.state.lifecycle.front().is_some_and(|step| {
                step.event.operation.target == "card-random-draw" && step.event.boundary.is_none()
            }) {
                return game;
            }
            game.apply(
                &format!("broom-privacy-route-{}", game.ledger.len()),
                Command::Advance,
            )
            .unwrap();
        }
        panic!("Broom route did not reach the draw body");
    }

    #[test]
    fn k_broom_observations_and_transition_share_private_result_visibility() {
        let mut game = dealt_broom_at_draw_body();
        let trusted = game.apply("broom-privacy-draw", Command::Advance).unwrap();
        let draw_index = trusted
            .lifecycle_events
            .iter()
            .position(|event| matches!(event.result, Some(LifecycleResult::MinorHandRedraw { .. })))
            .unwrap();
        let draw = &trusted.lifecycle_events[draw_index];
        assert!(matches!(&draw.result,
            Some(LifecycleResult::MinorHandRedraw { player: 0, discarded, drawn, .. })
                if discarded.len() == 6 && drawn.len() == 7));
        assert!(matches!(
            draw.subject,
            Some(LifecycleSubject::MinorHandRedraw {
                card: CardId::Broom,
                count: 7,
                ..
            })
        ));
        assert_eq!(trusted.clone().for_viewer(0).unwrap(), trusted);

        let committed = game.clone();
        for viewer in 0..PLAYER_COUNT {
            let observation = game.observe(viewer).unwrap();
            let state_only = game.observe_state_only(viewer).unwrap();
            assert_eq!(state_only.lifecycle_trace, observation.lifecycle_trace);
            let mut visible_draw = draw.clone();
            if viewer != 0 {
                visible_draw.result = None;
            }
            assert!(state_only.lifecycle_trace.contains(&visible_draw));
            let mut expected = trusted.clone();
            if viewer != 0 {
                expected.lifecycle_events[draw_index] = visible_draw;
            }
            assert_eq!(trusted.clone().for_viewer(viewer).unwrap(), expected);
        }
        assert_eq!(
            trusted.clone().for_viewer(PLAYER_COUNT),
            Err(RuleError::InvalidPlayer(PLAYER_COUNT))
        );
        assert_eq!(game, committed);
        assert_eq!(
            game.apply("broom-privacy-draw", Command::Advance).unwrap(),
            trusted
        );
        assert_eq!(game, committed);
    }

    #[test]
    fn k_broom_table_replaces_only_minors_and_preserves_ever_dealt_cards() {
        let mut table = CardTable::new([
            vec![CardId::LandingNet, CardId::Cook],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        let candidates = table.undealt_minors(&[Deck::K]);
        let drawn = candidates[..7].to_vec();
        for invalid in [
            drawn[..6].to_vec(),
            vec![drawn[0]; 7],
            vec![CardId::LandingNet; 7],
            vec![CardId::Cook; 7],
        ] {
            let before = table.clone();
            assert!(table.replace_minor_hand(0, &invalid).is_err());
            assert_eq!(table, before);
        }
        assert_eq!(
            table.replace_minor_hand(0, &drawn).unwrap(),
            vec![CardId::LandingNet]
        );
        table.validate().unwrap();
        assert!(table.hand(0).unwrap().contains(&CardId::Cook));
        assert!(!table.hand(0).unwrap().contains(&CardId::LandingNet));
        let remaining = table.undealt_minors(&[Deck::K]);
        assert!(!remaining.contains(&CardId::LandingNet));
        assert!(drawn.iter().all(|card| !remaining.contains(card)));
        let saved: CardTable =
            serde_json::from_value(serde_json::to_value(&table).unwrap()).unwrap();
        assert_eq!(saved, table);
        assert!(
            remaining
                .iter()
                .all(|&card| cards::metadata(card).deck == Some(Deck::K))
        );
    }

    #[test]
    fn k_broom_stale_source_and_pool_do_not_draw_or_close_undo() {
        let mut game = Game::new(37, 0).unwrap();
        game.state.card_table =
            CardTable::new([vec![CardId::Broom], vec![], vec![], vec![], vec![]]).unwrap();
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::Broom,
                &goods(&[(Good::Wood, 1)]),
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
        game.begin_attempt(0);
        let candidates = game.state.card_table.undealt_minors(&game.decks);
        for (player, activation, pool) in [
            (1, activation, candidates.clone()),
            (0, activation + 1, candidates.clone()),
            (0, activation, candidates[..7].to_vec()),
        ] {
            let before = game.clone();
            assert!(
                game.commit_minor_redraw(player, CardId::Broom, activation, &pool)
                    .is_err()
            );
            assert_eq!(game, before);
        }
        assert!(game.undo.is_some());
    }
}
