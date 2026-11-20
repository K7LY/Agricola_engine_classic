//! A passing card exchanges one actual stable for one free wooden room.
use super::*;
use crate::{
    card_table::CardPlayHistory,
    farm::CellId,
    rounds::{LifecycleEffect, LifecycleStep},
};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemodelChoice {
    pub stable: CellId,
    pub room: CellId,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemodelObservation {
    pub source: CardPlayHistory,
    pub choices: Vec<RemodelChoice>,
}
fn remodel_choice_iter(farm: &Farm) -> impl Iterator<Item = RemodelChoice> + '_ {
    farm.stables()
        .into_iter()
        .filter(move |&stable| {
            farm.material() == farm::HouseMaterial::Wood
                && farm.stable_family_room() != Some(stable)
        })
        .flat_map(move |stable| {
            farm.legal_room_cells()
                .into_iter()
                .chain([stable])
                .filter_map(move |room| {
                    farm.remodel_stable_to_room(stable, room)
                        .ok()
                        .map(|_| RemodelChoice { stable, room })
                })
        })
}
pub(crate) fn has_remodel_choice(farm: &Farm) -> bool {
    remodel_choice_iter(farm).next().is_some()
}
pub(crate) fn remodel_choices(farm: &Farm) -> Vec<RemodelChoice> {
    remodel_choice_iter(farm).collect()
}
impl Game {
    fn validate_remodel(
        &self,
        source: CardPlayHistory,
        choice: RemodelChoice,
    ) -> Result<Farm, RuleError> {
        if source.card != CardId::Remodeling
            || self.stored_good_source(source.owner, source.card) != Some(source)
        {
            return Err(RuleError::InvalidDecision(
                "remodeling lost its actual card-play source".into(),
            ));
        }
        self.state.players[source.owner]
            .farm
            .remodel_stable_to_room(choice.stable, choice.room)
            .map_err(|e| RuleError::InvalidDecision(e.to_string()))
    }
    pub(crate) fn queue_immediate_remodel(
        &mut self,
        source: CardPlayHistory,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        if !has_remodel_choice(&self.state.players[source.owner].farm) {
            return Err(RuleError::InvalidDecision(
                "no legal stable and room exchange".into(),
            ));
        }
        let mut marker = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &OperationRef {
                target: "card-play".into(),
                event_id: source.event_id,
                parent_event_id: None,
            },
            None,
            Some(source.owner),
            LifecycleEffect::AwaitImmediateRemodel { source },
        );
        marker.event.action_cause = cause;
        self.state.lifecycle.push_front(marker);
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn immediate_remodel_observation(&self) -> Option<RemodelObservation> {
        let LifecycleEffect::AwaitImmediateRemodel { source } =
            self.state.lifecycle.front()?.effect
        else {
            return None;
        };
        Some(RemodelObservation {
            source,
            choices: remodel_choices(&self.state.players[source.owner].farm),
        })
    }
    pub(crate) fn choose_immediate_remodel(
        &mut self,
        player: usize,
        source_card: CardId,
        choice: RemodelChoice,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let observed = self
            .immediate_remodel_observation()
            .ok_or_else(|| RuleError::InvalidDecision("no remodeling choice is pending".into()))?;
        if observed.source.owner != player {
            return Err(RuleError::WrongPlayer {
                expected: observed.source.owner,
                actual: player,
            });
        }
        if source_card != observed.source.card {
            return Err(RuleError::InvalidDecision(
                "remodeling source does not match".into(),
            ));
        }
        self.validate_remodel(observed.source, choice)?;
        let marker = self
            .state
            .lifecycle
            .pop_front()
            .expect("observed remodeling marker");
        let extension = self.operation("house-extend", Some(observed.source.event_id))?;
        let room = self.operation("room-build", Some(extension.event_id))?;
        let mut queue = VecDeque::new();
        for boundary in [Boundary::Start, Boundary::Before] {
            queue.push_back(LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &extension,
                Some(boundary),
                Some(player),
                LifecycleEffect::None,
            ));
        }
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &room,
            Some(player),
            LifecycleEffect::BuildImmediateRemodel {
                source: observed.source,
                choice,
                extension: extension.clone(),
            },
        );
        for boundary in [Boundary::After, Boundary::End] {
            queue.push_back(LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &extension,
                Some(boundary),
                Some(player),
                LifecycleEffect::None,
            ));
        }
        for step in &mut queue {
            step.event.action_cause = marker.event.action_cause;
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn build_immediate_remodel(
        &mut self,
        source: CardPlayHistory,
        choice: RemodelChoice,
    ) -> Result<LifecycleResult, RuleError> {
        let after = self.validate_remodel(source, choice)?;
        let before = std::mem::replace(&mut self.state.players[source.owner].farm, after.clone());
        Ok(LifecycleResult::Remodeling {
            source,
            choice,
            before: Box::new(before),
            after: Box::new(after),
        })
    }
}
