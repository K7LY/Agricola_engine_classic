//! Real person placements on source cards are distinct from board actions.
use crate::card_table::CardPlayHistory;
use crate::occupation_sources::RuleSource;
use crate::rounds::LifecycleEffect;
use crate::*;
use std::collections::VecDeque;
impl Game {
    pub(crate) fn card_person_eligible(
        &self,
        player: usize,
        worker: WorkerRef,
        card: CardId,
    ) -> bool {
        if self.is_shelter_worker(player, worker)
            || self.oyster_requires_skip_before(player, worker)
            || self.anatomist_guest_source(player, worker).is_some()
        {
            return false;
        }

        if card == CardId::GoldenEarring {
            return self.current_round_placements(player).take(2).count() == 1;
        }
        if card == CardId::Collector {
            return self
                .state
                .card_table
                .rule_source(player, card)
                .is_some_and(|source| {
                    self.source_uses(source.use_key()) < 4
                        && !self.source_used_in_round(source.use_key())
                });
        }
        if card == CardId::CanalBoatman {
            return matches!(worker, WorkerRef::Family { .. })
                && self
                    .state
                    .card_table
                    .rule_source(player, card)
                    .is_some_and(|source| {
                        self.canal_boatman_uses_this_round(source)
                            < self.canal_boatman_visits_this_round(source)
                    });
        }
        if card != CardId::Chef {
            return true;
        }
        matches!(worker, WorkerRef::Family { .. })
            && !self.placed_family_this_round(player)
            && self
                .state
                .players
                .iter()
                .any(|other| other.id != player && self.has_work_turn_opportunity(other.id))
    }

    pub(crate) fn placed_family_this_round(&self, player: usize) -> bool {
        self.state.trace[self.state.round_context.work_trace_start..].iter().any(|entry| {
                entry.actor == player && entry.stage == Stage::WorkerPlaceBody
                    && entry.action_use.as_ref().and_then(|action| action.placement)
                        .is_some_and(|placement| matches!(placement.worker, WorkerRef::Family { .. }))
            })
            || self.state.lifecycle_trace.iter().rev().take_while(|event| event.round == self.state.round).any(|event| {
                event.boundary.is_none() && matches!(event.result,
                    Some(LifecycleResult::CardWorkerPlacement { source, person: WorkerIdentity::Family { .. }, .. }) if source.user() == player
                )
            })
    }

    pub(crate) fn deposit_golden_earring_grain(
        &mut self,
        source: RuleSource,
    ) -> Result<(), RuleError> {
        if let Some(state) = self
            .state
            .card_animal_states
            .iter_mut()
            .find(|state| state.source == source)
        {
            let card_animals::CardAnimalHolding::StoredGoods { goods } = &mut state.holding else {
                return Err(RuleError::InvalidDecision(
                    "Golden Earring lost its grain stock".into(),
                ));
            };
            let grain = goods.entry(Good::Grain).or_default();
            *grain = grain
                .checked_add(1)
                .ok_or_else(|| RuleError::InvalidDecision("grain marker overflow".into()))?;
        } else {
            self.state.card_animal_states.push(CardAnimalState {
                source,
                holding: card_animals::CardAnimalHolding::StoredGoods {
                    goods: goods(&[(Good::Grain, 1)]),
                },
            });
        }
        Ok(())
    }
    fn canal_boatman_visits_this_round(&self, source: RuleSource) -> usize {
        self.state.trace[self.state.round_context.work_trace_start..]
            .iter()
            .filter(|entry| {
                entry.actor == source.user()
                    && entry.stage == Stage::ActionUseAfter
                    && matches!(entry.space.as_str(), "fishing" | "reed_bank")
                    && entry
                        .operation
                        .as_ref()
                        .is_some_and(|operation| operation.event_id > source.activation_event_id())
            })
            .count()
    }

    fn canal_boatman_uses_this_round(&self, source: RuleSource) -> usize {
        self.state.lifecycle_trace.iter().rev().take_while(|event| event.round == self.state.round).filter(|event| {
            event.boundary.is_none()
                && matches!(event.result, Some(LifecycleResult::CardWorkerPlacement { source: placed, .. }) if placed == source)
        }).count()
    }

    pub(crate) fn card_worker_food_cost(card: CardId) -> u32 {
        cards::card(card)
            .expect("supported placement card")
            .modifiers
            .into_iter()
            .find_map(|modifier| match modifier {
                cards::Modifier::CardWorkerPlacement { food_cost, .. } => {
                    food_cost.map(std::num::NonZeroU32::get)
                }
                _ => None,
            })
            .unwrap_or(0)
    }

