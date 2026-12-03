use crate::rounds::LifecycleEffect;
use crate::{CardId, Game, Good, ImmediateCardOption, LifecycleResult, Pending, RuleError, cards};
use std::collections::VecDeque;

impl Game {
    pub(crate) fn queue_spielwiese_draw(&mut self, pending: &Pending) -> Result<(), RuleError> {
        let activation_event_id = pending.card_event_id.expect("card activation");
        let operation = self.operation("occupation-public-draw", Some(activation_event_id))?;
        let mut steps = VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(pending.player),
            LifecycleEffect::DrawSpielwieseOccupations {
                player: pending.player,
                activation_event_id,
            },
        );
        for step in &mut steps {
            step.event.action_cause = pending.action_cause();
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }

    pub(crate) fn resolve_spielwiese_draw(
        &mut self,
        player: usize,
        activation_event_id: u64,
        action_cause: Option<crate::ActionUseCause>,
    ) -> Result<LifecycleResult, RuleError> {
        let card = CardId::Spielwiese;
        let pending = self
            .state
            .pending
            .as_ref()
            .filter(|pending| {
                pending.player == player
                    && pending.card_event_id == Some(activation_event_id)
                    && pending
                        .card_play
                        .as_ref()
                        .is_some_and(|plan| plan.card() == card)
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("public occupation draw lost its card play".into())
            })?;
        let action_event_id = pending.action_event_id;
        let drawn = self
            .state
            .card_table
            .draw_occupations_into_hand(player, 2)
            .map_err(crate::card_actions::card_error)?;
        if let Some(count) = drawn
            .iter()
            .map(|&id| cards::metadata(id).min_players.unwrap_or(1))
            .min()
        {
            let materials = [Good::Wood, Good::Clay, Good::Reed, Good::Stone];
            let choices = (1_u8..16)
                .filter(|mask| mask.count_ones() == u32::from(count))
                .map(|mask| ImmediateCardOption::Receive {
                    goods: materials
                        .into_iter()
                        .enumerate()
                        .filter_map(|(index, good)| (mask & (1 << index) != 0).then_some((good, 1)))
                        .collect(),
                })
                .collect();
            self.undo = None;
            self.queue_immediate_card_choice(
                player,
                card,
                activation_event_id,
                choices,
                action_event_id,
                action_cause,
            );
        }
        Ok(LifecycleResult::RevealedOccupations {
            owner: player,
            cards: drawn,
        })
    }
}
