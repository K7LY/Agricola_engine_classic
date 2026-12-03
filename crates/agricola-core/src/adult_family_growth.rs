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
    fn adult_family_growth_rooms(&self, player: usize) -> Vec<Option<farm::CellId>> {
        if self.free_family_pieces(player) == 0 {
            return vec![];
        }
        if self.family_rooms_without_new_backyard(player) > 0 {
            return vec![None];
        }
        self.backyard_growth_corners(player)
            .into_iter()
            .map(Some)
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
            .map(|backyard_corner| Command::GrowAdultFamily {
                player,
                source,
                backyard_corner,
            })
            .collect()
    }
    pub(crate) fn grow_adult_family(
        &mut self,
        player: usize,
        source: RuleSource,
        backyard_corner: Option<farm::CellId>,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if !self.adult_family_growth_window(player)
            || !self.adult_family_growth_eligible(player, source)
            || !self
                .adult_family_growth_rooms(player)
                .contains(&backyard_corner)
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
    ) -> Result<FamilyGrowthFact, RuleError> {
        if !self.adult_family_growth_eligible(player, source)
            || !self
                .adult_family_growth_rooms(player)
                .contains(&backyard_corner)
        {
            return Err(RuleError::InvalidDecision(
                "adult growth source, size or room changed".into(),
            ));
        }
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
        actor.workers.push(None);
        if let Some(corner) = backyard_corner {
            self.admit_backyard_resident(player, worker, corner)?;
        }
        Ok(FamilyGrowthFact {
            before_count,
            after_count: before_count + 1,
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
