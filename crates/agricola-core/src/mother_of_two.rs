//! One physical person can occupy and use two numbered spaces in the same turn.
use crate::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct MotherPairPlacement {
    person: WorkerPlacement,
    first: String,
    second: String,
}

fn board_destination(command: &Command) -> Option<(WorkerRef, &str)> {
    match command {
        Command::Place { worker, space, .. } => Some((WorkerRef::Family { index: *worker }, space)),
        Command::PlaceGuest { guest, space, .. } => {
            Some((WorkerRef::Guest { index: *guest }, space))
        }
        Command::PlaceReedHut { space, .. } => Some((WorkerRef::ReedHut, space)),
        _ => None,
    }
}

impl Game {
    fn mother_can_place_pair(&self, player: usize) -> bool {
        self.state.players[player].workers.len() == 4
            && self
                .state
                .card_table
                .rule_source(player, CardId::MotherOfTwo)
                .is_some()
            && self.work_person_placements(player).len() == 1
    }

    fn vacant_mother_space(&self, space: &str) -> bool {
        self.scheduled_space_round(space)
            .is_some_and(|round| (1..=7).contains(&round) && round <= self.state.round)
            && self.space_occupants(space).is_empty()
            && self
                .state
                .spaces
                .iter()
                .any(|actual| actual.id == space && actual.implementation.usable())
    }

    fn mother_space_pair_available(&self, first: &str, second: &str) -> bool {
        self.vacant_mother_space(first)
            && self.vacant_mother_space(second)
            && board_layout::adjacent_on_same_board(first, second, &self.round_order, None)
    }

    pub(crate) fn mother_pair_commands(
        &self,
        player: usize,
        first_placements: &[Command],
    ) -> Vec<Command> {
        if !self.mother_can_place_pair(player) {
            return vec![];
        }
        first_placements
            .iter()
            .filter_map(board_destination)
            .flat_map(|(worker, first)| {
                self.round_order
                    .iter()
                    .take(7)
                    .filter(move |second| {
                        self.mother_space_pair_available(first, second)
                            && self.placement_permission(player, worker, second).is_ok()
                            && self.action_space_fee(player, second).is_ok()
                            && (self.printed_space_action_available(player, worker, second)
                                || self.marked_space_bake_available(player, second))
                    })
                    .map(move |second| Command::PlaceBetweenRounds {
                        player,
                        worker,
                        first: first.to_owned(),
                        second: second.clone(),
                    })
            })
            .collect()
    }

    pub(crate) fn place_mother_pair(
        &mut self,
        player: usize,
        worker: WorkerRef,
        first: &str,
        second: &str,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let choice = Command::PlaceBetweenRounds {
            player,
            worker,
            first: first.into(),
            second: second.into(),
        };
        if !self.active_decision_actions().contains(&choice) {
            return Err(RuleError::InvalidDecision(
                "illegal two-space placement".into(),
            ));
        }
        self.place(player, worker, first)?;
        self.state
            .round_context
            .mother_pair_placements
            .push(MotherPairPlacement {
                person: WorkerPlacement { player, worker },
                first: first.into(),
                second: second.into(),
            });
        Ok(())
    }

    pub(crate) fn mother_second_occupants<'a>(
        &'a self,
        space: &'a str,
    ) -> impl Iterator<Item = WorkerPlacement> + 'a {
        self.state
            .round_context
            .mother_pair_placements
            .iter()
            .filter(move |pair| {
                pair.second == space
                    && self.state.players[pair.person.player]
                        .person_location(pair.person.worker)
                        .and_then(|location| location.as_deref())
                        == Some(pair.first.as_str())
            })
            .map(|pair| pair.person.clone())
    }

    pub(crate) fn mother_second_destination(&self, pending: &Pending) -> Option<&str> {
        if !matches!(
            pending.completion,
            PendingCompletion::WorkHandoff | PendingCompletion::PersonPairSecond { .. }
        ) {
            return None;
        }
        self.state
            .round_context
            .mother_pair_placements
            .iter()
            .find_map(|pair| {
                (pair.person
                    == WorkerPlacement {
                        player: pending.player,
                        worker: pending.worker,
                    }
                    && pair.first == pending.space)
                    .then_some(pair.second.as_str())
            })
    }

    pub(crate) fn begin_mother_second_action(
        &mut self,
        pending: &Pending,
    ) -> Result<bool, RuleError> {
        let Some(destination) = self.mother_second_destination(pending) else {
            return Ok(false);
        };
        let person = WorkerPlacement {
            player: pending.player,
            worker: pending.worker,
        };
        if !self.space_occupants(destination).contains(&person)
            || (!self.printed_space_action_available(person.player, person.worker, destination)
                && !self.marked_space_bake_available(person.player, destination))
        {
            return Ok(false);
        }
        let Ok(fee) = self.action_space_fee(person.player, destination) else {
            return Ok(false);
        };
        let space = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == destination)
            .cloned()
            .ok_or_else(|| RuleError::UnknownSpace(destination.into()))?;
        self.begin_action_resolution(
            person,
            space,
            None,
            fee,
            pending.completion,
            None,
            Some((pending.work_turn_event_id, pending.worker_event_id)),
        )?;
        Ok(true)
    }
}
