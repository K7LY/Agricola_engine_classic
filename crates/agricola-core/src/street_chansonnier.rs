//! A Street Chansonnier visitor occupies a place without using its action.
use crate::*;

impl Game {
    pub(crate) fn street_people(&self, player: usize, action: u64) -> Vec<WorkerRef> {
        let Some(pending) = self.state.pending.as_ref().filter(|pending| {
            pending.player == player
                && pending.action_event_id == action
                && pending.completion.is_work_turn()
                && (pending.space == "traveling_players"
                    || (pending.space == "p5_build_room_or_traveling_players"
                        && pending
                            .action_use
                            .completed_branches
                            .contains(&ActionBranch::TravelingPlayers)))
                && self.state.players[player]
                    .person_location(pending.worker)
                    .and_then(|location| location.as_deref())
                    == Some(pending.space.as_str())
        }) else {
            return vec![];
        };
        self.state.players[player]
            .people()
            .into_iter()
            .filter(|&worker| {
                worker != pending.worker && self.require_available_person(player, worker).is_ok()
            })
            .collect()
    }

    pub(crate) fn place_street_person(
        &mut self,
        source: AbilityReceiptSource,
        worker: WorkerRef,
        operation: &OperationRef,
    ) -> Result<String, RuleError> {
        let player = source.source.user();
        if source.card() != CardId::StreetChansonnier
            || !self.ability_payment_active(player, &source)
            || !self
                .street_people(player, source.trigger_event_id)
                .contains(&worker)
            || operation.parent_event_id != Some(source.trigger_event_id)
        {
            return Err(RuleError::InvalidDecision(
                "Street Chansonnier lost its Traveling Players visit".into(),
            ));
        }
        let pending = self
            .state
            .pending
            .as_ref()
            .expect("validated Traveling Players action");
        let space = pending.space.clone();
        let turn = pending.work_turn_event_id;
        *self.state.players[player]
            .person_location_mut(worker)
            .expect("qualified extra person") = Some(space.clone());
        self.capture_regular_placement(player);
        self.state.trace.push(TraceEntry {
            action_cause: None,
            work_turn: OperationRef {
                event_id: turn,
                parent_event_id: None,
                target: "work-turn".into(),
            },
            operation: Some(operation.clone()),
            stage: Stage::WorkerPlaceBody,
            boundary: None,
            actor: player,
            space: space.clone(),
            goods: vec![],
            action_use: Some(ActionUseFact {
                placement: Some(WorkerPlacementFact {
                    worker,
                    work_placement_ordinal: std::num::NonZeroU32::new(
                        u32::try_from(self.current_round_placements(player).count())
                            .expect("bounded work placements")
                            + 1,
                    ),
                    last_person: !self.has_remaining_placement_person(player),
                }),
                ..ActionUseFact::default()
            }),
            farm: None,
            family: None,
            card: None,
        });
        self.queue_card_receipts(
            source.card(),
            source.activation_event_id(),
            operation.event_id,
            vec![(player, goods(&[(Good::Grain, 2), (Good::Vegetable, 1)]))],
            None,
        )?;
        Ok(space)
    }
}
