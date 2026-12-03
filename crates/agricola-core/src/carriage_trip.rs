use crate::{
    CardId, Command, Game, ImmediateCardOption, PendingCompletion, Phase, RuleError, WorkerRef,
};

impl Game {
    pub(crate) fn carriage_trip_options(&self, player: usize) -> Vec<ImmediateCardOption> {
        if self.state.phase != Phase::Work
            || self.active_work_movement_window().is_some()
            || !self.state.players[player]
                .people()
                .into_iter()
                .any(|worker| self.require_available_person(player, worker).is_ok())
        {
            return vec![];
        }
        let mut projection = self.clone();
        // The card being played cannot also make an otherwise empty improvement
        // space a valid destination. This also bounds the quote to a single projection.
        if let Some(position) = self
            .state
            .card_table
            .hand(player)
            .expect("known player")
            .iter()
            .position(|&card| card == CardId::CarriageTrip)
        {
            projection
                .state
                .card_table
                .archive_hand_card(player, position)
                .expect("known hand card");
        }
        projection.state.round_context.early_work_turns.clear();
        projection
            .placement_actions(player)
            .into_iter()
            .chain(projection.card_worker_placement_actions(player))
            .filter_map(|command| {
                Some(match command {
                    Command::Place {
                        worker: index,
                        space,
                        ..
                    } => ImmediateCardOption::CarriageBoardPlacement {
                        worker: WorkerRef::Family { index },
                        space,
                    },
                    Command::PlaceGuest {
                        guest: index,
                        space,
                        ..
                    } => ImmediateCardOption::CarriageBoardPlacement {
                        worker: WorkerRef::Guest { index },
                        space,
                    },
                    Command::PlaceReedHut { space, .. } => {
                        ImmediateCardOption::CarriageBoardPlacement {
                            worker: WorkerRef::ReedHut,
                            space,
                        }
                    }
                    Command::PlacePersonOnCard { worker, card, .. } => {
                        ImmediateCardOption::CarriageCardPlacement { worker, card }
                    }
                    _ => return None,
                })
            })
            .collect()
    }

    pub(crate) fn start_carriage_placement(
        &mut self,
        player: usize,
        source_card: CardId,
        activation_event_id: u64,
        choice: ImmediateCardOption,
    ) -> Result<(), RuleError> {
        let parent = self
            .state
            .pending
            .as_ref()
            .filter(|pending| {
                source_card == CardId::CarriageTrip
                    && pending.player == player
                    && pending.card_event_id == Some(activation_event_id)
                    && pending
                        .card_play
                        .as_ref()
                        .is_some_and(|play| play.card() == source_card)
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("Carriage Trip play is no longer active".into())
            })?;
        if !self.carriage_trip_options(player).contains(&choice) {
            return Err(RuleError::InvalidDecision(
                "Carriage Trip placement is no longer available".into(),
            ));
        }
        let completion = PendingCompletion::CarriagePlacement {
            turn_event_id: parent.work_turn_event_id,
        };
        match choice {
            ImmediateCardOption::CarriageBoardPlacement { worker, space } => {
                let parent = self.state.pending.take().expect("validated card action");
                let lifecycle = std::mem::take(&mut self.state.lifecycle);
                self.begin_board_person_turn(player, worker, &space, completion)?;
                let child = self.state.pending.as_mut().expect("started action");
                child.suspended_pending = Some(Box::new(parent));
                child.suspended_lifecycle = lifecycle;
            }
            ImmediateCardOption::CarriageCardPlacement { worker, card } => {
                self.begin_card_person_turn(player, worker, card, completion)?;
            }
            _ => unreachable!("validated Carriage Trip choice"),
        }
        Ok(())
    }
}
