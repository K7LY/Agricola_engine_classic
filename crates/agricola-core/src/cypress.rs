use crate::card_table::CardPlayHistory;
use crate::rounds::LifecycleEffect;
use crate::{
    CardId, Game, LifecycleEvent, LifecycleResult, LifecycleSubject, Pending, Player, RuleError,
    WorkerRef,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyMemberRemoved {
    pub source: CardPlayHistory,
    pub worker: usize,
    pub space: String,
    pub work_turn_event_id: u64,
}

impl Game {
    fn cypress_removal(
        &self,
        pending: &Pending,
        source: CardPlayHistory,
    ) -> Option<FamilyMemberRemoved> {
        if pending.player != source.owner
            || pending.card_event_id != Some(source.event_id)
            || pending.card_play.as_ref()?.card() != CardId::Cypress
            || self.state.players[pending.player].family_count() != 3
        {
            return None;
        }
        let WorkerRef::Family { index } =
            self.acting_worker_for_pending(pending.player, pending)?
        else {
            return None;
        };
        let action = pending.worker_action()?;
        Some(FamilyMemberRemoved {
            source,
            worker: index,
            space: action.space.clone(),
            work_turn_event_id: action.work_turn_event_id,
        })
    }

    pub(crate) fn queue_cypress_removal(
        &mut self,
        pending: &Pending,
        activation_event_id: u64,
    ) -> Result<(), RuleError> {
        let source = self
            .state
            .card_table
            .successful_plays()
            .find(|played| {
                played.owner == pending.player
                    && played.card == CardId::Cypress
                    && played.event_id == activation_event_id
            })
            .ok_or_else(|| RuleError::InvalidDecision("Cypress is missing its play".into()))?;
        let removed = self.cypress_removal(pending, source).ok_or_else(|| {
            RuleError::InvalidDecision("Cypress requires its acting family member".into())
        })?;
        let operation = self.operation("worker-remove", Some(activation_event_id))?;
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(pending.player),
            LifecycleEffect::RemovePlayingWorker {
                removed: removed.clone(),
            },
        );
        for step in &mut queue {
            step.event.action_cause = pending.action_cause();
            step.event.subject = Some(LifecycleSubject::FamilyMemberRemoved {
                removed: removed.clone(),
            });
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        Ok(())
    }

    pub(crate) fn remove_cypress_family(
        &mut self,
        removed: &FamilyMemberRemoved,
        event: &LifecycleEvent,
    ) -> Result<(), RuleError> {
        let source = removed.source;
        if source.card != CardId::Cypress
            || event.boundary.is_some()
            || event.actor != Some(source.owner)
            || event.round != source.round
            || event.operation.target != "worker-remove"
            || event.operation.parent_event_id != Some(source.event_id)
            || !self
                .state
                .card_table
                .successful_plays()
                .any(|played| played == source)
            || self
                .state
                .pending
                .as_ref()
                .and_then(|pending| self.cypress_removal(pending, source))
                .as_ref()
                != Some(removed)
        {
            return Err(RuleError::InvalidDecision(
                "Cypress lost its acting family member".into(),
            ));
        }
        let actor = &mut self.state.players[source.owner];
        actor.workers[removed.worker] = None;
        actor
            .family_absences
            .insert(removed.worker, crate::FamilyAbsence::Retired { source });
        Ok(())
    }

    pub(crate) fn validate_family_retirement(
        &self,
        player: usize,
        actor: &Player,
    ) -> Result<(), RuleError> {
        let recorded: BTreeMap<_, _> = self
            .state
            .lifecycle_trace
            .iter()
            .filter_map(|event| match &event.result {
                Some(LifecycleResult::FamilyMemberRemoved { removed })
                    if event.boundary.is_none()
                        && removed.source.owner == player
                        && removed.source.card == CardId::Cypress =>
                {
                    Some((removed.worker, removed.source))
                }
                _ => None,
            })
            .collect();
        let retired: BTreeMap<_, _> = actor
            .family_absences
            .iter()
            .filter_map(|(&index, absence)| match *absence {
                crate::FamilyAbsence::Retired { source } if source.card == CardId::Cypress => {
                    Some((index, source))
                }
                _ => None,
            })
            .collect();
        if retired != recorded {
            return Err(RuleError::InvalidSnapshot(
                "retired family slots must follow successful removals".into(),
            ));
        }
        Ok(())
    }
}
