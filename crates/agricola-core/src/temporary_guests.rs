//! Optional guest opportunities are distinct from people already waiting to place.
use crate::occupation_sources::RuleSource;
use crate::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TemporaryGuestRule {
    AnimalExchange,
    AdvancePlacement,
}

impl Game {
    pub(crate) fn marriage_counselor_eligible(&self, player: usize) -> bool {
        let owner = self.state.players[player].family_count();
        let mut others = self
            .state
            .players
            .iter()
            .filter(|other| other.id != player)
            .map(Player::family_count);
        others.clone().any(|n| n >= owner + 2) || others.all(|n| n > owner)
    }

    pub(crate) fn create_paid_guest(
        &mut self,
        source: RuleSource,
        payment: &OperationRef,
        cause: Option<ActionUseCause>,
        timing: worker_availability::GuestPlacementTiming,
    ) -> Result<(), RuleError> {
        let player = source.user();
        let round = self.state.round;
        let operation = self.operation("guest-create", Some(payment.event_id))?;
        let guest_workers = &mut self.state.players[player].guest_workers;
        let index = guest_workers.len();
        guest_workers.push(GuestWorker {
            timing,
            use_decision: worker_availability::GuestUseDecision::Accepted,
            round,
            space: None,
        });
        let mut event = LifecycleStep::new(
            self.state.phase,
            round,
            &operation,
            None,
            Some(player),
            rounds::LifecycleEffect::None,
        )
        .event;
        event.action_cause = cause;
        event.result = Some(LifecycleResult::TemporaryGuestCreated {
            source,
            worker: WorkerIdentity::Guest { index, round },
            returned_animal: None,
        });
        self.state.lifecycle_trace.push(event);
        Ok(())
    }

    pub(crate) fn retire_speculoos_guest(&mut self, player: usize, person: WorkerRef) {
        let WorkerRef::Guest { index } = person else {
            return;
        };
        if let Some(guest) = self.state.players[player].guest_workers.get_mut(index)
            && matches!(guest.timing, worker_availability::GuestPlacementTiming::CardGranted { source }
                if source.card() == CardId::SpeculoosBakery)
        {
            guest.space = None;
            guest.use_decision = worker_availability::GuestUseDecision::Declined;
        }
    }

    pub(crate) fn retire_speculoos_card_guest(&mut self, player: usize, turn: u64) {
        if !self.state.players[player].guest_workers.iter().any(|guest| {
            guest.round == self.state.round
                && matches!(guest.timing, worker_availability::GuestPlacementTiming::CardGranted { source }
                    if source.card() == CardId::SpeculoosBakery)
        }) {
            return;
        }
        let guest = self
            .state
            .lifecycle_trace
            .iter()
            .rev()
            .find_map(|event| match &event.result {
                Some(LifecycleResult::CardWorkerPlacement {
                    source,
                    person: WorkerIdentity::Guest { index, round },
                    ..
                }) if event.operation.parent_event_id == Some(turn)
                    && source.user() == player
                    && *round == self.state.round =>
                {
                    Some(*index)
                }
                _ => None,
            });
        if let Some(index) = guest {
            self.retire_speculoos_guest(player, WorkerRef::Guest { index });
        }
    }

