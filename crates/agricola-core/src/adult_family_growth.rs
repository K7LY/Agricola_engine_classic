//! Immediate adult growth uses real family facts without a worker action.
use crate::occupation_sources::RuleSource;
use crate::rounds::LifecycleEffect;
use crate::*;
use std::collections::VecDeque;
impl Game {
    pub(crate) fn completed_family_growths(
        &self,
    ) -> impl Iterator<Item = (usize, &FamilyGrowthFact)> {
        self.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::FamilyGrowBody)
            .filter_map(|event| event.family.as_ref().map(|fact| (event.actor, fact)))
            .chain(
                self.state
                    .lifecycle_trace
                    .iter()
                    .filter(|event| event.boundary.is_none())
                    .filter_map(|event| match (&event.actor, &event.result) {
                        (Some(player), Some(LifecycleResult::FamilyGrowth { fact, .. })) => {
                            Some((*player, fact))
                        }
                        _ => None,
                    }),
            )
    }
    pub(crate) fn occupied_beguine_courtyard(&self) -> Option<RuleSource> {
        let card = CardId::BeguineCourtyard;
        if !self.state.card_table.effect_is_active(card) {
            return None;
        }
        self.state.players.iter().find_map(|actor| {
            if !self.state.card_table.owned(actor.id).ok()?.contains(&card)
                || actor.farm.room_count() != 5
                || ![(0, 0), (1, 0), (0, 1), (0, 2), (1, 2)]
                    .into_iter()
                    .all(|(x, y)| {
                        matches!(
                            actor
                                .farm
                                .cell(farm::CellId::new(x, y).expect("courtyard is on the farm")),
                            farm::Cell::Room
                        )
                    })
            {
                return None;
            }
            self.state.card_table.rule_source(actor.id, card)
        })
    }

    pub(crate) fn queue_courtyard_adults(
        &mut self,
        previous: Option<RuleSource>,
        events: &[TraceEntry],
        lifecycle_start: usize,
    ) -> Result<(), RuleError> {
        let Some(source) = self.occupied_beguine_courtyard() else {
            return Ok(());
        };
        let player = source.user();
        if Some(source) == previous || self.free_family_pieces(player) == 0 {
            return Ok(());
        }
        let event = events
            .iter()
            .rev()
            .find_map(|e| Some((e.operation.as_ref()?.event_id, e.action_cause)))
            .or_else(|| {
                self.state.lifecycle_trace[lifecycle_start..]
                    .last()
                    .map(|e| (e.operation.event_id, e.action_cause))
            });
        let (parent, cause) = event.unwrap_or((source.activation_event_id(), None));
        let operation = self.operation("family-growth", Some(parent))?;
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::GrowAdultFamily {
                player,
                source,
                backyard_corner: None,
                field_shelter: false,
            },
        );
        for step in &mut queue {
            step.event.action_cause = cause;
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        self.refresh_lifecycle_state();
        Ok(())
    }
    fn adult_family_growth_source(&self, player: usize, source: RuleSource) -> bool {
        source.user() == player
            && source.card() == CardId::LateBloomer
            && self.state.card_table.rule_source_live(source)
    }
    fn adult_family_growth_eligible(&self, player: usize, source: RuleSource) -> bool {
        !(matches!(self.state.phase, Phase::Work | Phase::WorkPhaseComplete)
            && self.opportunist_final_action_taken(player))
            && self.adult_family_growth_source(player, source)
            && self
                .state
                .players
                .iter()
                .filter(|other| other.id != player)
                .all(|other| self.state.players[player].family_count() < other.family_count())
            && self.vacant_family_rooms(player) > 0
    }
    fn adult_family_growth_rooms(&self, player: usize) -> Vec<(Option<farm::CellId>, bool)> {
        self.growth_destinations_with_room_quota(
            player,
            None,
            cards::FamilyGrowthRoomRule::VacantRoomsOnly,
            1,
            1,
            false,
        )
        .into_iter()
        .filter_map(|room| match room {
            FamilyGrowthDestination::Supply
                if self.family_rooms_without_new_backyard(player) > 0 =>
            {
                Some((None, false))
            }
            FamilyGrowthDestination::Backyard { corner, .. } => Some((Some(corner), false)),
            FamilyGrowthDestination::FieldShelter {
                backyard_corner: None,
                ..
            } => Some((None, true)),
            _ => None,
        })
        .collect()
    }
    fn adult_family_growth_window(&self, player: usize) -> bool {
        self.state.phase != Phase::GameComplete
            && !std::iter::successors(self.state.pending.as_ref(), |pending| {
                pending.suspended_pending.as_deref()
            })
            .any(|pending| {
                pending.player == player
                    && matches!(
                        pending.stage,
                        Stage::FamilyGrowthChoice | Stage::FamilyGrowBefore | Stage::FamilyGrowBody
                    )
            })
            && !self
                .state
                .lifecycle
                .iter()
                .any(|step| matches!(step.effect, LifecycleEffect::GrowAdultFamily { .. }))
            && (self.state.phase == Phase::WorkPhaseComplete
                || !matches!(
                    self.active_decision_actions().as_slice(),
                    [] | [Command::Advance]
                ))
    }
    pub(crate) fn adult_family_growth_choices(&self, player: usize) -> Vec<Command> {
        let Some(source) = self
            .state
            .card_table
            .rule_source(player, CardId::LateBloomer)
        else {
            return vec![];
        };
        if !self.adult_family_growth_eligible(player, source)
            || !self.adult_family_growth_window(player)
        {
            return vec![];
        }
        self.adult_family_growth_rooms(player)
            .into_iter()
            .map(
                |(backyard_corner, field_shelter)| Command::GrowAdultFamily {
                    player,
                    source,
                    backyard_corner,
                    field_shelter,
                },
            )
            .collect()
    }
    pub(crate) fn grow_adult_family(
        &mut self,
        player: usize,
        source: RuleSource,
        backyard_corner: Option<farm::CellId>,
        field_shelter: bool,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if !self.adult_family_growth_window(player)
            || !self.adult_family_growth_eligible(player, source)
            || !self
                .adult_family_growth_rooms(player)
                .contains(&(backyard_corner, field_shelter))
        {
            return Err(RuleError::InvalidDecision(
                "immediate adult growth is unavailable".into(),
            ));
        }
        self.begin_conversion_attempt(player);
        if self
            .undo
            .as_ref()
            .is_none_or(|checkpoint| checkpoint.actor != player)
        {
            self.begin_attempt(player);
        }
        let operation =
            self.operation("family-growth", Some(source.physical().activation_event_id))?;
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::GrowAdultFamily {
                player,
                source,
                backyard_corner,
                field_shelter,
            },
        );
        if self.state.lifecycle.is_empty() && self.state.pending.is_none() {
            let resumes_work = self.state.phase == Phase::WorkPhaseComplete
                || self.state.phase == Phase::Work && self.active_work_movement_window().is_some();
            queue.push_back(LifecycleStep::new(
                if resumes_work {
                    Phase::Work
                } else {
                    self.state.phase
                },
                self.state.round,
                &operation,
                None,
                None,
                LifecycleEffect::RestoreDecisionPlayer {
                    player: if resumes_work {
                        Some(player)
                    } else {
                        self.state.current_player
                    },
                },
            ));
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn grow_adult_family_body(
        &mut self,
        player: usize,
        source: RuleSource,
        backyard_corner: Option<farm::CellId>,
        field_shelter: bool,
    ) -> Result<FamilyGrowthFact, RuleError> {
        let available = self.free_family_pieces(player) as usize;
        let count = if source.card() == CardId::BeguineCourtyard {
            if field_shelter
                || backyard_corner.is_some()
                || available == 0
                || self.occupied_beguine_courtyard() != Some(source)
            {
                return Err(RuleError::InvalidDecision(
                    "courtyard growth requires its completed five-room house and family supply"
                        .into(),
                ));
            }
            available
        } else {
            if !self.adult_family_growth_eligible(player, source)
                || !self
                    .adult_family_growth_rooms(player)
                    .contains(&(backyard_corner, field_shelter))
            {
                return Err(RuleError::InvalidDecision(
                    "adult growth source, size or room changed".into(),
                ));
            }
            1
        };
        if let Some(instructor) = self
            .state
            .card_table
            .rule_source(player, CardId::SkiInstructor)
            .filter(|source| self.source_uses(source.use_key()) == 0)
        {
            self.record_source_use(instructor.use_key(), None)?;
        }
        let actor = &mut self.state.players[player];
        let before_count = actor.family_count();
        let worker = actor.workers.len();
        actor.workers.resize(worker + count, None);
        if field_shelter {
            actor.field_shelter_resident = Some(worker);
        }
        if let Some(corner) = backyard_corner {
            self.admit_backyard_resident(player, worker, corner)?;
        }
        Ok(FamilyGrowthFact {
            before_count,
            after_count: before_count + count,
            newborn_workers: vec![],
            reed_hut_admission: None,
            origin: FamilyGrowthOrigin::ImmediateAdult {
                source,
                worker: (worker != before_count).then_some(worker),
            },
            requires_room: true,
        })
    }
}
