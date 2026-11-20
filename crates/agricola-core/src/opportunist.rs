//! Direct action takes and actual ability receipts establish final-action bonuses.
use crate::*;
const MATERIALS: [Good; 4] = [Good::Wood, Good::Clay, Good::Reed, Good::Stone];
fn direct_bundle(bundle: &GoodsFact, space: &str) -> bool {
    bundle.base
        && match &bundle.from {
            GoodsSource::GeneralStock => true,
            GoodsSource::ActionSpace { space: from } => from == space,
            _ => false,
        }
}

impl Game {
    fn only_uncommitted_guests_remain(&self, player: usize) -> bool {
        use worker_availability::{GuestPlacementTiming, GuestUseDecision, WorkerAvailability};
        if self.has_committed_temporary_guest(player) {
            return false;
        }
        let actor = &self.state.players[player];
        let mut found = false;
        for person in actor.people() {
            let Ok(availability) = self.base_person_availability(player, person) else {
                return false;
            };
            if !matches!(
                availability,
                WorkerAvailability::Available | WorkerAvailability::AwaitingGuestDecision
            ) {
                continue;
            }
            let WorkerRef::Guest { index } = person else {
                return false;
            };
            let guest = &actor.guest_workers[index];
            if !matches!(guest.timing, GuestPlacementTiming::RoundGranted { source } if source.card() == CardId::LateSleeper)
                && !(guest.timing == GuestPlacementTiming::AfterOrdinaryPeople
                    && guest.use_decision == GuestUseDecision::Undecided)
            {
                return false;
            }
            found = true;
        }
        found
    }
    pub(crate) fn new_direct_action_resources(
        &self,
        owner: usize,
        cause: Option<ActionUseCause>,
    ) -> Vec<Good> {
        let Some(cause) = cause.filter(|c| c.player == owner) else {
            return vec![];
        };
        let mut seen = std::collections::BTreeSet::new();
        for event in self.state.trace[self.state.round_context.work_trace_start..]
            .iter()
            .filter(|e| e.stage == Stage::GoodsTakeBody)
        {
            let mut taken = Inventory::new();
            for b in event
                .goods
                .iter()
                .filter(|b| direct_bundle(b, &event.space))
            {
                add_goods(&mut taken, &b.goods);
            }
            // A held Mail Coach bundle still belongs to the actual take; its later receipt adds no new take.
            for receipt in self
                .state
                .round_context
                .deferred_action_receipts
                .iter()
                .filter(|r| Some(r.cause) == event.action_cause)
            {
                for b in receipt
                    .bundles
                    .iter()
                    .filter(|b| direct_bundle(b, &event.space))
                {
                    add_goods(&mut taken, &b.goods);
                }
            }
            let current: Vec<_> = MATERIALS
                .into_iter()
                .filter(|g| taken.get(g).copied().unwrap_or(0) > 0)
                .collect();
            if event.action_cause == Some(cause) {
                return current.into_iter().filter(|g| !seen.contains(g)).collect();
            }
            seen.extend(current);
        }
        vec![]
    }
    pub(crate) fn owner_final_action_available(
        &self,
        owner: usize,
        cause: Option<ActionUseCause>,
    ) -> bool {
        let Some(cause) = cause.filter(|c| c.player == owner) else {
            return false;
        };
        (!self.has_qualified_person(owner) || self.only_uncommitted_guests_remain(owner))
            && !self.opportunist_final_action_taken(owner)
            && self
                .state
                .pending
                .as_ref()
                .and_then(Pending::worker_action)
                .is_some_and(|p| {
                    p.action_cause() == Some(cause)
                        && !p
                            .golem_repeat
                            .is_some_and(|r| r.stage == golem::RepeatStage::First)
                })
    }
    pub(crate) fn owner_completed_movement_action(
        &self,
        owner: usize,
        cause: Option<ActionUseCause>,
    ) -> bool {
        self.owner_final_action_available(owner, cause)
            && self
                .action_receipt_facts()
                .is_some_and(|f| Some(f.cause) == cause && f.goods.movement.is_some())
    }
    pub(crate) fn opportunist_final_action_taken(&self, player: usize) -> bool {
        if !self
            .state
            .card_table
            .successful_plays()
            .any(|play| play.card == CardId::Opportunist)
        {
            return false;
        }
        self.state.lifecycle_trace.iter().any(|event| {
            if event.round != self.state.round || event.boundary.is_some() {
                return false;
            }
            let Some(LifecycleResult::AbilityReceipt { source, goods, .. }) = &event.result else {
                return false;
            };
            let Some(cause) = event.action_cause.filter(|c| c.player == player) else {
                return false;
            };
            if source.card() != CardId::Opportunist
                || source.source.user() != player
                || goods.values().all(|&n| n == 0)
            {
                return false;
            }
            let condition = source.key.ability_index().and_then(|i| {
                cards::card(source.card())
                    .ok()?
                    .abilities
                    .get(usize::from(i))
                    .map(|a| a.condition.clone())
            });
            self.state.trace[self.state.round_context.work_trace_start..]
                .iter()
                .any(|e| {
                    e.actor == player
                        && e.stage == Stage::ActionUseAfter
                        && e.action_cause == Some(cause)
                        && e.action_use.as_ref().is_some_and(|a| match condition {
                            Some(cards::Condition::OwnerFinalPlacementAction) => {
                                a.placement.is_some()
                            }
                            Some(cards::Condition::OwnerFinalMovementAction) => {
                                a.movement.is_some()
                            }
                            _ => false,
                        })
                })
        })
    }
}
