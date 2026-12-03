use std::collections::BTreeSet;

use crate::{
    CardId, Command, Game, ImmediateCardOption, Pending, PendingCompletion, Phase, RuleError,
    WorkerRef,
};

impl Game {
    pub(crate) fn stuck_cart_placed_family(&self, player: usize) -> Option<u32> {
        (self.state.phase == Phase::Work).then(|| {
            let board = self.state.trace[self.state.round_context.work_trace_start..]
                .iter()
                .filter_map(|event| {
                    if event.actor != player || event.stage != crate::Stage::WorkerPlaceBody {
                        return None;
                    }
                    match event.action_use.as_ref()?.placement?.worker {
                        WorkerRef::Family { index } => Some(index),
                        _ => None,
                    }
                });
            let improvements = self.state.lifecycle_trace.iter().filter_map(|event| {
                if event.round != self.state.round || event.boundary.is_some() {
                    return None;
                }
                match event.result {
                    Some(crate::LifecycleResult::CardWorkerPlacement {
                        source,
                        person: crate::WorkerIdentity::Family { index },
                        ..
                    }) if source.user() == player => Some(index),
                    _ => None,
                }
            });
            board.chain(improvements).collect::<BTreeSet<_>>().len() as u32
        })
    }

    pub(crate) fn carriage_placement_options(
        &self,
        player: usize,
        card: CardId,
    ) -> Vec<ImmediateCardOption> {
        if self.state.phase != Phase::Work
            || self.active_work_movement_window().is_some()
            || !self.state.players[player]
                .people()
                .into_iter()
                .any(|worker| {
                    (card != CardId::StuckCart || matches!(worker, WorkerRef::Family { .. }))
                        && self.require_available_person(player, worker).is_ok()
                })
        {
            return vec![];
        }
        let mut projection = self.clone();
        // The card being played cannot also make an otherwise empty improvement
        // space a valid destination. This also bounds the quote to a single projection.
        projection
            .state
            .card_table
            .project_carriage_play(player, card);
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
                    } if card != CardId::StuckCart => ImmediateCardOption::CarriageBoardPlacement {
                        worker: WorkerRef::Guest { index },
                        space,
                    },
                    Command::PlaceReedHut { space, .. } if card != CardId::StuckCart => {
                        ImmediateCardOption::CarriageBoardPlacement {
                            worker: WorkerRef::ReedHut,
                            space,
                        }
                    }
                    Command::PlacePersonOnCard {
                        worker,
                        card: destination,
                        ..
                    } if card != CardId::StuckCart
                        || matches!(worker, WorkerRef::Family { .. }) =>
                    {
                        ImmediateCardOption::CarriageCardPlacement {
                            worker,
                            card: destination,
                        }
                    }
                    _ => return None,
                })
            })
            .collect()
    }

    pub(crate) fn queue_carriage_placements(
        &mut self,
        pending: &Pending,
        source: CardId,
        activation_event_id: u64,
    ) {
        self.queue_carriage_choices(
            pending.player,
            source,
            activation_event_id,
            pending.action_event_id,
            pending.action_cause(),
        );
    }

    fn queue_carriage_choices(
        &mut self,
        player: usize,
        source: CardId,
        activation_event_id: u64,
        action_event_id: u64,
        cause: Option<crate::ActionUseCause>,
    ) {
        let options = self.carriage_placement_options(player, source);
        if !options.is_empty() {
            self.queue_immediate_card_choice(
                player,
                source,
                activation_event_id,
                options,
                action_event_id,
                cause,
            );
        }
    }

    pub(crate) fn queue_remaining_stuck_cart_placements(&mut self) {
        if let Some(parent) = self.state.pending.as_ref()
            && parent
                .card_play
                .as_ref()
                .is_some_and(|play| play.card() == CardId::StuckCart)
            && let Some(activation_event_id) = parent.card_event_id
        {
            self.queue_carriage_choices(
                parent.player,
                CardId::StuckCart,
                activation_event_id,
                parent.action_event_id,
                parent.action_cause(),
            );
        }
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
                matches!(source_card, CardId::CarriageTrip | CardId::StuckCart)
                    && pending.player == player
                    && pending.card_event_id == Some(activation_event_id)
                    && pending
                        .card_play
                        .as_ref()
                        .is_some_and(|play| play.card() == source_card)
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision(
                    "placement-granting card play is no longer active".into(),
                )
            })?;
        if !self
            .carriage_placement_options(player, source_card)
            .contains(&choice)
        {
            return Err(RuleError::InvalidDecision(
                "granted placement is no longer available".into(),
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
