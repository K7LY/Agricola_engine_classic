//! A successful play defers its owner only during the following real round.
use crate::{Game, Stage, card_table::CardPlayHistory, cards::CardId};
impl Game {
    pub(crate) fn neutrality_source(&self, round: u8) -> Option<CardPlayHistory> {
        if !(2..=14).contains(&round) {
            return None;
        }
        self.state.card_table.successful_plays().find(|play| {
            play.card == CardId::Neutrality
                && play.round.checked_add(1) == Some(round)
                && self.state.trace.iter().any(|event| {
                    event.stage == Stage::CardBody
                        && event.actor == play.owner
                        && event
                            .operation
                            .as_ref()
                            .is_some_and(|operation| operation.event_id == play.event_id)
                        && event
                            .card
                            .as_ref()
                            .and_then(|card| card.result.as_ref())
                            .is_some_and(|result| result.card == play.card)
                })
        })
    }
    pub(crate) fn neutrality_waits(&self, player: usize) -> bool {
        self.late_placement_waits(player)
    }
}
