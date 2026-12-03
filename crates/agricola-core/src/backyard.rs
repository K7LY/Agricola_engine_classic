//! A Backyard resident occupies a chosen unused rectangle while it remains viable.
use crate::card_table::CardPlayHistory;
use crate::farm::{Cell, CellId};
use crate::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackyardResidence {
    pub source: CardPlayHistory,
    /// Upper-left cell of the selected two-by-two area.
    pub corner: CellId,
    pub worker: usize,
}

fn is_backyard(farm: &Farm, corner: CellId, unused: &BTreeSet<CellId>) -> bool {
    let cells = [
        Some(corner),
        CellId::new(corner.x() + 1, corner.y()).ok(),
        CellId::new(corner.x(), corner.y() + 1).ok(),
        CellId::new(corner.x() + 1, corner.y() + 1).ok(),
    ];
    cells
        .iter()
        .all(|cell| cell.is_some_and(|cell| unused.contains(&cell)))
        && cells.into_iter().flatten().any(|cell| {
            cell.neighbors()
                .into_iter()
                .any(|neighbor| matches!(farm.cell(neighbor), Cell::Room))
        })
}

impl Game {
    fn backyard_source(&self, player: usize) -> Option<CardPlayHistory> {
        self.state.card_table.activation(CardId::Backyard)?;
        let active = self
            .state
            .card_table
            .physical_rule_source(player, CardId::Backyard)?;
        self.state
            .card_table
            .successful_plays()
            .find(|played| played.owner == player && played.event_id == active.activation_event_id)
    }

    pub(crate) fn backyard_growth_corners(&self, player: usize) -> Vec<CellId> {
        let actor = &self.state.players[player];
        if actor.backyard_residence.is_some() || self.backyard_source(player).is_none() {
            return vec![];
        }
        let unused = actor.farm.unused_cells();
        unused
            .iter()
            .copied()
            .filter(|&corner| is_backyard(&actor.farm, corner, &unused))
            .collect()
    }

    pub(crate) fn admit_backyard_resident(
        &mut self,
        player: usize,
        worker: usize,
        corner: CellId,
    ) -> Result<(), RuleError> {
        let source = self
            .backyard_source(player)
            .filter(|_| {
                self.state.players[player].family_present(worker)
                    && self.backyard_growth_corners(player).contains(&corner)
            })
            .ok_or_else(|| RuleError::InvalidDecision("Backyard room is unavailable".into()))?;
        self.state.players[player].backyard_residence = Some(BackyardResidence {
            source,
            corner,
            worker,
        });
        Ok(())
    }

    fn backyard_residence_valid(&self, player: usize, residence: BackyardResidence) -> bool {
        let farm = &self.state.players[player].farm;
        self.backyard_source(player) == Some(residence.source)
            && is_backyard(farm, residence.corner, &farm.unused_cells())
    }

    pub(crate) fn validate_backyard_residence(&self, player: usize) -> Result<(), RuleError> {
        let actor = &self.state.players[player];
        if let Some(residence) = actor.backyard_residence
            && (!actor.family_present(residence.worker)
                || !self.backyard_residence_valid(player, residence))
        {
            return Err(RuleError::InvalidSnapshot(
                "Backyard resident or its farm area is unavailable".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn reconcile_backyard_residences(&mut self) -> Result<(), RuleError> {
        for player in 0..PLAYER_COUNT {
            let actor = &mut self.state.players[player];
            if actor.field_shelter_resident.is_some_and(|worker| {
                matches!(
                    actor.family_absences.get(&worker),
                    Some(FamilyAbsence::Retired { .. } | FamilyAbsence::BackyardSupply { .. })
                )
            }) {
                actor.field_shelter_resident = None;
            }
            let actor = &self.state.players[player];
            let Some(residence) = actor.backyard_residence else {
                continue;
            };
            if !actor.family_present(residence.worker) {
                self.state.players[player].backyard_residence = None;
                continue;
            }
            if self.backyard_residence_valid(player, residence) {
                continue;
            }
            let returned_to_supply =
                (self.family_room_capacity_in_home(player) as usize) < actor.room_occupant_count();
            let actor = &mut self.state.players[player];
            actor.backyard_residence = None;
            if returned_to_supply {
                actor.workers[residence.worker] = None;
                actor.newborns.remove(&residence.worker);
                actor.family_absences.insert(
                    residence.worker,
                    FamilyAbsence::BackyardSupply {
                        source: residence.source,
                    },
                );
            }
            let action_cause = self.state.pending.as_ref().and_then(Pending::action_cause);
            let operation = self.operation(
                "backyard-relocation",
                Some(action_cause.map_or(residence.source.event_id, |cause| cause.action_event_id)),
            )?;
            self.state.lifecycle_trace.push(LifecycleEvent {
                action_cause,
                operation,
                boundary: None,
                round: self.state.round,
                actor: Some(player),
                subject: None,
                result: Some(LifecycleResult::BackyardResidenceLost {
                    source: residence.source,
                    worker: residence.worker,
                    returned_to_supply,
                }),
            });
        }
        Ok(())
    }
}
