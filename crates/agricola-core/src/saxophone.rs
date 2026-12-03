//! Saxophone resolves real family placements on one board before the first person's handoff.
use crate::action_spaces::ActionSpaceSource;
use crate::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaxophonePlacement {
    pub worker: usize,
    pub space: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SaxophoneSequence {
    pub(crate) player: usize,
    starting_board: u8,
    selected_board: Option<u8>,
    remaining: BTreeSet<usize>,
    visited: BTreeSet<String>,
}

impl Game {
    pub(crate) fn saxophone_first_person_board(&self, player: usize) -> Option<u8> {
        if self.state.phase != Phase::Work {
            return None;
        }
        let trace = &self.state.trace[self.state.round_context.work_trace_start..];
        let live_turn = self
            .state
            .pending
            .as_ref()
            .and_then(Pending::worker_action)
            .filter(|pending| pending.player == player)
            .map(|pending| pending.work_turn_event_id)
            .or_else(|| {
                // The card chooser and payment resolver temporarily detach the pending action.
                trace
                    .last()
                    .filter(|last| last.actor == player && last.stage != Stage::Handoff)
                    .map(|last| last.work_turn.event_id)
            })?;
        let first = trace.iter().find(|entry| {
            entry.actor == player
                && entry.stage == Stage::WorkerPlaceBody
                && entry
                    .action_use
                    .as_ref()
                    .is_some_and(|used| used.placement.is_some())
        })?;
        if first.work_turn.event_id != live_turn {
            return None;
        }
        let placement = first.action_use.as_ref()?.placement?;
        let live_space = self.state.players[player]
            .person_location(placement.worker)
            .and_then(|space| space.as_deref())
            .unwrap_or(&first.space);
        cards::action_space_board(live_space, &self.round_order)
    }

    pub(crate) fn saxophone_can_forecast_play(&self, player: usize, space: &str) -> bool {
        self.state.phase == Phase::Work
            && self.state.current_player == Some(player)
            && self.state.lifecycle.is_empty()
            && !self.has_placed_person_this_round(player)
            && cards::action_space_board(space, &self.round_order).is_some()
    }

    fn initial_saxophone_sequence(&self, player: usize) -> Option<SaxophoneSequence> {
        let starting_board = self.saxophone_first_person_board(player)?;
        Some(SaxophoneSequence {
            player,
            starting_board,
            selected_board: None,
            remaining: self.state.players[player]
                .people()
                .into_iter()
                .filter_map(|person| match person {
                    WorkerRef::Family { index }
                        if self.require_available_person(player, person).is_ok() =>
                    {
                        Some(index)
                    }
                    _ => None,
                })
                .collect(),
            visited: BTreeSet::new(),
        })
    }

    pub(crate) fn saxophone_placements(
        &self,
        player: usize,
        sequence: Option<&SaxophoneSequence>,
    ) -> Vec<SaxophonePlacement> {
        self.saxophone_placements_limited(player, sequence, usize::MAX)
    }

    pub(crate) fn has_saxophone_placement(
        &self,
        player: usize,
        sequence: Option<&SaxophoneSequence>,
    ) -> bool {
        !self
            .saxophone_placements_limited(player, sequence, 1)
            .is_empty()
    }

    fn saxophone_placements_limited(
        &self,
        player: usize,
        sequence: Option<&SaxophoneSequence>,
        limit: usize,
    ) -> Vec<SaxophonePlacement> {
        let initial;
        let sequence = match sequence {
            Some(sequence) if sequence.player == player => sequence,
            Some(_) => return vec![],
            None => {
                initial = self.initial_saxophone_sequence(player);
                let Some(initial) = &initial else {
                    return vec![];
                };
                initial
            }
        };
        if sequence.remaining.is_empty() {
            return vec![];
        }
        let spaces = self
            .state
            .spaces
            .iter()
            .filter_map(|space| {
                let board = cards::action_space_board(&space.id, &self.round_order)?;
                (space.source == ActionSpaceSource::Board
                    && space.implementation.usable()
                    && board != sequence.starting_board
                    && sequence
                        .selected_board
                        .is_none_or(|selected| board == selected)
                    && !sequence.visited.contains(&space.id)
                    && self.space_occupants(&space.id).is_empty())
                .then_some((board, space))
            })
            .collect::<Vec<_>>();
        let mut vacant = [0; 3];
        for &(board, _) in &spaces {
            vacant[usize::from(board)] += 1;
        }
        spaces
            .into_iter()
            .filter(|(board, _)| {
                sequence.selected_board.is_some()
                    || vacant[usize::from(*board)] >= sequence.remaining.len()
            })
            .flat_map(|(_, space)| {
                sequence
                    .remaining
                    .iter()
                    .copied()
                    .filter_map(move |worker| {
                        let person = WorkerRef::Family { index: worker };
                        let board_action = self
                            .printed_space_action_available(player, person, &space.id)
                            || self.marked_space_bake_available(player, &space.id);
                        (board_action
                            && self.require_available_person(player, person).is_ok()
                            && self.placement_permission(player, person, &space.id).is_ok()
                            && self.action_space_fee(player, &space.id).is_ok())
                        .then(|| SaxophonePlacement {
                            worker,
                            space: space.id.clone(),
                        })
                    })
            })
            .take(limit)
            .collect()
    }

    pub(crate) fn select_saxophone_placement(
        &self,
        player: usize,
        sequence: Option<&SaxophoneSequence>,
        choice: &SaxophonePlacement,
    ) -> Result<SaxophoneSequence, RuleError> {
        if !self.saxophone_placements(player, sequence).contains(choice) {
            return Err(RuleError::NoLegalAction(choice.space.clone()));
        }
        let mut sequence = sequence
            .cloned()
            .or_else(|| self.initial_saxophone_sequence(player))
            .expect("qualified Saxophone sequence");
        sequence.selected_board = cards::action_space_board(&choice.space, &self.round_order);
        sequence.remaining.remove(&choice.worker);
        sequence.visited.insert(choice.space.clone());
        Ok(sequence)
    }
}
