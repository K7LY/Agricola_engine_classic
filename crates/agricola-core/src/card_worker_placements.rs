//! Real person placements on source cards are distinct from board actions.
use crate::card_table::CardPlayHistory;
use crate::occupation_sources::RuleSource;
use crate::rounds::LifecycleEffect;
use crate::*;
impl Game {
    pub(crate) fn card_worker_quote(
        &self,
        player: usize,
        card: CardId,
    ) -> Result<(RuleSource, u32), RuleError> {
        check_player(player)?;
        let definition = cards::card(card)
            .map_err(|error| RuleError::InvalidDecision(format!("card: {error}")))?;
        let points = definition
            .modifiers
            .iter()
            .find_map(|modifier| match modifier {
                cards::Modifier::CardWorkerPlacement { points } => Some(*points),
                _ => None,
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("card does not accept person placements".into())
            })?;
        let source = self
            .state
            .card_table
            .rule_source(player, card)
            .ok_or_else(|| {
                RuleError::InvalidDecision("card placement rule source is unavailable".into())
            })?;
        Ok((source, points))
    }
    pub(crate) fn person_on_card(
        &self,
        player: usize,
        worker: WorkerRef,
    ) -> Option<CardPlayHistory> {
        let person = self.worker_identity(player, worker)?;
        // Admission changes family membership without granting the resident a second turn.
        let admitted_resident = match person {
            WorkerIdentity::Family { index } => self.state.trace
                [self.state.round_context.work_trace_start..]
                .iter()
                .filter(|event| event.actor == player && event.stage == Stage::FamilyGrowBody)
                .find_map(|event| {
                    let admission = event.family.as_ref()?.reed_hut_admission.as_ref()?;
                    (admission.family_worker == index).then_some(WorkerIdentity::ReedHut {
                        activation_event_id: admission.activation_event_id,
                    })
                }),
            _ => None,
        };
        self.state.lifecycle_trace.iter().find_map(|event| {
            if event.round != self.state.round || event.boundary.is_some() {
                return None;
            }
            match event.result.as_ref()? {
                LifecycleResult::CardWorkerPlacement {
                    source,
                    person: placed,
                    ..
                } if source.user() == player
                    && (*placed == person || Some(*placed) == admitted_resident) =>
                {
                    let physical = source.physical();
                    self.state.card_table.successful_plays().find(|played| {
                        played.card == physical.card
                            && played.owner == physical.owner
                            && played.event_id == physical.activation_event_id
                    })
                }
                _ => None,
            }
        })
    }
    pub(crate) fn place_person_on_card(
        &mut self,
        player: usize,
        worker: WorkerRef,
        card: CardId,
    ) -> Result<(), RuleError> {
        if self.person_pair_origin().is_some() {
            return self.place_person_pair(
                player,
                worker,
                cards::PersonPlacementDestination::Card(card),
            );
        }
        self.begin_card_person_turn(player, worker, card, PendingCompletion::WorkHandoff)
    }

    pub(crate) fn begin_card_person_turn(
        &mut self,
        player: usize,
        worker: WorkerRef,
        card: CardId,
        completion: PendingCompletion,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if self.state.pending.is_some() || !self.state.lifecycle.is_empty() {
            return Err(RuleError::ResolutionPending);
        }
        if self.state.phase != Phase::Work || self.active_work_movement_window().is_some() {
            return Err(RuleError::InvalidDecision(
                "card placement requires ordinary work".into(),
            ));
        }
        let expected = self.state.current_player.ok_or(RuleError::SliceComplete)?;
        if expected != player {
            return Err(RuleError::WrongPlayer {
                expected,
                actual: player,
            });
        }
        self.require_available_person(player, worker)?;
        // The next queued early permission belongs to a later turn, after this pair.
        if !matches!(completion, PendingCompletion::PersonPairSecond { .. })
            && !self.early_work_worker_allowed(player, worker)
        {
            return Err(RuleError::InvalidDecision(
                "early turn requires its authorized person".into(),
            ));
        }
        let (source, bonus_points) = self.card_worker_quote(player, card)?;
        let person = self
            .worker_identity(player, worker)
            .expect("qualified person has an identity");
        self.begin_attempt(player);
        let turn = self.operation("work-turn", None)?;
        self.state.card_table.bind_occupation_lease_turn(
            self.state.round_context.work_id,
            player,
            turn.event_id,
        );
        let placement = self.operation("worker-place", Some(turn.event_id))?;
        for (boundary, effect) in [
            (Some(Boundary::Before), LifecycleEffect::None),
            (
                None,
                LifecycleEffect::PlacePersonOnCard {
                    source,
                    person,
                    bonus_points,
                    pair_source: match completion {
                        PendingCompletion::PersonPairSecond { source, .. } => Some(source),
                        _ => None,
                    },
                },
            ),
            (Some(Boundary::After), LifecycleEffect::None),
        ] {
            let mut step = LifecycleStep::new(
                Phase::Work,
                self.state.round,
                &placement,
                boundary,
                Some(player),
                effect,
            );
            step.event.subject = Some(LifecycleSubject::CardWorkerPlacement { source, person });
            self.state.lifecycle.push_back(step);
        }
        self.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Work,
            self.state.round,
            &turn,
            None,
            Some(player),
            LifecycleEffect::EndCardWorkTurn { source, completion },
        ));
        Ok(())
    }
    pub(crate) fn card_worker_placement_actions(&self, player: usize) -> Vec<Command> {
        self.state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .iter()
            .filter(|&&card| self.card_worker_quote(player, card).is_ok())
            .flat_map(|&card| {
                self.state.players[player]
                    .people()
                    .into_iter()
                    .filter(move |&worker| {
                        self.person_availability(player, worker)
                            .is_ok_and(|availability| availability.is_available())
                            && self.early_work_worker_allowed(player, worker)
                    })
                    .map(move |worker| Command::PlacePersonOnCard {
                        player,
                        worker,
                        card,
                    })
            })
            .collect()
    }
    pub(crate) fn handoff_person_turn(&mut self, player: usize) {
        let early = self.consume_early_work_turn(player);
        self.state.current_player = if early {
            self.next_early_work_turn_player().or_else(|| {
                (0..PLAYER_COUNT)
                    .map(|offset| (self.state.round_starting_player + offset) % PLAYER_COUNT)
                    .find(|&actor| self.has_work_turn_opportunity(actor))
            })
        } else if !self.late_group_member(player) && self.late_group_ready() {
            (0..PLAYER_COUNT)
                .map(|offset| (self.state.round_starting_player + offset) % PLAYER_COUNT)
                .find(|&actor| self.has_work_turn_opportunity(actor))
        } else {
            (1..=PLAYER_COUNT)
                .map(|offset| (player + offset) % PLAYER_COUNT)
                .find(|&actor| self.has_work_turn_opportunity(actor))
        };
        if self.state.current_player.is_none() {
            self.state.phase = Phase::WorkPhaseComplete;
        } else {
            self.state.card_table.expire_occupation_lease(
                crate::occupation_sources::LeaseExpiry::WorkPhaseEnd {
                    event_id: self.state.round_context.work_id,
                },
            );
        }
    }
}
