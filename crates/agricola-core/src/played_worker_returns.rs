//! Returning the acting family preserves its completed placement and turn.
use crate::card_table::CardPlayHistory;
use crate::rounds::LifecycleEffect;
use crate::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayedWorkerReturn {
    pub source: CardPlayHistory,
    pub worker: WorkerRef,
    pub space: String,
    pub work_turn_event_id: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FamilyAbsence {
    Retired {
        source: CardPlayHistory,
    },
    BackyardSupply {
        source: CardPlayHistory,
    },
    Traveling {
        source: CardPlayHistory,
        return_round: u8,
    },
}

impl Game {
    fn playing_family_return(
        &self,
        source: CardPlayHistory,
        pending: &Pending,
    ) -> Option<PlayedWorkerReturn> {
        if !matches!(source.card, CardId::Bagpiper | CardId::Discoverer)
            || pending.player != source.owner
            || pending.card_event_id != Some(source.event_id)
            || pending.card_play.as_ref()?.card() != source.card
        {
            return None;
        }
        let pending = if source.card == CardId::Discoverer {
            pending.worker_action()?
        } else {
            if pending.granted_action.is_some()
                || !(matches!(
                    pending.space.as_str(),
                    "occupation" | "p5_occupation_or_family_growth"
                ) && self.state.spaces.iter().any(|space| {
                    space.id == pending.space
                        && space.source == action_spaces::ActionSpaceSource::Board
                }) || self
                    .additional_space_occupation_fee(&pending.space)
                    .is_some())
            {
                return None;
            }
            pending
        };
        if pending.player != source.owner
            || pending.action_cause()
                != Some(ActionUseCause {
                    player: source.owner,
                    work_turn_event_id: pending.work_turn_event_id,
                    action_event_id: pending.action_event_id,
                })
        {
            return None;
        }
        let worker = pending
            .action_use
            .placement
            .map(|placement| placement.worker)
            .or_else(|| {
                pending.action_use.movement.as_ref().and_then(|movement| {
                    self.resolve_worker_identity(source.owner, movement.worker.identity())
                })
            })?;
        if !matches!(worker, WorkerRef::Family { .. }) || pending.worker != worker {
            return None;
        }
        let trace = &self.state.trace[self.state.round_context.work_trace_start..];
        let actual_person = if let Some(placement) = pending.action_use.placement {
            trace.iter().any(|event| {
                event.stage == Stage::WorkerPlaceBody
                    && event.actor == source.owner
                    && event.work_turn.event_id == pending.work_turn_event_id
                    && event.space == pending.space
                    && event.operation.as_ref().is_some_and(|operation| {
                        operation.target == "worker-place"
                            && operation.event_id == pending.worker_event_id
                    })
            }) && trace.iter().any(|event| {
                event.actor == source.owner
                    && event.space == pending.space
                    && event.work_turn.event_id == pending.work_turn_event_id
                    && event.operation.as_ref().is_some_and(|operation| {
                        operation.target == "action-use"
                            && operation.event_id == pending.action_event_id
                    })
                    && event
                        .action_use
                        .as_ref()
                        .is_some_and(|action| action.placement == Some(placement))
            })
        } else {
            trace.iter().any(|event| {
                event.stage == Stage::WorkerMoveBody
                    && event.actor == source.owner
                    && event.space == pending.space
                    && event.work_turn.event_id == pending.work_turn_event_id
                    && event.operation.as_ref().is_some_and(|operation| {
                        operation.target == "worker-move"
                            && operation.event_id == pending.worker_event_id
                    })
                    && event
                        .action_use
                        .as_ref()
                        .is_some_and(|action| action.movement == pending.action_use.movement)
            })
        };
        actual_person.then(|| PlayedWorkerReturn {
            source,
            worker,
            space: pending.space.clone(),
            work_turn_event_id: pending.work_turn_event_id,
        })
    }

    pub(crate) fn queue_playing_family_return(
        &mut self,
        source: CardPlayHistory,
        pending: &Pending,
    ) -> Result<(), RuleError> {
        let Some(returned) = self.playing_family_return(source, pending) else {
            return Ok(());
        };
        self.queue_played_worker_return(returned, pending.action_cause())
    }

    pub(crate) fn closing_renovation_return(
        &self,
        owner: usize,
        trigger: &OperationRef,
    ) -> Option<PlayedWorkerReturn> {
        let active = self
            .state
            .card_table
            .physical_rule_source(owner, CardId::SlapdashRenovation)?;
        let source = self.state.card_table.successful_plays().find(|play| {
            play.owner == owner
                && play.card == active.card
                && play.event_id == active.activation_event_id
        })?;
        let pending = self.state.pending.as_ref()?;
        let placement = pending.action_use.placement?;
        if pending.player != owner
            || pending.stage != Stage::Handoff
            || !matches!(
                pending.completion,
                PendingCompletion::WorkHandoff | PendingCompletion::PersonPairSecond { .. }
            )
            || pending.action_operation() != *trigger
            // The first use of a Golem action must leave its worker in place for the repeat.
            || pending
                .golem_repeat
                .is_some_and(|repeat| repeat.stage == golem::RepeatStage::First)
            || !matches!(
                pending.space.as_str(),
                "renovate_then_improvement" | "renovate_then_fences"
            )
            || !matches!(pending.worker, WorkerRef::Family { .. })
            || placement.worker != pending.worker
            || self.state.players[source.owner]
                .person_location(placement.worker)
                .and_then(|location| location.as_deref())
                != Some(pending.space.as_str())
        {
            return None;
        }
        let placed = self.state.trace[self.state.round_context.work_trace_start..]
            .iter()
            .rev()
            .any(|entry| {
                entry.stage == Stage::WorkerPlaceBody
                    && entry.actor == source.owner
                    && entry.space == pending.space
                    && entry.work_turn.event_id == pending.work_turn_event_id
                    && entry.operation.as_ref().is_some_and(|operation| {
                        operation.target == "worker-place"
                            && operation.event_id == pending.worker_event_id
                            && operation.parent_event_id == Some(pending.work_turn_event_id)
                    })
                    && entry
                        .action_use
                        .as_ref()
                        .is_some_and(|action| action.placement == Some(placement))
            });
        placed.then(|| PlayedWorkerReturn {
            source,
            worker: placement.worker,
            space: pending.space.clone(),
            work_turn_event_id: pending.work_turn_event_id,
        })
    }

    pub(crate) fn queue_played_worker_return(
        &mut self,
        returned: PlayedWorkerReturn,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let source = returned.source;
        let traveling = source.card == CardId::Discoverer;
        let target = if traveling {
            "worker-travel"
        } else {
            "worker-return"
        };
        let operation = self.operation(target, Some(source.event_id))?;
        let mut steps = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(source.owner),
            if traveling {
                LifecycleEffect::SendDiscovererWorker {
                    traveler: returned.clone(),
                }
            } else {
                LifecycleEffect::ReturnPlayingWorker {
                    returned: returned.clone(),
                }
            },
        );
        for step in &mut steps {
            step.event.action_cause = cause;
            if !traveling {
                step.event.subject = Some(LifecycleSubject::PlayingWorkerReturn {
                    returned: returned.clone(),
                });
            }
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }

    pub(crate) fn return_playing_worker(
        &mut self,
        returned: &PlayedWorkerReturn,
    ) -> Result<(), RuleError> {
        let source = returned.source;
        let active = self
            .state
            .card_table
            .active_owned(source.owner)
            .is_ok_and(|owned| {
                owned.contains(&source.card)
                    && self
                        .state
                        .card_table
                        .successful_plays()
                        .any(|play| play == source)
                    && self
                        .state
                        .card_table
                        .activation(source.card)
                        .is_some_and(|activation| {
                            activation.event_id == source.event_id
                                && activation.round == source.round
                        })
            });
        let actual_play = match source.card {
            CardId::Bagpiper | CardId::Discoverer => {
                std::iter::successors(self.state.pending.as_ref(), |action| {
                    action.suspended_pending.as_deref()
                })
                .any(|action| {
                    action.card_event_id == Some(source.event_id)
                        && action
                            .card_result
                            .as_ref()
                            .is_some_and(|result| result.card == source.card)
                        && self.playing_family_return(source, action).as_ref() == Some(returned)
                })
            }
            CardId::SlapdashRenovation => {
                self.state
                    .pending
                    .as_ref()
                    .and_then(|pending| {
                        let trigger = pending.action_operation();
                        self.slapdash_return_in_flight(source, &trigger)
                            .then_some(())?;
                        self.closing_renovation_return(source.owner, &trigger)
                    })
                    .as_ref()
                    == Some(returned)
            }
            _ => false,
        };
        if !active
            || !actual_play
            || self
                .state
                .players
                .get(source.owner)
                .and_then(|player| player.person_location(returned.worker))
                .is_none_or(|location| location.as_deref() != Some(returned.space.as_str()))
        {
            return Err(RuleError::InvalidDecision(
                "playing family return source or position changed".into(),
            ));
        }
        *self.state.players[source.owner]
            .person_location_mut(returned.worker)
            .expect("validated acting family") = None;
        Ok(())
    }

    pub(crate) fn send_discoverer_worker(
        &mut self,
        traveler: &PlayedWorkerReturn,
    ) -> Result<u8, RuleError> {
        let source = traveler.source;
        let WorkerRef::Family { index } = traveler.worker else {
            return Err(RuleError::InvalidDecision(
                "only a family member can travel".into(),
            ));
        };
        if source.card != CardId::Discoverer || source.round != self.state.round {
            return Err(RuleError::InvalidDecision(
                "family travel source changed".into(),
            ));
        }
        self.return_playing_worker(traveler)?;
        let return_round = source.round + 3;
        self.state.players[source.owner].family_absences.insert(
            index,
            FamilyAbsence::Traveling {
                source,
                return_round,
            },
        );
        Ok(return_round)
    }

    pub(crate) fn validate_family_absences(&self, player: usize) -> Result<(), RuleError> {
        let actor = &self.state.players[player];
        for (&index, absence) in &actor.family_absences {
            let (source, qualified) = match *absence {
                FamilyAbsence::Traveling {
                    source,
                    return_round,
                } => (
                    source,
                    source.card == CardId::Discoverer
                        && source.round.checked_add(3) == Some(return_round)
                        && return_round >= self.state.round,
                ),
                FamilyAbsence::Retired { source } => (
                    source,
                    matches!(source.card, CardId::Matchmaker | CardId::Cypress)
                        && source.round <= self.state.round,
                ),
                FamilyAbsence::BackyardSupply { source } => (
                    source,
                    source.card == CardId::Backyard && source.round <= self.state.round,
                ),
            };
            if !matches!(actor.workers.get(index), Some(None))
                || actor.newborns.contains(&index)
                || !qualified
                || source.owner != player
                || !self
                    .state
                    .card_table
                    .successful_plays()
                    .any(|played| played == source)
            {
                return Err(RuleError::InvalidSnapshot(
                    "family absence does not match a committed card play".into(),
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn queue_discoverer_returns(
        &mut self,
        queue: &mut std::collections::VecDeque<rounds::LifecycleStep>,
        round: &OperationRef,
    ) -> Result<(), RuleError> {
        let mut returns = Vec::new();
        for offset in 0..PLAYER_COUNT {
            let player = (self.state.round_starting_player + offset) % PLAYER_COUNT;
            for (&worker, &absence) in &self.state.players[player].family_absences {
                if let FamilyAbsence::Traveling {
                    source,
                    return_round,
                } = absence
                    && return_round == self.state.round
                {
                    returns.push((source, worker));
                }
            }
        }
        for (source, worker) in returns {
            let arrival = self.operation("worker-return", Some(round.event_id))?;
            Self::queue_operation(
                queue,
                Phase::RoundStart,
                self.state.round,
                &arrival,
                Some(source.owner),
                LifecycleEffect::ReturnDiscovererWorker { source, worker },
            );
        }
        Ok(())
    }

    pub(crate) fn return_discoverer_worker(
        &mut self,
        source: CardPlayHistory,
        worker: usize,
        operation: &OperationRef,
    ) -> Result<(), RuleError> {
        let presence = self.state.players[source.owner]
            .family_absences
            .get(&worker);
        if presence
            != Some(&FamilyAbsence::Traveling {
                source,
                return_round: self.state.round,
            })
            || !self
                .state
                .card_table
                .successful_plays()
                .any(|played| played == source)
        {
            return Err(RuleError::InvalidDecision(
                "family traveler is not due to return".into(),
            ));
        }
        self.state.players[source.owner]
            .family_absences
            .remove(&worker);
        self.queue_card_receipts(
            source.card,
            source.event_id,
            operation.event_id,
            vec![(
                source.owner,
                goods(&[(Good::Food, 2), (Good::Vegetable, 1)]),
            )],
            None,
        )?;
        let points = self.operation("card-points", Some(operation.event_id))?;
        self.state.lifecycle.push_front(rounds::LifecycleStep::new(
            Phase::RoundStart,
            self.state.round,
            &points,
            None,
            Some(source.owner),
            LifecycleEffect::AwardCardPoints {
                source,
                bonus_points: 1,
            },
        ));
        Ok(())
    }

    pub(crate) fn queue_matchmaker_retirements(
        &mut self,
        queue: &mut std::collections::VecDeque<rounds::LifecycleStep>,
        home: &OperationRef,
    ) -> Result<(), RuleError> {
        let plays: Vec<_> = self
            .state
            .card_table
            .successful_plays()
            .filter(|source| source.card == CardId::Matchmaker && source.round == self.state.round)
            .collect();
        for source in plays {
            let retirement = self.operation("family-retirement", Some(home.event_id))?;
            queue.push_back(rounds::LifecycleStep::new(
                Phase::ReturnHome,
                self.state.round,
                &retirement,
                None,
                Some(source.owner),
                LifecycleEffect::OfferMatchmakerRetirement { source },
            ));
        }
        Ok(())
    }

    pub(crate) fn offer_matchmaker_retirement(
        &mut self,
        source: CardPlayHistory,
        operation: &OperationRef,
    ) {
        let actor = &self.state.players[source.owner];
        let options: Vec<_> = (0..actor.workers.len())
            .filter(|&worker| actor.family_present(worker))
            .map(|worker| ImmediateCardOption::RetireFamily { worker })
            .collect();
        if !options.is_empty() {
            self.queue_immediate_card_choice(
                source.owner,
                source.card,
                source.event_id,
                options,
                operation.event_id,
                None,
            );
        }
    }

    pub(crate) fn retire_matchmaker_family(
        &mut self,
        player: usize,
        worker: usize,
        activation_event_id: u64,
    ) -> Result<(), RuleError> {
        let source = self
            .state
            .card_table
            .successful_plays()
            .find(|play| {
                play.card == CardId::Matchmaker
                    && play.owner == player
                    && play.event_id == activation_event_id
                    && play.round == self.state.round
            })
            .ok_or_else(|| RuleError::InvalidDecision("retirement lost its card play".into()))?;
        let actor = &mut self.state.players[player];
        if self.state.phase != Phase::ReturnHome
            || !actor.family_present(worker)
            || actor
                .family_absences
                .values()
                .any(|absence| *absence == FamilyAbsence::Retired { source })
        {
            return Err(RuleError::InvalidDecision(
                "the retirement no longer has a qualifying family member".into(),
            ));
        }
        actor.workers[worker] = None;
        actor.newborns.remove(&worker);
        actor
            .family_absences
            .insert(worker, FamilyAbsence::Retired { source });
        Ok(())
    }

    pub(crate) fn returned_during_current_turn(
        &self,
        player: usize,
        worker: WorkerRef,
    ) -> Option<CardPlayHistory> {
        self.state.lifecycle_trace.iter().rev().find_map(|event| {
            let Some(LifecycleResult::PlayingWorkerReturn { returned }) = &event.result else {
                return None;
            };
            if event.boundary.is_some() || event.round != self.state.round
                || returned.source.owner != player || returned.worker != worker
            {
                return None;
            }
            let mut pending = self.state.pending.as_ref();
            while let Some(action) = pending {
                if action.player == player
                    && (action.work_turn_event_id == returned.work_turn_event_id
                        || matches!(action.completion, PendingCompletion::PersonPairSecond { first_work_turn_event_id, .. }
                            if first_work_turn_event_id == returned.work_turn_event_id))
                {
                    return Some(returned.source);
                }
                pending = action.suspended_pending.as_deref();
            }
            self.state.lifecycle.iter().any(|step| {
                matches!(step.effect, LifecycleEffect::EndCardWorkTurn {
                    source,
                    completion: PendingCompletion::PersonPairSecond { first_work_turn_event_id, .. },
                } if source.user() == player && first_work_turn_event_id == returned.work_turn_event_id)
            }).then_some(returned.source)
        })
    }

    pub(crate) fn worked_people_at_end(&self, player: usize) -> u32 {
        let actor = &self.state.players[player];
        let trace = &self.state.trace[self.state.round_context.work_trace_start..];
        let admissions: BTreeMap<_, _> = trace
            .iter()
            .filter(|event| event.actor == player)
            .filter_map(|event| {
                let admission = event.family.as_ref()?.reed_hut_admission.as_ref()?;
                admission.space_before.as_ref()?;
                Some((admission.family_worker, admission.activation_event_id))
            })
            .collect();
        let mut worked = Vec::new();
        for person in actor.people() {
            if !actor
                .person_location(person)
                .is_some_and(|location| location.is_some())
                || matches!(person, WorkerRef::Guest { index } if !actor.guest_workers[index].is_active_in_round(self.state.round))
            {
                continue;
            }
            let identity = match person {
                WorkerRef::Family { index } if actor.newborns.contains(&index) => admissions
                    .get(&index)
                    .map(|&activation_event_id| WorkerIdentity::ReedHut {
                        activation_event_id,
                    }),
                _ => self.worker_identity(player, person),
            };
            if let Some(identity) = identity
                && !worked.contains(&identity)
            {
                worked.push(identity);
            }
        }
        for event in &self.state.lifecycle_trace {
            if event.round != self.state.round || event.boundary.is_some() {
                continue;
            }
            let identity = match &event.result {
                Some(
                    LifecycleResult::PlayingWorkerReturn { returned }
                    | LifecycleResult::DiscovererDeparture {
                        traveler: returned, ..
                    },
                ) if returned.source.owner == player => {
                    self.worker_identity(player, returned.worker)
                }
                Some(LifecycleResult::FamilyMemberRemoved { removed })
                    if removed.source.owner == player =>
                {
                    Some(WorkerIdentity::Family {
                        index: removed.worker,
                    })
                }
                Some(LifecycleResult::MovedToBothy { source, person })
                    if source.source.user() == player =>
                {
                    Some(*person)
                }
                Some(LifecycleResult::CardWorkerPlacement { source, person, .. })
                    if source.user() == player && source.card() != CardId::Chef =>
                {
                    Some(*person)
                }
                _ => None,
            };
            if let Some(identity) = identity
                && !matches!(identity, WorkerIdentity::Guest { round, .. } if round != self.state.round)
                && !worked.contains(&identity)
            {
                worked.push(identity);
            }
        }
        worked.len() as u32
    }
}
