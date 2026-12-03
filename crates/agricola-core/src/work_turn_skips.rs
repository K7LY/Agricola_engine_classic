//! A skipped turn changes scheduling, never the person's placement history.
use crate::occupation_sources::RuleSource;
use crate::rounds::LifecycleEffect;
use crate::*;

impl Game {
    pub(crate) fn owed_oyster_skip(&self, player: usize) -> Option<u64> {
        self.state
            .round_context
            .oyster_skip_awards
            .get(&player)?
            .last()
            .copied()
    }

    pub(crate) fn honor_oyster_skip(
        &mut self,
        player: usize,
        award_event_id: u64,
    ) -> Result<(), RuleError> {
        let awards = &mut self.state.round_context.oyster_skip_awards;
        let owed = awards
            .get_mut(&player)
            .filter(|owed| owed.last().copied() == Some(award_event_id))
            .ok_or_else(|| RuleError::InvalidDecision("missing oyster work-turn skip".into()))?;
        owed.pop();
        if owed.is_empty() {
            awards.remove(&player);
        }
        Ok(())
    }

    pub(crate) fn oyster_requires_skip_before(&self, player: usize, worker: WorkerRef) -> bool {
        matches!(worker, WorkerRef::Family { .. })
            && self.state.phase == Phase::Work
            && self.owed_oyster_skip(player).is_some()
            && (0..self.state.players[player].workers.len())
                .filter(|&index| {
                    self.person_availability(player, WorkerRef::Family { index })
                        .is_ok_and(|availability| availability.is_available())
                })
                .take(2)
                .count()
                == 1
    }

    pub(crate) fn can_skip_oyster_turn(&self, player: usize) -> bool {
        self.state.phase == Phase::Work
            && self.state.current_player == Some(player)
            && self.state.pending.is_none()
            && self.state.lifecycle.is_empty()
            && self.active_work_movement_window().is_none()
            && self.owed_oyster_skip(player).is_some()
            && self.has_available_family(player)
    }