    pub(crate) fn can_pay_card_worker_food(&self, player: usize, card: CardId) -> bool {
        let food = Self::card_worker_food_cost(card);
        food == 0
            || self.action_food_ability_payment_available(player, &goods(&[(Good::Food, food)]))
    }

    pub(crate) fn pay_card_worker_food(
        &mut self,
        source: RuleSource,
        person: WorkerIdentity,
    ) -> Result<Inventory, RuleError> {
        let player = source.user();
        let worker = self
            .resolve_worker_identity(player, person)
            .ok_or_else(|| {
                RuleError::InvalidDecision("card placement worker is unavailable".into())
            })?;
        self.require_available_person(player, worker)?;
        let food = Self::card_worker_food_cost(source.card());
        if food == 0
            || self.card_worker_quote(player, source.card())?.0 != source
            || !self.card_person_eligible(player, worker, source.card())
        {
            return Err(RuleError::InvalidDecision(
                "card placement payment source changed".into(),
            ));
        }
        let payment = goods(&[(Good::Food, food)]);
        farm_actions::pay_inventory(&mut self.state.players[player].inventory, &payment)?;
        Ok(payment)
    }

    pub(crate) fn card_worker_food_paid(
        &self,
        source: RuleSource,
        person: WorkerIdentity,
        placement: u64,
    ) -> bool {
        let food = Self::card_worker_food_cost(source.card());
        food == 0 || self.state.lifecycle_trace.iter().rev().take_while(|event| event.round == self.state.round).any(|event| {
            event.boundary.is_none() && event.operation.parent_event_id == Some(placement)
                && event.subject == Some(LifecycleSubject::CardWorkerPlacement { source, person })
                && matches!(&event.result, Some(LifecycleResult::Payment { goods }) if goods.get(&Good::Food) == Some(&food))
        })
    }

    pub(crate) fn card_worker_quote(
        &self,
        player: usize,
        card: CardId,
    ) -> Result<(RuleSource, u32), RuleError> {
        check_player(player)?;
        let definition = cards::card(card)
            .map_err(|error| RuleError::InvalidDecision(format!("card: {error}")))?;
        let points = definition
            .modifiers
            .iter()
            .find_map(|modifier| match modifier {
                cards::Modifier::CardWorkerPlacement { points, .. } => Some(*points),
                _ => None,
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("card does not accept person placements".into())
            })?;
        let source = self
            .state
            .card_table
            .rule_source(player, card)
            .ok_or_else(|| {
                RuleError::InvalidDecision("card placement rule source is unavailable".into())
            })?;
        Ok((source, points))
    }
    pub(crate) fn bothy_visitor(&self, player: usize, action_id: u64) -> Option<(WorkerRef, Good)> {
        let pending = self.state.pending.as_ref()?;
        if pending.action_event_id != action_id || pending.player != player {
            return None;
        }
        let crop = match pending.space.as_str() {
            "plow_field" => Good::Grain,
            "plow_and_sow" => Good::Vegetable,
            _ => return None,
        };
        let worker = pending.action_use.placement.map(|p| p.worker).or_else(|| {
            pending.action_use.movement.as_ref().and_then(|movement| {
                self.resolve_worker_identity(player, movement.worker.identity())
            })
        })?;
        (self.state.players[player]
            .person_location(worker)?
            .as_deref()
            == Some(pending.space.as_str()))
        .then_some((worker, crop))
    }
    pub(crate) fn person_on_card(
        &self,
        player: usize,
        worker: WorkerRef,
    ) -> Option<CardPlayHistory> {
        if let WorkerRef::Guest { index } = worker
            && self
                .state
                .players
                .get(player)
                .and_then(|actor| actor.guest_workers.get(index))
                .is_some_and(|guest| {
                    matches!(
                        guest.timing,
                        worker_availability::GuestPlacementTiming::PhaseAction { .. }
                    ) && guest.use_decision == worker_availability::GuestUseDecision::Declined
                })
        {
            return None;
        }
        let person = self.worker_identity(player, worker)?;
        // Admission changes family membership without granting the resident a second turn.
        let admitted_resident = match person {
            WorkerIdentity::Family { index } => self.state.trace
                [self.state.round_context.work_trace_start..]
                .iter()
                .filter(|event| event.actor == player && event.stage == Stage::FamilyGrowBody)
                .find_map(|event| {
                    let admission = event.family.as_ref()?.reed_hut_admission.as_ref()?;
                    (admission.family_worker == index).then_some(WorkerIdentity::ReedHut {
                        activation_event_id: admission.activation_event_id,
                    })
                }),
            _ => None,
        };
        self.state.lifecycle_trace.iter().find_map(|event| {
            if event.round != self.state.round || event.boundary.is_some() {
                return None;
            }
            let (source, placed) = match event.result.as_ref()? {
                LifecycleResult::MovedToBothy { source, person } => (source.source, *person),
                LifecycleResult::CardWorkerPlacement {
                    source,
                    person: placed,
                    ..
                } => (*source, *placed),
                _ => return None,
            };
            if source.user() != player || (placed != person && Some(placed) != admitted_resident) {
                return None;
            }
            let physical = source.physical();
            self.state.card_table.successful_plays().find(|played| {
                played.card == physical.card
                    && played.owner == physical.owner
                    && played.event_id == physical.activation_event_id
            })
        })
    }
    pub(crate) fn place_person_on_card(
        &mut self,
        player: usize,
        worker: WorkerRef,
        card: CardId,
    ) -> Result<(), RuleError> {
        if self.person_pair_origin().is_some() {
            return self.place_person_pair(
                player,
                worker,
                cards::PersonPlacementDestination::Card(card),
            );
        }
        self.begin_card_person_turn(player, worker, card, PendingCompletion::WorkHandoff)
    }

