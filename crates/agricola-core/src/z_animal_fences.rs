//! Card farm changes conserve physical pieces and bypass construction rewards.
use super::*;
use crate::farm::{AnimalPlacement, CellId, EdgeId, FarmLandChange, HouseMaterial};
use crate::farm_actions::FarmStep;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FarmCardAction {
    ClaimField,
    PlaceBackyardWell,
    PlaceBonfire,
    BurnBonfire,
    ConvertStableToWineCellar,
    ReturnAlmStable,
    PlaceLatitudeStone,
    PlaceSkybridge,
    PlaceAppleTree,
    DownsizeWoodenRoom,
    DiscardTemporaryGrain,
    MoveStableToShed,
    PlaceWagonFort,
    ReturnWagonFort,
    PlaceHopsField,
    ConvertStableToFamilyRoom,
    ChangeFarmLand,
    PlaceMaypole,
    TipMaypole,
    RearrangeFences,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FarmCardMovement {
    PlaceBonfire {
        cell: CellId,
    },
    BurnBonfire {},
    PlaceBackyardWell {
        cell: CellId,
    },
    PlaceAppleTree {
        cell: CellId,
    },
    DiscardTemporaryGrain {
        cell: CellId,
        amount: u32,
    },
    DownsizeWoodenRoom {
        room: CellId,
        fences: Vec<EdgeId>,
    },
    ClaimField {
        cell: CellId,
    },
    MoveStableToShed {
        cell: CellId,
    },
    ConvertStableToWineCellar {
        cell: CellId,
    },
    ReturnAlmStable {
        cell: CellId,
    },
    PlaceLatitudeStone {
        cell: CellId,
    },
    PlaceSkybridge {
        edge: EdgeId,
    },
    PlaceWagonFort {
        cells: Vec<CellId>,
    },
    ReturnWagonFort {
        cells: Vec<CellId>,
    },
    PlaceHopsField {
        cell: CellId,
        fences: u8,
    },
    ConvertStableToFamilyRoom {
        cell: CellId,
    },
    ChangeFarmLand {
        change: FarmLandChange,
    },
    PlaceMaypole {
        cell: CellId,
    },
    TipMaypole {},
    RearrangeFences {
        edges: Vec<EdgeId>,
        placements: Vec<AnimalPlacement>,
    },
}
impl FarmCardMovement {
    pub(crate) fn payment(&self, paired_fences: bool) -> Inventory {
        if matches!(self, Self::PlaceSkybridge { .. }) {
            return goods(&[(Good::Stone, 1)]);
        }
        let amount = match self {
            Self::PlaceWagonFort { cells } => cells.len() as u32,
            Self::PlaceHopsField { fences, .. } => {
                u32::from(*fences).div_ceil(if paired_fences { 2 } else { 1 })
            }
            _ => 0,
        };
        if amount == 0 {
            Inventory::new()
        } else {
            goods(&[(Good::Wood, amount)])
        }
    }

    pub(crate) fn action(&self) -> FarmCardAction {
        match self {
            Self::PlaceBackyardWell { .. } => FarmCardAction::PlaceBackyardWell,
            Self::PlaceBonfire { .. } => FarmCardAction::PlaceBonfire,
            Self::BurnBonfire {} => FarmCardAction::BurnBonfire,
            Self::ClaimField { .. } => FarmCardAction::ClaimField,
            Self::PlaceAppleTree { .. } => FarmCardAction::PlaceAppleTree,
            Self::DownsizeWoodenRoom { .. } => FarmCardAction::DownsizeWoodenRoom,
            Self::DiscardTemporaryGrain { .. } => FarmCardAction::DiscardTemporaryGrain,
            Self::MoveStableToShed { .. } => FarmCardAction::MoveStableToShed,
            Self::ConvertStableToWineCellar { .. } => FarmCardAction::ConvertStableToWineCellar,
            Self::ReturnAlmStable { .. } => FarmCardAction::ReturnAlmStable,
            Self::PlaceLatitudeStone { .. } => FarmCardAction::PlaceLatitudeStone,
            Self::PlaceSkybridge { .. } => FarmCardAction::PlaceSkybridge,
            Self::PlaceWagonFort { .. } => FarmCardAction::PlaceWagonFort,
            Self::ReturnWagonFort { .. } => FarmCardAction::ReturnWagonFort,
            Self::PlaceHopsField { .. } => FarmCardAction::PlaceHopsField,
            Self::ConvertStableToFamilyRoom { .. } => FarmCardAction::ConvertStableToFamilyRoom,
            Self::ChangeFarmLand { .. } => FarmCardAction::ChangeFarmLand,
            Self::PlaceMaypole { .. } => FarmCardAction::PlaceMaypole,
            Self::TipMaypole {} => FarmCardAction::TipMaypole,
            Self::RearrangeFences { .. } => FarmCardAction::RearrangeFences,
        }
    }
    pub(crate) fn target(&self) -> &'static str {
        match self {
            Self::PlaceBackyardWell { .. } => "backyard-well-place",
            Self::PlaceBonfire { .. } => "bonfire-place",
            Self::BurnBonfire {} => "bonfire-burn",
            Self::ClaimField { .. } => "field-claim",
            Self::PlaceAppleTree { .. } => "apple-tree-place",
            Self::DownsizeWoodenRoom { .. } => "room-remove",
            Self::DiscardTemporaryGrain { .. } => "crop-discard",
            Self::MoveStableToShed { .. } => "stable-store",
            Self::ConvertStableToWineCellar { .. } => "wine-cellar-convert",
            Self::ReturnAlmStable { .. } => "alm-stable-return",
            Self::PlaceLatitudeStone { .. } => "latitude-stone-place",
            Self::PlaceSkybridge { .. } => "skybridge-place",
            Self::PlaceWagonFort { .. } => "wagon-fort-place",
            Self::ReturnWagonFort { .. } => "wagon-fort-return",
            Self::PlaceHopsField { .. } => "hops-field-place",
            Self::ConvertStableToFamilyRoom { .. } => "stable-room-convert",
            Self::ChangeFarmLand { .. } => "farm-land-change",
            Self::PlaceMaypole { .. } => "maypole-place",
            Self::TipMaypole {} => "maypole-tip",
            Self::RearrangeFences { .. } => "fence-rearrange",
        }
    }
}
impl Game {
    pub(crate) fn downsizing_source_available(&self, player: usize) -> bool {
        let farm = &self.state.players[player].farm;
        farm.material() == HouseMaterial::Wood
            && farm.room_count() > 2
            && self
                .state
                .card_table
                .rule_source(player, CardId::Downsizing)
                .is_some_and(|source| self.source_uses(source.use_key()) == 0)
    }

