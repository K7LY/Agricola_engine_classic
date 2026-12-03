//! Real person placements on source cards are distinct from board actions.
use crate::card_table::CardPlayHistory;
use crate::occupation_sources::RuleSource;
use crate::rounds::LifecycleEffect;
use crate::*;
impl Game {
    pub(crate) fn card_person_eligible(
        &self,
        player: usize,
        worker: WorkerRef,
        card: CardId,
    ) -> bool {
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
            && !self.state.trace[self.state.round_context.work_trace_start..].iter().any(|entry| {
                entry.actor == player && entry.stage == Stage::WorkerPlaceBody
                    && entry.action_use.as_ref().and_then(|action| action.placement)
                        .is_some_and(|placement| matches!(placement.worker, WorkerRef::Family { .. }))
            })
            && !self.state.lifecycle_trace.iter().rev().take_while(|event| event.round == self.state.round).any(|event| {
                event.boundary.is_none() && matches!(event.result,
                    Some(LifecycleResult::CardWorkerPlacement { source, person: WorkerIdentity::Family { .. }, .. }) if source.user() == player
                )
            })
            && self.state.players.iter().any(|other| other.id != player && self.has_work_turn_opportunity(other.id))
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
    pub(crate) fn person_on_card(
        &self,
        player: usize,
        worker: WorkerRef,
    ) -> Option<CardPlayHistory> {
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
            match event.result.as_ref()? {
                LifecycleResult::CardWorkerPlacement {
                    source,
                    person: placed,
                    ..
                } if source.user() == player
                    && (*placed == person || Some(*placed) == admitted_resident) =>
                {
                    let physical = source.physical();
                    self.state.card_table.successful_plays().find(|played| {
                        played.card == physical.card
                            && played.owner == physical.owner
                            && played.event_id == physical.activation_event_id
                    })
                }
                _ => None,
            }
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
        if self.state.pending.is_some() || !self.state.lifecycle.is_empty() {
            return Err(RuleError::ResolutionPending);
        }
        if self.state.phase != Phase::Work || self.active_work_movement_window().is_some() {
            return Err(RuleError::InvalidDecision(
                "card placement requires ordinary work".into(),
            ));
        }
        let expected = self.state.current_player.ok_or(RuleError::SliceComplete)?;
        if expected != player {
            return Err(RuleError::WrongPlayer {
                expected,
                actual: player,
            });
        }
        self.require_available_person(player, worker)?;
        // The next queued early permission belongs to a later turn, after this pair.
        if !matches!(completion, PendingCompletion::PersonPairSecond { .. })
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
        if food > 0
            && !self.action_food_ability_payment_available(player, &goods(&[(Good::Food, food)]))
        {
            return Err(RuleError::InvalidDecision(
                "card placement food is unavailable".into(),
            ));
        }
        let person = self
            .worker_identity(player, worker)
            .expect("qualified person has an identity");
        self.begin_attempt(player);
        let turn = self.operation("work-turn", None)?;
        self.state.card_table.bind_occupation_lease_turn(
            self.state.round_context.work_id,
            player,
            turn.event_id,
        );
        let placement = self.operation("worker-place", Some(turn.event_id))?;
        if food > 0 {
            let payment = self.operation("goods-pay", Some(placement.event_id))?;
            let mut steps = std::collections::VecDeque::new();
            Self::queue_operation(
                &mut steps,
                Phase::Work,
                self.state.round,
                &payment,
                Some(player),
                LifecycleEffect::PayCardWorkerFood { source, person },
            );
            for step in &mut steps {
                step.event.subject = Some(LifecycleSubject::CardWorkerPlacement { source, person });
            }
            self.state.lifecycle.extend(steps);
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
                Phase::Work,
                self.state.round,
                &placement,
                boundary,
                Some(player),
                effect,
            );
            step.event.subject = Some(LifecycleSubject::CardWorkerPlacement { source, person });
            self.state.lifecycle.push_back(step);
        }
        self.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Work,
            self.state.round,
            &turn,
            None,
            Some(player),
            LifecycleEffect::EndCardWorkTurn { source, completion },
        ));
        Ok(())
    }
    pub(crate) fn card_worker_placement_actions(&self, player: usize) -> Vec<Command> {
        self.state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .iter()
            .filter(|&&card| {
                self.card_worker_quote(player, card).is_ok() && {
                    let food = Self::card_worker_food_cost(card);
                    food == 0
                        || self.action_food_ability_payment_available(
                            player,
                            &goods(&[(Good::Food, food)]),
                        )
                }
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
