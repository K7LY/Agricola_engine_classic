//! Additional placements spend a real worker without advancing the underlying turn.
use super::*;
use crate::rule_actions::PhaseGuestDestination;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdditionalPersonPlacement {
    pub worker: WorkerRef,
    pub destination: PhaseGuestDestination,
}

impl AdditionalPersonPlacement {
    fn from_action(action: cards::GrantedAction) -> Self {
        let (worker, destination) = match action {
            cards::GrantedAction::PlacePersonOnBoard { worker, space } => {
                (worker, PhaseGuestDestination::ActionSpace { space })
            }
            cards::GrantedAction::PlacePersonOnCard { worker, card } => {
                (worker, PhaseGuestDestination::Card { card })
            }
            _ => unreachable!("additional person grant must place an actual person"),
        };
        Self {
            worker,
            destination,
        }
    }
}

impl Game {
    pub(crate) fn school_dropout_newborns(&self, player: usize) -> BTreeSet<usize> {
        let actor = &self.state.players[player];
        if actor.newborns.is_empty()
            || actor.people().into_iter().any(|worker| {
                self.person_availability(player, worker)
                    .is_ok_and(|availability| {
                        matches!(
                            availability,
                            worker_availability::WorkerAvailability::Available
                                | worker_availability::WorkerAvailability::AwaitingGuestDecision
                        )
                    })
            })
            || self.has_committed_temporary_guest(player)
        {
            return BTreeSet::new();
        }

        let work_trace = &self.state.trace[self.state.round_context.work_trace_start..];
        work_trace
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.actor == player && entry.stage == Stage::FamilyGrowBody)
            .filter(|(index, birth)| {
                !work_trace[index + 1..].iter().any(|entry| {
                    entry.actor == player
                        && entry.stage == Stage::ActionUseAfter
                        && entry.action_cause != birth.action_cause
                        && self.scheduled_space_round(&entry.space).is_some()
                        && entry.action_use.as_ref().is_some_and(|action| {
                            action.placement.is_some() || action.movement.is_some()
                        })
                })
            })
            .filter_map(|(_, entry)| entry.family.as_ref())
            .filter(|birth| !matches!(birth.origin, FamilyGrowthOrigin::ImmediateAdult { .. }))
            .flat_map(FamilyGrowthFact::offspring_workers)
            .filter(|worker| actor.newborns.contains(worker))
            .collect()
    }

    pub(crate) fn release_newborn_for_placement(&mut self, player: usize, worker: usize) {
        let actor = &mut self.state.players[player];
        actor.newborns.remove(&worker);
        // Newborns share the growing person's space before their first placement.
        actor.workers[worker] = None;
    }

    pub(crate) fn projected_additional_person_placements(
        &self,
        player: usize,
        mature: Option<usize>,
    ) -> Vec<AdditionalPersonPlacement> {
        let mut projection = self.clone();
        if let Some(worker) = mature {
            projection.release_newborn_for_placement(player, worker);
        }
        projection.state.current_player = Some(player);
        projection.state.pending = None;
        projection.state.lifecycle.clear();
        projection
            .additional_person_placements(player)
            .into_iter()
            .map(AdditionalPersonPlacement::from_action)
            .filter(|placement| {
                mature.is_none_or(|worker| placement.worker == WorkerRef::Family { index: worker })
            })
            .collect()
    }
}