    fn downsizing_fence_budget(&self, player: usize) -> Option<u32> {
        let pending = self.state.pending.as_ref()?;
        if pending.player != player || pending.stage != Stage::FarmAfter {
            return None;
        }
        let FarmStep::Operation {
            operation, fact, ..
        } = pending.farm_steps.get(pending.farm_step_index)?
        else {
            return None;
        };
        if operation.target != "fence-build"
            || fact.result.as_ref()?.after != self.state.players[player].farm
        {
            return None;
        }
        Some(
            self.available_fence_pieces(player, pending.granted_action.as_ref())
                .min(7),
        )
    }

    fn finish_downsizing(&mut self, trigger_event_id: u64, after: &Farm) -> Result<(), RuleError> {
        let invalid = || RuleError::InvalidDecision("Downsizing lost its fencing operation".into());
        let pending = self.state.pending.as_mut().ok_or_else(invalid)?;
        let Some(FarmStep::Operation {
            operation, fact, ..
        }) = pending.farm_steps.get_mut(pending.farm_step_index)
        else {
            return Err(invalid());
        };
        if trigger_event_id != operation.event_id {
            return Err(invalid());
        }
        let result = fact.result.as_mut().ok_or_else(invalid)?;
        // Fence-build aftermath uses the combined farm change, including any
        // added fences and the post-removal room count.
        result.pasture_change = Some(result.before.pasture_change(after));
        result.after = after.clone();
        Ok(())
    }

