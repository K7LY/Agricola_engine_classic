//! Crown Prince keeps the same family person throughout the before-work sequence.
use crate::occupation_sources::RuleSource;
use crate::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrownPrinceChoice {
    pub worker: usize,
    pub space: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CrownPrinceTour {
    source: RuleSource,
    frame_id: u64,
    worker: usize,
    work_turn_event_id: u64,
    visited: BTreeSet<String>,
    newborns: BTreeSet<usize>,
    pub(crate) finished: bool,
}

impl Game {
    pub(crate) fn crown_prince_work_finished(&self, player: usize) -> Option<RuleSource> {
        self.state
            .round_context
            .crown_prince
            .as_ref()
            .filter(|tour| tour.source.user() == player && tour.finished)
            .map(|tour| tour.source)
    }

    pub(crate) fn crown_prince_continues(&self, player: usize, frame_id: u64) -> bool {
        self.state
            .round_context
            .crown_prince
            .as_ref()
            .is_some_and(|tour| {
                tour.source.user() == player && tour.frame_id == frame_id && !tour.finished
            })
    }

    pub(crate) fn crown_prince_choices(&self, source: RuleSource) -> Vec<CrownPrinceChoice> {
        let player = source.user();
        if self.state.round != 14
            || self.state.phase != Phase::Work
            || source.card() != CardId::CrownPrince
            || !self.state.card_table.rule_source_live(source)
        {
            return vec![];
        }
        let tour = self.state.round_context.crown_prince.as_ref();
        let actor = &self.state.players[player];
        let workers = match tour {
            Some(tour)
                if tour.source == source
                    && !tour.finished
                    && actor.family_present(tour.worker)
                    && actor.workers[tour.worker]
                        .as_ref()
                        .is_some_and(|space| tour.visited.contains(space)) =>
            {
                vec![tour.worker]
            }
            None if !self.has_placed_person_this_round(self.state.round_starting_player) => (0
                ..actor.workers.len())
                .filter(|&index| {
                    self.require_available_person(player, WorkerRef::Family { index })
                        .is_ok()
                })
                .collect(),
            _ => return vec![],
        };
        self.round_order
            .iter()
            .skip(10)
            .take(4)
            .filter(|&space| tour.is_none_or(|tour| !tour.visited.contains(space)))
            .flat_map(|space| {
                workers
                    .iter()
                    .copied()
                    .filter(move |&worker| self.crown_prince_space_permitted(player, worker, space))
                    .map(move |worker| CrownPrinceChoice {
                        worker,
                        space: space.clone(),
                    })
            })
            .collect()
    }

    fn crown_prince_space_permitted(&self, player: usize, worker: usize, space: &str) -> bool {
        let person = WorkerRef::Family { index: worker };
        self.state.spaces.iter().any(|action| {
            action.id == space
                && action.implementation.usable()
                && (action.refill.is_empty()
                    || !action.accumulation.is_empty()
                    || self.marked_space_bake_available(player, space))
        }) && self.placement_permission(player, person, space).is_ok()
            && self.action_space_fee(player, space).is_ok()
            && (self.printed_space_action_available(player, person, space)
                || self.marked_space_bake_available(player, space))
    }

    pub(crate) fn begin_crown_prince_action(
        &mut self,
        source: RuleSource,
        frame_id: u64,
        key: BoundaryKey,
        choice: &CrownPrinceChoice,
    ) -> Result<(), RuleError> {
        let player = source.user();
        let worker = WorkerRef::Family {
            index: choice.worker,
        };
        let permission = self.placement_permission(player, worker, &choice.space)?;
        let fee = self.action_space_fee(player, &choice.space)?;
        let action = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == choice.space)
            .ok_or_else(|| RuleError::UnknownSpace(choice.space.clone()))?
            .clone();
        let turn = self
            .state
            .round_context
            .crown_prince
            .as_ref()
            .map(|tour| tour.work_turn_event_id);
        let moved_placement = turn
            .map(|turn| self.allocate_id().map(|movement| (turn, movement)))
            .transpose()?;
        self.begin_action_resolution(
            WorkerPlacement { player, worker },
            action,
            permission,
            fee,
            PendingCompletion::CrownPrinceAction {
                frame_id,
                key,
                source,
            },
            None,
            moved_placement,
        )?;
        let mut pending = self.state.pending.take().expect("Crown Prince action");
        if moved_placement.is_some() {
            pending.stage = Stage::WorkerMoveBody;
            self.queue_placement_stock_payment(&mut pending)?;
        } else {
            self.state.round_context.crown_prince = Some(CrownPrinceTour {
                source,
                frame_id,
                worker: choice.worker,
                work_turn_event_id: pending.work_turn_event_id,
                visited: BTreeSet::new(),
                newborns: BTreeSet::new(),
                finished: false,
            });
        }
        self.state.pending = Some(pending);
        self.refresh_lifecycle_state();
        Ok(())
    }

    pub(crate) fn move_crown_prince_body(
        &mut self,
        pending: &mut Pending,
        source: RuleSource,
    ) -> Result<(), RuleError> {
        let player = source.user();
        let tour = self
            .state
            .round_context
            .crown_prince
            .as_ref()
            .filter(|tour| tour.source == source && !tour.finished)
            .ok_or_else(|| RuleError::InvalidDecision("Crown Prince tour changed".into()))?;
        let from = self.state.players[player].workers[tour.worker]
            .as_ref()
            .filter(|space| tour.visited.contains(*space))
            .cloned()
            .ok_or_else(|| {
                RuleError::InvalidDecision("Crown Prince person left the tour".into())
            })?;
        if pending.player != player
            || pending.worker != (WorkerRef::Family { index: tour.worker })
            || pending.work_turn_event_id != tour.work_turn_event_id
            || tour.visited.contains(&pending.space)
        {
            return Err(RuleError::NoLegalAction(pending.space.clone()));
        }
        self.validate_placement_permission(pending)?;
        let actor = &mut self.state.players[player];
        actor.workers[tour.worker] = Some(pending.space.clone());
        for &newborn in &tour.newborns {
            if actor.newborns.contains(&newborn) && actor.workers[newborn].as_ref() == Some(&from) {
                actor.workers[newborn] = Some(pending.space.clone());
            }
        }
        pending.action_use.movement = Some(work_movements::WorkerMovementFact {
            source,
            work_phase_event_id: self.state.round_context.work_id,
            worker: work_movements::MovementPerson::Family(tour.worker),
            from,
            to: pending.space.clone(),
        });
        self.capture_regular_placement(player);
        Ok(())
    }

    pub(crate) fn complete_crown_prince_action(
        &mut self,
        pending: &Pending,
        source: RuleSource,
    ) -> Result<(), RuleError> {
        let tour = self
            .state
            .round_context
            .crown_prince
            .as_mut()
            .filter(|tour| tour.source == source && !tour.finished)
            .ok_or_else(|| RuleError::InvalidDecision("Crown Prince tour changed".into()))?;
        if !tour.visited.insert(pending.space.clone()) {
            return Err(RuleError::InvalidDecision(
                "Crown Prince already used this space".into(),
            ));
        }
        if let Some(growth) = &pending.family_result {
            tour.newborns.extend(growth.offspring_workers());
        }
        if self.crown_prince_choices(source).is_empty() {
            self.state
                .round_context
                .crown_prince
                .as_mut()
                .expect("Crown Prince tour")
                .finished = true;
            self.state.card_table.expire_occupation_lease(
                occupation_sources::LeaseExpiry::WorkTurnEnd {
                    event_id: pending.work_turn_event_id,
                },
            );
            self.record_source_use(source.use_key(), Some(pending.work_turn_event_id))?;
        }
        Ok(())
    }
}