    pub(crate) fn skip_oyster_turn(&mut self, player: usize) -> Result<(), RuleError> {
        check_player(player)?;
        let award_event_id = self
            .owed_oyster_skip(player)
            .filter(|_| self.can_skip_oyster_turn(player))
            .ok_or_else(|| {
                RuleError::InvalidDecision("oyster work-turn skip is unavailable".into())
            })?;
        self.begin_attempt(player);
        let turn = self.operation("work-turn", None)?;
        self.state.card_table.bind_occupation_lease_turn(
            self.state.round_context.work_id,
            player,
            turn.event_id,
        );
        let operation = self.operation("work-turn-skip", Some(turn.event_id))?;
        Self::queue_operation(
            &mut self.state.lifecycle,
            Phase::Work,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::HonorOysterSkip {
                player,
                award_event_id,
            },
        );
        self.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Work,
            self.state.round,
            &turn,
            None,
            Some(player),
            LifecycleEffect::EndSkippedWorkTurn { player },
        ));
        Ok(())
    }

    fn due_docker_work_deferral(&self, player: usize) -> Option<RuleSource> {
        let mut first_turn_elapsed = self.has_placed_person_this_round(player);
        for event in self
            .state
            .lifecycle_trace
            .iter()
            .rev()
            .take_while(|event| event.round == self.state.round)
        {
            if event.actor != Some(player) || event.boundary.is_some() {
                continue;
            }
            match &event.result {
                Some(LifecycleResult::DockerTurnSkipped { .. }) => return None,
                Some(LifecycleResult::WorkTurnSkipped { .. }) => first_turn_elapsed = true,
                Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                    if source.card() == CardId::Docker
                        && source.trigger_event_id == self.state.round_context.work_id =>
                {
                    let next_is_second =
                        matches!(goods.keys().next(), Some(Good::Wood | Good::Clay));
                    return (next_is_second == first_turn_elapsed).then_some(source.source);
                }
                _ => {}
            }
        }
        None
    }

    pub(crate) fn resolve_docker_work_deferrals(&mut self) -> Result<(), RuleError> {
        if self.state.phase != Phase::Work
            || self.state.pending.is_some()
            || !self.state.lifecycle.is_empty()
            || !self.state.timing_frames.is_empty()
            || self.active_work_movement_window().is_some()
        {
            return Ok(());
        }
        while let Some(player) = self.state.current_player {
            let Some(source) = self.due_docker_work_deferral(player) else {
                break;
            };
            let operation =
                self.operation("work-turn-skip", Some(self.state.round_context.work_id))?;
            self.state.lifecycle_trace.push(rounds::LifecycleEvent {
                action_cause: None,
                operation,
                boundary: None,
                round: self.state.round,
                actor: Some(player),
                subject: None,
                result: Some(LifecycleResult::DockerTurnSkipped { source }),
            });
            self.handoff_person_turn(player);
        }
        Ok(())
    }

    fn skip_turn_source(&self, player: usize) -> Option<RuleSource> {
        self.state
            .card_table
            .rule_cards(player)
            .ok()?
            .into_iter()
            .find_map(|card| {
                cards::card(card)
                    .is_ok_and(|definition| {
                        definition
                            .modifiers
                            .contains(&cards::Modifier::SkipWorkTurn)
                    })
                    .then(|| self.state.card_table.rule_source(player, card))
                    .flatten()
            })
    }

    fn skip_turn_eligible(&self, player: usize, source: RuleSource) -> bool {
        self.state.phase == Phase::Work
            && self.state.current_player == Some(player)
            && self.state.pending.is_none()
            && self.active_work_movement_window().is_none()
            && self.skip_turn_source(player) == Some(source)
            && (self.has_committed_temporary_guest(player)
                || self.state.players[player]
                    .people()
                    .into_iter()
                    .any(|person| {
                        self.person_availability(player, person)
                            .is_ok_and(|a| a.is_available())
                            && self.early_work_worker_allowed(player, person)
                    }))
            && (0..PLAYER_COUNT).any(|other| other != player && self.has_qualified_person(other))
            && source.user() == player
            && self.state.card_table.rule_source_live(source)
            && !self.source_used_in_round(source.use_key())
    }

    pub(crate) fn skip_work_turn_choices(&self, player: usize) -> Vec<Command> {
        if !self.state.lifecycle.is_empty() {
            return vec![];
        }
        let Some(source) = self
            .skip_turn_source(player)
            .filter(|source| self.skip_turn_eligible(player, *source))
        else {
            return vec![];
        };
        [Good::Food, Good::Wood]
            .into_iter()
            .map(|good| Command::SkipWorkTurn {
                player,
                source,
                good,
            })
            .collect()
    }

    pub(crate) fn skip_work_turn(
        &mut self,
        player: usize,
        source: RuleSource,
        good: Good,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if !self.state.lifecycle.is_empty()
            || !self.skip_turn_eligible(player, source)
            || !matches!(good, Good::Food | Good::Wood)
        {
            return Err(RuleError::InvalidDecision(
                "work-turn skip is unavailable".into(),
            ));
        }
        self.begin_attempt(player);
        let turn = self.operation("work-turn", None)?;
        self.state.card_table.bind_occupation_lease_turn(
            self.state.round_context.work_id,
            player,
            turn.event_id,
        );
        let operation = self.operation("work-turn-skip", Some(turn.event_id))?;
        Self::queue_operation(
            &mut self.state.lifecycle,
            Phase::Work,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::SkipWorkTurn {
                player,
                source,
                good,
            },
        );
        self.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Work,
            self.state.round,
            &turn,
            None,
            Some(player),
            LifecycleEffect::EndSkippedWorkTurn { player },
        ));
        Ok(())
    }

    pub(crate) fn resolve_work_turn_skip(
        &mut self,
        player: usize,
        source: RuleSource,
        good: Good,
        operation: &OperationRef,
    ) -> Result<LifecycleResult, RuleError> {
        if !self.skip_turn_eligible(player, source) || !matches!(good, Good::Food | Good::Wood) {
            return Err(RuleError::InvalidDecision(
                "work-turn skip source or permission changed".into(),
            ));
        }
        let receive = self.operation("goods-receive", Some(operation.event_id))?;
        let bundle_id = self.allocate_id()?;
        let goods = goods(&[(good, 1)]);
        let mut steps = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut steps,
            Phase::Work,
            self.state.round,
            &receive,
            Some(player),
            LifecycleEffect::ReceiveWorkTurnSkip {
                player,
                bundle_id,
                source,
                skip_event_id: operation.event_id,
                good,
            },
        );
        for step in &mut steps {
            step.event.subject = Some(LifecycleSubject::WorkTurnSkipReceipt {
                bundle_id,
                source,
                skip_event_id: operation.event_id,
                goods: goods.clone(),
            });
        }
        self.record_source_use(source.use_key(), operation.parent_event_id)?;
        if let Some(award_event_id) = self.owed_oyster_skip(player) {
            self.honor_oyster_skip(player, award_event_id)?;
            let fulfilled = self.operation("work-turn-skip", Some(operation.event_id))?;
            self.state.lifecycle_trace.push(LifecycleEvent {
                action_cause: None,
                operation: fulfilled,
                boundary: None,
                round: self.state.round,
                actor: Some(player),
                subject: None,
                result: Some(LifecycleResult::OysterEaterSkip { award_event_id }),
            });
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(LifecycleResult::WorkTurnSkipped { source, good })
    }

    pub(crate) fn receive_work_turn_skip(
        &mut self,
        player: usize,
        source: RuleSource,
        skip_event_id: u64,
        good: Good,
        operation: &OperationRef,
    ) -> Result<Inventory, RuleError> {
        check_player(player)?;
        let successful_skip = self.state.lifecycle_trace.iter().any(|event| {
            event.operation.event_id == skip_event_id
                && event.operation.target == "work-turn-skip"
                && event.boundary.is_none()
                && event.actor == Some(player)
                && event.round == self.state.round
                && self.source_used_in_turn(source.use_key(), event.operation.parent_event_id)
                && matches!(event.result,
                    Some(LifecycleResult::WorkTurnSkipped { source: used, good: earned })
                        if used == source && earned == good)
        });
        let already_received = self.state.lifecycle_trace.iter().any(|event| {
            event.boundary.is_none()
                && matches!(event.result,
                    Some(LifecycleResult::WorkTurnSkipReceipt { skip_event_id: used, .. })
                        if used == skip_event_id)
        });
        if self.state.phase != Phase::Work
            || !matches!(good, Good::Food | Good::Wood)
            || source.user() != player
            || !self.state.card_table.rule_source_live(source)
            || operation.target != "goods-receive"
            || operation.parent_event_id != Some(skip_event_id)
            || !successful_skip
            || already_received
        {
            return Err(RuleError::InvalidDecision(
                "skipped turn receipt lost its source or successful operation".into(),
            ));
        }
        let goods = goods(&[(good, 1)]);
        crate::shared_conversions::checked_receive(
            &mut self.state.players[player].inventory,
            &goods,
        )?;
        Ok(goods)
    }
}