    pub(crate) fn farm_card_movements(
        &self,
        player: usize,
        action: FarmCardAction,
    ) -> Vec<FarmCardMovement> {
        let actor = &self.state.players[player];
        let wood_budget = || {
            let discount = self.state.pending.as_ref().is_some_and(|pending| {
                self.village_school_source(player, Some(pending), None)
                    .is_some()
            });
            actor
                .inventory
                .get(&Good::Wood)
                .copied()
                .unwrap_or(0)
                .saturating_add(u32::from(discount))
                .saturating_add(u32::from(
                    self.willow_stock(player, self.state.pending.as_ref()) > 0,
                ))
        };
        match action {
            FarmCardAction::ChangeFarmLand => actor
                .farm
                .farm_land_changes()
                .into_iter()
                .map(|change| FarmCardMovement::ChangeFarmLand { change })
                .collect(),
            FarmCardAction::PlaceBonfire
                if actor.farm.card_site(farm::FarmSiteCard::Bonfire).is_none() =>
            {
                actor
                    .farm
                    .unused_cells()
                    .into_iter()
                    .map(|cell| FarmCardMovement::PlaceBonfire { cell })
                    .collect()
            }
            FarmCardAction::BurnBonfire
                if actor.farm.card_site(farm::FarmSiteCard::Bonfire).is_some() =>
            {
                vec![FarmCardMovement::BurnBonfire {}]
            }
            FarmCardAction::PlaceBackyardWell
                if actor
                    .farm
                    .card_site(farm::FarmSiteCard::BackyardWell)
                    .is_none() =>
            {
                actor
                    .farm
                    .legal_room_cells()
                    .into_iter()
                    .map(|cell| FarmCardMovement::PlaceBackyardWell { cell })
                    .collect()
            }
            FarmCardAction::ClaimField => actor
                .farm
                .empty_fields()
                .into_iter()
                .filter(|&cell| actor.farm.claim_field(cell).is_ok())
                .map(|cell| FarmCardMovement::ClaimField { cell })
                .collect(),
            FarmCardAction::ReturnAlmStable => actor
                .farm
                .stables()
                .into_iter()
                .filter(|&cell| actor.farm.without_returned_stables(&[cell]).is_ok())
                .map(|cell| FarmCardMovement::ReturnAlmStable { cell })
                .collect(),
            FarmCardAction::PlaceLatitudeStone
                if actor
                    .farm
                    .card_site(farm::FarmSiteCard::LatitudeStone)
                    .is_none() =>
            {
                actor
                    .farm
                    .construction_empty_cells()
                    .into_iter()
                    .map(|cell| FarmCardMovement::PlaceLatitudeStone { cell })
                    .collect()
            }
            FarmCardAction::PlaceSkybridge
                if actor
                    .inventory
                    .get(&Good::Stone)
                    .is_some_and(|&amount| amount > 0)
                    || self.state.pending.as_ref().is_some_and(|pending| {
                        self.village_school_source(player, Some(pending), None)
                            .is_some()
                    }) =>
            {
                actor
                    .farm
                    .available_skybridge_edges()
                    .map(|edge| FarmCardMovement::PlaceSkybridge { edge })
                    .collect()
            }
            FarmCardAction::PlaceAppleTree => actor
                .farm
                .empty_fields()
                .into_iter()
                .filter(|&cell| actor.farm.place_apple_tree(cell).is_ok())
                .map(|cell| FarmCardMovement::PlaceAppleTree { cell })
                .collect(),
            FarmCardAction::DiscardTemporaryGrain => actor
                .farm
                .temporary_grain_fields()
                .filter(|(_, source)| self.state.card_table.rule_source_live(*source))
                .flat_map(|(cell, _)| {
                    let count = actor.farm.field_stacks(cell)[0].count;
                    [Some(1), (count > 1).then_some(count)]
                        .into_iter()
                        .flatten()
                        .map(move |amount| FarmCardMovement::DiscardTemporaryGrain { cell, amount })
                })
                .collect(),
            FarmCardAction::DownsizeWoodenRoom => self
                .downsizing_fence_budget(player)
                .into_iter()
                .flat_map(|maximum| actor.farm.downsizing_choices(maximum))
                .map(|(room, fences)| FarmCardMovement::DownsizeWoodenRoom { room, fences })
                .collect(),
            FarmCardAction::MoveStableToShed => actor
                .farm
                .removable_stables()
                .map(|cell| FarmCardMovement::MoveStableToShed { cell })
                .collect(),
            FarmCardAction::ConvertStableToWineCellar => actor
                .farm
                .stables()
                .into_iter()
                .filter(|&cell| actor.farm.convert_stable_to_wine_cellar(cell).is_ok())
                .map(|cell| FarmCardMovement::ConvertStableToWineCellar { cell })
                .collect(),
            FarmCardAction::PlaceWagonFort => {
                let cells: Vec<_> = actor.farm.unused_cells().into_iter().collect();
                let maximum = self.available_fence_pieces(player, None).min(wood_budget()) as usize;
                cell_candidates(&cells, maximum)
                    .into_iter()
                    .filter(|cells| actor.farm.place_wagon_fort(cells).is_ok())
                    .map(|cells| FarmCardMovement::PlaceWagonFort { cells })
                    .collect()
            }
            FarmCardAction::ReturnWagonFort => {
                let cells: Vec<_> = actor
                    .farm
                    .purpose_markers()
                    .iter()
                    .filter_map(|(&cell, marker)| {
                        matches!(marker, farm::FarmPurposeMarker::WagonFort {}).then_some(cell)
                    })
                    .collect();
                cell_candidates(&cells, cells.len())
                    .into_iter()
                    .map(|cells| FarmCardMovement::ReturnWagonFort { cells })
                    .collect()
            }
            FarmCardAction::PlaceHopsField => {
                let affordable =
                    wood_budget().saturating_mul(if self.fence_dealer_active(player) {
                        2
                    } else {
                        1
                    });
                let maximum = self
                    .available_fence_builds(player, None)
                    .min(affordable)
                    .min(4) as u8;
                actor
                    .farm
                    .empty_fields()
                    .into_iter()
                    .flat_map(|cell| {
                        (1..=maximum)
                            .filter(move |&fences| {
                                actor.farm.place_hops_field(cell, fences).is_ok()
                            })
                            .map(move |fences| FarmCardMovement::PlaceHopsField { cell, fences })
                    })
                    .collect()
            }
            FarmCardAction::ConvertStableToFamilyRoom => actor
                .farm
                .stables()
                .iter()
                .copied()
                .filter(|&cell| actor.farm.convert_stable_to_family_room(cell).is_ok())
                .map(|cell| FarmCardMovement::ConvertStableToFamilyRoom { cell })
                .collect(),
            FarmCardAction::PlaceMaypole
                if self.state.round <= 4 && self.available_fence_pieces(player, None) > 0 =>
            {
                actor
                    .farm
                    .unused_cells()
                    .into_iter()
                    .filter(|&cell| actor.farm.place_maypole(cell).is_ok())
                    .map(|cell| FarmCardMovement::PlaceMaypole { cell })
                    .collect()
            }
            FarmCardAction::TipMaypole
                if actor.farm.maypole().is_some_and(|(_, standing)| standing) =>
            {
                vec![FarmCardMovement::TipMaypole {}]
            }
            FarmCardAction::RearrangeFences
                if actor.inventory.get(&Good::Cattle).copied().unwrap_or(0) > 0 =>
            {
                let owned: Vec<_> = self
                    .state
                    .card_table
                    .rule_cards(player)
                    .expect("known player")
                    .iter()
                    .copied()
                    .collect();
                actor
                    .farm
                    .fence_rearrangements()
                    .into_iter()
                    .flat_map(|edges| {
                        let farm = actor
                            .farm
                            .rearrange_fences(&edges)
                            .expect("validated geometry");
                        let capacities =
                            cards::animal_capacities(&farm, &owned).expect("supported capacities");
                        let plans = if capacities.iter().any(|capacity| {
                            matches!(capacity.pen, crate::farm::AnimalPen::FarmCell { .. })
                        }) {
                            crate::livestock::recommend_housing(&capacities, &actor.inventory)
                                .into_iter()
                                .filter(|plan| plan.released.is_empty())
                                .collect()
                        } else {
                            crate::livestock::legal_housing_plans(&capacities, &actor.inventory)
                                .into_iter()
                                .filter(|plan| plan.released.is_empty())
                                .collect::<Vec<_>>()
                        };
                        plans
                            .into_iter()
                            .map(move |plan| FarmCardMovement::RearrangeFences {
                                edges: edges.clone(),
                                placements: plan.placements,
                            })
                    })
                    .collect()
            }
            _ => vec![],
        }
    }
    pub(crate) fn preview_card_farm_movement(
        &self,
        player: usize,
        movement: &FarmCardMovement,
    ) -> Result<Farm, RuleError> {
        let invalid = || RuleError::InvalidDecision("card farm movement is no longer legal".into());
        let before = &self.state.players[player].farm;
        let after = match movement {
            FarmCardMovement::ChangeFarmLand { change } => {
                before.change_farm_land(*change).map_err(|_| invalid())?
            }
            FarmCardMovement::PlaceBonfire { cell } => before
                .place_card_site(farm::FarmSiteCard::Bonfire, *cell)
                .map_err(|_| invalid())?,
            FarmCardMovement::BurnBonfire {} => before
                .remove_card_site(farm::FarmSiteCard::Bonfire)
                .map_err(|_| invalid())?,
            FarmCardMovement::PlaceBackyardWell { cell } => {
                if !before.legal_room_cells().contains(cell) {
                    return Err(invalid());
                }
                before
                    .place_card_site(farm::FarmSiteCard::BackyardWell, *cell)
                    .map_err(|_| invalid())?
            }
            FarmCardMovement::ClaimField { cell } => {
                before.claim_field(*cell).map_err(|_| invalid())?
            }
            FarmCardMovement::ReturnAlmStable { cell } => before
                .without_returned_stables(&[*cell])
                .map_err(|_| invalid())?,
            FarmCardMovement::PlaceLatitudeStone { cell } => before
                .place_card_site(farm::FarmSiteCard::LatitudeStone, *cell)
                .map_err(|_| invalid())?,
            FarmCardMovement::PlaceSkybridge { edge } => {
                let source = self
                    .state
                    .card_table
                    .rule_source(player, CardId::Skybridge)
                    .ok_or_else(invalid)?;
                before
                    .place_skybridge(*edge, source.physical())
                    .map_err(|_| invalid())?
            }
            FarmCardMovement::PlaceAppleTree { cell } => {
                before.place_apple_tree(*cell).map_err(|_| invalid())?
            }
            FarmCardMovement::DiscardTemporaryGrain { cell, amount } => {
                let source = before.temporary_grain_source(*cell).ok_or_else(invalid)?;
                if source.user() != player || !self.state.card_table.rule_source_live(source) {
                    return Err(invalid());
                }
                let stack = before.field_stacks(*cell).first().ok_or_else(invalid)?;
                let mut farm = before.clone();
                farm.withdraw_crop_stack(stack.id, *amount)
                    .map_err(|_| invalid())?;
                farm
            }
            FarmCardMovement::DownsizeWoodenRoom { room, fences } => {
                if self
                    .downsizing_fence_budget(player)
                    .is_none_or(|maximum| fences.len() > maximum as usize)
                {
                    return Err(invalid());
                }
                before
                    .downsize_wooden_room(*room, fences)
                    .map_err(|_| invalid())?
            }
            FarmCardMovement::MoveStableToShed { cell } => {
                let source = self
                    .state
                    .card_table
                    .rule_source(player, CardId::StorageShed)
                    .ok_or_else(invalid)?;
                before
                    .move_stable_to_shed(*cell, source.physical())
                    .map_err(|_| invalid())?
            }
            FarmCardMovement::ConvertStableToWineCellar { cell } => before
                .convert_stable_to_wine_cellar(*cell)
                .map_err(|_| invalid())?,
            FarmCardMovement::PlaceWagonFort { cells } => {
                if cells.len() as u32 > self.available_fence_pieces(player, None) {
                    return Err(invalid());
                }
                before.place_wagon_fort(cells).map_err(|_| invalid())?
            }
            FarmCardMovement::ReturnWagonFort { cells } => {
                before.return_wagon_fort(cells).map_err(|_| invalid())?
            }
            FarmCardMovement::PlaceHopsField { cell, fences } => {
                if u32::from(*fences) > self.available_fence_builds(player, None) {
                    return Err(invalid());
                }
                before
                    .place_hops_field(*cell, *fences)
                    .map_err(|_| invalid())?
            }
            FarmCardMovement::ConvertStableToFamilyRoom { cell } => before
                .convert_stable_to_family_room(*cell)
                .map_err(|_| invalid())?,
            FarmCardMovement::PlaceMaypole { cell } => {
                if self.state.round > 4 || self.available_fence_pieces(player, None) == 0 {
                    return Err(invalid());
                }
                before.place_maypole(*cell).map_err(|_| invalid())?
            }
            FarmCardMovement::TipMaypole {} => before.tip_maypole().map_err(|_| invalid())?,
            FarmCardMovement::RearrangeFences { edges, placements } => {
                let actor = &self.state.players[player];
                if actor.inventory.get(&Good::Cattle).copied().unwrap_or(0) == 0 {
                    return Err(invalid());
                }
                let farm = before.rearrange_fences(edges).map_err(|_| invalid())?;
                let owned: Vec<_> = self
                    .state
                    .card_table
                    .rule_cards(player)
                    .map_err(invalid_card)?
                    .iter()
                    .copied()
                    .collect();
                let plan = crate::livestock::HousingPlan {
                    placements: placements.clone(),
                    released: Inventory::new(),
                };
                crate::livestock::validate_housing(
                    &cards::animal_capacities(&farm, &owned).map_err(|_| invalid())?,
                    &actor.inventory,
                    &plan,
                )
                .map_err(|_| invalid())?;
                farm
            }
        };
        Ok(after)
    }
    pub(crate) fn move_card_farm(
        &mut self,
        player: usize,
        source: &AbilityReceiptSource,
        movement: &FarmCardMovement,
    ) -> Result<(Farm, Farm), RuleError> {
        let invalid = || RuleError::InvalidDecision("card farm movement is no longer legal".into());
        if !self.ability_payment_active(player, source) {
            return Err(invalid());
        }
        let card = match movement {
            FarmCardMovement::ChangeFarmLand { .. } => CardId::WitchesDanceGround,
            FarmCardMovement::BurnBonfire {} | FarmCardMovement::PlaceBonfire { .. } => {
                CardId::Bonfire
            }
            FarmCardMovement::PlaceBackyardWell { .. } => CardId::BackyardWell,
            FarmCardMovement::ClaimField { .. } => CardId::FiveYearPlan,
            FarmCardMovement::PlaceAppleTree { .. } => CardId::AppleTree,
            FarmCardMovement::DownsizeWoodenRoom { .. } => CardId::Downsizing,
            FarmCardMovement::DiscardTemporaryGrain { .. } => CardId::Permaculturist,
            FarmCardMovement::MoveStableToShed { .. } => CardId::StorageShed,
            FarmCardMovement::ConvertStableToWineCellar { .. } => CardId::WineCellar,
            FarmCardMovement::ReturnAlmStable { .. } => CardId::Alm,
            FarmCardMovement::PlaceLatitudeStone { .. } => CardId::The52ndLatitude,
            FarmCardMovement::PlaceSkybridge { .. } => CardId::Skybridge,
            FarmCardMovement::PlaceWagonFort { .. } | FarmCardMovement::ReturnWagonFort { .. } => {
                CardId::WagonFort
            }
            FarmCardMovement::PlaceHopsField { .. } => CardId::HopsField,
            FarmCardMovement::ConvertStableToFamilyRoom { .. } => CardId::EmergencyHousing,
            FarmCardMovement::RearrangeFences { .. } => CardId::DozingBull,
            _ => CardId::Maypole,
        };
        if source.source.user() != player
            || !self.state.card_table.rule_source_live(source.source)
            || source.card() != card
        {
            return Err(invalid());
        }
        let Some(ability_index) = source.key.ability_index() else {
            return Err(invalid());
        };
        if cards::card(card).map_err(|_| invalid())?.abilities.get(usize::from(ability_index)).is_none_or(|ability| !matches!(ability.effect, cards::AbilityEffect::FarmCardAction { action } if action == movement.action())) { return Err(invalid()); }
        let before = self.state.players[player].farm.clone();
        if let FarmCardMovement::DiscardTemporaryGrain { cell, .. } = movement
            && before.temporary_grain_source(*cell) != Some(source.source)
        {
            return Err(invalid());
        }
        let after = self.preview_card_farm_movement(player, movement)?;
        if let FarmCardMovement::DownsizeWoodenRoom { .. } = movement {
            self.finish_downsizing(source.trigger_event_id, &after)?;
        }
        if let FarmCardMovement::RearrangeFences { placements, .. } = movement {
            self.state.players[player].housing = placements.clone();
        }
        self.state.players[player].farm = after.clone();
        Ok((before, after))
    }
}
// Full subsets multiply every timing query; explicit multi-cell plans remain valid through preview.
fn cell_candidates(cells: &[CellId], maximum: usize) -> Vec<Vec<CellId>> {
    if maximum == 0 {
        return vec![];
    }
    let mut candidates: Vec<_> = cells.iter().map(|&cell| vec![cell]).collect();
    let selected: Vec<_> = cells.iter().take(maximum).copied().collect();
    if selected.len() > 1 {
        candidates.push(selected);
    }
    candidates
}
fn invalid_card(error: crate::card_table::TableError) -> RuleError {
    RuleError::InvalidDecision(format!("card: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abilities::BoundaryKey;
    use crate::farm::{Animal, AnimalPen, FarmPlan};
    use crate::rule_actions::EffectOption;
    fn apply(game: &mut Game, command: Command) {
        let id = format!("z-farm-{}", game.ledger.len());
        game.apply(&id, command.clone())
            .unwrap_or_else(|error| panic!("{command:?}: {error}"));
    }
    fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
        for _ in 0..150 {
            if condition(game) {
                return;
            }
            apply(game, game.recommend().expect("bounded progress"));
        }
        panic!("short card operation did not settle");
    }
    fn play_fixture(card: CardId, farm: Farm) -> Game {
        let mut game = Game::new(7, 0).unwrap();
        game.state.card_table =
            crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 1)]);
        game.state.players[0].farm = farm;
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card,
                cost: cards::CostChoice::Resources,
            },
        );
        game
    }
    #[test]
    fn downsizing_frees_a_marked_room_and_finishes_the_same_fence_build() {
        let mut game = (0..16)
            .find_map(|seed| {
                let game = Game::new(seed, 0).unwrap();
                (game
                    .round_order
                    .first()
                    .is_some_and(|space| space == "fences"))
                .then_some(game)
            })
            .expect("round one with fencing");
        let owned = [CardId::Attic, CardId::HillFarmer, CardId::Downsizing];
        game.state.card_table = crate::card_table::CardTable::new(std::array::from_fn(|p| {
            if p == 0 { owned.to_vec() } else { vec![] }
        }))
        .unwrap();
        let inventory = goods(&[(Good::Wood, 4)]);
        game.state.players[0].inventory = inventory.clone();
        for card in owned {
            let plan = game
                .state
                .card_table
                .prepare_play_with_conditions(
                    0,
                    card,
                    &inventory,
                    cards::CostChoice::Resources,
                    game.card_play_conditions(0, Some(0)),
                    game.state.round,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(plan, event).unwrap();
        }
        let source = |game: &Game, card| game.state.card_table.rule_source(0, card).unwrap();
        let room = CellId::new(2, 0).unwrap();
        let pasture = CellId::new(2, 1).unwrap();
        let (farm, _) = game.state.players[0]
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![room],
                stables: vec![],
            })
            .unwrap();
        game.state.players[0].farm = farm
            .mark_room(crate::farm::RoomMarker {
                room,
                source: source(&game, CardId::Attic).physical(),
            })
            .unwrap();
        assert!(
            game.farm_card_movements(0, FarmCardAction::DownsizeWoodenRoom)
                .is_empty()
        );
        let food = game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "fences".into(),
            },
        );
        until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseFarm {
                wood_substitution: None,
                construction_payment: None,
                player: 0,
                plan: FarmPlan::Fence {
                    edges: pasture.edges().to_vec(),
                },
                room_costs: vec![],
                wood_carver: None,
                decline_hedge_keeper: false,
                renovation_cost: None,
            },
        );
        until(&mut game, |game| game.timing_observation().is_some());
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.boundary, Boundary::During);
        let trigger = timing.operation;
        assert_eq!(trigger.target, "fence-build");
        let key = timing
            .choices
            .iter()
            .find(|option| option.source_card == CardId::Downsizing)
            .unwrap()
            .key;
        let after_paid = &game.state.players[0].farm;
        assert_eq!(after_paid.room_count(), 3);
        assert_eq!(after_paid.fences().len(), 4);
        let mut added = room
            .edges()
            .into_iter()
            .filter(|edge| !after_paid.fences().contains(edge))
            .collect::<Vec<_>>();
        added.sort_unstable();
        assert_eq!(added.len(), 3);
        let movement = FarmCardMovement::DownsizeWoodenRoom {
            room,
            fences: added,
        };
        let choose = Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::FarmCardMovement { movement },
        };
        assert!(game.legal_actions().contains(&choose));
        assert!(
            game.preview_card_farm_movement(
                0,
                &FarmCardMovement::DownsizeWoodenRoom {
                    room: CellId::new(0, 0).unwrap(),
                    fences: vec![],
                }
            )
            .is_err()
        );
        assert!(
            game.preview_card_farm_movement(
                0,
                &FarmCardMovement::DownsizeWoodenRoom {
                    room,
                    fences: after_paid
                        .downsizing_choices(8)
                        .into_iter()
                        .find(|(_, edges)| edges.len() == 8)
                        .expect("valid eight-edge extension")
                        .1,
                }
            )
            .is_err()
        );
        apply(&mut game, choose);
        until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        let player = &game.state.players[0];
        assert_eq!(player.farm.room_count(), 2);
        assert!(player.farm.room_markers().is_empty());
        assert!(
            player
                .farm
                .pastures()
                .iter()
                .any(|pasture| pasture.cells.contains(&room))
        );
        assert_eq!(player.farm.fences().len(), 7);
        assert_eq!(player.inventory.get(&Good::Wood).copied().unwrap_or(0), 0);
        assert_eq!(player.inventory[&Good::Food], food + 2);
        assert!(!game.downsizing_source_available(0));
        assert_eq!(
            game.source_uses(source(&game, CardId::Downsizing).use_key()),
            1
        );
        let after: Vec<_> = game
            .state
            .trace
            .iter()
            .filter(|event| {
                event.stage == Stage::FarmAfter && event.operation.as_ref() == Some(&trigger)
            })
            .collect();
        assert_eq!(after.len(), 1);
        assert_eq!(
            after[0]
                .farm
                .as_ref()
                .unwrap()
                .result
                .as_ref()
                .unwrap()
                .after,
            player.farm
        );
        assert!(game.state.lifecycle_trace.iter().any(|event| {
            event.operation.target == "room-remove"
                && event.operation.parent_event_id.is_some()
                && event.boundary == Some(Boundary::After)
        }));
    }

    #[test]
    fn apple_tree_marks_a_field_without_putting_wood_on_it() {
        let [tree, empty] = [2, 3].map(|cell| CellId::try_from(cell).unwrap());
        let (farm, _) = Farm::new()
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![tree, empty],
            })
            .unwrap();
        let mut game = play_fixture(CardId::AppleTree, farm);
        until(&mut game, |game| game.timing_observation().is_some());
        let timing = game.timing_observation().unwrap();
        let choice = &timing.choices[0];
        assert_eq!(choice.source_card, CardId::AppleTree);
        assert_eq!(choice.execution, abilities::Execution::Mandatory);
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key: choice.key,
                option: EffectOption::FarmCardMovement {
                    movement: FarmCardMovement::PlaceAppleTree { cell: tree },
                },
            },
        );
        until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });

        let player = &game.state.players[0];
        assert_eq!(
            player.farm.purpose_markers().get(&tree),
            Some(&farm::FarmPurposeMarker::AppleTree {})
        );
        assert_eq!(player.farm.empty_fields(), vec![empty]);
        assert_eq!(player.farm.scoring_field_count(), 2);
        assert!(player.farm.crops().is_empty() && player.inventory.is_empty());
        assert_eq!(player.farm.used_fence_pieces(), 0);
        assert_eq!(game.calculate_outcome().scores[0].cards, 1);
        assert!(
            player
                .farm
                .plan(FarmPlan::Sow {
                    plantings: vec![farm::Planting {
                        site: tree.into(),
                        crop: farm::Crop::Grain
                    }],
                })
                .is_err()
        );

        let operation = game.operation("harvest-field", None).unwrap();
        let boundary = rounds::LifecycleStep::new(
            Phase::Harvest,
            game.state.round,
            &operation,
            Some(Boundary::During),
            None,
            rounds::LifecycleEffect::None,
        )
        .event;
        game.enter_timing(crate::rule_actions::TimingContext::from_lifecycle(&boundary).unwrap())
            .unwrap();
        until(&mut game, |game| game.state.lifecycle.is_empty());
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    }
    #[test]
    fn fr_witches_dance_ground_chooses_cover_or_extension_and_scores_cloister_columns() {
        let card = CardId::WitchesDanceGround;
        let occupations = [
            CardId::CloisterDweller,
            CardId::Woodcutter,
            CardId::Stonecutter,
        ];
        let mut game = Game::new(7, 0).unwrap();
        game.state.card_table = crate::card_table::CardTable::new([
            occupations.into_iter().chain([card]).collect(),
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for occupation in occupations {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    occupation,
                    &Inventory::new(),
                    cards::CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, event).unwrap();
        }
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card,
                cost: cards::CostChoice::Resources,
            },
        );
        until(&mut game, |game| {
            game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == card)
            })
        });
        let key = game
            .timing_observation()
            .unwrap()
            .choices
            .into_iter()
            .find(|choice| choice.source_card == card)
            .unwrap()
            .key;
        let bonus_before = game.calculate_outcome().scores[0].cards;
        let unused_before = game.state.players[0].farm.unused_cells().len();
        let covered = [CellId::new(0, 1).unwrap(), CellId::new(0, 2).unwrap()];
        let added = [CellId::at(0, -1).unwrap(), CellId::at(1, -1).unwrap()];
        for (change, count, score) in [
            (
                FarmLandChange::Cover { cells: covered },
                unused_before - 2,
                bonus_before + 1,
            ),
            (
                FarmLandChange::Extend { cells: added },
                unused_before + 2,
                bonus_before + 1,
            ),
        ] {
            let mut resolved = game.clone();
            let command = Command::ChooseEffectOption {
                player: 0,
                key,
                option: EffectOption::FarmCardMovement {
                    movement: FarmCardMovement::ChangeFarmLand { change },
                },
            };
            assert!(resolved.legal_actions().contains(&command));
            apply(&mut resolved, command);
            until(&mut resolved, |game| {
                game.state.pending.is_none() && game.state.lifecycle.is_empty()
            });
            assert_eq!(resolved.state.players[0].farm.unused_cells().len(), count);
            assert_eq!(resolved.calculate_outcome().scores[0].cards, score);
            let saved = serde_json::to_value(&resolved).unwrap();
            let replayed: Game = serde_json::from_value(saved).unwrap();
            assert_eq!(replayed, resolved);
        }
    }

    #[test]
    fn z_maypole_printed_play_chooses_cell_and_owner_tip_keeps_piece() {
        let mut game = play_fixture(CardId::Maypole, Farm::new());
        until(&mut game, |g| {
            g.timing_observation()
                .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::Maypole))
        });
        let timing = game.timing_observation().unwrap();
        let key = timing
            .choices
            .iter()
            .find(|c| c.source_card == CardId::Maypole)
            .unwrap()
            .key;
        let cell = CellId::new(2, 0).unwrap();
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key,
                option: EffectOption::FarmCardMovement {
                    movement: FarmCardMovement::PlaceMaypole { cell },
                },
            },
        );
        until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].farm.maypole(), Some((cell, true)));
        assert_eq!(game.state.players[0].farm.used_fence_pieces(), 1);
        assert_eq!(game.calculate_outcome().scores[0].cards, 2);
        assert!(game.state.trace.iter().all(|e| {
            e.operation
                .as_ref()
                .is_none_or(|op| op.target != "fence-build")
        }));
        let activation = game
            .state
            .card_table
            .activation(CardId::Maypole)
            .unwrap()
            .event_id;
        let key = BoundaryKey::Ability {
            instance_id: activation,
            ability_index: 1,
        };
        game.state.current_player = Some(0);
        let before = game.clone();
        assert!(
            game.apply(
                "foreign-tip",
                Command::ChooseEffectOption {
                    player: 1,
                    key,
                    option: EffectOption::FarmCardMovement {
                        movement: FarmCardMovement::TipMaypole {}
                    }
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key,
                option: EffectOption::FarmCardMovement {
                    movement: FarmCardMovement::TipMaypole {},
                },
            },
        );
        until(&mut game, |g| g.state.lifecycle.is_empty());
        assert_eq!(game.state.players[0].farm.maypole(), Some((cell, false)));
        assert_eq!(game.state.players[0].farm.used_fence_pieces(), 1);
        assert_eq!(game.calculate_outcome().scores[0].cards, 0);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state.players[0].farm.maypole(), Some((cell, true)));
    }
    #[test]
    fn z_farm_movement_rejects_unrecognized_tip_fields() {
        assert!(
            serde_json::from_value::<FarmCardMovement>(
                serde_json::json!({"kind":"tip_maypole", "cell":2})
            )
            .is_err()
        );
        assert_eq!(
            serde_json::from_value::<FarmCardMovement>(serde_json::json!({"kind":"tip_maypole"}))
                .unwrap(),
            FarmCardMovement::TipMaypole {}
        );
    }
    #[test]
    fn z_maypole_round_and_piece_limits_survive_tipping() {
        let mut game = Game::new(7, 0).unwrap();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Maypole],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 1)]);
        game.state.round = 4;
        assert!(
            !game
                .card_choices_for_card_at(0, "starting_player", CardId::Maypole)
                .is_empty()
        );
        game.state.round = 5;
        assert!(
            game.card_choices_for_card_at(0, "starting_player", CardId::Maypole)
                .is_empty()
        );
        let edges: Vec<_> = [(2, 1), (3, 1), (4, 1), (2, 2), (3, 2)]
            .into_iter()
            .flat_map(|(x, y)| CellId::new(x, y).unwrap().edges())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        assert_eq!(edges.len(), 15);
        assert!(
            Farm::new()
                .plan(FarmPlan::Fence {
                    edges: edges.clone()
                })
                .is_ok()
        );
        let pole = Farm::new()
            .place_maypole(CellId::new(2, 0).unwrap())
            .unwrap();
        for farm in [pole.clone(), pole.tip_maypole().unwrap()] {
            assert!(
                farm.plan(FarmPlan::Fence {
                    edges: edges.clone()
                })
                .is_err()
            );
            game.state.players[0].farm = farm;
            assert_eq!(game.available_fence_pieces(0, None), 14);
        }
    }
    #[test]
    fn z_dozing_bull_conserves_fences_and_all_live_animals_without_build_rewards() {
        let mut game = play_fixture(CardId::DozingBull, Farm::new());
        until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        game.state.current_player = Some(0);
        let original = CellId::new(2, 0).unwrap();
        let destination = CellId::new(3, 0).unwrap();
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Fence {
                edges: original.edges().to_vec(),
            })
            .unwrap()
            .0;
        assert!(
            game.farm_card_movements(0, FarmCardAction::RearrangeFences)
                .is_empty()
        );
        game.state.players[0].inventory = goods(&[(Good::Cattle, 2), (Good::Sheep, 1)]);
        let activation = game
            .state
            .card_table
            .activation(CardId::DozingBull)
            .unwrap()
            .event_id;
        let key = BoundaryKey::Ability {
            instance_id: activation,
            ability_index: 0,
        };
        let layout = vec![
            AnimalPlacement {
                pen: AnimalPen::House {},
                animal: Animal::Sheep,
                count: 1,
            },
            AnimalPlacement {
                pen: AnimalPen::Pasture {
                    anchor: destination,
                },
                animal: Animal::Cattle,
                count: 2,
            },
        ];
        let movement = FarmCardMovement::RearrangeFences {
            edges: destination.edges().to_vec(),
            placements: layout.clone(),
        };
        assert!(game.preview_card_farm_movement(0, &movement).is_ok());
        assert!(game.farm_card_movements(0, FarmCardAction::RearrangeFences).iter().any(|candidate| matches!(candidate, FarmCardMovement::RearrangeFences { edges, .. } if edges.iter().copied().collect::<BTreeSet<_>>() == destination.edges().into_iter().collect())));
        for rejected in [
            FarmCardMovement::RearrangeFences {
                edges: destination.edges().to_vec(),
                placements: vec![layout[0].clone()],
            },
            FarmCardMovement::RearrangeFences {
                edges: destination.edges()[..3].to_vec(),
                placements: layout.clone(),
            },
        ] {
            let before = game.clone();
            assert!(
                game.apply(
                    "reject-bull",
                    Command::ChooseEffectOption {
                        player: 0,
                        key,
                        option: EffectOption::FarmCardMovement { movement: rejected }
                    }
                )
                .is_err()
            );
            assert_eq!(game, before);
        }
        let before = game.state.players[0].clone();
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key,
                option: EffectOption::FarmCardMovement { movement },
            },
        );
        until(&mut game, |g| g.state.lifecycle.is_empty());
        assert_eq!(
            game.state.players[0].farm.fences(),
            &destination.edges().into_iter().collect()
        );
        assert_eq!(game.state.players[0].inventory, before.inventory);
        assert_eq!(game.state.players[0].housing, layout);
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .all(|e| e.operation.target != "fence-build")
        );
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state.players[0], before);
    }
    fn bull_work_end(round: u8, winterer: bool) -> (Game, Command) {
        bull_work_end_with_cards(round, if winterer { &[CardId::Winterer] } else { &[] })
    }
    fn bull_work_end_with_cards(round: u8, extra: &[CardId]) -> (Game, Command) {
        let mut game = Game::new(7, 0).unwrap();
        let mut owned = vec![CardId::DozingBull];
        owned.extend_from_slice(extra);
        game.state.card_table =
            crate::card_table::CardTable::new([owned.clone(), vec![], vec![], vec![], vec![]])
                .unwrap();
        for player in &mut game.state.players {
            player.inventory = goods(&[(Good::Food, 20)]);
            player.workers.fill(Some("forest".into()));
        }
        if extra.contains(&CardId::CowBell) {
            game.state.players[0].inventory.insert(Good::Clay, 1);
        }
        for card in owned {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    cards::CostChoice::Resources,
                    (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0),
                    1,
                )
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, activation)
                .unwrap();
        }
        let boundary = |cells: &[(u8, u8)]| {
            let mut counts = BTreeMap::new();
            for &(x, y) in cells {
                for edge in CellId::new(x, y).unwrap().edges() {
                    *counts.entry(edge).or_insert(0) += 1;
                }
            }
            counts
                .into_iter()
                .filter_map(|(edge, count)| (count == 1).then_some(edge))
                .collect::<Vec<_>>()
        };
        let line = boundary(&[(2, 0), (3, 0), (4, 0)]);
        let square = boundary(&[(2, 0), (3, 0), (2, 1), (3, 1)]);
        assert_eq!(line.len(), 8);
        assert_eq!(square.len(), 8);
        game.state.players[0].farm = Farm::new().plan(FarmPlan::Fence { edges: line }).unwrap().0;
        game.state.players[0].inventory.insert(Good::Cattle, 2);
        let placement = AnimalPlacement {
            pen: AnimalPen::Pasture {
                anchor: CellId::new(2, 0).unwrap(),
            },
            animal: Animal::Cattle,
            count: 2,
        };
        game.state.players[0].housing = vec![placement.clone()];
        let activation = game
            .state
            .card_table
            .activation(CardId::DozingBull)
            .unwrap()
            .event_id;
        let command = Command::ChooseEffectOption {
            player: 0,
            key: BoundaryKey::Ability {
                instance_id: activation,
                ability_index: 0,
            },
            option: EffectOption::FarmCardMovement {
                movement: FarmCardMovement::RearrangeFences {
                    edges: square,
                    placements: vec![placement],
                },
            },
        };
        game.state.round = round;
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        (game, command)
    }

    #[test]
    fn dozing_bull_rearrangement_with_farm_cell_housing_keeps_all_animals() {
        let (mut game, _) = bull_work_end_with_cards(8, &[CardId::Sheepdog, CardId::CowBell]);
        game.state.players[0].inventory.insert(Good::Sheep, 6);
        let movements = game.farm_card_movements(0, FarmCardAction::RearrangeFences);
        assert!(!movements.is_empty());
        for movement in movements {
            let farm = game.preview_card_farm_movement(0, &movement).unwrap();
            let FarmCardMovement::RearrangeFences { placements, .. } = movement else {
                panic!("expected fence rearrangement");
            };
            let owned: Vec<_> = game
                .state
                .card_table
                .rule_cards(0)
                .unwrap()
                .iter()
                .copied()
                .collect();
            let capacities = cards::animal_capacities(&farm, &owned).unwrap();
            crate::livestock::validate_housing(
                &capacities,
                &game.state.players[0].inventory,
                &crate::livestock::HousingPlan {
                    placements,
                    released: Inventory::new(),
                },
            )
            .unwrap();
        }
    }

    fn bull_settle(game: &mut Game, stop: impl Fn(&Game) -> bool) {
        for _ in 0..600 {
            if stop(game) {
                return;
            }
            let command = if let Some(window) = game.timing_observation() {
                window
                    .choices
                    .iter()
                    .find(|choice| choice.execution == abilities::Execution::Mandatory)
                    .map(|choice| Command::ChooseEffect {
                        player: window.player,
                        key: choice.key,
                    })
                    .unwrap_or(Command::FinishTiming {
                        player: window.player,
                    })
            } else if let Some(feed) = game.feeding_observation() {
                Command::Feed {
                    player: feed.player,
                    food: feed.required.min(feed.available_food),
                }
            } else {
                game.recommend().unwrap_or(Command::Advance)
            };
            apply(game, command);
        }
        panic!("Bull harvest continuation did not settle");
    }

    fn assert_bull_expands_pasture(game: &mut Game, mut command: Command) {
        let inventory = game.state.players[0].inventory.clone();
        let cattle = inventory[&Good::Cattle];
        if let Command::ChooseEffectOption {
            option:
                EffectOption::FarmCardMovement {
                    movement: FarmCardMovement::RearrangeFences { placements, .. },
                },
            ..
        } = &mut command
        {
            placements[0].count = cattle;
        }
        let Command::ChooseEffectOption { player, key, .. } = &command else {
            panic!("Bull fixture must supply its concrete farm movement");
        };
        assert!(
            game.during_ability_sources()
                .iter()
                .any(|&(owner, card, candidate)| {
                    owner == *player && card == CardId::DozingBull && candidate == *key
                }),
            "the settled window must expose the printed anytime rearrangement"
        );
        assert!(game.legal_actions().contains(&command));
        let unused = game.state.players[0].farm.unused_cells().len();
        apply(game, command);
        bull_settle(game, |g| {
            g.state.players[0].farm.unused_cells().len() + 1 == unused
        });
        assert_eq!(game.state.players[0].farm.fences().len(), 8);
        assert_eq!(game.state.players[0].inventory, inventory);
        assert_eq!(
            game.state.players[0]
                .housing
                .iter()
                .map(|p| p.count)
                .sum::<u32>(),
            cattle
        );
    }

    #[test]
    fn z_dozing_bull_can_rearrange_after_the_final_work_phase() {
        let (mut game, command) = bull_work_end(14, false);
        assert_bull_expands_pasture(&mut game, command);
    }

    #[test]
    fn z_dozing_bull_can_rearrange_after_the_last_feeding_body() {
        let (mut game, command) = bull_work_end(14, false);
        game.state.round_starting_player = 1;
        bull_settle(&mut game, |g| {
            g.feeding_observation().is_some_and(|feed| feed.player == 0)
        });
        let feed = game.feeding_observation().unwrap();
        apply(
            &mut game,
            Command::Feed {
                player: 0,
                food: feed.required,
            },
        );
        bull_settle(&mut game, |g| {
            g.state.lifecycle_trace.iter().any(|event| {
                event.actor == Some(0)
                    && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
            })
        });
        assert!(game.feeding_observation().is_none());
        assert!(game.breeding_observation().is_none());
        assert_bull_expands_pasture(&mut game, command);
    }

    #[test]
    fn z_dozing_bull_can_rearrange_in_the_final_harvest_end_window() {
        let (mut game, command) = bull_work_end(14, true);
        bull_settle(&mut game, |g| {
            g.timing_observation().is_some_and(|window| {
                window.operation.target == "harvest" && window.boundary == Boundary::End
            })
        });
        assert!(game.state.outcome.is_none());
        assert_bull_expands_pasture(&mut game, command);
    }

    #[test]
    fn z_dozing_bull_does_not_interrupt_an_accepted_feeding_payment() {
        let (mut game, command) = bull_work_end(4, false);
        bull_settle(&mut game, |g| {
            g.feeding_observation().is_some_and(|f| f.player == 0)
        });
        let feed = game.feeding_observation().unwrap();
        apply(
            &mut game,
            Command::Feed {
                player: 0,
                food: feed.required,
            },
        );
        for _ in 0..20 {
            if game.state.lifecycle_trace.iter().any(|event| {
                event.actor == Some(0)
                    && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
            }) {
                return;
            }
            assert!(
                !game
                    .during_ability_sources()
                    .iter()
                    .any(|(_, card, _)| *card == CardId::DozingBull)
            );
            let before = game.clone();
            assert!(game.apply("bull-during-feed", command.clone()).is_err());
            assert_eq!(game, before);
            apply(&mut game, Command::Advance);
        }
        panic!("accepted feeding did not settle");
    }

    #[test]
    fn z_dozing_bull_cannot_reopen_play_in_a_final_scoring_card_window() {
        let (mut game, command) = bull_work_end_with_cards(14, &[CardId::HideFarmer]);
        bull_settle(&mut game, |g| {
            g.timing_observation().is_some_and(|window| {
                window
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::HideFarmer)
            })
        });
        assert!(game.state.outcome.is_none());
        assert!(
            !game
                .during_ability_sources()
                .iter()
                .any(|(_, card, _)| *card == CardId::DozingBull)
        );
        let before = game.clone();
        assert!(game.apply("bull-after-harvest", command).is_err());
        assert_eq!(game, before);
    }

    #[test]
    fn z_barbecue_normal_e_z_hand_zero_choice_save_retry_undo_public_record() {
        let decks = vec![Deck::E, Deck::Z];
        let seed = (0..150)
            .find(|&seed| {
                crate::setup::deal_cards_from_pool(seed, &decks, None)
                    .unwrap()
                    .hands[0]
                    .contains(&CardId::Barbecue)
            })
            .unwrap();
        let mut game = Game::with_decks(seed, 0, decks).unwrap();
        let before = game.state.clone();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::Barbecue,
                cost: cards::CostChoice::Resources,
            },
        );
        until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.space == "farm_grant" && p.stage == Stage::ActionChoice)
        });
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        saved.validate().unwrap();
        let command = Command::FinishAction { player: 0 };
        let transition = game.apply("zero-barbecue", command.clone()).unwrap();
        assert_eq!(
            game.apply("zero-barbecue", command.clone()).unwrap(),
            transition
        );
        assert_eq!(saved.apply("zero-barbecue", command).unwrap(), transition);
        until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        until(&mut saved, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game, saved);
        game.validate().unwrap();
        assert!(
            game.state
                .card_table
                .hand(1)
                .unwrap()
                .contains(&CardId::Barbecue)
        );
        assert_eq!(game.record().replay().unwrap().game().state, game.state);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
    }
}
