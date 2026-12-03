use crate::{
    ActionUseCause, CardId, Game, Good, ImmediateCardOption, LifecycleResult, PLAYER_COUNT,
    Pending, RuleError, goods,
};

impl Game {
    pub(crate) fn offer_spinning_mill_food(&mut self, pending: &Pending) {
        let activation = pending.card_event_id.expect("card activation");
        for offset in (1..PLAYER_COUNT).rev() {
            let recipient = (pending.player + offset) % PLAYER_COUNT;
            self.queue_immediate_card_choice(
                recipient,
                CardId::RavensbergerSpinningMill,
                activation,
                [false, true]
                    .into_iter()
                    .map(|accept| ImmediateCardOption::AcceptSpinningMillFood { accept })
                    .collect(),
                pending.action_event_id,
                pending.action_cause(),
            );
        }
    }

    pub(crate) fn resolve_spinning_mill_food(
        &mut self,
        player: usize,
        card: CardId,
        activation: u64,
        cause: Option<ActionUseCause>,
        accept: bool,
    ) -> Result<(), RuleError> {
        if card != CardId::RavensbergerSpinningMill
            || self.state.pending.as_ref().is_none_or(|pending| {
                pending.player == player
                    || pending.card_event_id != Some(activation)
                    || self
                        .state
                        .card_table
                        .activation(card)
                        .is_none_or(|source| source.event_id != activation)
            })
        {
            return Err(RuleError::InvalidDecision(
                "Spinning Mill offer lost its card play".into(),
            ));
        }
        if accept {
            self.queue_card_receipts(
                card,
                activation,
                activation,
                vec![(player, goods(&[(Good::Food, 2)]))],
                cause,
            )?;
        }
        Ok(())
    }

    pub(crate) fn spinning_mill_has_unclaimed_bonus(&self, activation: u64) -> bool {
        let mut accepted = 0;
        let mut awarded = 0;
        for event in self
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none())
        {
            match event.result {
                Some(LifecycleResult::ImmediateCardChoice {
                    source_card: CardId::RavensbergerSpinningMill,
                    option: ImmediateCardOption::AcceptSpinningMillFood { accept: true },
                }) if event.operation.event_id == activation => accepted += 1,
                Some(LifecycleResult::AbilityPoints {
                    ref source,
                    bonus_points,
                }) if source.card() == CardId::RavensbergerSpinningMill
                    && source.trigger_event_id == activation =>
                {
                    awarded += bonus_points
                }
                _ => {}
            }
        }
        accepted > awarded
    }
}