    pub(crate) fn has_committed_temporary_guest(&self, player: usize) -> bool {
        if self.finished_round_placements(player).is_some() {
            return false;
        }
        let Some(active) = self
            .state
            .card_table
            .rule_source(player, CardId::HiredHelpers)
        else {
            return false;
        };
        if self.source_used_in_round(active.use_key()) {
            return false;
        }
        self.state.lifecycle_trace.iter().any(|e| {
            e.round == self.state.round
                && matches!(e.result, Some(LifecycleResult::TemporaryGuestCommitted { source, .. })
                if source == active && self.state.card_table.rule_source_live(source))
        })
    }
    fn guest_commitment_choice(&self, player: usize) -> Option<Command> {
        let pending = self
            .state
            .pending
            .as_ref()
            .filter(|p| p.player == player && p.stage == Stage::WorkerPlaceBefore)?;
        if self.has_committed_temporary_guest(player)
            || self.is_delayed_guest(player, pending.worker)
            || !self.state.lifecycle.is_empty()
            || self.state.players[player]
                .people()
                .into_iter()
                .filter(|&p| !self.is_delayed_guest(player, p))
                .filter(|&p| {
                    self.base_person_availability(player, p)
                        .is_ok_and(|a| a.is_available())
                })
                .count()
                != 1
        {
            return None;
        }
        self.hired_guest_source(player)
            .map(|_| Command::CommitTemporaryGuest {
                player,
                card: CardId::HiredHelpers,
            })
    }
    pub(crate) fn commit_temporary_guest(
        &mut self,
        player: usize,
        card: CardId,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if self.guest_commitment_choice(player)
            != Some(Command::CommitTemporaryGuest { player, card })
        {
            return Err(RuleError::InvalidDecision(
                "temporary guest commitment is unavailable".into(),
            ));
        }
        let source = self
            .hired_guest_source(player)
            .expect("quoted guest source");
        let turn = self
            .state
            .pending
            .as_ref()
            .expect("quoted placement")
            .work_turn_event_id;
        let operation = self.operation("guest-commitment", Some(turn))?;
        let mut event = LifecycleStep::new(
            Phase::Work,
            self.state.round,
            &operation,
            None,
            Some(player),
            rounds::LifecycleEffect::None,
        )
        .event;
        event.action_cause = self.state.pending.as_ref().and_then(Pending::action_cause);
        event.result = Some(LifecycleResult::TemporaryGuestCommitted {
            source,
            work_turn_event_id: turn,
        });
        self.state.lifecycle_trace.push(event);
        Ok(())
    }
    pub(crate) fn hired_guest_debt(&self, player: usize) -> Option<RuleSource> {
        if !self
            .state
            .card_table
            .successful_plays()
            .any(|play| play.card == CardId::HiredHelpers)
        {
            return None;
        }
        self.state.lifecycle_trace.iter().find_map(|e| {
            if e.round.checked_add(1) != Some(self.state.round) {
                return None;
            }
            let Some(LifecycleResult::TemporaryGuestCreated {
                source,
                worker: WorkerIdentity::Guest { index, .. },
                returned_animal: None,
            }) = e.result
            else {
                return None;
            };
            if source.card() != CardId::HiredHelpers || source.user() != player {
                return None;
            }
            (self.state
                .trace
                .iter()
                .any(|t| {
                    t.actor == player
                        && t.stage == Stage::WorkerPlaceBody
                        && t.work_turn.event_id > e.operation.event_id
                        && t.work_turn.event_id < self.state.round_context.round_id
                        && t.action_use
                            .as_ref()
                            .and_then(|a| a.placement)
                            .is_some_and(|p| p.worker == WorkerRef::Guest { index })
                })
                || self.state.lifecycle_trace.iter().any(|placement| {
                    placement.round == e.round
                        && placement.boundary.is_none()
                        && placement.operation.event_id > e.operation.event_id
                        && matches!(placement.result,
                            Some(LifecycleResult::CardWorkerPlacement {
                                source: card_source,
                                person: WorkerIdentity::Guest { index: placed, round },
                                ..
                            }) if card_source.user() == player && placed == index && round == e.round)
                }))
                .then_some(source)
        })
    }
    fn hired_guest_source(&self, player: usize) -> Option<RuleSource> {
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::HiredHelpers)?;
        (self.state.round < 14
            && !self.source_used_in_round(source.use_key())
            && self.hired_guest_debt(player).is_none()
            && !self.last_person_bonus_used(player))
        .then_some(source)
    }
    fn last_person_bonus_used(&self, player: usize) -> bool {
        if self.opportunist_final_action_taken(player) {
            return true;
        }
        let Some(last_turn) = self
            .state
            .trace
            .iter()
            .rev()
            .find(|e| {
                e.actor == player
                    && e.stage == Stage::WorkerPlaceBody
                    && e.work_turn.event_id > self.state.round_context.round_id
                    && e.action_use
                        .as_ref()
                        .and_then(|a| a.placement)
                        .is_some_and(|p| p.last_person)
            })
            .map(|e| e.work_turn.event_id)
        else {
            return false;
        };
        self.state.lifecycle_trace.iter().any(|e| {
            if e.boundary.is_some()
                || !e
                    .action_cause
                    .is_some_and(|c| c.player == player && c.work_turn_event_id == last_turn)
            {
                return false;
            }
            let Some(LifecycleResult::AbilityReceipt { source, .. }) = &e.result else {
                return false;
            };
            source.source.user() == player
                && source.key.ability_index().is_some_and(|i| {
                    cards::card(source.card()).is_ok_and(|c| {
                        c.abilities.get(usize::from(i)).is_some_and(|a| {
                            a.condition == cards::Condition::OwnerLastPersonPlacement
                        })
                    })
                })
        })
    }
    pub(crate) fn hired_guest_priority(&self, player: usize) -> Option<usize> {
        self.state.players[player].guest_workers.iter().enumerate().find_map(|(index,g)|
            (g.round==self.state.round && g.space.is_none() && matches!(g.timing,
                worker_availability::GuestPlacementTiming::CardGranted { source }
                if source.card()==CardId::HiredHelpers && self.state.card_table.rule_source_live(source))
                && self.person_on_card(player, WorkerRef::Guest { index }).is_none()).then_some(index))
    }
    fn animal_guest_source(&self, player: usize) -> Option<RuleSource> {
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::AnimalFarm)?;
        if !cards::card(source.card())
            .ok()?
            .modifiers
            .contains(&cards::Modifier::TemporaryGuest {
                rule: TemporaryGuestRule::AnimalExchange,
            })
        {
            return None;
        }
        (!self.opportunist_final_action_taken(player)
            && !self.source_used_in_round(source.use_key())
            && [Good::Sheep, Good::Boar, Good::Cattle]
                .into_iter()
                .any(|g| {
                    self.state.players[player]
                        .inventory
                        .get(&g)
                        .copied()
                        .unwrap_or(0)
                        > 0
                }))
        .then_some(source)
    }
    pub(crate) fn guest_turn_deadline_open(&self, player: usize) -> bool {
        if self.state.card_table.rule_cards(player).is_ok_and(|cards| cards.iter().any(|&card| {
            cards::card(card).is_ok_and(|definition| definition.modifiers.iter().any(|modifier| {
                matches!(modifier, cards::Modifier::OwnerPeopleRestriction { rounds } if rounds.contains(&self.state.round))
            }))
        })) {
            return false;
        }
        let ordinary_left = self.state.players[player]
            .people()
            .into_iter()
            .filter(|&p| !self.is_delayed_guest(player, p))
            .any(|p| {
                self.base_person_availability(player, p)
                    .is_ok_and(|a| a.is_available())
            });
        if ordinary_left {
            return true;
        }
        let last_board = self
            .state
            .trace
            .iter()
            .filter(|e| {
                e.actor == player
                    && e.stage == Stage::WorkerPlaceBody
                    && e.work_turn.event_id > self.state.round_context.round_id
            })
            .filter(|e| {
                e.action_use
                    .as_ref()
                    .and_then(|a| a.placement)
                    .is_some_and(|p| !self.is_delayed_guest(player, p.worker))
            })
            .map(|e| e.work_turn.event_id)
            .max()
            .unwrap_or(0);
        let mut card_turns = self.state.lifecycle_trace.iter().filter_map(|event| {
            if event.round != self.state.round || event.boundary.is_some() {
                return None;
            }
            let Some(LifecycleResult::CardWorkerPlacement { source, person, .. }) = event.result
            else {
                return None;
            };
            if source.user() != player {
                return None;
            }
            let delayed = match person {
                WorkerIdentity::Guest { index, round } => self.state.players[player]
                    .guest_workers
                    .get(index)
                    .is_some_and(|guest| {
                        guest.round == round
                            && guest.timing
                                == worker_availability::GuestPlacementTiming::AfterOrdinaryPeople
                    }),
                _ => false,
            };
            Some((event.operation.parent_event_id?, delayed))
        });
        let last_card = card_turns
            .clone()
            .filter(|(_, delayed)| !delayed)
            .map(|(turn, _)| turn)
            .max()
            .unwrap_or(0);
        let last = last_board.max(last_card);
        if last == 0 {
            return false;
        }
        let passed = self.state.lifecycle_trace.iter().any(|e| e.round == self.state.round && e.operation.event_id > last && matches!(e.result, Some(LifecycleResult::OptionalGuestTurnPassed { player: p }) if p == player));
        let later_turn = self.state.trace.iter().any(|e| {
            e.actor == player
                && e.stage == Stage::WorkerPlaceBody
                && e.work_turn.event_id > last
                && e.action_use.as_ref().is_some_and(|a| a.placement.is_some())
        });
        let later_card_turn = card_turns.any(|(turn, _)| turn > last);
        !passed && !later_turn && !later_card_turn
    }
    pub(crate) fn undelayed_work_turn_opportunity(&self, player: usize) -> bool {
        self.finished_round_placements(player).is_none()
            && (self.has_qualified_person(player)
                || (self.state.phase == Phase::Work
                    && (self.animal_guest_source(player).is_some()
                        || self.hired_guest_source(player).is_some())
                    && self.guest_turn_deadline_open(player)))
    }
    pub(crate) fn has_work_turn_opportunity(&self, player: usize) -> bool {
        self.finished_round_placements(player).is_none()
            && !self.late_placement_waits(player)
            && (self.has_unplaced_worker(player)
                || (self.state.phase == Phase::Work
                    && self.guest_turn_deadline_open(player)
                    && (self.animal_guest_source(player).is_some()
                        || self.hired_guest_source(player).is_some())))
    }
    fn animal_guest_player(&self) -> Option<usize> {
        if self.state.phase != Phase::Work
            || !(0..PLAYER_COUNT).any(|player| {
                self.state
                    .card_table
                    .rule_source(player, CardId::AnimalFarm)
                    .is_some()
                    || self
                        .state
                        .card_table
                        .rule_source(player, CardId::HiredHelpers)
                        .is_some()
            })
            || self.active_work_movement_window().is_some()
            || self.immediate_card_choice_observation().is_some()
            || self.private_round_order_waiting().is_some()
            || self.resolving_breeding()
        {
            return None;
        }
        match self.state.lifecycle.front().map(|step| &step.effect) {
            Some(rounds::LifecycleEffect::AwaitHousing { player, .. }) => Some(*player),
            Some(rounds::LifecycleEffect::AwaitTiming { .. }) => {
                self.timing_observation().map(|timing| timing.player)
            }
            Some(_) => None,
            None => {
                let player = self.state.current_player?;
                self.state
                    .pending
                    .as_ref()
                    .is_none_or(|p| p.worker_action().is_some_and(|root| root.player == player))
                    .then_some(player)
            }
        }
    }
    pub(crate) fn temporary_guest_choices(&self) -> Vec<Command> {
        let mut choices = Vec::new();
        if let Some(player) = self.state.current_player.filter(|&player| {
            self.state.phase == Phase::Work
                && self.state.pending.is_none()
                && self.state.lifecycle.is_empty()
                && self.only_optional_round_guests_remain(player)
                && !self.late_placement_waits(player)
        }) {
            choices.push(Command::PassOptionalGuestTurn { player });
        }
        let Some(player) = self.animal_guest_player() else {
            return choices;
        };
        if !self.guest_turn_deadline_open(player) {
            return choices;
        }
        let animal_available = self.animal_guest_source(player).is_some();
        choices.extend(
            [Good::Sheep, Good::Boar, Good::Cattle]
                .into_iter()
                .filter(|g| {
                    animal_available
                        && self.state.players[player]
                            .inventory
                            .get(g)
                            .copied()
                            .unwrap_or(0)
                            > 0
                })
                .map(|animal| Command::ActivateTemporaryGuest {
                    player,
                    card: CardId::AnimalFarm,
                    animal: Some(animal),
                }),
        );
        if self.state.current_player == Some(player)
            && self.state.pending.is_none()
            && self.state.lifecycle.is_empty()
            && self.hired_guest_source(player).is_some()
            && self.early_work_worker_allowed(
                player,
                WorkerRef::Guest {
                    index: self.state.players[player].guest_workers.len(),
                },
            )
        {
            choices.push(Command::ActivateTemporaryGuest {
                player,
                card: CardId::HiredHelpers,
                animal: None,
            });
        }
        if let Some(commitment) = self.guest_commitment_choice(player) {
            choices.push(commitment);
        }
        if self.state.current_player == Some(player)
            && !self.has_committed_temporary_guest(player)
            && !choices.is_empty()
            && !choices.contains(&Command::PassOptionalGuestTurn { player })
            && self.state.pending.is_none()
            && self.state.lifecycle.is_empty()
            && !self.state.players[player]
                .people()
                .into_iter()
                .filter(|&p| !self.is_delayed_guest(player, p))
                .any(|p| {
                    self.base_person_availability(player, p)
                        .is_ok_and(|a| a.is_available())
                })
        {
            choices.push(Command::PassOptionalGuestTurn { player });
        }
        choices
    }
    pub(crate) fn activate_temporary_guest(
        &mut self,
        player: usize,
        card: CardId,
        animal: Option<Good>,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let command = Command::ActivateTemporaryGuest {
            player,
            card,
            animal,
        };
        if !self.temporary_guest_choices().contains(&command) {
            return Err(RuleError::InvalidDecision(
                "temporary guest creation is not available".into(),
            ));
        }
        let source = if card == CardId::AnimalFarm {
            self.animal_guest_source(player)
        } else {
            self.hired_guest_source(player)
        }
        .expect("quoted source");
        self.begin_conversion_attempt(player);
        if self.undo.is_none() {
            self.begin_attempt(player);
        }
        let operation = self.operation(
            "temporary-guest",
            self.state.pending.as_ref().map(|p| p.work_turn_event_id),
        )?;
        if let Some(animal) = animal {
            crate::farm_actions::pay_inventory(
                &mut self.state.players[player].inventory,
                &goods(&[(animal, 1)]),
            )?;
            self.consume_terminal_animals(player, &goods(&[(animal, 1)]));
            if let Some(index) = self.state.players[player]
                .housing
                .iter()
                .position(|p| p.animal.good() == animal)
            {
                let housing = &mut self.state.players[player].housing[index];
                housing.count -= 1;
                if housing.count == 0 {
                    self.state.players[player].housing.remove(index);
                }
            }
        }
        let index = self.state.players[player].guest_workers.len();
        self.state.players[player].guest_workers.push(GuestWorker {
            timing: worker_availability::GuestPlacementTiming::CardGranted { source },
            use_decision: worker_availability::GuestUseDecision::Accepted,
            round: self.state.round,
            space: None,
        });
        self.record_source_use(source.use_key(), None)?;
        let mut event = LifecycleStep::new(
            Phase::Work,
            self.state.round,
            &operation,
            None,
            Some(player),
            rounds::LifecycleEffect::None,
        )
        .event;
        event.action_cause = self.state.pending.as_ref().and_then(Pending::action_cause);
        event.result = Some(LifecycleResult::TemporaryGuestCreated {
            source,
            worker: WorkerIdentity::Guest {
                index,
                round: self.state.round,
            },
            returned_animal: animal,
        });
        self.state.lifecycle_trace.push(event);
        Ok(())
    }
    pub(crate) fn pass_optional_guest_turn(&mut self, player: usize) -> Result<(), RuleError> {
        check_player(player)?;
        if !self
            .temporary_guest_choices()
            .contains(&Command::PassOptionalGuestTurn { player })
        {
            return Err(RuleError::InvalidDecision(
                "optional guest turn is not available".into(),
            ));
        }
        self.begin_attempt(player);
        let operation = self.operation("optional-guest-turn", None)?;
        let mut event = LifecycleStep::new(
            Phase::Work,
            self.state.round,
            &operation,
            None,
            Some(player),
            rounds::LifecycleEffect::None,
        )
        .event;
        event.result = Some(LifecycleResult::OptionalGuestTurnPassed { player });
        self.state.lifecycle_trace.push(event);
        for guest in &mut self.state.players[player].guest_workers {
            if guest.round == self.state.round
                && guest.space.is_none()
                && matches!(guest.timing, worker_availability::GuestPlacementTiming::CardGranted { source } if source.card() == CardId::Caregiver)
            {
                guest.use_decision = worker_availability::GuestUseDecision::Declined;
            }
        }
        self.handoff_person_turn(player);
        if self.state.current_player.is_none() {
            self.open_work_movements();
        }
        Ok(())
    }
}
