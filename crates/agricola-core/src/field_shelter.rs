use super::*;

pub(crate) fn allows_space(space: &str) -> bool {
    matches!(
        space,
        "grain_seeds" | "vegetable" | "plow_field" | "sow_and_bake"
    )
}

impl Game {
    pub(crate) fn shelter_room_free(&self, player: usize) -> bool {
        self.state.players[player].field_shelter_resident.is_none()
            && self
                .state
                .card_table
                .physical_rule_source(player, CardId::ShelterInTheField)
                .is_some()
    }

    pub(crate) fn is_shelter_worker(&self, player: usize, worker: WorkerRef) -> bool {
        matches!(worker, WorkerRef::Family { index } if self.state.players[player].field_shelter_resident == Some(index))
    }

    pub(crate) fn shelter_work_available(&self, player: usize, worker: WorkerRef) -> bool {
        self.state.spaces.iter().any(|space| {
            allows_space(&space.id)
                && space.implementation.usable()
                && self.action_space_fee(player, &space.id).is_ok()
                && self
                    .board_space_permission(player, worker, &space.id)
                    .is_ok()
                && (self.printed_space_action_available(player, worker, &space.id)
                    || self.marked_space_bake_available(player, &space.id))
        })
    }

    pub(crate) fn validate_field_shelter_resident(&self, player: usize) -> Result<(), RuleError> {
        let actor = &self.state.players[player];
        if let Some(worker) = actor.field_shelter_resident
            && (worker >= actor.workers.len()
                || matches!(
                    actor.family_absences.get(&worker),
                    Some(FamilyAbsence::Retired { .. } | FamilyAbsence::BackyardSupply { .. })
                )
                || actor
                    .backyard_residence
                    .is_some_and(|residence| residence.worker == worker)
                || self
                    .state
                    .card_table
                    .physical_rule_source(player, CardId::ShelterInTheField)
                    .is_none())
        {
            return Err(RuleError::InvalidSnapshot(
                "invalid Shelter in the Field resident".into(),
            ));
        }
        Ok(())
    }
}
