use crate::rounds::{LifecycleEffect, LifecycleStep};
use crate::worker_availability::{GuestPlacementTiming, GuestUseDecision, WorkerAvailability};
use crate::{
    ActionReceiptAdvance, Command, Game, PLAYER_COUNT, Phase, RuleError, Stage, WorkerRef,
};

impl Game {
    pub(crate) fn refresh_delayed_guest_eligibility(&mut self) {
        let has_delayed_guest = self.state.players.iter().any(|actor| {
            actor.guest_workers.iter().any(|guest| {
                guest.round == self.state.round
                    && guest.timing == GuestPlacementTiming::AfterOrdinaryPeople
                    && guest.use_decision != GuestUseDecision::Declined
                    && guest.space.is_none()
            })
        });
        if !has_delayed_guest || !self.has_ordinary_people() {
            return;
        }
        for player in 0..self.state.players.len() {
            for index in 0..self.state.players[player].guest_workers.len() {
                let guest = &self.state.players[player].guest_workers[index];
                if guest.round == self.state.round
                    && guest.timing == GuestPlacementTiming::AfterOrdinaryPeople
                    && guest.use_decision == GuestUseDecision::Accepted
                    && guest.space.is_none()
                    && self
                        .person_on_card(player, WorkerRef::Guest { index })
                        .is_none()
                {
                    self.state.players[player].guest_workers[index].use_decision =
                        GuestUseDecision::Undecided;
                }
            }
        }
        if self.delayed_guest_offer().is_some() {
            self.state.lifecycle.pop_front();
            self.refresh_lifecycle_state();
        }
        if self.state.phase == Phase::Work
            && self.state.pending.is_none()
            && self.state.lifecycle.is_empty()
            && self.active_work_movement_window().is_none()
            && self
                .state
                .current_player
                .is_some_and(|player| !self.has_unplaced_worker(player))
        {
            let first = self.state.current_player.expect("checked work player");
            self.state.current_player = (1..=PLAYER_COUNT)
                .map(|offset| (first + offset) % PLAYER_COUNT)
                .find(|&player| self.has_unplaced_worker(player));
        }
    }

    pub(crate) fn delayed_guest_offer(&self) -> Option<(usize, usize)> {
        match self.state.lifecycle.front()?.effect {
            LifecycleEffect::AwaitDelayedGuest { player, guest } => Some((player, guest)),
            _ => None,
        }
    }

    pub(crate) fn eligible_delayed_guest_offer(&self) -> Option<(usize, usize)> {
        let pending = self.state.pending.as_ref()?;
        if self.state.phase != Phase::Work
            || !self.state.lifecycle.is_empty()
            || pending.stage != Stage::ActionUseEnd
            || !pending.completion.is_work_turn()
            || (pending.action_use.placement.is_none() && pending.action_use.movement.is_none())
            || self
                .action_receipt_facts()
                .and_then(|facts| facts.advance)
                .is_some_and(ActionReceiptAdvance::fee_due)
        {
            return None;
        }
        self.delayed_guest_after_person_turn(pending.player)
    }

    pub(crate) fn delayed_guest_after_person_turn(&self, player: usize) -> Option<(usize, usize)> {
        if self.has_ordinary_people()
            || (0..PLAYER_COUNT).any(|actor| self.has_unplaced_worker(actor))
        {
            return None;
        }
        let first = if self.early_work_turn_player().is_some() {
            self.state.round_starting_player
        } else {
            (player + 1) % PLAYER_COUNT
        };
        (0..PLAYER_COUNT).find_map(|offset| {
            let player = (first + offset) % PLAYER_COUNT;
            self.state.players[player]
                .guest_workers
                .iter()
                .enumerate()
                .find(|(index, guest)| {
                    guest.round == self.state.round
                        && guest.timing == GuestPlacementTiming::AfterOrdinaryPeople
                        && guest.use_decision == GuestUseDecision::Undecided
                        && self
                            .guest_availability(player, *index)
                            .is_ok_and(|availability| {
                                availability == WorkerAvailability::AwaitingGuestDecision
                            })
                })
                .map(|(index, _)| (player, index))
        })
    }

    pub(crate) fn delayed_guest_can_place(&self, player: usize, guest: usize) -> bool {
        let mut draft = self.clone();
        draft.state.players[player].guest_workers[guest].use_decision = GuestUseDecision::Accepted;
        draft.state.pending = None;
        draft.state.lifecycle.clear();
        draft.state.current_player = Some(player);
        draft.state.round_context.early_work_turns.clear();
        draft.placement_actions(player).iter().any(|command| {
            matches!(command, Command::PlaceGuest { guest: index, .. } if *index == guest)
        }) || draft.card_worker_placement_actions(player).iter().any(|command| {
            matches!(command, Command::PlacePersonOnCard { worker: WorkerRef::Guest { index }, .. } if *index == guest)
        })
    }

    pub(crate) fn open_delayed_guest_offer(
        &mut self,
        player: usize,
        guest: usize,
    ) -> Result<(), RuleError> {
        let cause = self.action_receipt_facts().map(|facts| facts.cause);
        let operation = self.operation(
            "delayed-guest-use",
            cause.map(|cause| cause.action_event_id),
        )?;
        let mut step = LifecycleStep::new(
            Phase::Work,
            self.state.round,
            &operation,
            None,
            Some(player),
            LifecycleEffect::AwaitDelayedGuest { player, guest },
        );
        step.event.action_cause = cause;
        self.state.lifecycle.push_front(step);
        self.refresh_lifecycle_state();
        Ok(())
    }

    pub(crate) fn choose_delayed_guest(
        &mut self,
        player: usize,
        guest: usize,
        use_guest: bool,
    ) -> Result<(), RuleError> {
        if self.delayed_guest_offer() != Some((player, guest))
            || !self
                .state
                .players
                .get(player)
                .and_then(|actor| actor.guest_workers.get(guest))
                .is_some_and(|worker| {
                    worker.round == self.state.round
                        && worker.timing == GuestPlacementTiming::AfterOrdinaryPeople
                        && worker.use_decision == GuestUseDecision::Undecided
                        && worker.space.is_none()
                })
            || (use_guest && !self.delayed_guest_can_place(player, guest))
        {
            return Err(RuleError::InvalidDecision(
                "invalid delayed guest use decision".into(),
            ));
        }
        self.begin_attempt(player);
        self.state.players[player].guest_workers[guest].use_decision = if use_guest {
            GuestUseDecision::Accepted
        } else {
            GuestUseDecision::Declined
        };
        let mut step = self
            .state
            .lifecycle
            .pop_front()
            .expect("validated guest offer");
        step.event.result = Some(crate::LifecycleResult::DelayedGuestUse { guest, use_guest });
        self.state.lifecycle_trace.push(step.event);
        self.refresh_lifecycle_state();
        Ok(())
    }
}
