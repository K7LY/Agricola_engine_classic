//! A round-start choice grants this round's late placement policy and guest.
use crate::occupation_sources::RuleSource;
use crate::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LateSleepDecision {
    pub source: RuleSource,
    pub sleep: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LateSleepObservation {
    pub player: usize,
    pub source: RuleSource,
}
impl Game {
    pub(crate) fn sleeps_late(&self, player: usize) -> bool {
        self.state
            .round_context
            .late_sleep
            .iter()
            .any(|d| d.source.user() == player && d.sleep)
    }
    pub(crate) fn late_group_member(&self, player: usize) -> bool {
        self.sleeps_late(player)
            || self
                .neutrality_source(self.state.round)
                .is_some_and(|s| s.owner == player)
    }
    pub(crate) fn late_group_ready(&self) -> bool {
        (0..PLAYER_COUNT).any(|p| self.late_group_member(p))
            && !(0..PLAYER_COUNT)
                .filter(|&p| !self.late_group_member(p))
                .any(|p| self.undelayed_work_turn_opportunity(p))
    }
    pub(crate) fn late_placement_waits(&self, player: usize) -> bool {
        self.late_group_member(player)
            && (0..PLAYER_COUNT)
                .filter(|&p| !self.late_group_member(p))
                .any(|p| self.undelayed_work_turn_opportunity(p))
    }
    pub(crate) fn queue_late_sleep_choices(
        &mut self,
        queue: &mut std::collections::VecDeque<LifecycleStep>,
        round: &OperationRef,
    ) -> Result<(), RuleError> {
        for offset in 0..PLAYER_COUNT {
            let player = (self.state.round_starting_player + offset) % PLAYER_COUNT;
            let Some(source) = self
                .state
                .card_table
                .rule_source(player, CardId::LateSleeper)
            else {
                continue;
            };
            let operation = self.operation("late-sleep-choice", Some(round.event_id))?;
            queue.push_back(LifecycleStep::new(
                Phase::RoundStart,
                self.state.round,
                &operation,
                None,
                Some(player),
                rounds::LifecycleEffect::AwaitLateSleep { source },
            ));
        }
        Ok(())
    }
    pub fn late_sleep_observation(&self) -> Option<LateSleepObservation> {
        let rounds::LifecycleEffect::AwaitLateSleep { source } =
            self.state.lifecycle.front()?.effect
        else {
            return None;
        };
        self.state
            .card_table
            .rule_source_live(source)
            .then_some(LateSleepObservation {
                player: source.user(),
                source,
            })
    }
    pub(crate) fn choose_late_sleep(
        &mut self,
        player: usize,
        source: RuleSource,
        sleep: bool,
    ) -> Result<(), RuleError> {
        if self.late_sleep_observation() != Some(LateSleepObservation { player, source }) {
            return Err(RuleError::InvalidDecision(
                "late sleep is only chosen at its live round-start announcement".into(),
            ));
        }
        self.begin_attempt(player);
        let mut step = self
            .state
            .lifecycle
            .pop_front()
            .expect("quoted late-sleep choice");
        self.state
            .round_context
            .late_sleep
            .push(LateSleepDecision { source, sleep });
        step.event.result = Some(LifecycleResult::LateSleepDecision { source, sleep });
        let choice_operation = step.event.operation.clone();
        self.state.lifecycle_trace.push(step.event);
        if sleep {
            let index = self.state.players[player].guest_workers.len();
            self.state.players[player]
                .guest_workers
                .push(worker_availability::GuestWorker {
                    timing: worker_availability::GuestPlacementTiming::RoundGranted { source },
                    use_decision: worker_availability::GuestUseDecision::Accepted,
                    round: self.state.round,
                    space: None,
                });
            let operation = self.operation("guest-create", Some(choice_operation.event_id))?;
            let mut event = LifecycleStep::new(
                Phase::RoundStart,
                self.state.round,
                &operation,
                None,
                Some(player),
                rounds::LifecycleEffect::None,
            )
            .event;
            event.result = Some(LifecycleResult::TemporaryGuestCreated {
                source,
                worker: WorkerIdentity::Guest {
                    index,
                    round: self.state.round,
                },
                returned_animal: None,
            });
            self.state.lifecycle_trace.push(event);
        }
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn round_guest_available(&self, player: usize, source: RuleSource) -> bool {
        self.state.round_context.late_sleep.iter().any(|d|d.source==source && d.source.user()==player && d.sleep)
            && !self.opportunist_final_action_taken(player)
            && !self.state.lifecycle_trace.iter().any(|e|e.round==self.state.round && matches!(e.result,Some(LifecycleResult::OptionalGuestTurnPassed{player:p}) if p==player))
    }
    pub(crate) fn only_optional_round_guests_remain(&self, player: usize) -> bool {
        let actor = &self.state.players[player];
        let mut available = actor
            .people()
            .into_iter()
            .filter(|&person| {
                self.base_person_availability(player, person)
                    .is_ok_and(|availability| availability.is_available())
            })
            .peekable();
        available.peek().is_some()
            && available.all(|person| {
                let WorkerRef::Guest { index } = person else {
                    return false;
                };
                match actor.guest_workers[index].timing {
                    worker_availability::GuestPlacementTiming::RoundGranted { source } => {
                        source.card() == CardId::LateSleeper
                    }
                    worker_availability::GuestPlacementTiming::CardGranted { source } => {
                        source.card() == CardId::Caregiver
                    }
                    _ => false,
                }
            })
    }
}
