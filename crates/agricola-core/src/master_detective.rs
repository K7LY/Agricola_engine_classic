//! A temporary public round reveal and the original acting person's immediate move.
use crate::action_spaces::CardActionSpaceRef;
use crate::rounds::LifecycleEffect;
use crate::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DetectiveReveal {
    pub source: CardActionSpaceRef,
    pub space: String,
    pub hide_when_done: bool,
}

impl Game {
    pub(crate) fn queue_detective_reveal(
        &mut self,
        source: CardActionSpaceRef,
    ) -> Result<(), RuleError> {
        let operation = self.operation("round-card-reveal", Some(source.activation_event_id))?;
        self.state.lifecycle.push_front(rounds::LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &operation,
            None,
            Some(source.owner),
            LifecycleEffect::RevealDetectiveRound { source },
        ));
        Ok(())
    }

    fn detective_origin(
        &self,
        parent: &Pending,
        source: CardActionSpaceRef,
    ) -> Option<(WorkerRef, String, u64)> {
        let root = parent.worker_action()?;
        if self.state.phase != Phase::Work || root.player != source.owner {
            return None;
        }
        let from = self.state.players[root.player]
            .person_location(root.worker)?
            .as_ref()?;
        Some((root.worker, from.clone(), root.work_turn_event_id))
    }

    fn detective_action_possible(
        &self,
        player: usize,
        worker: WorkerRef,
        space: &ActionSpace,
    ) -> bool {
        space.implementation.usable()
            && !self.caregiver_restricts_space(player, worker, &space.id)
            && self.space_occupants(&space.id).is_empty()
            && !self.claimed_space_used(player, &space.id)
            && self.action_space_fee(player, &space.id).is_ok()
            && (self.printed_space_action_available(player, worker, &space.id)
                || self.marked_space_bake_available(player, &space.id))
    }

    pub(crate) fn reveal_detective_round(
        &mut self,
        source: CardActionSpaceRef,
    ) -> Result<rounds::LifecycleResult, RuleError> {
        let player = source.owner;
        let parent = self
            .state
            .pending
            .as_ref()
            .filter(|parent| {
                parent.player == player
                    && parent.card_event_id == Some(source.activation_event_id)
                    && parent
                        .card_result
                        .as_ref()
                        .is_some_and(|result| result.card == CardId::MasterDetective)
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("Master Detective lost its card play".into())
            })?;
        if source.card != CardId::MasterDetective
            || self.state.round_context.detective_reveal.is_some()
        {
            return Err(RuleError::InvalidDecision(
                "unexpected Detective reveal".into(),
            ));
        }
        self.validate_owned_action_source(source)?;
        let destination = self
            .round_order
            .get(usize::from(self.state.round) + 2)
            .ok_or_else(|| RuleError::InvalidDecision("no round card three rounds ahead".into()))?
            .clone();
        let origin = self.detective_origin(parent, source);
        let already_open = self
            .state
            .spaces
            .iter()
            .any(|space| space.id == destination);
        if let Some(space) = self
            .state
            .spaces
            .iter_mut()
            .find(|space| space.id == destination)
        {
            add_goods(&mut space.accumulation, &space.refill);
        } else {
            let mut space = round_space(&destination);
            space.accumulation.clone_from(&space.refill);
            self.state.spaces.push(space);
            self.undo = None;
        }
        self.state.round_context.detective_reveal = Some(DetectiveReveal {
            source,
            space: destination.clone(),
            hide_when_done: !already_open,
        });
        let Some((worker, _, turn_event_id)) = origin else {
            return Ok(rounds::LifecycleResult::Reveal { space: destination });
        };
        let space = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == destination)
            .expect("Detective destination was revealed")
            .clone();
        if !self.detective_action_possible(player, worker, &space) {
            *self.state.players[player]
                .person_location_mut(worker)
                .expect("acting person") = Some(destination.clone());
            return Ok(rounds::LifecycleResult::Reveal { space: destination });
        }
        let fee = self.action_space_fee(player, &destination)?;
        let parent = self.state.pending.take().expect("qualified Detective play");
        let suspended = std::mem::take(&mut self.state.lifecycle);
        self.begin_person_action(
            player,
            worker,
            space,
            None,
            fee,
            PendingCompletion::DetectiveRoundMove {
                source,
                turn_event_id,
            },
        )?;
        let child = self
            .state
            .pending
            .as_mut()
            .expect("started Detective action");
        child.suspended_pending = Some(Box::new(parent));
        child.suspended_lifecycle = suspended;
        Ok(rounds::LifecycleResult::Reveal { space: destination })
    }

    pub(crate) fn move_detective_body(
        &mut self,
        pending: &mut Pending,
        source: CardActionSpaceRef,
    ) -> Result<(), RuleError> {
        let from = pending
            .suspended_pending
            .as_ref()
            .and_then(|parent| self.detective_origin(parent, source))
            .filter(|(worker, _, turn)| {
                *worker == pending.worker && *turn == pending.work_turn_event_id
            })
            .map(|(_, from, _)| from)
            .ok_or_else(|| {
                RuleError::InvalidDecision("Master Detective lost the acting person".into())
            })?;
        self.validate_owned_action_source(source)?;
        let space = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == pending.space)
            .filter(|space| {
                self.state
                    .round_context
                    .detective_reveal
                    .as_ref()
                    .is_some_and(|reveal| reveal.source == source && reveal.space == space.id)
            })
            .filter(|space| self.detective_action_possible(pending.player, pending.worker, space))
            .ok_or_else(|| RuleError::NoLegalAction(pending.space.clone()))?;
        if self.action_space_fee(pending.player, &space.id)? != pending.action_space_fee {
            return Err(RuleError::InvalidDecision(
                "Master Detective action payment changed".into(),
            ));
        }
        let person = self
            .worker_identity(pending.player, pending.worker)
            .expect("validated acting person");
        *self.state.players[pending.player]
            .person_location_mut(pending.worker)
            .expect("validated acting person") = Some(pending.space.clone());
        pending.action_use.movement = Some(work_movements::WorkerMovementFact {
            source: source.physical_rule_source(),
            work_phase_event_id: self.state.round_context.work_id,
            worker: work_movements::MovementPerson::new(person),
            from,
            to: pending.space.clone(),
        });
        Ok(())
    }

    pub(crate) fn hide_detective_round(&mut self) -> Option<String> {
        let reveal = self.state.round_context.detective_reveal.take()?;
        if reveal.hide_when_done {
            self.state.spaces.retain(|space| space.id != reveal.space);
            Some(reveal.space)
        } else {
            None
        }
    }
}
