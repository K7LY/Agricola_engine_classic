use crate::{
    CardId, Game, Pending, PendingCompletion, Phase, RuleError, WorkerRef,
    stored_goods::PlacementPermission,
};

const SPACE: &str = "family_growth_then_minor";

impl Game {
    pub(crate) fn back_door_people(&self, player: usize) -> Vec<WorkerRef> {
        if self.state.phase != Phase::Work
            || !matches!(self.scheduled_space_round(SPACE), Some(round) if round <= self.state.round)
            || !self.state.spaces.iter().any(|space| space.id == SPACE)
            || self.action_space_fee(player, SPACE).is_err()
        {
            return vec![];
        }
        self.state.players[player]
            .people()
            .into_iter()
            .filter(|worker| matches!(worker, WorkerRef::Family { .. }))
            .filter(|&worker| {
                self.require_available_person(player, worker).is_ok()
                    && self.can_grow_family_with_person(player, SPACE, worker)
                    && matches!(
                        self.placement_permission(player, worker, SPACE),
                        Ok(_) | Err(RuleError::OccupiedSpace(_))
                    )
            })
            .collect()
    }

    pub(crate) fn start_back_door_placement(
        &mut self,
        player: usize,
        worker: WorkerRef,
        activation_event_id: u64,
    ) -> Result<(), RuleError> {
        if !self.back_door_people(player).contains(&worker) {
            return Err(RuleError::InvalidDecision(
                "unavailable Back Door family member".into(),
            ));
        }
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::BackDoor)
            .filter(|source| source.physical().activation_event_id == activation_event_id)
            .ok_or_else(|| RuleError::InvalidDecision("inactive Back Door".into()))?;
        let space = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == SPACE)
            .expect("revealed growth action")
            .clone();
        let fee = self.action_space_fee(player, SPACE)?;
        let parent = self
            .state
            .pending
            .take()
            .filter(|pending| {
                pending.player == player && pending.card_event_id == Some(activation_event_id)
            })
            .ok_or_else(|| RuleError::InvalidDecision("missing Back Door play".into()))?;
        let suspended = std::mem::take(&mut self.state.lifecycle);
        self.begin_person_action(
            player,
            worker,
            space,
            Some(PlacementPermission::SourceAccess(source)),
            fee,
            PendingCompletion::BackDoor {
                activation_event_id,
                turn_event_id: parent.work_turn_event_id,
            },
        )?;
        let child = self.state.pending.as_mut().expect("started growth action");
        child.suspended_pending = Some(Box::new(parent));
        child.suspended_lifecycle = suspended;
        Ok(())
    }

    pub(crate) fn validate_back_door_placement(
        &self,
        pending: &Pending,
        activation_event_id: u64,
    ) -> Result<(), RuleError> {
        let source = self
            .state
            .card_table
            .rule_source(pending.player, CardId::BackDoor)
            .filter(|source| source.physical().activation_event_id == activation_event_id);
        if pending.space == SPACE
            && pending.suspended_pending.as_ref().is_some_and(|p| {
                p.card_event_id == Some(activation_event_id) && p.player == pending.player
            })
            && source.is_some_and(|source| {
                pending.placement_permission == Some(PlacementPermission::SourceAccess(source))
            })
            && self
                .back_door_people(pending.player)
                .contains(&pending.worker)
        {
            Ok(())
        } else {
            Err(RuleError::InvalidDecision(
                "Back Door placement is no longer available".into(),
            ))
        }
    }
}