    pub(crate) fn begin_card_person_turn(
        &mut self,
        player: usize,
        worker: WorkerRef,
        card: CardId,
        completion: PendingCompletion,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let enclosing_turn = completion.enclosing_work_turn();
        let phase_guest = matches!(completion, PendingCompletion::PhaseGuestAction { .. });
        if enclosing_turn.is_none()
            && (self.state.pending.is_some() || !self.state.lifecycle.is_empty())
        {
            return Err(RuleError::ResolutionPending);
        }
        if !phase_guest
            && (self.state.phase != Phase::Work || self.active_work_movement_window().is_some())
        {
            return Err(RuleError::InvalidDecision(
                "card placement requires ordinary work".into(),
            ));
        }
        let additional = matches!(
            completion,
            PendingCompletion::AdditionalTimingPlacement { .. }
        );
        if !additional {
            let expected = self.state.current_player.ok_or(RuleError::SliceComplete)?;
            if expected != player {
                return Err(RuleError::WrongPlayer {
                    expected,
                    actual: player,
                });
            }
        }
        self.require_available_person(player, worker)?;
        // The next queued early permission belongs to a later turn, after this pair.
        if enclosing_turn.is_none()
            && !phase_guest
            && !additional
            && !matches!(completion, PendingCompletion::PersonPairSecond { .. })
            && !self.early_work_worker_allowed(player, worker)
        {
            return Err(RuleError::InvalidDecision(
                "early turn requires its authorized person".into(),
            ));
        }
        if !self.card_person_eligible(player, worker, card) {
            return Err(RuleError::InvalidDecision(
                "person is ineligible for the card placement".into(),
            ));
        }
        let (source, bonus_points) = self.card_worker_quote(player, card)?;
        let food = Self::card_worker_food_cost(card);
        if !self.can_pay_card_worker_food(player, card) {
            return Err(RuleError::InvalidDecision(
                "card placement food is unavailable".into(),
            ));
        }
        let person = self
            .worker_identity(player, worker)
            .expect("qualified person has an identity");
        let turn = if let Some(event_id) = enclosing_turn {
            OperationRef {
                event_id,
                parent_event_id: None,
                target: "work-turn".into(),
            }
        } else if let PendingCompletion::PhaseGuestAction { phase_event_id, .. } = completion {
            self.operation("work-turn", Some(phase_event_id))?
        } else {
            if !additional {
                self.begin_attempt(player);
            }
            let turn = self.operation("work-turn", None)?;
            self.state.card_table.bind_occupation_lease_turn(
                self.state.round_context.work_id,
                player,
                turn.event_id,
            );
            turn
        };
        let placement = self.operation("worker-place", Some(turn.event_id))?;
        let mut steps = VecDeque::new();
        if food > 0 {
            let payment = self.operation("goods-pay", Some(placement.event_id))?;
            Self::queue_operation(
                &mut steps,
                self.state.phase,
                self.state.round,
                &payment,
                Some(player),
                LifecycleEffect::PayCardWorkerFood { source, person },
            );
            for step in &mut steps {
                step.event.subject = Some(LifecycleSubject::CardWorkerPlacement { source, person });
            }
        }
        for (boundary, effect) in [
            (Some(Boundary::Before), LifecycleEffect::None),
            (
                None,
                LifecycleEffect::PlacePersonOnCard {
                    source,
                    person,
                    bonus_points,
                    pair_source: match completion {
                        PendingCompletion::PersonPairSecond { source, .. } => Some(source),
                        _ => None,
                    },
                },
            ),
            (Some(Boundary::After), LifecycleEffect::None),
        ] {
            let mut step = LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &placement,
                boundary,
                Some(player),
                effect,
            );
            step.event.subject = Some(LifecycleSubject::CardWorkerPlacement { source, person });
            steps.push_back(step);
        }
        if enclosing_turn.is_none() {
            steps.push_back(LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &turn,
                None,
                Some(player),
                LifecycleEffect::EndCardWorkTurn { source, completion },
            ));
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }
    pub(crate) fn card_worker_placement_actions(&self, player: usize) -> Vec<Command> {
        self.state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .iter()
            .filter(|&&card| {
                self.card_worker_quote(player, card).is_ok()
                    && self.can_pay_card_worker_food(player, card)
            })
            .flat_map(|&card| {
                self.state.players[player]
                    .people()
                    .into_iter()
                    .filter(move |&worker| {
                        self.person_availability(player, worker)
                            .is_ok_and(|availability| availability.is_available())
                            && self.early_work_worker_allowed(player, worker)
                            && self.card_person_eligible(player, worker, card)
                    })
                    .map(move |worker| Command::PlacePersonOnCard {
                        player,
                        worker,
                        card,
                    })
            })
            .collect()
    }
    pub(crate) fn handoff_person_turn(&mut self, player: usize) {
        let early = self.consume_early_work_turn(player);
        self.state.current_player = if early {
            self.next_early_work_turn_player().or_else(|| {
                (0..PLAYER_COUNT)
                    .map(|offset| (self.state.round_starting_player + offset) % PLAYER_COUNT)
                    .find(|&actor| self.has_work_turn_opportunity(actor))
            })
        } else if !self.late_group_member(player) && self.late_group_ready() {
            (0..PLAYER_COUNT)
                .map(|offset| (self.state.round_starting_player + offset) % PLAYER_COUNT)
                .find(|&actor| self.has_work_turn_opportunity(actor))
        } else {
            (1..=PLAYER_COUNT)
                .map(|offset| (player + offset) % PLAYER_COUNT)
                .find(|&actor| self.has_work_turn_opportunity(actor))
        };
        if self.state.current_player.is_none() {
            self.state.phase = Phase::WorkPhaseComplete;
        } else {
            self.state.card_table.expire_occupation_lease(
                crate::occupation_sources::LeaseExpiry::WorkPhaseEnd {
                    event_id: self.state.round_context.work_id,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worker_availability::WorkerAvailability;

    #[test]
    fn chef_uses_the_first_family_turn_and_restricts_the_replacement_guest() {
        let mut game = Game::new(107, 0).unwrap();
        game.state.card_table = CardTable::new([
            vec![CardId::Chef, CardId::Freeloader, CardId::Lasso],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory =
            goods(&[(Good::Food, 2), (Good::Wood, 3), (Good::Reed, 3)]);
        for card in [CardId::Chef, CardId::Freeloader, CardId::Lasso] {
            let play = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
                    (card != CardId::Lasso).then_some(0),
                    1,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(play, event).unwrap();
        }
        assert!(
            game.person_pair_source(
                0,
                cards::PersonPlacementDestination::Card(CardId::Chef),
                cards::PersonPlacementDestination::ActionSpace("day_laborer"),
            )
            .is_none()
        );
        let family = WorkerRef::Family { index: 0 };
        let place = Command::PlacePersonOnCard {
            player: 0,
            worker: family,
            card: CardId::Chef,
        };
        assert!(game.legal_actions().contains(&place));
        game.apply("chef-placement", place).unwrap();
        for index in 0..12 {
            if game.state.lifecycle.is_empty() {
                break;
            }
            game.apply(&format!("chef-step-{index}"), Command::Advance)
                .unwrap();
        }
        assert!(matches!(
            game.person_availability(0, family).unwrap(),
            WorkerAvailability::PlacedOnCard { .. }
        ));
        assert_eq!(game.state.players[0].inventory[&Good::Food], 4);
        assert_eq!(game.state.current_player, Some(1));
        assert!(game.state.trace.is_empty());
        assert_eq!(game.worked_people_at_end(0), 0);
        let guest = WorkerRef::Guest { index: 0 };
        assert!(game.person_availability(0, guest).unwrap().is_available());
        assert!(
            game.placement_permission(0, guest, "starting_player")
                .is_err()
        );
        assert!(
            game.placement_permission(0, WorkerRef::Family { index: 1 }, "starting_player")
                .is_ok()
        );
        assert!(!game.card_person_eligible(0, WorkerRef::Family { index: 1 }, CardId::Chef));
    }
}
