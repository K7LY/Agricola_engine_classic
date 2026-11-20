//! Earned Coffee visits and paid Taster turns precede the ordinary starting player.
use crate::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum EarlyWorkTurn {
    Taster { player: usize },
    CoffeeVisitor { action_event_id: u64 },
}

impl Game {
    fn coffee_visit(&self, event_id: u64) -> Option<(usize, action_spaces::CardActionSpaceVisit)> {
        self.state.trace.iter().find_map(|event| {
            if event.stage != Stage::ActionUseEnd || event.operation.as_ref()?.event_id != event_id
            {
                return None;
            }
            let action = event.action_use.as_ref()?;
            let visit = action.card_space_visit?;
            // Expiring guests can change the slot after this canonical visit was captured.
            (visit.source.card == CardId::CoffeeHouse && action.placement.is_some())
                .then_some((event.actor, visit))
        })
    }
    fn early_turn_player(&self, turn: EarlyWorkTurn) -> Option<usize> {
        match turn {
            EarlyWorkTurn::Taster { player } => Some(player),
            EarlyWorkTurn::CoffeeVisitor { action_event_id } => {
                self.coffee_visit(action_event_id).map(|(player, _)| player)
            }
        }
    }
    pub(crate) fn coffee_next_round_turn(&self) -> Option<EarlyWorkTurn> {
        self.state.trace[self.state.round_context.work_trace_start..]
            .iter()
            .rev()
            .find_map(|event| {
                if event.stage != Stage::ActionUseEnd {
                    return None;
                }
                let event_id = event.operation.as_ref()?.event_id;
                self.coffee_visit(event_id)?;
                Some(EarlyWorkTurn::CoffeeVisitor {
                    action_event_id: event_id,
                })
            })
    }
    pub(crate) fn early_work_turn_player(&self) -> Option<usize> {
        self.state
            .round_context
            .early_work_turns
            .front()
            .and_then(|&turn| self.early_turn_player(turn))
    }
    pub(crate) fn early_work_worker_allowed(&self, player: usize, worker: WorkerRef) -> bool {
        if self.early_work_turn_player() != Some(player) {
            return true;
        }
        if self.person_pair_origin().is_some() {
            return true;
        }
        match self.state.round_context.early_work_turns.front().copied() {
            Some(EarlyWorkTurn::Taster { .. }) => matches!(worker, WorkerRef::Family { .. }),
            Some(EarlyWorkTurn::CoffeeVisitor { action_event_id }) => self
                .coffee_visit(action_event_id)
                .is_some_and(|(player, visit)| {
                    self.resolve_worker_identity(player, visit.visitor) == Some(worker)
                }),
            None => true,
        }
    }
    pub(crate) fn next_early_work_turn_player(&mut self) -> Option<usize> {
        let live = self
            .state
            .round_context
            .early_work_turns
            .iter()
            .copied()
            .filter(|turn| match *turn {
                EarlyWorkTurn::Taster { player } => {
                    !self.sleeps_late(player) && self.has_available_family(player)
                }
                EarlyWorkTurn::CoffeeVisitor { action_event_id } => self
                    .coffee_visit(action_event_id)
                    .is_some_and(|(player, visit)| {
                        !self.sleeps_late(player)
                            && self
                                .resolve_worker_identity(player, visit.visitor)
                                .is_some_and(|worker| {
                                    self.person_availability(player, worker)
                                        .is_ok_and(|availability| availability.is_available())
                                })
                    }),
            })
            .collect();
        self.state.round_context.early_work_turns = live;
        self.early_work_turn_player()
    }
    pub(crate) fn coffee_priority_player(&self) -> Option<usize> {
        if self.state.phase != Phase::Work
            || self.state.pending.is_some()
            || !self.state.lifecycle.is_empty()
            || self.active_work_movement_window().is_some()
            || !matches!(
                self.state.round_context.early_work_turns.front(),
                Some(EarlyWorkTurn::CoffeeVisitor { .. })
            )
        {
            return None;
        }
        self.early_work_turn_player()
            .filter(|&player| self.state.current_player == Some(player))
    }

    pub(crate) fn decline_coffee_priority(&mut self, player: usize) -> Result<(), RuleError> {
        check_player(player)?;
        if self.coffee_priority_player() != Some(player) {
            return Err(RuleError::InvalidDecision(
                "no Coffee House priority is available to decline".into(),
            ));
        }
        self.begin_attempt(player);
        self.state.round_context.early_work_turns.pop_front();
        self.state.current_player = self.next_early_work_turn_player().or_else(|| {
            (0..PLAYER_COUNT)
                .map(|offset| (self.state.round_starting_player + offset) % PLAYER_COUNT)
                .find(|&p| self.has_unplaced_worker(p))
        });
        Ok(())
    }

    pub(crate) fn consume_early_work_turn(&mut self, player: usize) -> bool {
        if self.early_work_turn_player() != Some(player) {
            return false;
        }
        self.state.round_context.early_work_turns.pop_front();
        true
    }
}
