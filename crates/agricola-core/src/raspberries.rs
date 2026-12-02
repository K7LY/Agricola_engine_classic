use crate::{
    CardId, Game, Good, ImmediateCardOption, RuleError, Stage, TraceEntry,
    farm::{CellId, Farm},
    goods,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RaspberryPatch {
    pub activation_event_id: u64,
    pub cells: Vec<CellId>,
}
impl RaspberryPatch {
    pub(crate) fn validate(&self, game: &Game, player: usize) -> Result<(), RuleError> {
        let unused = game.state.players[player].farm.unused_cells();
        if self.cells.is_empty()
            || self.cells.len() > 3
            || self.cells.iter().any(|cell| !unused.contains(cell))
            || self.cells.windows(2).any(|s| s[0] >= s[1])
            || !game.state.card_table.successful_plays().any(|play| {
                play.owner == player
                    && play.card == CardId::Raspberries
                    && play.event_id == self.activation_event_id
            })
        {
            return Err(RuleError::InvalidSnapshot(
                "invalid raspberry food placement".into(),
            ));
        }
        Ok(())
    }
}
pub(crate) fn site_choices(farm: &Farm) -> Vec<ImmediateCardOption> {
    let mut choices = vec![Vec::new()];
    for cell in farm.empty_cells() {
        let mut new = Vec::new();
        for sites in choices.iter().filter(|s| s.len() < 3) {
            let mut next = sites.clone();
            next.push(cell);
            new.push(next);
        }
        choices.extend(new);
    }
    choices
        .into_iter()
        .map(|cells| ImmediateCardOption::RaspberrySites { cells })
        .collect()
}
impl Game {
    pub(crate) fn collect_used_raspberries(
        &mut self,
        events: &[TraceEntry],
        lifecycle_start: usize,
    ) -> Result<(), RuleError> {
        for player in 0..self.state.players.len() {
            if self.state.players[player].raspberries.is_none() {
                continue;
            }
            let cause = events
                .iter()
                .rev()
                .find(|e| {
                    e.actor == player
                        && e.stage == Stage::FarmBody
                        && e.farm.as_ref().is_some_and(|f| f.result.is_some())
                })
                .and_then(|e| Some((e.operation.as_ref()?.event_id, e.action_cause)))
                .or_else(|| {
                    self.state
                        .lifecycle_trace
                        .get(lifecycle_start..)?
                        .iter()
                        .rev()
                        .find(|e| e.actor == Some(player) && e.result.is_some())
                        .map(|e| (e.operation.event_id, e.action_cause))
                });
            let Some((event, cause)) = cause else {
                continue;
            };
            let actor = &mut self.state.players[player];
            let unused = actor.farm.unused_cells();
            let patch = actor.raspberries.as_mut().expect("pending raspberry food");
            let before = patch.cells.len();
            patch.cells.retain(|cell| unused.contains(cell));
            let collected = before - patch.cells.len();
            if collected == 0 {
                continue;
            }
            let source = patch.activation_event_id;
            if patch.cells.is_empty() {
                actor.raspberries = None;
            }
            self.queue_card_receipts(
                CardId::Raspberries,
                source,
                event,
                vec![(player, goods(&[(Good::Food, collected as u32)]))],
                cause,
            )?;
        }
        Ok(())
    }
}
