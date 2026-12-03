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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IslandsFood {
    pub activation_event_id: u64,
    /// Each upper-left cell identifies a junction of four neighboring cells.
    pub junctions: Vec<CellId>,
}

impl IslandsFood {
    fn cells(anchor: CellId) -> Option<[CellId; 4]> {
        let (x, y) = (anchor.x(), anchor.y());
        Some([
            anchor,
            CellId::at(x + 1, y)?,
            CellId::at(x, y + 1)?,
            CellId::at(x + 1, y + 1)?,
        ])
    }

    pub(crate) fn place(farm: &Farm, activation_event_id: u64) -> Option<Self> {
        let unused = farm.unused_cells();
        let junctions: Vec<_> = farm
            .active_cells()
            .filter(|&anchor| {
                Self::cells(anchor)
                    .is_some_and(|cells| cells.iter().all(|cell| unused.contains(cell)))
            })
            .collect();
        (!junctions.is_empty()).then_some(Self {
            activation_event_id,
            junctions,
        })
    }

    pub(crate) fn validate(&self, game: &Game, player: usize) -> Result<(), RuleError> {
        let unused = game.state.players[player].farm.unused_cells();
        if self.junctions.is_empty()
            || self.junctions.windows(2).any(|pair| pair[0] >= pair[1])
            || self.junctions.iter().any(|&anchor| {
                !Self::cells(anchor)
                    .is_some_and(|cells| cells.iter().any(|cell| unused.contains(cell)))
            })
            || !game.state.card_table.successful_plays().any(|play| {
                play.owner == player
                    && play.card == CardId::IslandsOfPeace
                    && play.event_id == self.activation_event_id
            })
        {
            return Err(RuleError::InvalidSnapshot(
                "invalid Islands of Peace junctions".into(),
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
    pub(crate) fn collect_farm_site_food(
        &mut self,
        events: &[TraceEntry],
        lifecycle_start: usize,
    ) -> Result<(), RuleError> {
        for player in 0..self.state.players.len() {
            if self.state.players[player].raspberries.is_none()
                && self.state.players[player].islands_food.is_none()
            {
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
                        .find(|event| match &event.result {
                            Some(crate::LifecycleResult::ImmediateCardChoice {
                                option: ImmediateCardOption::MarkNeighborCell { owner, .. },
                                ..
                            }) => *owner == player,
                            Some(_) => event.actor == Some(player),
                            None => false,
                        })
                        .map(|e| (e.operation.event_id, e.action_cause))
                });
            let Some((event, cause)) = cause else {
                continue;
            };
            let actor = &mut self.state.players[player];
            let unused = actor.farm.unused_cells();
            let raspberry_food = actor.raspberries.as_mut().and_then(|patch| {
                let before = patch.cells.len();
                patch.cells.retain(|cell| unused.contains(cell));
                (before > patch.cells.len()).then_some((
                    CardId::Raspberries,
                    patch.activation_event_id,
                    before - patch.cells.len(),
                ))
            });
            if actor
                .raspberries
                .as_ref()
                .is_some_and(|patch| patch.cells.is_empty())
            {
                actor.raspberries = None;
            }
            let islands_food = actor.islands_food.as_mut().and_then(|patch| {
                let before = patch.junctions.len();
                patch.junctions.retain(|&anchor| {
                    IslandsFood::cells(anchor)
                        .is_some_and(|cells| cells.iter().any(|cell| unused.contains(cell)))
                });
                (before > patch.junctions.len()).then_some((
                    CardId::IslandsOfPeace,
                    patch.activation_event_id,
                    before - patch.junctions.len(),
                ))
            });
            if actor
                .islands_food
                .as_ref()
                .is_some_and(|patch| patch.junctions.is_empty())
            {
                actor.islands_food = None;
            }
            for (card, activation, food) in [islands_food, raspberry_food].into_iter().flatten() {
                self.queue_card_receipts(
                    card,
                    activation,
                    event,
                    vec![(player, goods(&[(Good::Food, food as u32)]))],
                    cause,
                )?;
            }
        }
        Ok(())
    }
}
