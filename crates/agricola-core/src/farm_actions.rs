//! Staged ordinary farm operations. Each paid operation has a goods-pay child;
//! a multi-room extension wraps separately resolved room-build children.
use super::*;
use crate::farm::FarmPlan;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FarmFact {
    pub plan: FarmPlan,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rooms_before_remodeler: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tower_builder: Option<crate::occupation_sources::RuleSource>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub pitchfork_reed: std::collections::BTreeMap<String, u32>,
    pub borrowed_modifier_source: Option<crate::occupation_sources::BorrowedRuleSource>,
    pub sow_sources: Vec<crate::crop_fields::SowSourceRef>,
    pub plow_source: Option<crate::ploughs::PlowUseRef>,
    pub room_costs: Vec<cards::RoomCostChoice>,
    pub renovation_cost: Option<cards::HouseCostPlan>,
    pub wood_substitution: Option<cards::WoodReplacement>,
    pub wood_carver: Option<wood_carver::FarmDiscount>,
    pub decline_hedge_keeper: bool,
    pub wood_carver_activation: Option<crate::occupation_sources::RuleSource>,
    pub construction_payment: Option<ConstructionPayment>,
    pub stable_discount: Option<StableDiscountUse>,
    pub stored_reed: Option<cards::StoredReedPayment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expert_builder_source: Option<occupation_sources::RuleSource>,
    pub cost: Inventory,
    pub result: Option<Box<FarmResult>>,
}

struct RenovationRemodelQuote {
    farm: Farm,
    cost: Inventory,
    stored_reed: Option<cards::StoredReedPayment>,
    borrowed_modifier_source: Option<crate::occupation_sources::BorrowedRuleSource>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FarmPaymentDomain {
    /// A true value means the action list may omit valid payment combinations.
    pub truncated: bool,
    pub room_cost_choices: Vec<cards::RoomCostChoice>,
    pub wood_substitutions: Vec<Option<cards::WoodReplacement>>,
    pub inventory: Inventory,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FarmChoice {
    pub plan: FarmPlan,
    pub room_costs: Vec<cards::RoomCostChoice>,
    pub renovation_cost: Option<cards::HouseCostPlan>,
    pub wood_substitution: Option<cards::WoodReplacement>,
    pub wood_carver: Option<wood_carver::FarmDiscount>,
    pub decline_hedge_keeper: bool,
    pub construction_payment: Option<ConstructionPayment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StableDiscountUse {
    pub source: crate::occupation_sources::RuleSource,
    pub round: u8,
    pub stables: u32,
    pub wood: u32,
}

/// Immutable operation evidence. Later effects read this result rather than
/// reconstructing old counts or new pasture identity from the current farm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FarmResult {
    pub before: Farm,
    pub after: Farm,
    pub pasture_change: Option<crate::farm::PastureChange>,
    pub sow: Option<Box<crate::crop_fields::SowResult>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum FarmStep {
    Boundary {
        operation: OperationRef,
        boundary: Boundary,
        /// Immutable state before a compound operation. The aggregate result
        /// is derived only when its final boundary is actually traced, after
        /// every nested operation and timing continuation has completed.
        fact: Option<FarmFact>,
        before: Option<Box<Farm>>,
    },
    Operation {
        operation: OperationRef,
        payment: Option<OperationRef>,
        fact: FarmFact,
    },
}

impl Pending {
    pub(crate) fn prior_farm_payments(&self) -> impl Iterator<Item = u64> + '_ {
        self.farm_steps
            .iter()
            .take(self.farm_step_index)
            .filter_map(|step| match step {
                FarmStep::Operation {
                    payment: Some(payment),
                    ..
                } => Some(payment.event_id),
                _ => None,
            })
    }

    pub(crate) fn farm_trace_operation(&self) -> Option<OperationRef> {
        match self.farm_steps.get(self.farm_step_index)? {
            FarmStep::Boundary { operation, .. } => Some(operation.clone()),
            FarmStep::Operation {
                operation, payment, ..
            } => {
                if matches!(
                    self.stage,
                    Stage::PaymentBefore | Stage::PaymentBody | Stage::PaymentAfter
                ) {
                    payment.clone()
                } else {
                    Some(operation.clone())
                }
            }
        }
    }
    pub(crate) fn farm_boundary(&self) -> Option<Boundary> {
        if self.stage == Stage::FarmBoundary {
            match self.farm_steps.get(self.farm_step_index) {
                Some(FarmStep::Boundary { boundary, .. }) => Some(*boundary),
                _ => None,
            }
        } else {
            None
        }
    }
    pub(crate) fn farm_fact(&self) -> Option<FarmFact> {
        if !matches!(
            self.stage,
            Stage::FarmBefore
                | Stage::FarmBody
                | Stage::FarmDuring
                | Stage::FarmAfter
                | Stage::FarmBoundary
                | Stage::PaymentBefore
                | Stage::PaymentBody
                | Stage::PaymentAfter
        ) {
            return None;
        }
        match self.farm_steps.get(self.farm_step_index)? {
            FarmStep::Boundary { fact, .. } => fact.clone(),
            FarmStep::Operation { fact, .. } => Some(fact.clone()),
        }
    }
    pub(crate) fn finalize_farm_boundary(&mut self, current_farm: &Farm) {
        if self.stage != Stage::FarmBoundary {
            return;
        }
        let Some(FarmStep::Boundary {
            operation,
            boundary: Boundary::After,
            before: Some(before),
            ..
        }) = self.farm_steps.get(self.farm_step_index)
        else {
            return;
        };
        if operation.target != "house-extend" {
            return;
        }
        let parent_event_id = operation.event_id;
        let before = before.as_ref().clone();
        let mut rooms = Vec::new();
        let mut cost = Inventory::new();
        let mut room_costs = Vec::new();
        let mut pitchfork_reed = BTreeMap::new();
        let mut stored_reed: Option<cards::StoredReedPayment> = None;
        let mut expert_builder_source = None;
        for step in &self.farm_steps {
            if let FarmStep::Operation {
                operation, fact, ..
            } = step
                && operation.target == "room-build"
                && operation.parent_event_id == Some(parent_event_id)
                && fact.result.is_some()
            {
                add_goods(&mut cost, &fact.cost);
                for (space, amount) in &fact.pitchfork_reed {
                    *pitchfork_reed.entry(space.clone()).or_default() += amount;
                }
                expert_builder_source = expert_builder_source.or(fact.expert_builder_source);
                if let Some(payment) = fact.stored_reed {
                    stored_reed = Some(match stored_reed {
                        None => payment,
                        Some(previous) => cards::StoredReedPayment {
                            source: previous.source,
                            amount: std::num::NonZeroU32::new(
                                previous.amount.get() + payment.amount.get(),
                            )
                            .expect("positive bounded room Reed"),
                        },
                    });
                }
                room_costs.extend_from_slice(&fact.room_costs);
                if let FarmPlan::Build { rooms: built, .. } = &fact.plan {
                    rooms.extend_from_slice(built);
                }
            }
        }
        if let Some(FarmStep::Boundary { fact, .. }) = self.farm_steps.get_mut(self.farm_step_index)
        {
            *fact = Some(FarmFact {
                pitchfork_reed,
                tower_builder: None,
                rooms_before_remodeler: None,
                decline_hedge_keeper: false,
                stored_reed,
                expert_builder_source,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                wood_carver_activation: None,
                borrowed_modifier_source: None,
                stable_discount: None,
                sow_sources: vec![],
                plow_source: None,
                plan: FarmPlan::Build {
                    rooms,
                    stables: vec![],
                },
                room_costs,
                renovation_cost: None,
                cost,
                result: Some(Box::new(FarmResult {
                    before,
                    after: current_farm.clone(),
                    pasture_change: None,
                    sow: None,
                })),
            });
        }
    }
    fn next_farm_stage(&self) -> Stage {
        match self.farm_steps.get(self.farm_step_index) {
            Some(FarmStep::Boundary { .. }) => Stage::FarmBoundary,
            Some(FarmStep::Operation { .. }) => Stage::FarmBefore,
            None if self.completion.is_work_turn() => self.progress.farm_continuation(),
            None => Stage::Handoff,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct FarmCostContext<'a> {
    pub(crate) wood_substitution: Option<cards::WoodReplacement>,
    pub(crate) grant: Option<&'a cards::GrantedAction>,
    pub(crate) work_turn: Option<u64>,
    pub(crate) decline_hedge_keeper: bool,
}

impl Game {
    pub(crate) fn farm_only_space(space: &str) -> bool {
        matches!(
            space,
            "build_rooms_or_stables"
                | "plow_field"
                | "sow_and_bake"
                | "fences"
                | "renovate_then_improvement"
                | "renovate_then_fences"
                | "plow_and_sow"
                | "p5_build_room_or_traveling_players"
        )
    }
    pub(crate) fn farm_plan_matches(&self, player: usize, space: &str, plan: &FarmPlan) -> bool {
        match (space, plan) {
            ("build_rooms_or_stables", FarmPlan::Build { .. }) => true,
            (
                "build_rooms_or_stables" | "p5_build_room_or_traveling_players",
                FarmPlan::Renovate { .. },
            ) => self.glasses_maker_active(player),
            (
                "renovate_then_improvement" | "renovate_then_fences",
                FarmPlan::Build { rooms, stables },
            ) => !rooms.is_empty() && stables.is_empty() && self.glasses_maker_active(player),
            ("p5_build_room_or_traveling_players", FarmPlan::Build { rooms, stables }) => {
                rooms.len() == 1 && stables.is_empty()
            }
            ("plow_field" | "plow_and_sow", FarmPlan::Plow { cells, .. }) => !cells.is_empty(),
            (
                "sow_and_bake" | "plow_and_sow",
                FarmPlan::Sow { .. }
                | FarmPlan::SowWithSmallholder { .. }
                | FarmPlan::SowWithScarecrow { .. },
            ) => true,
            ("fences" | "renovate_then_fences", FarmPlan::Fence { .. }) => true,
            ("renovate_then_improvement" | "renovate_then_fences", FarmPlan::Renovate { .. }) => {
                true
            }
            _ => false,
        }
    }
    pub(crate) fn granted_farm_plan_matches(
        &self,
        player: usize,
        action: &cards::GrantedAction,
        plan: &FarmPlan,
    ) -> bool {
        match (action.base_action(), plan) {
            (cards::GrantedAction::WhiteBrazilianStable, FarmPlan::Build { rooms, stables }) => {
                rooms.is_empty() && matches!(stables.as_slice(), [cell] if self.white_brazilian_stable_sites(player).contains(cell))
            }
            (cards::GrantedAction::BuildStablesAtOrdinaryCost, FarmPlan::Build { rooms, stables }) => {
                rooms.is_empty() && !stables.is_empty() && stables.len() <= self.available_stable_pieces(player, &self.state.players[player].farm, Some(action))
            }
            (cards::GrantedAction::DevelopFarmCell { cell }, plan) => {
                let farm = &self.state.players[player].farm;
                match plan {
                    FarmPlan::Plow {
                        source: crate::PlowSource::Ordinary,
                        cells,
                    } => cells.as_slice() == [*cell],
                    FarmPlan::Build { rooms, stables } => {
                        rooms.is_empty()
                            && stables.as_slice() == [*cell]
                            && self.available_stable_pieces(player, farm, Some(action)) > 0
                    }
                    FarmPlan::Fence { edges } => {
                        let perimeter = Self::unfenced_cell_edges(farm, *cell);
                        edges.len() == perimeter.len()
                            && perimeter.iter().all(|edge| edges.contains(edge))
                            && edges.len() as u32
                                <= self.available_fence_builds(player, Some(action))
                    }
                    _ => false,
                }
            }
            (
                cards::GrantedAction::PlowThenSowGrain,
                FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells,
                },
            ) => cells.len() == 1,
            (
                cards::GrantedAction::SowInFields { cells, crop },
                FarmPlan::Sow { plantings } | FarmPlan::SowWithSmallholder { plantings },
            ) => !plantings.is_empty() && plantings.iter().all(|planting| {
                planting.crop == *crop
                    && matches!(planting.site, SowSite::FarmCell { cell } if cells.contains(&cell))
            }),
            (
                cards::GrantedAction::SowGrainInNewField { cell },
                FarmPlan::Sow { plantings } | FarmPlan::SowWithSmallholder { plantings },
            ) => {
                plantings.len() == 1
                    && plantings[0].crop == crate::farm::Crop::Grain
                    && plantings[0].site == (*cell).into()
            }
            (
                cards::GrantedAction::PlowOneOf {
                    cells: eligible, ..
                },
                FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells,
                },
            ) => matches!(cells.as_slice(), [cell] if eligible.contains(cell)),
            (
                cards::GrantedAction::Plow { maximum_fields, .. },
                FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells,
                },
            ) => !cells.is_empty() && cells.len() <= *maximum_fields as usize,
            (
                cards::GrantedAction::PlowExactly { fields, .. },
                FarmPlan::Plow { source: crate::PlowSource::Ordinary, cells },
            ) => cells.len() == usize::from(*fields),
            (
                cards::GrantedAction::GroundPickaxePlow { slots, .. },
                FarmPlan::Plow { source: crate::PlowSource::Ordinary, cells },
            ) => cells.len() == slots.len(),
            (cards::GrantedAction::PlowAfterParkCemetery, FarmPlan::Plow {
                source: crate::PlowSource::Ordinary, cells,
            }) => cells.len() == 1 && self.park_cemetery_can_discard(player),
            (
                cards::GrantedAction::CopyExtension { maximum_rooms, material }
                | cards::GrantedAction::BuildRoomsAtOrdinaryCost { maximum_rooms, material },
                FarmPlan::Build { rooms, stables },
            ) => {
                !rooms.is_empty()
                    && rooms.len() <= *maximum_rooms as usize
                    && stables.is_empty()
                    && self.state.players[player].farm.material() == *material
            }
            (
                cards::GrantedAction::CopyRenovation { from },
                FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial,
                },
            ) => self.state.players[player].farm.material() == *from,
            (
                cards::GrantedAction::RotateCrops { sites },
                FarmPlan::Sow { plantings } | FarmPlan::SowWithSmallholder { plantings },
            ) => {
                !plantings.is_empty()
                    && plantings
                        .iter()
                        .all(|planting| sites.contains(&(planting.site, planting.crop)))
            }
            (
                cards::GrantedAction::ReclaimStableSites,
                FarmPlan::ReplaceStablesWithFields { .. },
            ) => true,
            (
                cards::GrantedAction::BuildStable { .. }
                | cards::GrantedAction::BuildBeeStable
                | cards::GrantedAction::BuildFoundingFatherStable
                | cards::GrantedAction::StableDelivery { .. },
                FarmPlan::Build { rooms, stables },
            ) => {
                rooms.is_empty()
                    && stables.len() == 1
                    && self.available_stable_pieces(
                        player,
                        &self.state.players[player].farm,
                        Some(action),
                    ) > 0
            }
            (
                cards::GrantedAction::BuildUpToTwoStables { .. },
                FarmPlan::Build { rooms, stables },
            ) => rooms.is_empty() && !stables.is_empty() && stables.len() <= 2,
            (
                cards::GrantedAction::BuildRoom {
                    forbidden_material, ..
                }
                | cards::GrantedAction::BuildRoomAtOrdinaryCost { forbidden_material },
                FarmPlan::Build { rooms, stables },
            ) => {
                rooms.len() == 1
                    && stables.is_empty()
                    && forbidden_material.is_none_or(|material| {
                        self.state.players[player].farm.material() != material
                    })
            }
            (
                cards::GrantedAction::BuildRoomWithReedDiscount { .. },
                FarmPlan::Build { rooms, stables },
            ) => rooms.len() == 1 && stables.is_empty(),
            (
                cards::GrantedAction::BuildRoomAfterRenovation { from, to },
                FarmPlan::Build { rooms, stables },
            ) => {
                rooms.len() == 1
                    && stables.is_empty()
                    && self.state.players[player].farm.material() == *to
                    && cards::weekend_room_base(*from, *to).is_ok()
            }
            (
                cards::GrantedAction::BuildRoomAtMaterialDiscount { material, .. },
                FarmPlan::Build { rooms, stables },
            ) => {
                rooms.len() == 1
                    && stables.is_empty()
                    && self.state.players[player].farm.material() == *material
            }
            (
                cards::GrantedAction::Sow {
                    maximum_plantings,
                    crop,
                },
                FarmPlan::Sow { plantings }
                | FarmPlan::SowWithSmallholder { plantings }
                | FarmPlan::SowWithScarecrow { plantings, .. },
            ) => {
                !plantings.is_empty()
                    && maximum_plantings.is_none_or(|maximum| {
                        plantings.len() + usize::from(plan.scarecrow_cell().is_some())
                            <= maximum as usize
                    })
                    && crop
                        .is_none_or(|crop| plantings.iter().all(|planting| planting.crop == crop))
            }
            (
                cards::GrantedAction::SowReducedGrain,
                FarmPlan::Sow { plantings }
                | FarmPlan::SowWithSmallholder { plantings }
                | FarmPlan::SowWithScarecrow { plantings, .. },
            ) => {
                !plantings.is_empty()
                    && plantings
                        .iter()
                        .all(|planting| planting.crop == crate::farm::Crop::Grain)
            }
            (
                cards::GrantedAction::SowFiveYearPlan,
                FarmPlan::Sow { plantings }
                | FarmPlan::SowWithSmallholder { plantings }
                | FarmPlan::SowWithScarecrow { plantings, .. },
            ) => {
                self.state.players[player].farm.claimed_field().is_some()
                    && !plantings.is_empty()
                    && plantings.iter().all(|planting| {
                        matches!(
                            planting.crop,
                            crate::farm::Crop::Grain | crate::farm::Crop::Vegetable
                        )
                    })
            }
            (
                cards::GrantedAction::RenovateAtOrdinaryCost { from },
                FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial,
                },
            ) => self.state.players[player].farm.material() == *from,
            (
                cards::GrantedAction::RenovateAtFixedCost { from, rooms, .. },
                FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial,
                },
            ) => {
                self.state.players[player].farm.material() == *from
                    && self.state.players[player].farm.room_count() as u32 == *rooms
            }
            (
                cards::GrantedAction::Fence
                | cards::GrantedAction::FenceAfterAction
                | cards::GrantedAction::FenceAfterCrate
                | cards::GrantedAction::FenceDelivery { .. },
                FarmPlan::Fence { edges },
            ) => !edges.is_empty(),
            (
                cards::GrantedAction::FenceWithDiscount { minimum, maximum, .. },
                FarmPlan::Fence { edges },
            ) => (*minimum..=*maximum).contains(&(edges.len() as u32)),
            (cards::GrantedAction::SplitPastures { .. }, FarmPlan::Fence { edges }) => {
                !edges.is_empty()
                    && Self::paddocks_interior_edges(&self.state.players[player].farm, edges)
            }
            (cards::GrantedAction::FenceNewStable { eligible_cells }, FarmPlan::Fence { .. }) => {
                self.free_single_pasture_base(player,
                    &self.state.players[player].farm,
                    plan,
                    Some(eligible_cells),
                )
                .is_some()
            }
            (cards::GrantedAction::FenceSingleSpaceOnly, FarmPlan::Fence { edges }) => {
                self.state.players[player].farm.single_cell_fence_plans(self.available_fence_pieces(player,Some(action)))
                    .any(|candidate| matches!(candidate, FarmPlan::Fence { edges: required } if edges.len()==required.len() && required.iter().all(|e|edges.contains(e))))
            }
            (cards::GrantedAction::FenceSingleSpace, FarmPlan::Fence { .. }) => {
                self.free_single_pasture_base(player, &self.state.players[player].farm, plan, None)
                    .is_some()
            }
            (
                cards::GrantedAction::PlayHandCard { .. }
                | cards::GrantedAction::PlayCard { .. }
                | cards::GrantedAction::OriginalImprovementSequence { .. }
                | cards::GrantedAction::AdditionalImprovementSequence { .. }
                | cards::GrantedAction::PlayImprovement { .. }
                | cards::GrantedAction::PlayMajorImprovement { .. },
                _,
            ) => false,
            (
                cards::GrantedAction::AfterPayingTriggerActor { .. }
                | cards::GrantedAction::AfterPayingSourceOwner { .. }
                | cards::GrantedAction::AfterPayingSupply { .. },
                _,
            ) => {
                unreachable!("base_action removes payment wrappers")
            }
            _ => false,
        }
    }

    fn unfenced_cell_edges(farm: &Farm, cell: crate::farm::CellId) -> Vec<crate::farm::EdgeId> {
        cell.edges()
            .into_iter()
            .filter(|edge| !farm.fences().contains(edge))
            .collect()
    }

    fn granted_farm_candidates_for_stock(
        &self,
        player: usize,
        action: &cards::GrantedAction,
        stock: &Inventory,
    ) -> Vec<FarmPlan> {
        let actor = &self.state.players[player];
        match action.base_action() {
            cards::GrantedAction::WhiteBrazilianStable => self
                .white_brazilian_stable_sites(player)
                .into_iter()
                .map(|cell| FarmPlan::Build {
                    rooms: vec![],
                    stables: vec![cell],
                })
                .collect(),
            cards::GrantedAction::DevelopFarmCell { cell } => [
                FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells: vec![*cell],
                },
                FarmPlan::Build {
                    rooms: vec![],
                    stables: vec![*cell],
                },
                FarmPlan::Fence {
                    edges: Self::unfenced_cell_edges(&actor.farm, *cell),
                },
            ]
            .into_iter()
            .filter(|plan| actor.farm.plan(plan.clone()).is_ok())
            .collect(),
            cards::GrantedAction::CopyExtension { .. }
            | cards::GrantedAction::BuildRoomsAtOrdinaryCost { .. } => self
                .room_group_choices_for_stock(player, action, stock)
                .into_iter()
                .map(|choice| match choice.plan {
                    FarmPlan::Build { rooms, .. } => rooms,
                    _ => unreachable!(),
                })
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .map(|rooms| FarmPlan::Build {
                    rooms,
                    stables: vec![],
                })
                .collect(),
            cards::GrantedAction::ReclaimStableSites => {
                let farm = &actor.farm;
                let stables: Vec<_> = farm
                    .stables()
                    .into_iter()
                    .filter(|&cell| farm.stable_family_room() != Some(cell))
                    .collect();
                let mut choices = Vec::new();
                for (index, &stable) in stables.iter().enumerate() {
                    for selected in std::iter::once(vec![stable])
                        .chain(stables[index + 1..].iter().map(|&next| vec![stable, next]))
                    {
                        let after_return = farm
                            .without_returned_stables(&selected)
                            .expect("validated stable selection");
                        for plan in crate::ploughs::card_plow_plans(
                            &after_return,
                            crate::PlowSource::Ordinary,
                            selected.len(),
                        ) {
                            let FarmPlan::Plow { cells, .. } = plan else {
                                unreachable!("plow candidate must be a plow plan");
                            };
                            if cells.len() == selected.len() {
                                choices.push(FarmPlan::ReplaceStablesWithFields {
                                    stables: selected.clone(),
                                    cells,
                                });
                            }
                        }
                    }
                }
                choices
            }
            cards::GrantedAction::PlowOneOf { .. } | cards::GrantedAction::PlowThenSowGrain => {
                crate::ploughs::card_plow_plans(&actor.farm, crate::PlowSource::Ordinary, 1)
            }
            cards::GrantedAction::PlowExactly { fields, .. } => {
                crate::ploughs::exact_plow_plans(&actor.farm, usize::from(*fields))
            }
            cards::GrantedAction::GroundPickaxePlow { slots, .. } => {
                crate::ploughs::exact_plow_plans(&actor.farm, slots.len())
            }
            cards::GrantedAction::Plow { maximum_fields, .. } => crate::ploughs::card_plow_plans(
                &actor.farm,
                crate::PlowSource::Ordinary,
                *maximum_fields as usize,
            ),
            cards::GrantedAction::SowGrainInNewField { cell } => {
                if stock.get(&Good::Grain).copied().unwrap_or(0) == 0 {
                    return vec![];
                }
                let plantings = vec![crate::farm::Planting {
                    site: (*cell).into(),
                    crop: crate::farm::Crop::Grain,
                }];
                [
                    FarmPlan::Sow {
                        plantings: plantings.clone(),
                    },
                    FarmPlan::SowWithSmallholder { plantings },
                ]
                .into_iter()
                .filter(|plan| {
                    self.plan_farm_with_crops(player, &actor.farm, plan, Some(action))
                        .is_ok()
                })
                .collect()
            }
            cards::GrantedAction::Sow { .. }
            | cards::GrantedAction::RotateCrops { .. }
            | cards::GrantedAction::SowInFields { .. }
            | cards::GrantedAction::SowFiveYearPlan => {
                self.legal_sow_plans(player, stock, Some(action))
            }
            cards::GrantedAction::BuildUpToTwoStables { .. } => {
                let cells = actor.farm.legal_stable_cells();
                let plan = |stables| FarmPlan::Build {
                    rooms: vec![],
                    stables,
                };
                let mut choices: Vec<_> = cells.iter().map(|&cell| plan(vec![cell])).collect();
                for (index, &first) in cells.iter().enumerate() {
                    choices.extend(
                        cells[index + 1..]
                            .iter()
                            .map(|&second| plan(vec![first, second])),
                    );
                }
                choices
            }
            cards::GrantedAction::SowReducedGrain => {
                self.legal_sow_plans(player, &Self::grain_sowing_stock(stock), Some(action))
            }
            cards::GrantedAction::FenceSingleSpaceOnly => actor
                .farm
                .single_cell_fence_plans(self.available_fence_pieces(player, Some(action)))
                .collect(),
            cards::GrantedAction::SplitPastures { .. } => Self::paddocks_split_candidates(
                &actor.farm,
                self.fence_piece_budget(player, stock, Some(action), self.farm_work_turn()),
            ),
            cards::GrantedAction::Fence
            | cards::GrantedAction::FenceAfterAction
            | cards::GrantedAction::FenceAfterCrate
            | cards::GrantedAction::FenceWithDiscount { .. }
            | cards::GrantedAction::FenceDelivery { .. }
            | cards::GrantedAction::FenceSingleSpace
            | cards::GrantedAction::FenceNewStable { .. } => self.player_fence_plans(
                player,
                self.fence_piece_budget(player, stock, Some(action), self.farm_work_turn()),
            ),
            _ => actor.farm.legal_single_plans(),
        }
    }

    pub(crate) fn grain_sowing_stock(stock: &Inventory) -> Inventory {
        goods(&[
            (Good::Grain, stock.get(&Good::Grain).copied().unwrap_or(0)),
            (Good::Wood, stock.get(&Good::Wood).copied().unwrap_or(0)),
        ])
    }

    fn room_group_choices_for_stock(
        &self,
        player: usize,
        action: &cards::GrantedAction,
        stock: &Inventory,
    ) -> Vec<FarmChoice> {
        let Some((maximum_rooms, _)) = action.room_group_limit() else {
            return Vec::new();
        };
        let farm = &self.state.players[player].farm;
        let choices = self.room_choices_for_grant(player, farm, Some(action));
        let costs = choices
            .iter()
            .map(|&choice| {
                self.room_build_cost(player, farm, choice, Some(action))
                    .expect("generated group room cost")
            })
            .collect::<Vec<_>>();
        let room_reed = choices
            .iter()
            .map(|choice| choice.stored_reed())
            .collect::<Vec<_>>();
        let stored_reed = self.pelt_roof_reed(player).map_or(0, |(_, amount)| amount);
        let builder_balance = self.expert_builder_balance(player);
        let builder_amounts = choices
            .iter()
            .map(|choice| choice.expert_builder())
            .collect::<Vec<_>>();
        let expert_builder =
            (!builder_balance.is_empty()).then_some(crate::farm::ExpertBuilderBudget {
                room_amounts: &builder_amounts,
                available: builder_balance,
            });
        let franki_room_costs: Vec<_> = choices
            .iter()
            .map(|choice| choice.franki_resource().is_some())
            .collect();
        self.build_plans_with_payment_modifiers(player, farm, stock, &costs, &[vec![Inventory::new()]], crate::farm::BuildPlanOptions { single_room_costs: None, franki_room_costs: Some(&franki_room_costs), wood_carver: self.wood_carver_available(player).is_some(), stable_stone_payment: false, stable_wood_costs: None, maximum_rooms: maximum_rooms as usize, expert_builder, compact_designer: expert_builder.is_some() || self.state.card_table.rule_source(player, CardId::AlternativeDesigner).is_some() || self.cat_lover_limit(player, farm.material()) > 0, stored_reed: Some(crate::farm::StoredReedBudget { room_amounts: &room_reed, available: stored_reed }) },).into_iter().filter_map(|(plan, indices, _, wood_carver)| {
            if !matches!(&plan, FarmPlan::Build { rooms, stables } if !rooms.is_empty() && stables.is_empty())
                || !self.granted_farm_plan_matches(player, action, &plan) {
                return None;
            }
            let choice = FarmChoice {
                plan,
                room_costs: indices.into_iter().map(|index| choices[index]).collect(),
                renovation_cost: None,
                wood_substitution: None,
                wood_carver,
                decline_hedge_keeper: false,
                construction_payment: None,
            };
            self.farm_choice_affordable(player, stock, &choice, Some(action)).then_some(choice)
        }).collect()
    }

    pub(crate) fn farm_choice_affordable(
        &self,
        player: usize,
        stock: &Inventory,
        choice: &FarmChoice,
        grant: Option<&cards::GrantedAction>,
    ) -> bool {
        let farm = &self.state.players[player].farm;
        let Ok((mut cost, actual_cost)) = self
            .quote_farm_payment(
                player,
                farm,
                &choice.plan,
                &choice.room_costs,
                choice.renovation_cost,
                FarmCostContext {
                    decline_hedge_keeper: choice.decline_hedge_keeper,
                    wood_substitution: choice.wood_substitution,
                    grant,
                    work_turn: self.farm_work_turn(),
                },
                choice.wood_carver,
                choice.construction_payment,
            )
            .and_then(|cost| {
                self.personal_farm_payment(
                    player,
                    &choice.room_costs,
                    choice.renovation_cost,
                    cost.clone(),
                )
                .map(|personal| (personal, cost))
            })
        else {
            return false;
        };
        let funded = self.pitchfork_stock(player, stock, crate::pitchfork::supports(&choice.plan));
        let stock = funded.as_ref();
        if !affordable(stock, &cost)
            && let FarmPlan::Build { rooms, .. } = &choice.plan
            && grant.and_then(cards::GrantedAction::fixed_cost).is_none()
            && rooms.iter().any(|&cell| farm.franki_stone(cell).is_some())
        {
            let mut spent = 0_u32;
            let mut returned = 0_u32;
            let mut required = 0_u32;
            for (&cell, &room_cost) in rooms.iter().zip(&choice.room_costs) {
                let Ok(room) = self.room_build_cost(player, farm, room_cost, grant) else {
                    return false;
                };
                spent += room.get(&Good::Stone).copied().unwrap_or(0);
                required = required.max(spent.saturating_sub(returned));
                returned += u32::from(farm.franki_stone(cell).is_some());
            }
            let stone = cost.entry(Good::Stone).or_default();
            *stone = required.max(stone.saturating_sub(returned));
        }
        let eligible = if let FarmPlan::Build { rooms, stables } = &choice.plan
            && !rooms.is_empty()
            && !stables.is_empty()
            && self.branch_collector_active(player)
        {
            choice.room_costs.iter().any(|&room| {
                self.room_build_cost(player, farm, room, grant)
                    .is_ok_and(|cost| crate::branch_collector::uses_clay_or_stone(&cost))
            })
        } else {
            crate::branch_collector::for_farm_plan(&choice.plan, &actual_cost)
        };
        let projected = self.project_branch_collector(player, stock, eligible);
        let stock = projected.as_ref();
        if affordable(stock, &cost) {
            return true;
        }
        let willow = self.willow_stock(player, self.state.pending.as_ref());
        if willow > 1
            && let FarmPlan::Build { rooms, stables } = &choice.plan
            && rooms.len() + usize::from(!stables.is_empty()) > 1
        {
            let mut wood_paid_in_rooms = 0;
            let mut wood_payments = 0;
            for &room in &choice.room_costs {
                let Ok(room_cost) = self.room_build_cost(player, farm, room, grant) else {
                    return false;
                };
                let wood = room_cost.get(&Good::Wood).copied().unwrap_or(0);
                wood_paid_in_rooms += wood;
                wood_payments += u32::from(wood > 0);
            }
            wood_payments += u32::from(
                !stables.is_empty()
                    && cost.get(&Good::Wood).copied().unwrap_or(0) > wood_paid_in_rooms,
            );
            for _ in 1..willow.min(wood_payments) {
                crate::village_school::reduce(&mut cost, Good::Wood);
            }
        }
        self.village_school_projected_farm_cost(player, &choice.plan, stock, &cost)
    }

    pub(crate) fn granted_farm_choices_for_stock(
        &self,
        player: usize,
        action: &cards::GrantedAction,
        stock: &Inventory,
    ) -> Vec<FarmChoice> {
        let available = self.fraudster_materials_stock(player, stock);
        let stock = available.as_ref();
        if matches!(
            action.base_action(),
            cards::GrantedAction::CopyExtension { .. }
                | cards::GrantedAction::BuildRoomsAtOrdinaryCost { .. }
        ) {
            return self.room_group_choices_for_stock(player, action, stock);
        }
        let actor = &self.state.players[player];
        self.granted_farm_candidates_for_stock(player, action, stock)
            .into_iter()
            .filter(|plan| self.granted_farm_plan_matches(player, action, plan))
            .flat_map(|plan| self.farm_cost_choices(player, &actor.farm, plan, Some(action)))
            .filter(|choice| self.farm_choice_affordable(player, stock, choice, Some(action)))
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn granted_farm_choices(
        &self,
        player: usize,
        action: &cards::GrantedAction,
    ) -> Vec<FarmChoice> {
        self.granted_farm_choices_for_stock(player, action, &self.state.players[player].inventory)
    }

    pub(crate) fn has_structural_granted_farm_choice(
        &self,
        player: usize,
        action: &cards::GrantedAction,
    ) -> bool {
        if let Some((maximum_rooms, material)) = action.room_group_limit() {
            let farm = &self.state.players[player].farm;
            return maximum_rooms > 0
                && farm.material() == material
                && !farm.legal_room_cells().is_empty();
        }
        self.granted_farm_candidates_for_stock(
            player,
            action,
            &self.state.players[player].inventory,
        )
        .into_iter()
        .any(|plan| {
            self.granted_farm_plan_matches(player, action, &plan)
                && (!matches!(
                    action.base_action(),
                    cards::GrantedAction::FenceSingleSpace
                        | cards::GrantedAction::FenceSingleSpaceOnly
                        | cards::GrantedAction::FenceNewStable { .. }
                ) || self
                    .quote_farm_cost(
                        player,
                        &self.state.players[player].farm,
                        &plan,
                        &[],
                        None,
                        FarmCostContext {
                            decline_hedge_keeper: false,
                            wood_substitution: None,
                            grant: Some(action),
                            work_turn: self.farm_work_turn(),
                        },
                    )
                    .is_ok())
        })
    }

    fn gimlet_stable_discount(
        &self,
        player: usize,
        stable_count: usize,
        grant: Option<&cards::GrantedAction>,
    ) -> Option<StableDiscountUse> {
        let source = self.state.card_table.rule_source(player, CardId::Gimlet)?;
        let (amount, maximum) = cards::card(source.card()).ok()?.modifiers.iter().find_map(
            |modifier| match modifier {
                cards::Modifier::StableWoodDiscount {
                    amount,
                    maximum_per_round,
                } => Some((*amount, *maximum_per_round)),
                _ => None,
            },
        )?;
        if grant
            .and_then(cards::GrantedAction::fixed_cost)
            .is_some_and(|cost| cost.get(&Good::Wood).copied().unwrap_or(0) == 0)
        {
            return None;
        }
        let free =
            usize::from(stable_count > 0 && self.sawhorse_unused_activation(player).is_some());
        let mut seen = std::collections::BTreeSet::new();
        let used: u32 = self
            .state
            .trace
            .iter()
            .filter_map(|entry| {
                let fact = entry.farm.as_ref()?;
                let usage = fact.stable_discount?;
                let operation = entry.operation.as_ref()?;
                (entry.stage == Stage::FarmBody
                    && fact.result.is_some()
                    && usage.source == source
                    && usage.round == self.state.round
                    && seen.insert(operation.event_id))
                .then_some(usage.stables)
            })
            .sum();
        let stables = (stable_count - free) as u32;
        let stables = stables.min(maximum.saturating_sub(used));
        (stables > 0).then_some(StableDiscountUse {
            source,
            round: self.state.round,
            stables,
            wood: stables * amount,
        })
    }
    fn stable_wood_cost(
        &self,
        player: usize,
        stable_count: usize,
        grant: Option<&cards::GrantedAction>,
    ) -> u32 {
        let free =
            usize::from(stable_count > 0 && self.sawhorse_unused_activation(player).is_some());
        let discount = self
            .gimlet_stable_discount(player, stable_count, grant)
            .map_or(0, |usage| usage.wood);
        let wood_each = match grant.map(cards::GrantedAction::base_action) {
            Some(cards::GrantedAction::BuildUpToTwoStables { wood_each, .. }) => {
                u32::from(*wood_each)
            }
            _ => 2,
        };
        ((stable_count - free) as u32 * wood_each).saturating_sub(discount)
    }

    fn construction_discount_cost(
        &self,
        player: usize,
        mut cost: Inventory,
        discount: Option<Good>,
        allowed: bool,
    ) -> Result<Inventory, RuleError> {
        if !allowed && discount.is_some() {
            return Err(RuleError::InvalidDecision(
                "construction discount requires its copied operation".into(),
            ));
        }
        if allowed
            && self
                .state
                .card_table
                .rule_source(player, CardId::StoneCrane)
                .is_none()
        {
            return Err(RuleError::InvalidDecision(
                "copy requires the live Stone Crane".into(),
            ));
        }
        if let Some(good) = discount {
            if !matches!(good, Good::Wood | Good::Clay | Good::Reed | Good::Stone)
                || cost.get(&good).copied().unwrap_or(0) == 0
            {
                return Err(RuleError::InvalidDecision(
                    "select a building resource in the copied cost".into(),
                ));
            }
            *cost.get_mut(&good).unwrap() -= 1;
            cost.retain(|_, amount| *amount > 0);
        } else if allowed
            && cost
                .keys()
                .any(|good| matches!(good, Good::Wood | Good::Clay | Good::Reed | Good::Stone))
        {
            return Err(RuleError::InvalidDecision(
                "select the copied construction reduction".into(),
            ));
        }
        Ok(cost)
    }
    fn cat_lover_limit(&self, player: usize, material: crate::farm::HouseMaterial) -> u8 {
        if material != crate::farm::HouseMaterial::Wood
            || self
                .state
                .card_table
                .rule_source(player, CardId::CatLover)
                .is_none()
        {
            return 0;
        }
        let animals = [Good::Sheep, Good::Boar, Good::Cattle]
            .into_iter()
            .map(|good| {
                u64::from(
                    self.state.players[player]
                        .inventory
                        .get(&good)
                        .copied()
                        .unwrap_or(0),
                )
            })
            .sum::<u64>();
        [1, 2, 4, 7]
            .into_iter()
            .filter(|&minimum| animals >= minimum)
            .count() as u8
    }

    fn miser_board_space(space: &str) -> bool {
        matches!(
            space,
            "build_rooms_or_stables" | "p5_build_room_or_traveling_players"
        )
    }

    fn current_miser_action(&self, player: usize) -> bool {
        self.state.pending.as_ref().is_some_and(|pending| {
            pending.player == player
                && pending.granted_action.is_none()
                && Self::miser_board_space(&pending.space)
        })
    }

    fn room_choices_for_grant(
        &self,
        player: usize,
        farm: &Farm,
        grant: Option<&cards::GrantedAction>,
    ) -> Vec<cards::RoomCostChoice> {
        self.room_choices_with_miser(player, farm, grant, self.current_miser_action(player))
    }

    fn room_choices_with_miser(
        &self,
        player: usize,
        farm: &Farm,
        grant: Option<&cards::GrantedAction>,
        allow_miser: bool,
    ) -> Vec<cards::RoomCostChoice> {
        let owned = self
            .state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .iter()
            .copied()
            .collect::<Vec<_>>();
        let choices = if let Some(cards::GrantedAction::BuildRoomAfterRenovation { from, to }) =
            grant.map(cards::GrantedAction::base_action)
        {
            cards::weekend_room_base(*from, *to)
                .and_then(|base| {
                    cards::room_cost_choices_with_base(*to, &base, &owned, self.frame_exchange)
                })
                .unwrap_or_default()
        } else {
            cards::room_cost_choices_with_discount(
                farm.material(),
                &owned,
                grant.map_or_else(
                    cards::RoomDiscount::default,
                    cards::GrantedAction::room_discount,
                ),
                self.frame_exchange,
            )
            .expect("supported house costs")
        };
        let mut choices = if matches!(
            grant.map(cards::GrantedAction::base_action),
            Some(cards::GrantedAction::CopyExtension { .. })
        ) {
            choices
                .into_iter()
                .flat_map(|choice| {
                    let cost = cards::quote_room_cost(farm.material(), choice, &owned)
                        .expect("generated ordinary cost");
                    if cost.is_empty() {
                        return vec![choice];
                    }
                    let (base_card, mut substitutions) = match choice {
                        cards::RoomCostChoice::Ordinary => (
                            None,
                            cards::HouseCostPlan {
                                miser: false,
                                cat_lover: None,
                                spars: None,
                                designer: None,
                                reed: cards::ReedCostPlan::Ordinary,
                                frame: None,
                                construction_discount: None,
                                contractor_resource: None,
                                expert_builder: Default::default(),
                            },
                        ),
                        cards::RoomCostChoice::Card { card } => (
                            Some(card),
                            cards::HouseCostPlan {
                                miser: false,
                                cat_lover: None,
                                spars: None,
                                designer: None,
                                reed: cards::ReedCostPlan::Ordinary,
                                frame: None,
                                construction_discount: None,
                                contractor_resource: None,
                                expert_builder: Default::default(),
                            },
                        ),
                        cards::RoomCostChoice::Modified {
                            base_card,
                            substitutions,
                        } => (base_card, substitutions),
                        cards::RoomCostChoice::Franki { .. } => {
                            unreachable!("base choices do not select a farm site")
                        }
                    };
                    cost.keys()
                        .filter(|good| {
                            matches!(good, Good::Wood | Good::Clay | Good::Reed | Good::Stone)
                        })
                        .map(|&good| {
                            substitutions.construction_discount = Some(good);
                            cards::RoomCostChoice::Modified {
                                base_card,
                                substitutions,
                            }
                        })
                        .collect()
                })
                .collect()
        } else {
            choices
        };
        if allow_miser && grant.is_none() && owned.contains(&CardId::Miser) {
            choices.extend(
                cards::room_cost_choices_with_discount(
                    farm.material(),
                    &owned,
                    cards::RoomDiscount::default().with_miser(),
                    self.frame_exchange,
                )
                .expect("supported Miser house costs")
                .into_iter()
                .map(cards::RoomCostChoice::with_miser),
            );
        }
        let cat_limit = self.cat_lover_limit(player, farm.material());
        if cat_limit > 0 {
            let discounted: Vec<_> = choices
                .iter()
                .copied()
                .flat_map(|choice| {
                    let Ok(cost) = self.room_build_cost(player, farm, choice, grant) else {
                        return vec![];
                    };
                    cards::CatLoverDiscount::choices(&cost, cat_limit, choice.stored_reed())
                        .into_iter()
                        .map(|discount| choice.with_cat_lover_discount(discount))
                        .collect::<Vec<_>>()
                })
                .collect();
            choices.extend(discounted);
        }
        if farm
            .purpose_markers()
            .values()
            .any(|marker| matches!(marker, crate::farm::FarmPurposeMarker::FrankiStone { .. }))
        {
            let mut discounted = Vec::new();
            for &choice in &choices {
                if let Ok(cost) = self.room_build_cost(player, farm, choice, grant) {
                    discounted.extend(
                        cost.keys()
                            .copied()
                            .filter(|&good| cards::is_building_resource(good))
                            .map(|good| choice.with_franki_discount(good)),
                    );
                }
            }
            choices.extend(discounted);
        }
        self.with_expert_builder_room_payments(player, farm, grant, choices)
    }

    fn with_expert_builder_room_payments(
        &self,
        player: usize,
        farm: &Farm,
        grant: Option<&cards::GrantedAction>,
        mut choices: Vec<cards::RoomCostChoice>,
    ) -> Vec<cards::RoomCostChoice> {
        if self.expert_builder_balance(player).is_empty() {
            return choices;
        }
        let additional = choices
            .iter()
            .flat_map(|&choice| {
                let cost = grant
                    .and_then(cards::GrantedAction::fixed_cost)
                    .cloned()
                    .unwrap_or_else(|| {
                        self.room_build_cost(player, farm, choice, grant)
                            .expect("generated room cost")
                    });
                self.expert_builder_allocations(player, &cost, choice.stored_reed())
                    .into_iter()
                    .map(move |materials| choice.with_expert_builder(materials))
            })
            .collect::<Vec<_>>();
        choices.extend(additional);
        choices
    }
    pub(crate) fn room_build_cost(
        &self,
        player: usize,
        farm: &Farm,
        choice: cards::RoomCostChoice,
        grant: Option<&cards::GrantedAction>,
    ) -> Result<Inventory, RuleError> {
        let owned: Vec<_> = self
            .state
            .card_table
            .rule_cards(player)
            .map_err(|error| RuleError::InvalidDecision(error.to_string()))?
            .iter()
            .copied()
            .collect();
        let franki = choice.franki_resource();
        let (choice, discount, cat_lover, miser) = match choice.without_franki_discount() {
            cards::RoomCostChoice::Modified {
                base_card,
                mut substitutions,
            } => {
                let discount = substitutions.construction_discount.take();
                let cat_lover = substitutions.cat_lover.take();
                let miser = std::mem::take(&mut substitutions.miser);
                let choice = if substitutions.is_ordinary()
                    && (discount.is_some() || cat_lover.is_some() || miser)
                {
                    base_card.map_or(cards::RoomCostChoice::Ordinary, |card| {
                        cards::RoomCostChoice::Card { card }
                    })
                } else {
                    cards::RoomCostChoice::Modified {
                        base_card,
                        substitutions,
                    }
                };
                (choice, discount, cat_lover, miser)
            }
            other => (other, None, None, false),
        };
        if miser && (grant.is_some() || !owned.contains(&CardId::Miser)) {
            return Err(RuleError::InvalidDecision(
                "Miser requires its owner's ordinary room action".into(),
            ));
        }
        let quote = if let Some(cards::GrantedAction::BuildRoomAfterRenovation { from, to }) =
            grant.map(cards::GrantedAction::base_action)
        {
            if farm.material() != *to {
                return Err(RuleError::InvalidFarmPlan(
                    "renovation room requires its frozen new material".into(),
                ));
            }
            cards::weekend_room_base(*from, *to)
                .and_then(|base| cards::quote_room_cost_with_base(*to, base, choice, &owned))
        } else {
            let mut room_discount = grant.map_or_else(
                cards::RoomDiscount::default,
                cards::GrantedAction::room_discount,
            );
            if miser {
                room_discount = room_discount.with_miser();
            }
            cards::quote_room_cost_with_discount(farm.material(), choice, &owned, room_discount)
        };
        let mut cost = self.construction_discount_cost(
            player,
            quote.map_err(|error| RuleError::InvalidDecision(error.to_string()))?,
            discount,
            matches!(
                grant.map(cards::GrantedAction::base_action),
                Some(cards::GrantedAction::CopyExtension { .. })
            ),
        )?;
        if let Some(cat_lover) = cat_lover {
            cat_lover
                .apply(
                    &mut cost,
                    self.cat_lover_limit(player, farm.material()),
                    choice.stored_reed(),
                )
                .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
        }
        if let Some(good) = franki {
            let amount = cost
                .get_mut(&good)
                .filter(|amount| **amount > 0 && cards::is_building_resource(good))
                .ok_or_else(|| {
                    RuleError::InvalidDecision(
                        "Franki Pile discount requires a paid building resource".into(),
                    )
                })?;
            *amount -= 1;
            cost.retain(|_, amount| *amount > 0);
        }
        Ok(cost)
    }
    pub(crate) fn farm_cost_choices(
        &self,
        player: usize,
        farm: &Farm,
        plan: FarmPlan,
        grant: Option<&cards::GrantedAction>,
    ) -> Vec<FarmChoice> {
        self.farm_cost_choices_with_miser(
            player,
            farm,
            plan,
            grant,
            self.current_miser_action(player),
        )
    }

    pub(crate) fn printed_farm_cost_choices(
        &self,
        player: usize,
        farm: &Farm,
        plan: FarmPlan,
        space: &str,
    ) -> Vec<FarmChoice> {
        self.farm_cost_choices_with_miser(player, farm, plan, None, Self::miser_board_space(space))
    }

    fn farm_cost_choices_with_miser(
        &self,
        player: usize,
        farm: &Farm,
        plan: FarmPlan,
        grant: Option<&cards::GrantedAction>,
        allow_miser: bool,
    ) -> Vec<FarmChoice> {
        let final_cost = grant.and_then(cards::GrantedAction::fixed_cost);
        let rooms = match &plan {
            FarmPlan::Build { rooms, .. } => rooms.as_slice(),
            _ => &[],
        };
        let choices = if rooms.is_empty() {
            vec![cards::RoomCostChoice::Ordinary]
        } else if final_cost.is_some() {
            self.with_expert_builder_room_payments(
                player,
                farm,
                grant,
                vec![cards::RoomCostChoice::Ordinary],
            )
        } else {
            self.room_choices_with_miser(player, farm, grant, allow_miser && rooms.len() == 1)
        };
        let mut combinations = vec![Vec::new()];
        for &cell in rooms {
            let franki = farm.franki_stone(cell).is_some();
            combinations = combinations
                .into_iter()
                .flat_map(|prefix| {
                    choices
                        .iter()
                        .filter(|choice| franki || choice.franki_resource().is_none())
                        .map(move |&choice| {
                            let mut next = prefix.clone();
                            next.push(choice);
                            next
                        })
                })
                .collect();
        }
        let choices = combinations
            .into_iter()
            .flat_map(|room_costs| {
                let substitutions =
                    if final_cost.is_none() && matches!(plan, FarmPlan::Renovate { .. }) {
                        let owned: Vec<_> = self
                            .state
                            .card_table
                            .rule_cards(player)
                            .expect("valid owner")
                            .iter()
                            .copied()
                            .collect();
                        farm.plan(plan.clone())
                            .ok()
                            .and_then(|(after, base)| {
                                cards::renovation_base_cost(base, after.material(), &owned)
                                    .ok()
                                    .map(|base| (base, after.material()))
                            })
                            .and_then(|(base, to)| {
                                cards::house_cost_plans(
                                    &base,
                                    cards::CostOperation::Renovation { to },
                                    &owned,
                                )
                                .ok()
                            })
                            .unwrap_or_default()
                    } else {
                        vec![None]
                    };
                let substitutions = if matches!(
                    grant.map(cards::GrantedAction::base_action),
                    Some(cards::GrantedAction::CopyRenovation { .. })
                ) {
                    let owned = self
                        .state
                        .card_table
                        .rule_cards(player)
                        .expect("known player")
                        .iter()
                        .copied()
                        .collect::<Vec<_>>();
                    let (after, base) = farm.plan(plan.clone()).expect("generated renovation");
                    substitutions
                        .into_iter()
                        .flat_map(|ordinary| {
                            let cost = cards::quote_renovation_cost(
                                base.clone(),
                                after.material(),
                                ordinary,
                                &owned,
                            )
                            .expect("generated renovation cost");
                            if cost.is_empty() {
                                return vec![ordinary];
                            }
                            let mut selected = ordinary.unwrap_or(cards::HouseCostPlan {
                                miser: false,
                                cat_lover: None,
                                spars: None,
                                designer: None,
                                reed: cards::ReedCostPlan::Ordinary,
                                frame: None,
                                construction_discount: None,
                                contractor_resource: None,
                                expert_builder: Default::default(),
                            });
                            cost.keys()
                                .filter(|good| {
                                    matches!(
                                        good,
                                        Good::Wood | Good::Clay | Good::Reed | Good::Stone
                                    )
                                })
                                .map(|&good| {
                                    selected.construction_discount = Some(good);
                                    Some(selected)
                                })
                                .collect()
                        })
                        .collect::<Vec<_>>()
                } else {
                    substitutions
                };
                substitutions
                    .into_iter()
                    .map(|renovation_cost| FarmChoice {
                        construction_payment: None,
                        plan: plan.clone(),
                        room_costs: room_costs.clone(),
                        renovation_cost,
                        wood_substitution: None,
                        wood_carver: None,
                        decline_hedge_keeper: false,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut choices: Vec<FarmChoice> = choices;
        if matches!(&plan, FarmPlan::Renovate { .. })
            && !self.expert_builder_balance(player).is_empty()
        {
            let additional = choices
                .iter()
                .flat_map(|choice| {
                    let cost = self
                        .quote_farm_cost(
                            player,
                            farm,
                            &plan,
                            &[],
                            choice.renovation_cost,
                            FarmCostContext {
                                grant,
                                work_turn: self.farm_work_turn(),
                                ..FarmCostContext::default()
                            },
                        )
                        .unwrap_or_default();
                    let plan = choice
                        .renovation_cost
                        .unwrap_or_else(cards::HouseCostPlan::ordinary);
                    self.expert_builder_allocations(player, &cost, plan.reed.stored_reed())
                        .into_iter()
                        .map(move |expert_builder| {
                            let mut choice = choice.clone();
                            choice.renovation_cost = Some(cards::HouseCostPlan {
                                expert_builder,
                                ..plan
                            });
                            choice
                        })
                })
                .collect::<Vec<_>>();
            choices.extend(additional);
        }
        if self
            .state
            .card_table
            .rule_cards(player)
            .is_ok_and(|owned| owned.contains(&CardId::HedgeKeeper))
        {
            let declined: Vec<_> = choices
                .iter()
                .filter(|choice| matches!(choice.plan, FarmPlan::Fence { .. }))
                .map(|choice| {
                    let mut choice = choice.clone();
                    choice.decline_hedge_keeper = true;
                    choice
                })
                .collect();
            choices.extend(declined);
        }
        let choices = self.with_wood_substitution_choices(player, farm, grant, choices);
        self.with_construction_payment_choices(
            player,
            farm,
            self.with_wood_carver_choices(player, choices),
            grant,
        )
    }
    fn with_wood_substitution_choices(
        &self,
        player: usize,
        farm: &Farm,
        grant: Option<&cards::GrantedAction>,
        choices: Vec<FarmChoice>,
    ) -> Vec<FarmChoice> {
        let owned = self
            .state
            .card_table
            .rule_cards(player)
            .expect("valid player")
            .into_iter()
            .collect::<Vec<_>>();
        choices
            .into_iter()
            .flat_map(|choice| {
                let base = match &choice.plan {
                    FarmPlan::Build { stables, .. } if !stables.is_empty() => {
                        if let Some(cost) = grant.and_then(cards::GrantedAction::fixed_cost) {
                            cost.clone()
                        } else {
                            goods(&[(
                                Good::Wood,
                                self.stable_wood_cost(player, stables.len(), grant),
                            )])
                        }
                    }
                    FarmPlan::Fence { .. } => self
                        .fence_payment(
                            player,
                            farm,
                            &choice.plan,
                            grant,
                            self.farm_work_turn(),
                            choice.decline_hedge_keeper,
                        )
                        .map(|payment| payment.0.cost)
                        .unwrap_or_default(),
                    _ => return vec![choice],
                };
                cards::wood_replacement_choices(&base, &owned)
                    .into_iter()
                    .map(|(wood_substitution, _)| {
                        let mut next = choice.clone();
                        next.wood_substitution = wood_substitution;
                        next
                    })
                    .collect()
            })
            .collect()
    }
    fn with_wood_carver_choices(
        &self,
        player: usize,
        mut choices: Vec<FarmChoice>,
    ) -> Vec<FarmChoice> {
        if self.wood_carver_available(player).is_some() {
            let extra: Vec<_> = choices
                .iter()
                .flat_map(|choice| {
                    let scopes = match &choice.plan {
                        FarmPlan::Build { rooms, stables } => {
                            let mut scopes = Vec::new();
                            if self.state.players[player].farm.material()
                                == crate::farm::HouseMaterial::Wood
                            {
                                scopes.extend(
                                    rooms
                                        .iter()
                                        .map(|&cell| wood_carver::FarmDiscount::Room { cell }),
                                );
                            }
                            if !stables.is_empty() {
                                scopes.push(wood_carver::FarmDiscount::Stables {});
                            }
                            scopes
                        }
                        FarmPlan::Fence { .. } => vec![wood_carver::FarmDiscount::Fences {}],
                        _ => vec![],
                    };
                    scopes
                        .into_iter()
                        .map(|scope| {
                            let mut discounted = choice.clone();
                            discounted.wood_carver = Some(scope);
                            discounted
                        })
                        .collect::<Vec<_>>()
                })
                .collect();
            choices.extend(extra);
        }
        choices
    }
    fn build_plans_with_payment_modifiers(
        &self,
        player: usize,
        farm: &Farm,
        stock: &Inventory,
        room_costs: &[Inventory],
        stable_costs: &[Vec<Inventory>],
        options: crate::farm::BuildPlanOptions<'_>,
    ) -> Vec<(
        FarmPlan,
        Vec<usize>,
        usize,
        Option<wood_carver::FarmDiscount>,
    )> {
        let branch_collector = self.branch_collector_active(player);
        let plan = |stock: &Inventory| {
            farm.legal_build_plans_with_room_wood(
                stock,
                room_costs,
                stable_costs,
                options,
                branch_collector,
            )
        };
        let mut funded = self
            .pitchfork_stock(player, stock, options.maximum_rooms > 0)
            .into_owned();
        let willow = self.willow_stock(player, self.state.pending.as_ref());
        if willow > 0 {
            let maximum_payments = options.maximum_rooms + usize::from(stable_costs.len() > 1);
            let wood = funded.entry(Good::Wood).or_default();
            *wood = wood.saturating_add(willow.min(maximum_payments as u32));
        }
        let mut plans = plan(&funded);
        if self
            .village_school_source(player, self.state.pending.as_ref(), None)
            .is_none()
        {
            return plans;
        }
        for material in crate::village_school::MATERIALS {
            let mut funded = funded.clone();
            let quantity = funded.entry(material).or_default();
            *quantity = quantity.saturating_add(1);
            plans.extend(plan(&funded));
        }
        let mut seen = std::collections::BTreeSet::new();
        plans.retain(|(plan, costs, stable, discount)| {
            let FarmPlan::Build { rooms, stables } = plan else {
                return false;
            };
            seen.insert((
                rooms.clone(),
                stables.clone(),
                costs.clone(),
                *stable,
                *discount,
            ))
        });
        plans
    }

    fn build_choices(
        &self,
        player: usize,
        stock: &Inventory,
        allow_rooms: bool,
        allow_stables: bool,
    ) -> Vec<FarmChoice> {
        let farm = &self.state.players[player].farm;
        let owned: Vec<_> = self
            .state
            .card_table
            .rule_cards(player)
            .expect("valid player")
            .iter()
            .copied()
            .collect();
        let choices = self.room_choices_for_grant(player, farm, None);
        let miser_room_costs = choices
            .iter()
            .copied()
            .any(cards::RoomCostChoice::uses_miser)
            .then(|| {
                choices
                    .iter()
                    .copied()
                    .map(cards::RoomCostChoice::uses_miser)
                    .collect::<Vec<_>>()
            });
        let franki_room_costs: Vec<_> = choices
            .iter()
            .map(|choice| choice.franki_resource().is_some())
            .collect();
        let costs: Vec<_> = choices
            .iter()
            .map(|&choice| {
                self.room_build_cost(player, farm, choice, None)
                    .expect("valid base choice")
            })
            .collect();
        let stable_wood_costs =
            std::array::from_fn(|count| self.stable_wood_cost(player, count, None));
        let stable_limit = if allow_stables {
            self.available_stable_pieces(player, farm, None)
        } else {
            0
        };
        let stable_choices = (0..=stable_limit)
            .map(|count| {
                cards::wood_replacement_choices(
                    &goods(&[(Good::Wood, stable_wood_costs[count])]),
                    &owned,
                )
            })
            .collect::<Vec<_>>();
        let stable_costs = stable_choices
            .iter()
            .map(|choices| choices.iter().map(|(_, cost)| cost.clone()).collect())
            .collect::<Vec<Vec<_>>>();
        let room_reed = choices
            .iter()
            .map(|choice| choice.stored_reed())
            .collect::<Vec<_>>();
        let stored_reed = self.pelt_roof_reed(player).map_or(0, |(_, amount)| amount);
        let builder_balance = self.expert_builder_balance(player);
        let builder_amounts = choices
            .iter()
            .map(|choice| choice.expert_builder())
            .collect::<Vec<_>>();
        let expert_builder =
            (!builder_balance.is_empty()).then_some(crate::farm::ExpertBuilderBudget {
                room_amounts: &builder_amounts,
                available: builder_balance,
            });
        let choices = self
            .build_plans_with_payment_modifiers(
                player,
                farm,
                stock,
                &costs,
                &stable_costs,
                crate::farm::BuildPlanOptions {
                    wood_carver: self.wood_carver_available(player).is_some(),
                    stable_stone_payment: self.construction_payment_source(player).is_some(),
                    stable_wood_costs: Some(&stable_wood_costs),
                    maximum_rooms: if allow_rooms {
                        farm.room_construction_cells().len()
                    } else {
                        0
                    },
                    single_room_costs: miser_room_costs.as_deref(),
                    franki_room_costs: Some(&franki_room_costs),
                    compact_designer: expert_builder.is_some()
                        || owned.contains(&CardId::AlternativeDesigner)
                        || self.cat_lover_limit(player, farm.material()) > 0,
                    expert_builder,
                    stored_reed: Some(crate::farm::StoredReedBudget {
                        room_amounts: &room_reed,
                        available: stored_reed,
                    }),
                },
            )
            .into_iter()
            .map(|(plan, indices, stable_choice, wood_carver)| {
                let count = match &plan {
                    FarmPlan::Build { stables, .. } => stables.len(),
                    _ => unreachable!(),
                };
                FarmChoice {
                    construction_payment: None,
                    renovation_cost: None,
                    wood_substitution: stable_choices[count][stable_choice].0,
                    wood_carver,
                    decline_hedge_keeper: false,
                    plan,
                    room_costs: indices.into_iter().map(|index| choices[index]).collect(),
                }
            })
            .collect();
        self.with_construction_payment_choices(player, farm, choices, None)
    }
    pub(crate) fn farm_payment_domain(&self, viewer: usize) -> Option<FarmPaymentDomain> {
        let pending = self.state.pending.as_ref().filter(|pending| {
            pending.player == viewer
                && pending.stage == Stage::ActionChoice
                && self.state.lifecycle.is_empty()
        })?;
        let accepts_construction = pending.granted_action.as_ref().map_or_else(
            || {
                matches!(
                    pending.space.as_str(),
                    "build_rooms_or_stables"
                        | "p5_build_room_or_traveling_players"
                        | "fences"
                        | "renovate_then_fences"
                        | "renovate_then_improvement"
                )
            },
            |action| {
                matches!(
                    action.base_action(),
                    cards::GrantedAction::CopyExtension { .. }
                        | cards::GrantedAction::BuildRoomsAtOrdinaryCost { .. }
                        | cards::GrantedAction::CopyRenovation { .. }
                        | cards::GrantedAction::BuildStable { .. }
                        | cards::GrantedAction::BuildBeeStable
                        | cards::GrantedAction::BuildFoundingFatherStable
                        | cards::GrantedAction::StableDelivery { .. }
                        | cards::GrantedAction::BuildStablesAtOrdinaryCost
                        | cards::GrantedAction::BuildUpToTwoStables { .. }
                        | cards::GrantedAction::BuildRoom { .. }
                        | cards::GrantedAction::BuildRoomAtOrdinaryCost { .. }
                        | cards::GrantedAction::BuildRoomWithReedDiscount { .. }
                        | cards::GrantedAction::BuildRoomAfterRenovation { .. }
                        | cards::GrantedAction::BuildRoomAtMaterialDiscount { .. }
                        | cards::GrantedAction::RenovateAtOrdinaryCost { .. }
                        | cards::GrantedAction::RenovateAtFixedCost { .. }
                        | cards::GrantedAction::Fence
                        | cards::GrantedAction::FenceAfterAction
                        | cards::GrantedAction::FenceAfterCrate
                        | cards::GrantedAction::FenceWithDiscount { .. }
                        | cards::GrantedAction::FenceDelivery { .. }
                        | cards::GrantedAction::FenceNewStable { .. }
                        | cards::GrantedAction::FenceSingleSpace
                        | cards::GrantedAction::FenceSingleSpaceOnly
                        | cards::GrantedAction::SplitPastures { .. }
                )
            },
        );
        let progress_allows_construction = [
            FarmPlan::Build {
                rooms: vec![],
                stables: vec![],
            },
            FarmPlan::Fence { edges: vec![] },
            FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            },
        ]
        .iter()
        .any(|plan| pending.progress.allows_farm(plan));
        if !accepts_construction || !progress_allows_construction {
            return None;
        }
        let farm = &self.state.players[viewer].farm;
        let owned: Vec<_> = self
            .state
            .card_table
            .rule_cards(viewer)
            .ok()?
            .into_iter()
            .collect();
        if !owned.contains(&CardId::AlternativeDesigner)
            && self.expert_builder_balance(viewer).is_empty()
            && self.cat_lover_limit(viewer, farm.material()) == 0
            && !(owned.contains(&CardId::Miser) && self.current_miser_action(viewer))
        {
            return None;
        }
        let room_cost_choices =
            self.room_choices_for_grant(viewer, farm, pending.granted_action.as_ref());
        let wood_substitutions =
            cards::wood_replacement_choices(&goods(&[(Good::Wood, 15)]), &owned)
                .into_iter()
                .map(|(choice, _)| choice)
                .collect();
        Some(FarmPaymentDomain {
            truncated: true,
            room_cost_choices,
            wood_substitutions,
            inventory: self
                .fraudster_materials_stock(viewer, &self.state.players[viewer].inventory)
                .into_owned(),
        })
    }
    fn compact_payment_candidates(
        &self,
        player: usize,
        farm: &Farm,
        stock: &Inventory,
        grant: Option<&cards::GrantedAction>,
    ) -> bool {
        let Ok(owned) = self.state.card_table.rule_cards(player) else {
            return false;
        };
        if !owned.contains(&CardId::AlternativeDesigner)
            && self.expert_builder_balance(player).is_empty()
            && self.cat_lover_limit(player, farm.material()) == 0
        {
            return false;
        }
        let owned: Vec<_> = owned.into_iter().collect();
        let costs = self
            .room_choices_for_grant(player, farm, grant)
            .into_iter()
            .filter_map(|choice| self.room_build_cost(player, farm, choice, grant).ok())
            .collect::<Vec<_>>();
        let (stable_costs, maximum_rooms) = match grant.map(cards::GrantedAction::base_action) {
            Some(
                cards::GrantedAction::CopyExtension { maximum_rooms, .. }
                | cards::GrantedAction::BuildRoomsAtOrdinaryCost { maximum_rooms, .. },
            ) => (vec![vec![Inventory::new()]], *maximum_rooms as usize),
            _ => (
                (0..=4)
                    .map(|count| {
                        cards::wood_replacement_choices(
                            &goods(&[(Good::Wood, self.stable_wood_cost(player, count, grant))]),
                            &owned,
                        )
                        .into_iter()
                        .map(|(_, cost)| cost)
                        .collect()
                    })
                    .collect(),
                farm.construction_empty_cells().len(),
            ),
        };
        let mut total = stock.clone();
        for (good, amount) in self.expert_builder_balance(player).goods() {
            let quantity = total.entry(good).or_default();
            *quantity = quantity.saturating_add(amount);
        }
        Farm::payment_enumeration_may_be_large(&total, &costs, &stable_costs, maximum_rooms)
    }

    pub(crate) fn farm_work_turn(&self) -> Option<u64> {
        self.state
            .pending
            .as_ref()
            .map(|pending| pending.work_turn_event_id)
    }

    fn fence_bonus(
        &self,
        player: usize,
        turn: Option<u64>,
        independent: bool,
    ) -> Option<(CardId, u32)> {
        self.state
            .card_table
            .rule_cards(player)
            .ok()?
            .iter()
            .find_map(|&id| {
                let source = self.state.card_table.rule_source(player, id)?;
                if !independent && self.source_used_in_turn(source.use_key(), turn) {
                    return None;
                }
                cards::card(id)
                    .ok()?
                    .modifiers
                    .iter()
                    .find_map(|modifier| match modifier {
                        cards::Modifier::FreeAdditionalFences { amount } => Some((id, *amount)),
                        _ => None,
                    })
            })
    }

    pub(crate) fn available_stable_pieces(
        &self,
        player: usize,
        farm: &Farm,
        grant: Option<&cards::GrantedAction>,
    ) -> usize {
        let grant = grant.map(cards::GrantedAction::base_action);
        let held_founding_father = self.held_founding_father_stables(player);
        if matches!(grant, Some(cards::GrantedAction::BuildFoundingFatherStable)) {
            return held_founding_father;
        }
        let use_delivery = matches!(grant, Some(cards::GrantedAction::StableDelivery { .. }));
        // The farm already counts this piece while its reservation awaits the grant's handoff.
        let placed_delivery = std::iter::successors(self.state.pending.as_ref(), |pending| {
            pending.suspended_pending.as_deref()
        })
        .find_map(|pending| {
            if pending.player != player
                || !matches!(
                    pending
                        .granted_action
                        .as_ref()
                        .map(cards::GrantedAction::base_action),
                    Some(cards::GrantedAction::StableDelivery { .. }),
                )
            {
                return None;
            }
            let PendingCompletion::TimingEffect {
                key: crate::abilities::BoundaryKey::Reservation { id },
                ..
            } = pending.completion
            else {
                return None;
            };
            pending
                .farm_steps
                .iter()
                .any(|step| matches!(step, FarmStep::Operation { fact, .. } if fact.result.is_some()))
                .then_some(id)
        });
        let held = self
            .state
            .card_table
            .reservations()
            .filter(|reservation| {
                reservation.owner == player
                    && reservation.source == CardId::StableDeliveryman
                    && reservation.status == crate::card_table::ReservationStatus::Pending
                    && Some(reservation.id) != placed_delivery
                    && !(use_delivery && reservation.round == self.state.round)
            })
            .count();
        crate::farm::STABLE_PIECE_LIMIT
            .saturating_sub(farm.used_stable_pieces() + held + held_founding_father)
    }

    pub(crate) fn white_brazilian_stable_sites(&self, player: usize) -> Vec<crate::farm::CellId> {
        let farm = &self.state.players[player].farm;
        if self.available_stable_pieces(player, farm, None) == 0 {
            return vec![];
        }
        // The engine stores the initial hut at y=0. The printed top row lies opposite it.
        let row = (0..5).map(|x| crate::farm::CellId::new(x, 2).expect("valid far row"));
        let unused = farm.unused_cells();
        if !row.clone().all(|cell| unused.contains(&cell)) {
            return vec![];
        }
        let stable_cells = farm.legal_stable_cells();
        row.filter(|cell| matches!(cell.x(), 0 | 4) && stable_cells.contains(cell))
            .collect()
    }

    /// The reservation itself owns held pieces; no parallel stock ledger.
    pub(crate) fn available_fence_pieces(
        &self,
        player: usize,
        grant: Option<&cards::GrantedAction>,
    ) -> u32 {
        let held: u32 = self
            .state
            .card_table
            .reservations()
            .filter(|reservation| {
                reservation.owner == player
                    && reservation.status == crate::card_table::ReservationStatus::Pending
            })
            .filter_map(|reservation| {
                let cards::ReservationResolution::GrantAction { action } = &reservation.resolution
                else {
                    return None;
                };
                let action = action.base_action();
                if reservation.round == self.state.round
                    && grant.is_some_and(|grant| grant.base_action() == action)
                {
                    return None;
                }
                match action {
                    cards::GrantedAction::FenceDelivery { maximum } => Some(*maximum),
                    cards::GrantedAction::FenceAfterCrate => Some(12),
                    _ => None,
                }
            })
            .sum();
        15_u32
            .saturating_sub(self.state.players[player].farm.used_fence_pieces() as u32)
            .saturating_sub(self.state.players[player].unicycle_roads.len() as u32)
            .saturating_sub(held)
            .saturating_sub(
                self.state
                    .card_table
                    .rule_source(player, CardId::PestExterminator)
                    .and_then(|source| self.round_card_fences(source))
                    .map_or(0, |spaces| spaces.len() as u32),
            )
            .saturating_sub(self.held_virtuous_fences(player))
            .saturating_sub(self.fencing_master_pieces(player))
            .saturating_sub(u32::from(
                self.state.card_table.fence_marker(player).is_some(),
            ))
    }

    pub(crate) fn fence_dealer_active(&self, player: usize) -> bool {
        self.state
            .card_table
            .rule_source(player, CardId::FenceDealer)
            .is_some()
    }
    fn full_fences_action(grant: Option<&cards::GrantedAction>) -> bool {
        grant.is_none_or(|grant| {
            matches!(
                grant.base_action(),
                cards::GrantedAction::Fence | cards::GrantedAction::FenceAfterAction
            )
        })
    }

    fn fencing_master_credit(&self, player: usize, grant: Option<&cards::GrantedAction>) -> u32 {
        if Self::full_fences_action(grant) {
            self.fencing_master_pieces(player)
        } else {
            0
        }
    }

    pub(crate) fn available_fence_builds(
        &self,
        player: usize,
        grant: Option<&cards::GrantedAction>,
    ) -> u32 {
        let pieces =
            self.available_fence_pieces(player, grant) + self.fencing_master_credit(player, grant);
        if self.fence_dealer_active(player) {
            let farm = &self.state.players[player].farm;
            let built = farm.fences().len() as u32 + farm.hops_fence_count();
            pieces.min(12_u32.saturating_sub(built))
        } else {
            pieces
        }
    }

    pub(crate) fn carpenter_available(
        &self,
        player: usize,
    ) -> Option<crate::occupation_sources::RuleSource> {
        self.state
            .card_table
            .rule_source(player, CardId::MasterCarpenter)
            .filter(|source| !self.source_used_in_round(source.use_key()))
    }

    fn player_fence_plans(&self, player: usize, maximum: u32) -> Vec<FarmPlan> {
        let farm = &self.state.players[player].farm;
        if self.carpenter_available(player).is_some() {
            farm.carpenter_fence_plans(maximum)
        } else {
            farm.legal_fence_plans(maximum)
        }
    }

    pub(crate) fn has_player_fence_plan(&self, player: usize, maximum: u32) -> bool {
        let farm = &self.state.players[player].farm;
        (self.carpenter_available(player).is_some()
            && farm.room_fence_plans(maximum).next().is_some())
            || farm.has_legal_fence_plan(maximum)
    }

    pub(crate) fn fence_piece_budget(
        &self,
        player: usize,
        stock: &Inventory,
        grant: Option<&cards::GrantedAction>,
        turn: Option<u64>,
    ) -> u32 {
        let bonus = self
            .fence_bonus(
                player,
                turn,
                grant.is_some_and(|action| {
                    matches!(action.base_action(), cards::GrantedAction::FenceAfterAction)
                }),
            )
            .map_or(0, |(_, amount)| amount);
        let delivery = grant.and_then(|action| match action.base_action() {
            cards::GrantedAction::FenceDelivery { maximum }
            | cards::GrantedAction::SplitPastures {
                maximum_fences: maximum,
            } => Some(*maximum),
            _ => None,
        });
        let mini = grant.is_some_and(|action| {
            matches!(
                action.base_action(),
                cards::GrantedAction::FenceSingleSpace
                    | cards::GrantedAction::FenceSingleSpaceOnly
                    | cards::GrantedAction::FenceNewStable { .. }
            )
        });
        let designer = self
            .state
            .card_table
            .rule_source(player, CardId::AlternativeDesigner)
            .is_some();
        let wood = stock
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0)
            .saturating_add(if designer {
                stock.get(&Good::Clay).copied().unwrap_or(0)
            } else {
                0
            })
            .saturating_add(if self.construction_payment_source(player).is_some() {
                stock
                    .get(&Good::Stone)
                    .copied()
                    .unwrap_or(0)
                    .saturating_mul(2)
            } else if designer {
                stock.get(&Good::Stone).copied().unwrap_or(0)
            } else {
                0
            });
        let wood = wood.saturating_add(u32::from(
            self.willow_stock(player, self.state.pending.as_ref()) > 0,
        ));
        let wood = wood.saturating_add(
            if self
                .village_school_source(player, self.state.pending.as_ref(), None)
                .is_some()
            {
                if self.construction_payment_source(player).is_some() {
                    2
                } else {
                    1
                }
            } else {
                0
            },
        );
        let sawhorse = self
            .state
            .card_table
            .rule_cards(player)
            .is_ok_and(|cards| cards.contains(&CardId::Sawhorse));
        let existing = self.state.players[player].farm.fences().len() as u32;
        let (minimum, maximum, discount) = match grant.map(cards::GrantedAction::base_action) {
            Some(cards::GrantedAction::FenceWithDiscount {
                minimum,
                maximum,
                wood_discount,
            }) => (*minimum, *maximum, *wood_discount),
            _ => (0, 15, 0),
        };
        (minimum..=self.available_fence_builds(player, grant).min(maximum))
            .rev()
            .find(|&new| {
                let base = (delivery.unwrap_or(if mini { 4 } else { discount })
                    + self.fencing_master_credit(player, grant))
                .min(new);
                let payment = cards::fence_payment(
                    new,
                    base,
                    bonus,
                    sawhorse.then_some(existing),
                    self.fence_dealer_active(player),
                );
                let cost = payment.cost.get(&Good::Wood).copied().unwrap_or(0);
                if mini || delivery.is_some() {
                    cost == 0
                } else {
                    cost.saturating_sub(u32::from(self.wood_carver_available(player).is_some()))
                        <= wood
                }
            })
            .unwrap_or(0)
    }

    fn paddocks_interior_edges(farm: &Farm, edges: &[crate::farm::EdgeId]) -> bool {
        farm.pastures().iter().any(|pasture| {
            edges.iter().all(|edge| {
                let cells: Vec<_> = farm.edge_cells(*edge).collect();
                !farm.fences().contains(edge)
                    && cells.len() == 2
                    && cells.iter().all(|cell| pasture.cells.contains(cell))
            })
        })
    }

    fn paddocks_split_candidates(farm: &Farm, maximum: u32) -> Vec<FarmPlan> {
        fn collect(
            farm: &Farm,
            edges: &[crate::farm::EdgeId],
            maximum: usize,
            start: usize,
            selected: &mut Vec<crate::farm::EdgeId>,
            plans: &mut Vec<FarmPlan>,
        ) {
            if !selected.is_empty() {
                let plan = FarmPlan::Fence {
                    edges: selected.clone(),
                };
                if farm.plan(plan.clone()).is_ok() {
                    plans.push(plan);
                }
            }
            if selected.len() == maximum {
                return;
            }
            for index in start..edges.len() {
                selected.push(edges[index]);
                collect(farm, edges, maximum, index + 1, selected, plans);
                selected.pop();
            }
        }

        let mut plans = Vec::new();
        for pasture in farm.pastures() {
            let edges: Vec<_> = pasture
                .cells
                .iter()
                .flat_map(|cell| cell.edges())
                .filter(|edge| {
                    let cells: Vec<_> = farm.edge_cells(*edge).collect();
                    !farm.fences().contains(edge)
                        && cells.len() == 2
                        && cells.iter().all(|cell| pasture.cells.contains(cell))
                })
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            collect(
                farm,
                &edges,
                maximum as usize,
                0,
                &mut Vec::new(),
                &mut plans,
            );
        }
        plans
    }

    /// Select a newly enclosed single cell from the immutable final geometry.
    /// Shared existing perimeter pieces need no new piece and no free allowance.
    fn free_single_pasture_base(
        &self,
        player: usize,
        farm: &Farm,
        plan: &FarmPlan,
        eligible: Option<&[crate::farm::CellId]>,
    ) -> Option<u32> {
        let FarmPlan::Fence { edges } = plan else {
            return None;
        };
        let (after, _) = farm
            .plan_with_room_fencing(plan.clone(), self.carpenter_available(player).is_some())
            .ok()?;
        after
            .pastures()
            .into_iter()
            .filter(|pasture| pasture.cells.len() == 1)
            .filter_map(|pasture| {
                let cell = *pasture.cells.iter().next()?;
                if eligible
                    .is_some_and(|cells| !cells.contains(&cell) || !farm.stables().contains(&cell))
                {
                    return None;
                }
                (!farm.pastures().iter().any(|old| old.cells.contains(&cell))).then(|| {
                    cell.edges()
                        .into_iter()
                        .filter(|edge| edges.contains(edge))
                        .count() as u32
                })
            })
            .max()
            .filter(|&count| count > 0)
    }

    fn sawhorse_unused_activation(&self, player: usize) -> Option<u64> {
        self.state
            .card_table
            .rule_cards(player)
            .ok()?
            .contains(&CardId::Sawhorse)
            .then(|| self.state.card_table.activation(CardId::Sawhorse))
            .flatten()
            .map(|activation| activation.event_id)
            .filter(|&activation| {
                self.source_uses(AbilityUseKey::Physical {
                    activation_event_id: activation,
                }) == 0
            })
    }

    fn fence_payment(
        &self,
        player: usize,
        farm: &Farm,
        plan: &FarmPlan,
        grant: Option<&cards::GrantedAction>,
        turn: Option<u64>,
        decline_hedge_keeper: bool,
    ) -> Result<(cards::FencePayment, Option<CardId>), RuleError> {
        let FarmPlan::Fence { edges } = plan else {
            unreachable!("fence payment is only for fences")
        };
        if edges.len() as u32 > self.available_fence_builds(player, grant) {
            return Err(RuleError::InvalidFarmPlan(
                "fence construction exceeds available pieces or the active construction limit"
                    .into(),
            ));
        }
        let delivery = grant.and_then(|action| match action.base_action() {
            cards::GrantedAction::FenceDelivery { maximum }
            | cards::GrantedAction::SplitPastures {
                maximum_fences: maximum,
            } => Some(*maximum),
            _ => None,
        });
        let mini = grant.is_some_and(|action| {
            matches!(
                action.base_action(),
                cards::GrantedAction::FenceSingleSpace
                    | cards::GrantedAction::FenceSingleSpaceOnly
                    | cards::GrantedAction::FenceNewStable { .. }
            )
        });
        if matches!(
            grant.map(cards::GrantedAction::base_action),
            Some(cards::GrantedAction::SplitPastures { .. })
        ) && !Self::paddocks_interior_edges(farm, edges)
        {
            return Err(RuleError::InvalidFarmPlan(
                "Paddocks fences must divide existing pasture cells".into(),
            ));
        }
        let free_base = if matches!(
            grant.map(cards::GrantedAction::base_action),
            Some(cards::GrantedAction::DevelopFarmCell { .. })
        ) {
            edges.len() as u32
        } else if let Some(maximum) = delivery {
            maximum.min(edges.len() as u32)
        } else if mini {
            let eligible = grant.and_then(|action| match action.base_action() {
                cards::GrantedAction::FenceNewStable { eligible_cells } => {
                    Some(eligible_cells.as_slice())
                }
                _ => None,
            });
            self.free_single_pasture_base(player, farm, plan, eligible)
                .ok_or_else(|| {
                    RuleError::InvalidFarmPlan(
                        "free pasture requires a newly enclosed eligible single space".into(),
                    )
                })?
        } else if let Some(cards::GrantedAction::FenceWithDiscount {
            minimum,
            maximum,
            wood_discount,
        }) = grant.map(cards::GrantedAction::base_action)
        {
            if !(*minimum..=*maximum).contains(&(edges.len() as u32)) {
                return Err(RuleError::InvalidFarmPlan(
                    "fence count falls outside the granted action".into(),
                ));
            }
            *wood_discount
        } else {
            0
        };
        let sawhorse_existing = self
            .state
            .card_table
            .active_owned(player)
            .is_ok_and(|cards| cards.contains(&CardId::Sawhorse))
            .then_some(farm.fences().len() as u32);
        let bonus = if decline_hedge_keeper {
            None
        } else {
            self.fence_bonus(
                player,
                turn,
                grant.is_some_and(|action| {
                    matches!(action.base_action(), cards::GrantedAction::FenceAfterAction)
                }),
            )
        };
        let payment = cards::fence_payment(
            edges.len() as u32,
            free_base + self.fencing_master_credit(player, grant),
            bonus.map_or(0, |(_, amount)| amount),
            sawhorse_existing,
            self.fence_dealer_active(player),
        );
        if (mini || delivery.is_some()) && !payment.cost.is_empty() {
            return Err(RuleError::InvalidFarmPlan(
                "free fence opportunity permits only its free allowance and free additional fences"
                    .into(),
            ));
        }
        let source = (payment.free_additional_used > 0).then(|| bonus.expect("positive bonus").0);
        Ok((payment, source))
    }

    pub(crate) fn quote_farm_cost(
        &self,
        player: usize,
        farm: &Farm,
        plan: &FarmPlan,
        room_costs: &[cards::RoomCostChoice],
        renovation_cost: Option<cards::HouseCostPlan>,
        context: FarmCostContext<'_>,
    ) -> Result<Inventory, RuleError> {
        let FarmCostContext {
            grant,
            work_turn,
            decline_hedge_keeper,
            wood_substitution,
        } = context;
        if decline_hedge_keeper
            && (!matches!(plan, FarmPlan::Fence { .. })
                || !self
                    .state
                    .card_table
                    .rule_cards(player)
                    .is_ok_and(|owned| owned.contains(&CardId::HedgeKeeper)))
        {
            return Err(RuleError::InvalidDecision(
                "Hedge Keeper can only be declined for its owner's fence construction".into(),
            ));
        }
        if wood_substitution.is_some()
            && !(matches!(plan, FarmPlan::Fence { .. })
                || matches!(plan, FarmPlan::Build { stables, .. } if !stables.is_empty()))
        {
            return Err(RuleError::InvalidDecision(
                "Wood replacement requires a paid stable or fence build".into(),
            ));
        }
        let owned = self
            .state
            .card_table
            .rule_cards(player)
            .map_err(|error| RuleError::InvalidDecision(error.to_string()))?
            .into_iter()
            .collect::<Vec<_>>();
        if renovation_cost.is_some() && !matches!(plan, FarmPlan::Renovate { .. }) {
            return Err(RuleError::InvalidDecision(
                "Reed substitution is only a renovation choice".into(),
            ));
        }
        self.validate_renovation_permission(player, plan)?;
        let (after, base, _) = self.plan_farm_with_crops(player, farm, plan, grant)?;
        let room_count = match plan {
            FarmPlan::Build { rooms, .. } => rooms.len(),
            _ => 0,
        };
        if room_costs
            .iter()
            .copied()
            .any(cards::RoomCostChoice::uses_miser)
            && (room_count != 1 || grant.is_some())
        {
            return Err(RuleError::InvalidDecision(
                "Miser requires exactly one room on a build action space".into(),
            ));
        }
        if room_costs.len() != room_count {
            return Err(RuleError::InvalidDecision(
                "select one base cost per room".into(),
            ));
        }
        if let FarmPlan::Plow { cells, .. } | FarmPlan::ReplaceStablesWithFields { cells, .. } =
            plan
            && owned.contains(&CardId::DwellingMound)
        {
            let mut cost = grant
                .and_then(cards::GrantedAction::fixed_cost)
                .cloned()
                .unwrap_or(base);
            let food = cost.entry(Good::Food).or_default();
            *food = food
                .checked_add(cells.len() as u32)
                .ok_or_else(|| RuleError::InvalidFarmPlan("plowing food cost overflow".into()))?;
            return Ok(cost);
        }
        if let Some(cost) = grant.and_then(cards::GrantedAction::fixed_cost)
            && !matches!(plan, FarmPlan::Fence { .. })
        {
            if matches!(plan,FarmPlan::Build{stables,..} if !stables.is_empty())
                && self.sawhorse_unused_activation(player).is_some()
            {
                return cards::quote_wood_replacement(Inventory::new(), wood_substitution, &owned)
                    .map_err(|error| RuleError::InvalidDecision(error.to_string()));
            }
            let mut cost = cost.clone();
            if let FarmPlan::Build { stables, .. } = plan
                && let Some(discount) = self.gimlet_stable_discount(player, stables.len(), grant)
                && let Some(wood) = cost.get_mut(&Good::Wood)
            {
                *wood = wood.saturating_sub(discount.wood);
                cost.retain(|_, amount| *amount > 0);
            }
            return cards::quote_wood_replacement(cost, wood_substitution, &owned)
                .map_err(|error| RuleError::InvalidDecision(error.to_string()));
        }
        match plan {
            FarmPlan::Build { rooms, stables } => {
                let mut cost = Inventory::new();
                for (&cell, &choice) in rooms.iter().zip(room_costs) {
                    if choice.franki_resource().is_some() && farm.franki_stone(cell).is_none() {
                        return Err(RuleError::InvalidFarmPlan(
                            "Franki Pile discount requires a marked room site".into(),
                        ));
                    }
                    add_goods(
                        &mut cost,
                        &self.room_build_cost(player, farm, choice, grant)?,
                    );
                }
                let stable_cost = cards::quote_wood_replacement(
                    goods(&[(
                        Good::Wood,
                        self.stable_wood_cost(player, stables.len(), grant),
                    )]),
                    wood_substitution,
                    &owned,
                )
                .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
                add_goods(&mut cost, &stable_cost);
                cost.retain(|_, amount| *amount > 0);
                Ok(cost)
            }
            FarmPlan::Renovate { .. } => {
                let owned: Vec<_> = self
                    .state
                    .card_table
                    .rule_cards(player)
                    .map_err(|error| RuleError::InvalidDecision(error.to_string()))?
                    .iter()
                    .copied()
                    .collect();
                let mut ordinary = renovation_cost;
                let discount = ordinary
                    .as_mut()
                    .and_then(|plan| plan.construction_discount.take());
                if discount.is_some() {
                    ordinary = ordinary.filter(|plan| !plan.is_ordinary());
                }
                let cost = cards::quote_renovation_cost(base, after.material(), ordinary, &owned)
                    .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
                self.construction_discount_cost(
                    player,
                    cost,
                    discount,
                    matches!(
                        grant.map(cards::GrantedAction::base_action),
                        Some(cards::GrantedAction::CopyRenovation { .. })
                    ),
                )
            }
            FarmPlan::Fence { .. } => cards::quote_wood_replacement(
                self.fence_payment(player, farm, plan, grant, work_turn, decline_hedge_keeper)?
                    .0
                    .cost,
                wood_substitution,
                &owned,
            )
            .map_err(|error| RuleError::InvalidDecision(error.to_string())),
            _ => Ok(base),
        }
    }

    pub(crate) fn personal_farm_payment(
        &self,
        player: usize,
        rooms: &[cards::RoomCostChoice],
        renovation: Option<cards::HouseCostPlan>,
        cost: Inventory,
    ) -> Result<Inventory, RuleError> {
        let payment = self.stored_reed_payment(player, rooms, renovation, &cost)?;
        let mut personal = pelt_roof::personal_cost(cost, payment)?;
        self.expert_builder_payment(
            player,
            expert_builder::selected_materials(rooms, renovation),
            &mut personal,
        )?;
        Ok(personal)
    }

    pub(crate) fn validate_five_year_plan_grant(&self, pending: &Pending) -> Result<(), RuleError> {
        if !matches!(
            pending
                .granted_action
                .as_ref()
                .map(cards::GrantedAction::base_action),
            Some(cards::GrantedAction::SowFiveYearPlan)
        ) {
            return Ok(());
        }
        let PendingCompletion::TimingEffect { frame_id, key } = pending.completion else {
            return Err(RuleError::InvalidDecision(
                "Five Year Plan requires its original card-play source".into(),
            ));
        };
        if !self.five_year_plan_grant_source_valid(pending.player, frame_id, key) {
            return Err(RuleError::InvalidDecision(
                "Five Year Plan lost its claim or active source".into(),
            ));
        }
        Ok(())
    }

    fn borrowed_farm_modifier_source(
        &self,
        player: usize,
        farm: &Farm,
        plan: &FarmPlan,
        room_costs: &[cards::RoomCostChoice],
        renovation_cost: Option<cards::HouseCostPlan>,
        context: FarmCostContext<'_>,
    ) -> Option<crate::occupation_sources::BorrowedRuleSource> {
        let source = self.state.card_table.occupation_lease()?.source;
        if source.jack.owner != player
            || !self
                .state
                .card_table
                .rule_source_live(crate::occupation_sources::RuleSource::Borrowed { source })
        {
            return None;
        }
        let owned: Vec<_> = self
            .state
            .card_table
            .rule_cards(player)
            .ok()?
            .into_iter()
            .collect();
        let without: Vec<_> = owned
            .iter()
            .copied()
            .filter(|card| *card != source.copied.card)
            .collect();
        if matches!(
            plan,
            FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::DirectToStone
            }
        ) && !cards::permits_direct_stone_renovation(&without)
        {
            return Some(source);
        }
        if matches!(
            plan,
            FarmPlan::Renovate {
                route: farm::RenovationRoute::StoneToWood
            }
        ) && source.copied.card == CardId::Altruist
        {
            return Some(source);
        }
        if source.copied.card == CardId::AlternativeDesigner && context.wood_substitution.is_some()
        {
            return Some(source);
        }
        if context
            .grant
            .and_then(cards::GrantedAction::fixed_cost)
            .is_some()
        {
            return None;
        }
        let contributes = match plan {
            FarmPlan::Build { .. } => room_costs.iter().any(|&choice| {
                let choice = choice.without_franki_discount();
                let quote = |owned: &[CardId]| {
                    if let Some(cards::GrantedAction::BuildRoomAfterRenovation { from, to }) =
                        context.grant.map(cards::GrantedAction::base_action)
                    {
                        cards::weekend_room_base(*from, *to)
                            .and_then(|base| {
                                cards::quote_room_cost_with_base(*to, base, choice, owned)
                            })
                            .ok()
                    } else {
                        cards::quote_room_cost_with_discount(
                            farm.material(),
                            choice,
                            owned,
                            context.grant.map_or_else(
                                cards::RoomDiscount::default,
                                cards::GrantedAction::room_discount,
                            ),
                        )
                        .ok()
                    }
                };
                quote(&owned) != quote(&without)
            }),
            FarmPlan::Renovate { .. } => {
                let (after, base) = farm.plan(plan.clone()).ok()?;
                cards::quote_renovation_cost(
                    base.clone(),
                    after.material(),
                    renovation_cost,
                    &owned,
                )
                .ok()
                    != cards::quote_renovation_cost(
                        base,
                        after.material(),
                        renovation_cost,
                        &without,
                    )
                    .ok()
            }
            FarmPlan::Fence { .. } => self
                .fence_payment(
                    player,
                    farm,
                    plan,
                    context.grant,
                    context.work_turn,
                    context.decline_hedge_keeper,
                )
                .ok()
                .is_some_and(|(_, card)| card == Some(source.copied.card)),
            _ => false,
        };
        contributes.then_some(source)
    }

    fn validate_borrowed_farm_modifier(
        &self,
        pending: &Pending,
        fact: &FarmFact,
    ) -> Result<(), RuleError> {
        let current = self.borrowed_farm_modifier_source(
            pending.player,
            &self.state.players[pending.player].farm,
            &fact.plan,
            &fact.room_costs,
            fact.renovation_cost,
            FarmCostContext {
                grant: pending.granted_action.as_ref(),
                work_turn: Some(pending.work_turn_event_id),
                decline_hedge_keeper: fact.decline_hedge_keeper,
                wood_substitution: fact.wood_substitution,
            },
        );
        if fact.borrowed_modifier_source != current
            || fact.borrowed_modifier_source.is_some_and(|source| {
                !self
                    .state
                    .card_table
                    .rule_source_live(crate::occupation_sources::RuleSource::Borrowed { source })
            })
        {
            return Err(RuleError::InvalidDecision(
                "borrowed farm modifier source changed".into(),
            ));
        }
        Ok(())
    }

    fn validate_bound_farm_grant(
        &self,
        pending: &Pending,
        plan: &FarmPlan,
    ) -> Result<(), RuleError> {
        if let Some(cards::GrantedAction::DevelopFarmCell { cell }) =
            pending.granted_action.as_ref()
        {
            let activation = pending
                .suspended_pending
                .as_ref()
                .and_then(|parent| parent.card_event_id);
            let live = self
                .state
                .card_table
                .physical_rule_source(pending.player, CardId::FieldMessenger)
                .is_some_and(|source| Some(source.activation_event_id) == activation);
            let matching_draw = self.state.lifecycle_trace.iter().rev().any(|event| {
                event.actor == Some(pending.player) && event.operation.parent_event_id == activation
                    && matches!(event.result, Some(LifecycleResult::FieldMessengerCell { cell: drawn }) if drawn == *cell)
            });
            if !live || !matching_draw {
                return Err(RuleError::InvalidDecision(
                    "farm development requires its actual Field Messenger draw".into(),
                ));
            }
        }
        if matches!(
            pending.granted_action.as_ref(),
            Some(
                cards::GrantedAction::PlowThenSowGrain
                    | cards::GrantedAction::SowGrainInNewField { .. }
            )
        ) {
            if !self.immediate_plow_sow_source_live(pending)
                || !self.granted_farm_plan_matches(
                    pending.player,
                    pending.granted_action.as_ref().expect("checked grant"),
                    plan,
                )
            {
                return Err(RuleError::InvalidFarmPlan(
                    "plow/sow continuation lost its actual field or live source".into(),
                ));
            }
            return Ok(());
        }
        if let Some(cards::GrantedAction::RenovateAtFixedCost { from, rooms, .. }) = pending
            .granted_action
            .as_ref()
            .map(cards::GrantedAction::base_action)
        {
            if !self.immediate_renovation_source_live(pending) {
                return Err(RuleError::InvalidDecision(
                    "immediate renovation lost its active card body".into(),
                ));
            }
            let farm = &self.state.players[pending.player].farm;
            let original_rooms = pending
                .farm_fact()
                .and_then(|fact| fact.rooms_before_remodeler)
                .unwrap_or(farm.room_count() as u32);
            if farm.material() != *from
                || original_rooms != *rooms
                || !matches!(
                    plan,
                    FarmPlan::Renovate {
                        route: farm::RenovationRoute::NextMaterial
                    }
                )
            {
                return Err(RuleError::InvalidFarmPlan(
                    "plan no longer matches its granted renovation".into(),
                ));
            }
            return Ok(());
        }
        if pending.granted_action.is_some()
            && let PendingCompletion::TimingEffect { frame_id, key } = pending.completion
            && !self.granted_timing_source_owned(pending.player, frame_id, key)
        {
            return Err(RuleError::InvalidDecision(
                "granted farm action lost its live source".into(),
            ));
        }
        if let Some(cards::GrantedAction::FenceNewStable { eligible_cells }) = pending
            .granted_action
            .as_ref()
            .map(cards::GrantedAction::base_action)
        {
            let PendingCompletion::TimingEffect { frame_id, key } = pending.completion else {
                return Err(RuleError::InvalidDecision(
                    "Fence Overseer requires its active construction source".into(),
                ));
            };
            if !self.granted_farm_plan_matches(
                pending.player,
                pending.granted_action.as_ref().expect("checked grant"),
                plan,
            ) || !self.fence_overseer_grant_source_valid(
                pending.player,
                frame_id,
                key,
                eligible_cells,
            ) {
                return Err(RuleError::InvalidDecision(
                    "Fence Overseer lost its original stable construction".into(),
                ));
            }
            return Ok(());
        }
        if !matches!(
            pending
                .granted_action
                .as_ref()
                .map(cards::GrantedAction::base_action),
            Some(
                cards::GrantedAction::RenovateAtOrdinaryCost { .. }
                    | cards::GrantedAction::CopyExtension { .. }
                    | cards::GrantedAction::BuildRoomsAtOrdinaryCost { .. }
                    | cards::GrantedAction::CopyRenovation { .. }
                    | cards::GrantedAction::SowReducedGrain
                    | cards::GrantedAction::PlowAfterParkCemetery
                    | cards::GrantedAction::BuildRoomAfterRenovation { .. }
                    | cards::GrantedAction::BuildRoomAtMaterialDiscount { .. }
            )
        ) {
            return Ok(());
        }
        if !self.granted_farm_plan_matches(
            pending.player,
            pending.granted_action.as_ref().expect("checked grant"),
            plan,
        ) {
            return Err(RuleError::InvalidFarmPlan(
                "plan no longer matches its granted action".into(),
            ));
        }
        let PendingCompletion::TimingEffect { frame_id, key } = pending.completion else {
            return Err(RuleError::InvalidDecision(
                "granted action requires an active timing source".into(),
            ));
        };
        let source_valid = match pending
            .granted_action
            .as_ref()
            .expect("checked grant")
            .base_action()
        {
            cards::GrantedAction::BuildRoomAfterRenovation { from, to } => {
                self.weekend_worker_grant_source_valid(pending.player, frame_id, key, *from, *to)
            }
            _ => self.granted_timing_source_owned(pending.player, frame_id, key),
        };
        if !source_valid {
            return Err(RuleError::InvalidDecision(
                "granted action lost its active source".into(),
            ));
        }
        Ok(())
    }

    fn immediate_plow_sow_source_live(&self, pending: &Pending) -> bool {
        if !matches!(
            pending.completion,
            PendingCompletion::ImmediateCardEffect { .. }
        ) {
            return false;
        }
        let Some((card, activation)) = pending
            .suspended_pending
            .as_ref()
            .and_then(|parent| Some((parent.card_play.as_ref()?.card(), parent.card_event_id?)))
        else {
            return false;
        };
        let live = self
            .state
            .card_table
            .physical_rule_source(pending.player, card)
            .is_some_and(|source| source.activation_event_id == activation)
            && cards::on_play(card, self.state.round).is_ok_and(|effects| {
                effects.iter().any(|effect| {
                    matches!(
                        effect,
                        cards::Effect::ImmediateAction {
                            action: cards::GrantedAction::PlowThenSowGrain,
                            ..
                        }
                    )
                })
            });
        live && match pending.granted_action.as_ref() {
            Some(cards::GrantedAction::PlowThenSowGrain) => true,
            Some(cards::GrantedAction::SowGrainInNewField { cell }) => self.state.trace.iter().any(|event|
                event.actor == pending.player && event.stage == Stage::FarmBody
                && event.operation.as_ref().is_some_and(|operation| operation.target == "field-plow"
                    && operation.parent_event_id == Some(pending.action_event_id))
                && event.farm.as_ref().is_some_and(|fact| fact.result.is_some()
                    && matches!(&fact.plan, FarmPlan::Plow { cells, .. } if cells.as_slice() == [*cell]))),
            _ => false,
        }
    }
    fn immediate_renovation_source_live(&self, pending: &Pending) -> bool {
        if !matches!(
            pending.completion,
            PendingCompletion::ImmediateCardEffect { .. }
        ) {
            return false;
        }
        let Some((card, activation)) = pending
            .suspended_pending
            .as_ref()
            .and_then(|parent| Some((parent.card_play.as_ref()?.card(), parent.card_event_id?)))
        else {
            return false;
        };
        let mut farm = self.card_farm_facts(pending.player);
        if let Some(rooms) = pending
            .farm_fact()
            .and_then(|fact| fact.rooms_before_remodeler)
        {
            farm.rooms = rooms;
        }
        self.state
            .card_table
            .physical_rule_source(pending.player, card)
            .is_some_and(|source| source.activation_event_id == activation)
            && cards::on_play_with_facts(
                card,
                self.state.round,
                cards::OnPlayFacts {
                    well_has_goblet: false,
                    farm,
                    active_ploughs: 0,
                    uniquely_fewest_occupations: false,
                    first_occupation_play: false,
                    timing: cards::CardPlayTiming::Ordinary,
                },
            )
            .is_ok_and(|effects| {
                effects.iter().any(|effect| {
                    matches!(effect, cards::Effect::ImmediateAction { action, .. }
                    if Some(action) == pending.granted_action.as_ref())
                })
            })
    }

    fn altruist_source(&self, player: usize) -> Option<crate::occupation_sources::RuleSource> {
        self.state
            .card_table
            .rule_source(player, CardId::Altruist)
            .filter(|source| self.source_uses(source.use_key()) < 2)
    }

    fn validate_renovation_permission(
        &self,
        player: usize,
        plan: &FarmPlan,
    ) -> Result<Option<crate::occupation_sources::RuleSource>, RuleError> {
        if matches!(plan, FarmPlan::Renovate { .. })
            && self
                .state
                .card_table
                .physical_rule_source(player, CardId::SmokingMantlepiece)
                .is_some()
        {
            return Err(RuleError::InvalidFarmPlan(
                "Smoking Mantlepiece prevents renovation".into(),
            ));
        }
        if matches!(
            plan,
            FarmPlan::Renovate {
                route: farm::RenovationRoute::StoneToWood
            }
        ) {
            return self.altruist_source(player).map(Some).ok_or_else(|| {
                RuleError::InvalidFarmPlan(
                    "stone to wood renovation requires an unused Altruist action".into(),
                )
            });
        }
        if matches!(
            plan,
            FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::DirectToStone
            }
        ) {
            let owned: Vec<_> = self
                .state
                .card_table
                .rule_cards(player)
                .map_err(|error| RuleError::InvalidDecision(error.to_string()))?
                .iter()
                .copied()
                .collect();
            if !cards::permits_direct_stone_renovation(&owned) {
                return Err(RuleError::InvalidFarmPlan(
                    "direct stone renovation requires Conservator".into(),
                ));
            }
        }
        Ok(None)
    }

    pub(crate) fn simple_farm_plans(&self, player: usize) -> Vec<FarmPlan> {
        let actor = &self.state.players[player];
        let mut plans = actor.farm.legal_single_plans();
        if actor.farm.material() == crate::farm::HouseMaterial::Wood
            && self.state.card_table.rule_cards(player).is_ok_and(|owned| {
                cards::permits_direct_stone_renovation(&owned.iter().copied().collect::<Vec<_>>())
            })
        {
            plans.push(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::DirectToStone,
            });
        }
        if actor.farm.material() == farm::HouseMaterial::Stone
            && self.altruist_source(player).is_some()
        {
            plans.push(FarmPlan::Renovate {
                route: farm::RenovationRoute::StoneToWood,
            });
        }
        plans
    }

    pub(crate) fn farm_choices(&self, player: usize, space: &str) -> Vec<FarmChoice> {
        if let Some(pending) = self.state.pending.as_ref().filter(|pending| {
            pending.player == player
                && pending.space == space
                && matches!(
                    pending
                        .granted_action
                        .as_ref()
                        .map(cards::GrantedAction::base_action),
                    Some(cards::GrantedAction::RenovateAtFixedCost { .. })
                )
        }) && !self.immediate_renovation_source_live(pending)
        {
            return vec![];
        }
        if let Some(pending) = self
            .state
            .pending
            .as_ref()
            .filter(|pending| pending.player == player && pending.space == space)
            && matches!(
                pending.granted_action.as_ref(),
                Some(
                    cards::GrantedAction::PlowThenSowGrain
                        | cards::GrantedAction::SowGrainInNewField { .. }
                )
            )
            && !self.immediate_plow_sow_source_live(pending)
        {
            return vec![];
        }
        let actor = &self.state.players[player];
        let stock = self.fraudster_materials_stock(player, &actor.inventory);
        let mut plans = self.simple_farm_plans(player);
        plans.extend(self.upgraded_plow_plans(player, space));
        if space == "build_rooms_or_stables" {
            plans.retain(|plan| !matches!(plan, FarmPlan::Build { .. }));
        }
        if matches!(space, "sow_and_bake" | "plow_and_sow") {
            plans.extend(self.legal_sow_plans(player, &stock, None));
        }
        if matches!(space, "fences" | "renovate_then_fences") {
            plans.extend(self.player_fence_plans(
                player,
                self.fence_piece_budget(player, &stock, None, self.farm_work_turn()),
            ));
        }
        if let Some(action) = self
            .state
            .pending
            .as_ref()
            .filter(|pending| pending.player == player && pending.space == space)
            .and_then(|pending| pending.granted_action.as_ref())
        {
            match action.base_action() {
                cards::GrantedAction::Plow { .. }
                | cards::GrantedAction::PlowExactly { .. }
                | cards::GrantedAction::GroundPickaxePlow { .. }
                | cards::GrantedAction::DevelopFarmCell { .. }
                | cards::GrantedAction::ReclaimStableSites
                | cards::GrantedAction::PlowOneOf { .. }
                | cards::GrantedAction::PlowThenSowGrain
                | cards::GrantedAction::SowGrainInNewField { .. } => {
                    plans = self.granted_farm_candidates_for_stock(player, action, &stock);
                }
                cards::GrantedAction::CopyExtension { .. }
                | cards::GrantedAction::BuildRoomsAtOrdinaryCost { .. } => {
                    plans.retain(|plan| !matches!(plan, FarmPlan::Build { .. }));
                }
                cards::GrantedAction::Sow { .. }
                | cards::GrantedAction::RotateCrops { .. }
                | cards::GrantedAction::SowInFields { .. }
                | cards::GrantedAction::SowReducedGrain
                | cards::GrantedAction::SowFiveYearPlan => {
                    plans.extend(self.granted_farm_candidates_for_stock(player, action, &stock));
                }
                cards::GrantedAction::SplitPastures { .. }
                | cards::GrantedAction::BuildUpToTwoStables { .. }
                | cards::GrantedAction::FenceSingleSpaceOnly => {
                    plans = self.granted_farm_candidates_for_stock(player, action, &stock);
                }
                cards::GrantedAction::Fence
                | cards::GrantedAction::FenceAfterAction
                | cards::GrantedAction::FenceAfterCrate
                | cards::GrantedAction::FenceWithDiscount { .. }
                | cards::GrantedAction::FenceDelivery { .. }
                | cards::GrantedAction::FenceSingleSpace
                | cards::GrantedAction::FenceNewStable { .. } => {
                    plans.extend(self.player_fence_plans(
                        player,
                        self.fence_piece_budget(
                            player,
                            &stock,
                            Some(action),
                            self.farm_work_turn(),
                        ),
                    ));
                }
                _ => {}
            }
        }
        let granted = self
            .state
            .pending
            .as_ref()
            .filter(|pending| pending.player == player && pending.space == space)
            .and_then(|pending| pending.granted_action.as_ref());
        let mut choices: Vec<_> = plans
            .into_iter()
            .flat_map(|plan| self.farm_cost_choices(player, &actor.farm, plan, granted))
            .collect();
        if (space == "build_rooms_or_stables"
            || (matches!(space, "renovate_then_improvement" | "renovate_then_fences")
                && self.glasses_maker_active(player)))
            && !granted.is_some_and(|action| action.room_group_limit().is_some())
        {
            let progress = self
                .state
                .pending
                .as_ref()
                .filter(|pending| pending.player == player && pending.space == space)
                .map(|pending| &pending.progress);
            let (allow_rooms, allow_stables) = match progress {
                Some(ActionProgress::RenovateOrBuildThenStables {
                    main_completed,
                    built_stables,
                }) => (!main_completed, !built_stables),
                Some(
                    ActionProgress::RenovateThenImprovement { renovated }
                    | ActionProgress::RenovateThenFences { renovated, .. },
                ) => (!renovated, false),
                _ => (true, space == "build_rooms_or_stables"),
            };
            if allow_rooms || allow_stables {
                choices.extend(self.build_choices(player, &stock, allow_rooms, allow_stables));
            }
        }
        if let Some(action) = granted
            && action.room_group_limit().is_some()
        {
            choices.extend(self.room_group_choices_for_stock(player, action, &stock));
        }
        if granted.is_some_and(|action| {
            matches!(
                action.base_action(),
                cards::GrantedAction::BuildStablesAtOrdinaryCost
            )
        }) {
            choices = self.build_choices(player, &actor.inventory, false, true);
        }
        let choices: Vec<_> = choices
            .into_iter()
            .filter(|choice| {
                let plan = &choice.plan;
                granted.map_or_else(
                    || self.farm_plan_matches(player, space, plan),
                    |action| self.granted_farm_plan_matches(player, action, plan),
                ) && self
                    .state
                    .pending
                    .as_ref()
                    .filter(|pending| pending.player == player && pending.space == space)
                    .is_none_or(|pending| self.validate_bound_farm_grant(pending, plan).is_ok())
            })
            .filter(|choice| {
                let plan = &choice.plan;
                self.state
                    .pending
                    .as_ref()
                    .filter(|p| p.player == player && p.space == space)
                    .map_or_else(
                        || {
                            self.initial_action_progress(player, space)
                                .allows_farm(plan)
                        },
                        |p| p.progress.allows_farm(plan),
                    )
            })
            .filter(|choice| self.farm_choice_affordable(player, &stock, choice, granted))
            .collect();
        if self
            .state
            .card_table
            .rule_source(player, CardId::AlternativeDesigner)
            .is_none()
        {
            return choices;
        }
        let limit = if self.compact_payment_candidates(player, &actor.farm, &stock, granted) {
            4
        } else {
            64
        };
        let mut build_counts = std::collections::BTreeMap::new();
        let mut fence_counts = std::collections::BTreeMap::new();
        choices
            .into_iter()
            .filter(|choice| {
                let count = match &choice.plan {
                    FarmPlan::Build { rooms, stables } => build_counts
                        .entry((rooms.clone(), stables.clone()))
                        .or_insert(0usize),
                    FarmPlan::Fence { edges } => {
                        fence_counts.entry(edges.clone()).or_insert(0usize)
                    }
                    _ => return true,
                };
                *count += 1;
                *count <= limit
            })
            .collect()
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn choose_farm(
        &mut self,
        player: usize,
        plan: FarmPlan,
        room_costs: Vec<cards::RoomCostChoice>,
        renovation_cost: Option<cards::HouseCostPlan>,
        wood_substitution: Option<cards::WoodReplacement>,
        wood_carver: Option<wood_carver::FarmDiscount>,
        decline_hedge_keeper: bool,
        construction_payment: Option<ConstructionPayment>,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let mut pending = self
            .state
            .pending
            .take()
            .ok_or(RuleError::NoResolutionPending)?;
        if pending.player != player {
            return Err(RuleError::WrongPlayer {
                expected: pending.player,
                actual: player,
            });
        }
        if pending.stage != Stage::ActionChoice {
            return Err(RuleError::DecisionRequired);
        }
        if !self.state.lifecycle.is_empty() {
            return Err(RuleError::ResolutionPending);
        }
        if !pending.progress.allows_farm(&plan) {
            return Err(RuleError::InvalidDecision(
                "farm branch is unavailable or already completed".into(),
            ));
        }
        let plan_matches = pending.granted_action.as_ref().map_or_else(
            || self.farm_plan_matches(player, &pending.space, &plan),
            |action| self.granted_farm_plan_matches(player, action, &plan),
        );
        if !plan_matches {
            return Err(RuleError::InvalidFarmPlan(
                "plan does not match the selected action space".into(),
            ));
        }
        self.validate_five_year_plan_grant(&pending)?;
        self.validate_bound_farm_grant(&pending, &plan)?;
        let plow_source = self.validate_plow_source(
            player,
            &pending.space,
            pending.granted_action.is_some(),
            &plan,
        )?;
        let expected = match &plan {
            FarmPlan::Build { rooms, .. } => rooms.len(),
            _ => 0,
        };
        if room_costs
            .iter()
            .copied()
            .any(cards::RoomCostChoice::uses_miser)
            && (expected != 1
                || pending.granted_action.is_some()
                || !Self::miser_board_space(&pending.space))
        {
            return Err(RuleError::InvalidDecision(
                "Miser requires exactly one room on a build action space".into(),
            ));
        }
        if room_costs.len() != expected {
            return Err(RuleError::InvalidDecision(
                "select one base cost per room".into(),
            ));
        }
        if pending
            .granted_action
            .as_ref()
            .and_then(cards::GrantedAction::fixed_cost)
            .is_some()
            && room_costs
                .iter()
                .any(|choice| !choice.ordinary_except_expert_builder())
        {
            return Err(RuleError::InvalidDecision(
                "explicit farm cost cannot select a room base card".into(),
            ));
        }
        if let Some(renovation_cost) = renovation_cost
            && (!matches!(plan, FarmPlan::Renovate { .. })
                || pending
                    .granted_action
                    .as_ref()
                    .and_then(cards::GrantedAction::fixed_cost)
                    .is_some()
                    && !renovation_cost.ordinary_except_expert_builder())
        {
            return Err(RuleError::InvalidDecision(
                "Reed substitution requires a paid renovation".into(),
            ));
        }
        let wood_carver_activation = if let Some(discount) = wood_carver {
            if !discount.matches(&plan, self.state.players[player].farm.material()) {
                return Err(RuleError::InvalidDecision(
                    "invalid Wood Carver scope".into(),
                ));
            }
            Some(self.wood_carver_available(player).ok_or_else(|| {
                RuleError::InvalidDecision("Wood Carver is unavailable this round".into())
            })?)
        } else {
            None
        };
        if construction_payment.is_some() {
            self.quote_farm_payment(
                player,
                &self.state.players[player].farm,
                &plan,
                &room_costs,
                renovation_cost,
                FarmCostContext {
                    grant: pending.granted_action.as_ref(),
                    work_turn: Some(pending.work_turn_event_id),
                    decline_hedge_keeper,
                    wood_substitution,
                },
                wood_carver,
                construction_payment,
            )?;
        }
        if pelt_roof::stored_reed_amount(&room_costs, renovation_cost)? > 0
            || !expert_builder::selected_materials(&room_costs, renovation_cost).is_empty()
        {
            let full_cost = self.quote_farm_payment(
                player,
                &self.state.players[player].farm,
                &plan,
                &room_costs,
                renovation_cost,
                FarmCostContext {
                    decline_hedge_keeper,
                    wood_substitution,
                    grant: pending.granted_action.as_ref(),
                    work_turn: Some(pending.work_turn_event_id),
                },
                wood_carver,
                construction_payment,
            )?;
            self.personal_farm_payment(player, &room_costs, renovation_cost, full_cost)?;
        }
        let mut farm = self.state.players[player].farm.clone();
        let mut stock = self
            .fraudster_materials_stock(player, &self.state.players[player].inventory)
            .into_owned();
        let mut board_reed = if crate::pitchfork::supports(&plan) {
            self.pitchfork_available(player)
        } else {
            0
        };
        let mut willow = self.willow_stock(player, Some(&pending));
        let mut village_school_available = self
            .village_school_source(player, Some(&pending), None)
            .is_some();
        let mut branch_collector_available = self.branch_collector_active(player);
        let mut steps = Vec::new();
        let granted_action = pending.granted_action.clone();
        let mut add_operation = |game: &mut Game,
                                 plan: FarmPlan,
                                 room_costs: Vec<cards::RoomCostChoice>,
                                 renovation_cost: Option<cards::HouseCostPlan>,
                                 target: &str,
                                 parent: u64|
         -> Result<(), RuleError> {
            let (next, _, _) =
                game.plan_farm_with_crops(player, &farm, &plan, granted_action.as_ref())?;
            let child_substitution = wood_substitution.filter(|_| {
                matches!(&plan, FarmPlan::Fence { .. })
                    || matches!(&plan, FarmPlan::Build { stables, .. } if !stables.is_empty())
            });
            let child_discount =
                wood_carver.filter(|discount| discount.matches(&plan, farm.material()));
            let child_payment =
                construction_payment.filter(|_| construction_payments::supports(&plan));
            let cost = game.quote_farm_payment(
                player,
                &farm,
                &plan,
                &room_costs,
                renovation_cost,
                FarmCostContext {
                    decline_hedge_keeper,
                    wood_substitution: child_substitution,
                    grant: granted_action.as_ref(),
                    work_turn: Some(pending.work_turn_event_id),
                },
                child_discount,
                child_payment,
            )?;
            let stored_reed =
                game.stored_reed_payment(player, &room_costs, renovation_cost, &cost)?;
            let branch_collector =
                branch_collector_available && crate::branch_collector::for_farm_plan(&plan, &cost);
            if branch_collector {
                crate::branch_collector::supply_wood(&mut stock);
                branch_collector_available = false;
            }
            let mut personal = pelt_roof::personal_cost(cost.clone(), stored_reed)?;
            let expert_builder_source = game.expert_builder_payment(
                player,
                expert_builder::selected_materials(&room_costs, renovation_cost),
                &mut personal,
            )?;
            if crate::pitchfork::supports(&plan) {
                crate::pitchfork::project(&stock, &mut personal, &mut board_reed);
            }
            let before_discounts = personal.clone();
            let school_eligible = crate::village_school::eligible_farm_payment(&plan);
            let mut school = village_school_available && school_eligible;
            crate::cut_willows::project_material_payment(
                &stock,
                &mut personal,
                &mut willow,
                &mut school,
            );
            if branch_collector && village_school_available && !school {
                let mut discounted = cost.clone();
                for resource in [Good::Clay, Good::Stone] {
                    if personal.get(&resource).copied().unwrap_or(0)
                        < before_discounts.get(&resource).copied().unwrap_or(0)
                    {
                        crate::village_school::reduce(&mut discounted, resource);
                    }
                }
                if !crate::branch_collector::uses_clay_or_stone(&discounted) {
                    pay_inventory(&mut stock, &goods(&[(Good::Wood, 1)]))?;
                    branch_collector_available = true;
                }
            }
            if school_eligible {
                village_school_available = school;
            }
            pay_inventory(&mut stock, &personal)?;
            if let FarmPlan::Build { rooms, .. } = &plan
                && rooms.iter().any(|&cell| farm.franki_stone(cell).is_some())
            {
                let stone = stock.entry(Good::Stone).or_default();
                *stone = stone.checked_add(1).ok_or_else(|| {
                    RuleError::InvalidFarmPlan("Franki Pile stone count overflow".into())
                })?;
            }
            let operation = OperationRef {
                event_id: game.allocate_id()?,
                parent_event_id: Some(parent),
                target: target.into(),
            };
            let payment = if cost.is_empty()
                || matches!(
                    plan,
                    FarmPlan::Sow { .. }
                        | FarmPlan::SowWithSmallholder { .. }
                        | FarmPlan::SowWithScarecrow { .. }
                ) {
                None
            } else {
                Some(OperationRef {
                    event_id: game.allocate_id()?,
                    parent_event_id: Some(operation.event_id),
                    target: "goods-pay".into(),
                })
            };
            steps.push(FarmStep::Operation {
                operation,
                payment,
                fact: FarmFact {
                    pitchfork_reed: BTreeMap::new(),
                    tower_builder: None,
                    rooms_before_remodeler: None,
                    borrowed_modifier_source: game.borrowed_farm_modifier_source(
                        player,
                        &farm,
                        &plan,
                        &room_costs,
                        renovation_cost,
                        FarmCostContext {
                            grant: granted_action.as_ref(),
                            work_turn: Some(pending.work_turn_event_id),
                            decline_hedge_keeper,
                            wood_substitution: child_substitution,
                        },
                    ),
                    stored_reed,
                    expert_builder_source,
                    construction_payment: child_payment,
                    sow_sources: game.sow_sources(player, &plan),
                    plow_source,
                    plan,
                    room_costs,
                    renovation_cost,
                    wood_substitution: child_substitution,
                    wood_carver: child_discount,
                    decline_hedge_keeper,
                    wood_carver_activation: child_discount.and(wood_carver_activation),
                    stable_discount: None,
                    cost,
                    result: None,
                },
            });
            farm = next;
            Ok(())
        };
        match plan {
            FarmPlan::Build { rooms, stables } => {
                if rooms.is_empty() && stables.is_empty() {
                    return Err(RuleError::InvalidFarmPlan("select a room or stable".into()));
                }
                // A declared room order is an execution order: each room must
                // connect when built and pays only its own ordinary cost.
                let extension = if rooms.is_empty() {
                    None
                } else {
                    Some(OperationRef {
                        event_id: self.allocate_id()?,
                        parent_event_id: Some(pending.action_event_id),
                        target: "house-extend".into(),
                    })
                };
                for (cell, choice) in rooms.iter().copied().zip(room_costs) {
                    add_operation(
                        self,
                        FarmPlan::Build {
                            rooms: vec![cell],
                            stables: vec![],
                        },
                        vec![choice],
                        None,
                        "room-build",
                        extension.as_ref().expect("rooms have extension").event_id,
                    )?;
                }
                // End closure's borrow before inserting parent boundaries.
                if !stables.is_empty() {
                    add_operation(
                        self,
                        FarmPlan::Build {
                            rooms: vec![],
                            stables,
                        },
                        vec![],
                        None,
                        "stable-build",
                        pending.action_event_id,
                    )?;
                }
                if let Some(extension) = extension {
                    let room_end = steps.iter().take_while(|step| matches!(step, FarmStep::Operation { operation, .. } if operation.target == "room-build")).count();
                    steps.insert(
                        room_end,
                        FarmStep::Boundary {
                            operation: extension.clone(),
                            boundary: Boundary::After,
                            fact: None,
                            before: Some(Box::new(self.state.players[pending.player].farm.clone())),
                        },
                    );
                    steps.insert(
                        0,
                        FarmStep::Boundary {
                            operation: extension,
                            boundary: Boundary::Before,
                            fact: None,
                            before: None,
                        },
                    );
                }
            }
            other => {
                let target = match &other {
                    FarmPlan::Plow { .. } | FarmPlan::ReplaceStablesWithFields { .. } => {
                        "field-plow"
                    }
                    FarmPlan::Sow { .. }
                    | FarmPlan::SowWithSmallholder { .. }
                    | FarmPlan::SowWithScarecrow { .. } => "crop-sow",
                    FarmPlan::Renovate { .. } => "house-renovate",
                    FarmPlan::Fence { .. } => "fence-build",
                    FarmPlan::Build { .. } => unreachable!(),
                };
                add_operation(
                    self,
                    other,
                    vec![],
                    renovation_cost,
                    target,
                    pending.action_event_id,
                )?;
            }
        }
        pending.farm_steps = steps;
        pending.farm_step_index = 0;
        pending.stage = pending.next_farm_stage();
        self.state.pending = Some(pending);
        Ok(())
    }
    fn renovation_for_remodeler(
        &self,
        player: usize,
        renovation: u64,
    ) -> Option<(&Pending, &FarmFact, &Option<OperationRef>)> {
        let pending = self
            .state
            .pending
            .as_ref()
            .filter(|pending| pending.player == player)?;
        let FarmStep::Operation {
            operation,
            payment,
            fact,
        } = pending.farm_steps.get(pending.farm_step_index)?
        else {
            return None;
        };
        (operation.target == "house-renovate"
            && operation.event_id == renovation
            && fact.rooms_before_remodeler.is_none()
            && (pending.stage == Stage::PaymentBefore
                || pending.stage == Stage::FarmBody && payment.is_none()))
        .then_some((pending, fact, payment))
    }

    fn quote_renovation_remodel(
        &self,
        player: usize,
        renovation: u64,
        choice: crate::remodeling::RemodelChoice,
    ) -> Option<RenovationRemodelQuote> {
        let (pending, fact, _) = self.renovation_for_remodeler(player, renovation)?;
        let actor = &self.state.players[player];
        let farm = actor
            .farm
            .remodel_stable_to_room(choice.stable, choice.room)
            .ok()?;
        let context = FarmCostContext {
            decline_hedge_keeper: fact.decline_hedge_keeper,
            wood_substitution: fact.wood_substitution,
            grant: pending.granted_action.as_ref(),
            work_turn: Some(pending.work_turn_event_id),
        };
        let cost = self
            .quote_farm_payment(
                player,
                &farm,
                &fact.plan,
                &fact.room_costs,
                fact.renovation_cost,
                context,
                fact.wood_carver,
                fact.construction_payment,
            )
            .ok()?;
        let stored_reed = self
            .stored_reed_payment(player, &fact.room_costs, fact.renovation_cost, &cost)
            .ok()?;
        let personal = self
            .personal_farm_payment(player, &fact.room_costs, fact.renovation_cost, cost.clone())
            .ok()?;

        let available = self.fraudster_materials_stock(player, &actor.inventory);
        let branch_stock = self.project_branch_collector(
            player,
            &available,
            crate::branch_collector::for_farm_plan(&fact.plan, &cost),
        );
        let funded = self.pitchfork_stock(player, &branch_stock, true);
        if !affordable(&funded, &personal)
            && !self.village_school_projected_farm_cost(player, &fact.plan, &funded, &personal)
        {
            return None;
        }
        let borrowed_modifier_source = self.borrowed_farm_modifier_source(
            player,
            &farm,
            &fact.plan,
            &fact.room_costs,
            fact.renovation_cost,
            context,
        );
        Some(RenovationRemodelQuote {
            farm,
            cost,
            stored_reed,
            borrowed_modifier_source,
        })
    }

    pub(crate) fn renovation_remodel_choices(
        &self,
        player: usize,
        renovation: u64,
    ) -> Vec<crate::remodeling::RemodelChoice> {
        crate::remodeling::remodel_choices(&self.state.players[player].farm)
            .into_iter()
            .filter(|&choice| {
                self.quote_renovation_remodel(player, renovation, choice)
                    .is_some()
            })
            .collect()
    }

    pub(crate) fn build_renovation_remodel(
        &mut self,
        player: usize,
        source: &AbilityReceiptSource,
        choice: crate::remodeling::RemodelChoice,
    ) -> Result<LifecycleResult, RuleError> {
        if source.card() != CardId::Remodeler || !self.ability_payment_active(player, source) {
            return Err(RuleError::InvalidDecision(
                "Remodeler requires its current renovation".into(),
            ));
        }
        let renovation = source.trigger_event_id;
        let physical = source.source.physical();
        let played = self
            .state
            .card_table
            .successful_plays()
            .find(|play| {
                play.card == physical.card
                    && play.owner == physical.owner
                    && play.event_id == physical.activation_event_id
            })
            .ok_or_else(|| RuleError::InvalidDecision("Remodeler lost its card play".into()))?;
        let quote = self
            .quote_renovation_remodel(player, renovation, choice)
            .ok_or_else(|| {
                RuleError::InvalidDecision("the enlarged renovation cannot be paid".into())
            })?;
        let (_, _, existing_payment) = self
            .renovation_for_remodeler(player, renovation)
            .expect("quoted renovation");
        let payment = if quote.cost.is_empty() {
            None
        } else if let Some(payment) = existing_payment {
            Some(payment.clone())
        } else {
            Some(self.operation("goods-pay", Some(renovation))?)
        };
        let before = std::mem::replace(&mut self.state.players[player].farm, quote.farm.clone());
        let pending = self.state.pending.as_mut().expect("quoted renovation");
        pending.stage = if payment.is_some() {
            Stage::PaymentBefore
        } else {
            Stage::FarmBody
        };
        let FarmStep::Operation {
            payment: scheduled,
            fact,
            ..
        } = &mut pending.farm_steps[pending.farm_step_index]
        else {
            unreachable!("quoted renovation operation")
        };
        *scheduled = payment;
        fact.rooms_before_remodeler = Some(before.room_count() as u32);
        fact.cost = quote.cost;
        fact.stored_reed = quote.stored_reed;
        fact.borrowed_modifier_source = quote.borrowed_modifier_source;
        Ok(LifecycleResult::Remodeling {
            source: played,
            choice,
            before: Box::new(before),
            after: Box::new(quote.farm),
        })
    }

    fn quote_selected_farm_payment(
        &self,
        pending: &Pending,
        fact: &FarmFact,
    ) -> Result<Inventory, RuleError> {
        self.quote_farm_payment(
            pending.player,
            &self.state.players[pending.player].farm,
            &fact.plan,
            &fact.room_costs,
            fact.renovation_cost,
            FarmCostContext {
                decline_hedge_keeper: fact.decline_hedge_keeper,
                wood_substitution: fact.wood_substitution,
                grant: pending.granted_action.as_ref(),
                work_turn: Some(pending.work_turn_event_id),
            },
            fact.wood_carver,
            fact.construction_payment,
        )
    }

    pub(crate) fn tower_room_cells(
        &self,
        card: CardId,
        owner: usize,
        trigger: &OperationRef,
    ) -> Vec<farm::CellId> {
        if card != CardId::TowerBuilder || trigger.target != "room-build" {
            return vec![];
        }
        let Some(pending) = self.state.pending.as_ref() else {
            return vec![];
        };
        let farm = &self.state.players[owner].farm;
        if pending.player != owner || pending.granted_action.is_some()
            || !matches!(pending.space.as_str(), "build_rooms_or_stables" | "p5_build_room_or_traveling_players")
            || farm.room_count() != 3
            || self.state.players.iter().enumerate().any(|(other,actor)| other != owner && actor.farm.room_count() < 3)
            || !pending.farm_step_index.checked_sub(1).and_then(|index| pending.farm_steps.get(index))
                .is_some_and(|step| matches!(step,FarmStep::Operation {operation, fact,..} if operation == trigger && fact.result.is_some()))
        { return vec![]; }
        farm.legal_room_cells().into_iter().filter(|cell| !pending.farm_steps[pending.farm_step_index..].iter().any(|step|
            matches!(step, FarmStep::Operation {fact,..} if matches!(&fact.plan,FarmPlan::Build{rooms,stables} if rooms.contains(cell)||stables.contains(cell)))
        )).collect()
    }

    pub(crate) fn queue_tower_room(
        &mut self,
        source: occupation_sources::RuleSource,
        trigger: &OperationRef,
        cell: farm::CellId,
    ) -> Result<(), RuleError> {
        if !self
            .tower_room_cells(source.card(), source.user(), trigger)
            .contains(&cell)
        {
            return Err(RuleError::InvalidFarmPlan(
                "additional room is no longer available".into(),
            ));
        }
        let operation = self.operation("room-build", trigger.parent_event_id)?;
        let pending = self
            .state
            .pending
            .as_mut()
            .expect("verified active extension");
        let fact = FarmFact {
            plan: FarmPlan::Build {
                rooms: vec![cell],
                stables: vec![],
            },
            tower_builder: Some(source),
            expert_builder_source: None,
            rooms_before_remodeler: None,
            pitchfork_reed: BTreeMap::new(),
            borrowed_modifier_source: None,
            sow_sources: vec![],
            plow_source: None,
            room_costs: vec![cards::RoomCostChoice::Ordinary],
            renovation_cost: None,
            wood_substitution: None,
            wood_carver: None,
            decline_hedge_keeper: false,
            wood_carver_activation: None,
            construction_payment: None,
            stable_discount: None,
            stored_reed: None,
            cost: Inventory::new(),
            result: None,
        };
        pending.farm_steps.insert(
            pending.farm_step_index,
            FarmStep::Operation {
                operation,
                payment: None,
                fact,
            },
        );
        pending.stage = pending.next_farm_stage();
        Ok(())
    }

    pub(crate) fn advance_farm(&mut self, pending: &mut Pending) -> Result<Stage, RuleError> {
        let step = pending.farm_steps[pending.farm_step_index].clone();
        match pending.stage {
            Stage::FarmBoundary | Stage::FarmAfter => {
                if pending.stage == Stage::FarmAfter
                    && pending.granted_action == Some(cards::GrantedAction::WhiteBrazilianStable)
                    && let FarmStep::Operation {
                        operation, fact, ..
                    } = &step
                    && let FarmPlan::Build { stables, .. } = &fact.plan
                    && let [cell] = stables.as_slice()
                {
                    self.queue_white_brazilian_flip(
                        pending.player,
                        *cell,
                        operation,
                        pending.action_cause(),
                    )?;
                }
                if pending.stage == Stage::FarmAfter
                    && matches!(
                        pending.granted_action,
                        Some(cards::GrantedAction::PlowThenSowGrain)
                    )
                    && let FarmStep::Operation { fact, .. } = &step
                    && fact.result.is_some()
                    && let FarmPlan::Plow { cells, .. } = &fact.plan
                    && cells.len() == 1
                {
                    pending.granted_action =
                        Some(cards::GrantedAction::SowGrainInNewField { cell: cells[0] });
                    return Ok(Stage::ActionChoice);
                }
                pending.farm_step_index += 1;
                Ok(pending.next_farm_stage())
            }
            Stage::FarmBefore => match step {
                FarmStep::Operation {
                    payment: Some(_), ..
                } => Ok(Stage::PaymentBefore),
                _ => Ok(Stage::FarmBody),
            },
            Stage::PaymentBefore => {
                if let FarmStep::Operation { fact, .. } = &step
                    && crate::branch_collector::farm_construction(&fact.plan)
                    && self.branch_collector_active(pending.player)
                {
                    let cost = self.quote_selected_farm_payment(pending, fact)?;
                    if let FarmStep::Operation { fact, .. } =
                        &mut pending.farm_steps[pending.farm_step_index]
                    {
                        fact.cost = cost;
                    }
                }
                Ok(Stage::PaymentBody)
            }
            Stage::PaymentBody => {
                if let FarmStep::Operation { fact, payment, .. } = step {
                    self.validate_bound_farm_grant(pending, &fact.plan)?;
                    self.validate_borrowed_farm_modifier(pending, &fact)?;
                    if fact.wood_carver.is_some() != fact.wood_carver_activation.is_some() {
                        return Err(RuleError::InvalidDecision(
                            "Wood Carver farm selection lost its source".into(),
                        ));
                    }
                    self.validate_selected_wood_carver(
                        pending.player,
                        fact.wood_carver_activation,
                    )?;
                    let mut cost = self.quote_selected_farm_payment(pending, &fact)?;
                    let payment_id = payment.as_ref().map(|payment| payment.event_id);
                    self.apply_village_school_discount(pending.player, payment_id, &mut cost)?;
                    if crate::branch_collector::for_farm_plan(&fact.plan, &fact.cost)
                        && !crate::branch_collector::uses_clay_or_stone(&cost)
                        && self.branch_collector_paid_wood(payment_id)
                    {
                        return Err(RuleError::InvalidDecision(
                            "construction no longer pays for Branch Collector".into(),
                        ));
                    }
                    let stored_reed = self.stored_reed_payment(
                        pending.player,
                        &fact.room_costs,
                        fact.renovation_cost,
                        &cost,
                    )?;
                    if stored_reed != fact.stored_reed {
                        return Err(RuleError::InvalidDecision(
                            "stored Reed payment source changed".into(),
                        ));
                    }
                    let mut personal = pelt_roof::personal_cost(cost.clone(), stored_reed)?;
                    let materials =
                        expert_builder::selected_materials(&fact.room_costs, fact.renovation_cost);
                    let source =
                        self.expert_builder_payment(pending.player, materials, &mut personal)?;
                    if source != fact.expert_builder_source {
                        return Err(RuleError::InvalidDecision(
                            "Expert Builder source changed".into(),
                        ));
                    }
                    let mut personal =
                        self.personal_wood_payment(pending.player, payment_id, personal)?;
                    let board_reed = self.take_pitchfork_reed(pending.player, &fact, &personal)?;
                    pay_inventory(&mut personal, &goods(&[(Good::Reed, board_reed)]))?;
                    self.pay_with_fraudster_materials(pending.player, &personal)?;
                    if let Some(payment) = stored_reed {
                        self.pay_stored_reed(pending.player, payment)?;
                    }
                    if let Some(source) = source {
                        self.pay_expert_builder(source, materials)?;
                    }
                    if let FarmStep::Operation { fact, .. } =
                        &mut pending.farm_steps[pending.farm_step_index]
                    {
                        fact.cost = cost;
                    }
                }
                Ok(Stage::PaymentAfter)
            }
            Stage::PaymentAfter => Ok(Stage::FarmBody),
            Stage::FarmDuring => Ok(Stage::FarmAfter),
            Stage::FarmBody => {
                if let FarmStep::Operation {
                    fact,
                    operation,
                    payment,
                } = step
                {
                    self.validate_stored_reed_source(pending.player, fact.stored_reed)?;
                    self.validate_construction_payment(pending.player, fact.construction_payment)?;
                    self.validate_bound_farm_grant(pending, &fact.plan)?;
                    self.validate_borrowed_farm_modifier(pending, &fact)?;
                    if fact.wood_carver.is_some() != fact.wood_carver_activation.is_some() {
                        return Err(RuleError::InvalidDecision(
                            "Wood Carver farm selection lost its source".into(),
                        ));
                    }
                    self.validate_selected_wood_carver(
                        pending.player,
                        fact.wood_carver_activation,
                    )?;
                    if matches!(
                        &fact.plan,
                        FarmPlan::Build { .. } | FarmPlan::Renovate { .. } | FarmPlan::Fence { .. }
                    ) {
                        let tower_grant =
                            fact.tower_builder.map(|_| cards::GrantedAction::BuildRoom {
                                cost: Inventory::new(),
                                forbidden_material: None,
                            });
                        let mut current_cost = self.quote_farm_payment(
                            pending.player,
                            &self.state.players[pending.player].farm,
                            &fact.plan,
                            &fact.room_costs,
                            fact.renovation_cost,
                            FarmCostContext {
                                decline_hedge_keeper: fact.decline_hedge_keeper,
                                wood_substitution: fact.wood_substitution,
                                grant: tower_grant.as_ref().or(pending.granted_action.as_ref()),
                                work_turn: Some(pending.work_turn_event_id),
                            },
                            fact.wood_carver,
                            fact.construction_payment,
                        )?;
                        self.apply_village_school_discount(
                            pending.player,
                            payment.as_ref().map(|payment| payment.event_id),
                            &mut current_cost,
                        )?;
                        if current_cost != fact.cost {
                            return Err(RuleError::InvalidFarmPlan(
                                "selected construction cost changed after payment".into(),
                            ));
                        }
                    }
                    if fact.sow_sources != self.sow_sources(pending.player, &fact.plan) {
                        return Err(RuleError::InvalidFarmPlan(
                            "stale card cultivation activation".into(),
                        ));
                    }
                    let altruist =
                        self.validate_renovation_permission(pending.player, &fact.plan)?;
                    let current_plow = self.validate_plow_source(
                        pending.player,
                        &pending.space,
                        pending.granted_action.is_some(),
                        &fact.plan,
                    )?;
                    if current_plow != fact.plow_source {
                        return Err(RuleError::InvalidFarmPlan("stale plough activation".into()));
                    }
                    // Seed placement is part of crop-sow, not a payment.
                    if matches!(
                        &fact.plan,
                        FarmPlan::Sow { .. }
                            | FarmPlan::SowWithSmallholder { .. }
                            | FarmPlan::SowWithScarecrow { .. }
                    ) {
                        self.pay_with_fraudster_materials(pending.player, &fact.cost)?;
                    }
                    pending.progress.complete_farm(&fact.plan);
                    // These are normal action-space subactions only. Granted
                    // farm actions use `farm_grant`, so they never satisfy a
                    // work-phase action-space condition.
                    if pending.space == "build_rooms_or_stables"
                        && matches!(&fact.plan, FarmPlan::Build { stables, .. } if !stables.is_empty())
                    {
                        pending.action_use.complete(ActionBranch::BuildStable);
                    }
                    if matches!(pending.space.as_str(), "fences" | "renovate_then_fences")
                        && matches!(&fact.plan, FarmPlan::Fence { .. })
                    {
                        pending.action_use.complete(ActionBranch::BuildFences);
                    }
                    let before = self.state.players[pending.player].farm.clone();
                    let is_fence = matches!(&fact.plan, FarmPlan::Fence { .. });
                    let completes_five_player_room = pending.space
                        == "p5_build_room_or_traveling_players"
                        && matches!(&fact.plan, FarmPlan::Build { rooms, .. } if !rooms.is_empty());
                    let (after, _, sow) = self.plan_farm_crop_body(
                        pending.player,
                        &before,
                        &fact.plan,
                        pending.granted_action.as_ref(),
                    )?;
                    if after.fenced_room_count() > before.fenced_room_count() {
                        let source = self.carpenter_available(pending.player).ok_or_else(|| {
                            RuleError::InvalidFarmPlan(
                                "room fencing requires an unused Master Carpenter".into(),
                            )
                        })?;
                        self.record_source_use(source.use_key(), Some(pending.work_turn_event_id))?;
                    }
                    if let Some(source) = altruist {
                        self.record_source_use(source.use_key(), Some(pending.work_turn_event_id))?;
                    }
                    if let Some(source) = fact.plow_source {
                        self.commit_plow_use(source)?;
                    }
                    if let Some(cards::GrantedAction::GroundPickaxePlow { slots, .. }) = pending
                        .granted_action
                        .as_ref()
                        .map(cards::GrantedAction::base_action)
                    {
                        self.state.ground_pickaxe_wood.extend(slots.iter().cloned());
                    }
                    if matches!(
                        pending
                            .granted_action
                            .as_ref()
                            .map(cards::GrantedAction::base_action),
                        Some(cards::GrantedAction::PlowAfterParkCemetery)
                    ) {
                        self.state
                            .card_table
                            .discard_owned_card(pending.player, CardId::ParkCemetery);
                    }
                    let sow = sow.map(|outcome| {
                        self.state.players[pending.player].card_crops = outcome.card_crops;
                        Box::new(outcome.result)
                    });
                    self.queue_winter_room_discard(
                        pending.player,
                        operation.event_id,
                        pending.action_cause(),
                    )?;
                    let pasture_change = is_fence.then(|| before.pasture_change(&after));
                    if is_fence {
                        let (_, source) = self.fence_payment(
                            pending.player,
                            &before,
                            &fact.plan,
                            pending.granted_action.as_ref(),
                            Some(pending.work_turn_event_id),
                            fact.decline_hedge_keeper,
                        )?;
                        if let Some(source) = source {
                            let qualified = self
                                .state
                                .card_table
                                .rule_source(pending.player, source)
                                .ok_or_else(|| {
                                    RuleError::InvalidDecision(
                                        "fence discount source changed".into(),
                                    )
                                })?;
                            self.record_source_use(
                                qualified.use_key(),
                                Some(pending.work_turn_event_id),
                            )?;
                        }
                    }
                    let stable_discount = match &fact.plan {
                        FarmPlan::Build { stables, .. } => self.gimlet_stable_discount(
                            pending.player,
                            stables.len(),
                            pending.granted_action.as_ref(),
                        ),
                        _ => None,
                    };
                    if let FarmStep::Operation { fact, .. } =
                        &mut pending.farm_steps[pending.farm_step_index]
                    {
                        fact.stable_discount = stable_discount;
                    }
                    if after.stables().len() > before.stables().len()
                        && let Some(activation) = self.sawhorse_unused_activation(pending.player)
                    {
                        self.record_source_use(
                            AbilityUseKey::Physical {
                                activation_event_id: activation,
                            },
                            Some(pending.work_turn_event_id),
                        )?;
                    }
                    if let Some(activation) = fact.wood_carver_activation {
                        self.record_source_use(
                            activation.use_key(),
                            Some(pending.work_turn_event_id),
                        )?;
                    }
                    if matches!(
                        pending
                            .granted_action
                            .as_ref()
                            .map(cards::GrantedAction::base_action),
                        Some(cards::GrantedAction::BuildFoundingFatherStable)
                    ) {
                        self.use_founding_father_stable(pending.player)?;
                    }
                    let fresco_replacements = if pending
                        .granted_action
                        .as_ref()
                        .and_then(cards::GrantedAction::fixed_cost)
                        .is_none()
                    {
                        fact.room_costs
                            .iter()
                            .map(|choice| choice.fresco_replacements())
                            .sum::<u32>()
                            + fact
                                .renovation_cost
                                .map_or(0, |cost| cost.reed.fresco_replacements())
                    } else {
                        0
                    };
                    if fresco_replacements > 0 {
                        let source = self
                            .state
                            .card_table
                            .rule_source(pending.player, CardId::FrescoPainter)
                            .ok_or_else(|| {
                                RuleError::InvalidDecision(
                                    "Fresco Painter substitution lost its source".into(),
                                )
                            })?;
                        self.queue_card_receipts(
                            source.card(),
                            source.activation_event_id(),
                            operation.event_id,
                            vec![(
                                pending.player,
                                goods(&[(Good::Food, fresco_replacements * 2)]),
                            )],
                            pending.action_cause(),
                        )?;
                    }
                    if Self::full_fences_action(pending.granted_action.as_ref())
                        && let FarmPlan::Fence { edges } = &fact.plan
                    {
                        self.use_fencing_master_pieces(pending.player, edges.len() as u32);
                    }
                    self.state.players[pending.player].farm = after.clone();
                    if let FarmPlan::Build { rooms, .. } = &fact.plan {
                        for source in rooms.iter().filter_map(|&cell| before.franki_stone(cell)) {
                            self.queue_card_receipts_from(
                                source.card,
                                source.activation_event_id,
                                operation.event_id,
                                [(
                                    pending.player,
                                    goods(&[(Good::Stone, 1)]),
                                    GoodsSource::CardStock {
                                        card: source.card,
                                        activation_event_id: source.activation_event_id,
                                    },
                                )],
                                pending.action_cause(),
                            )?;
                        }
                    }
                    if let FarmStep::Operation { fact, .. } =
                        &mut pending.farm_steps[pending.farm_step_index]
                    {
                        fact.result = Some(Box::new(FarmResult {
                            before,
                            after,
                            pasture_change,
                            sow,
                        }));
                    }
                    if completes_five_player_room {
                        pending.action_use.complete(ActionBranch::BuildRoom);
                    }
                    if is_fence && self.downsizing_source_available(pending.player) {
                        return Ok(Stage::FarmDuring);
                    }
                }
                Ok(Stage::FarmAfter)
            }
            _ => Err(RuleError::DecisionRequired),
        }
    }
}

pub(crate) fn affordable(stock: &Inventory, cost: &Inventory) -> bool {
    cost.iter()
        .all(|(good, amount)| stock.get(good).copied().unwrap_or(0) >= *amount)
}
pub(crate) fn pay_inventory(stock: &mut Inventory, cost: &Inventory) -> Result<(), RuleError> {
    if !affordable(stock, cost) {
        return Err(RuleError::InsufficientGoods);
    }
    for (good, amount) in cost {
        if *amount == 0 {
            continue;
        }
        let remaining = stock[good] - amount;
        if remaining == 0 {
            stock.remove(good);
        } else {
            stock.insert(*good, remaining);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card_table::CardTable;
    use crate::cards::CardKind;
    use crate::farm::{CellId, Crop, HouseMaterial, Planting};

    fn fixture(space: &str, stock: Inventory) -> Game {
        let mut game = (0..100)
            .map(|seed| Game::new(seed, 0).unwrap())
            .find(|game| game.state.spaces.iter().any(|s| s.id == space))
            .unwrap();
        // An operation-level fixture models resources earned in earlier rounds.
        // Full-game serialization tests use only normal command-driven setup.
        game.state.players[0].inventory = stock;
        game
    }
    fn start(game: &mut Game, space: &str) {
        if game.scheduled_space_round(space).is_some() {
            crate::schedule_round_space_for_test(game, space);
        }
        game.apply(
            "place",
            Command::Place {
                player: 0,
                worker: 0,
                space: space.into(),
            },
        )
        .unwrap();
        for step in 0..4 {
            game.apply(&format!("before-{step}"), Command::Advance)
                .unwrap();
        }
        assert_eq!(
            game.state.pending.as_ref().unwrap().stage,
            Stage::ActionChoice
        );
    }
    fn finish(game: &mut Game) -> Vec<TraceEntry> {
        let mut events = vec![];
        for step in 0..80 {
            if game.state.pending.is_none() {
                return events;
            }
            events.extend(
                game.apply(
                    &format!("finish-{step}"),
                    if game
                        .legal_actions()
                        .contains(&Command::FinishAction { player: 0 })
                    {
                        Command::FinishAction { player: 0 }
                    } else {
                        Command::Advance
                    },
                )
                .unwrap()
                .events,
            );
        }
        panic!("farm resolution did not terminate")
    }
    fn activate(game: &mut Game, card: CardId) {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                (cards::metadata(card).kind == CardKind::Occupation).then_some(0),
                game.state.round,
            )
            .unwrap();
        let instance = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, instance)
            .unwrap();
    }
    fn cost_reduction_fixture(stock: Inventory, cards: &[CardId]) -> Game {
        let mut game = fixture("build_rooms_or_stables", stock);
        game.state.card_table = CardTable::new(std::array::from_fn(|player| {
            if player == 0 { cards.to_vec() } else { vec![] }
        }))
        .unwrap();
        for &card in cards {
            activate(&mut game, card);
        }
        game
    }

    fn clay_roof_substitution(amount: u32) -> cards::HouseCostPlan {
        cards::HouseCostPlan {
            miser: false,
            cat_lover: None,
            spars: None,
            construction_discount: None,
            contractor_resource: None,
            expert_builder: Default::default(),
            designer: None,
            reed: cards::ReedCostPlan::Roofs {
                clay: amount,
                wood: 0,
            },
            frame: None,
        }
    }

    #[test]
    fn fr_cat_lover_applies_the_live_discount_separately_to_each_wooden_room() {
        use crate::farm::{Animal, AnimalPen, AnimalPlacement};

        let stock = goods(&[(Good::Wood, 7), (Good::Reed, 1), (Good::Sheep, 2)]);
        let mut game = cost_reduction_fixture(stock, &[CardId::CatLover, CardId::Ladder]);
        let stable = CellId::new(4, 2).unwrap();
        let actor = &mut game.state.players[0];
        actor.farm = actor
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![stable],
            })
            .unwrap()
            .0;
        actor.housing = [
            AnimalPen::House {},
            AnimalPen::UnfencedStable { cell: stable },
        ]
        .into_iter()
        .map(|pen| AnimalPlacement {
            pen,
            animal: Animal::Sheep,
            count: 1,
        })
        .collect();
        for (animals, discount) in [(0, 0), (1, 1), (2, 2), (3, 2), (4, 3), (6, 3), (7, 4)] {
            let mut projected = game.clone();
            projected.state.players[0]
                .inventory
                .insert(Good::Sheep, animals);
            assert_eq!(projected.cat_lover_limit(0, HouseMaterial::Wood), discount);
            assert_eq!(projected.cat_lover_limit(0, HouseMaterial::Clay), 0);
        }
        let plan = FarmPlan::Build {
            rooms: vec![CellId::new(2, 0).unwrap(), CellId::new(3, 0).unwrap()],
            stables: vec![],
        };
        let discounts = [
            cards::CatLoverDiscount {
                wood: 2,
                clay: 0,
                reed: 0,
                stone: 0,
            },
            cards::CatLoverDiscount {
                wood: 1,
                clay: 0,
                reed: 1,
                stone: 0,
            },
        ]
        .map(|discount| cards::RoomCostChoice::Ordinary.with_cat_lover_discount(discount));
        let mut cheated = game.clone();
        cheated.state.players[0].inventory.insert(Good::Sheep, 1);
        assert!(
            cheated
                .room_build_cost(0, &cheated.state.players[0].farm, discounts[0], None)
                .is_err()
        );
        start(&mut game, "build_rooms_or_stables");
        let command = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(
                    command,
                    Command::ChooseFarm { plan: actual, room_costs, .. }
                        if actual == &plan && room_costs.iter().copied().eq(discounts)
                )
            })
            .expect("both paid room discounts");
        game.apply("cat-lover-rooms", command).unwrap();
        finish(&mut game);
        assert_eq!(game.state.players[0].farm.room_count(), 4);
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Sheep, 2)]));
    }

    #[test]
    fn fr_miser_combines_with_cat_lover_for_one_board_room_and_a_stable() {
        let stock = goods(&[(Good::Wood, 6), (Good::Sheep, 1)]);
        let mut game = cost_reduction_fixture(stock, &[CardId::Miser, CardId::CatLover]);
        game.state.players[0].housing = vec![crate::farm::AnimalPlacement {
            pen: crate::farm::AnimalPen::House {},
            animal: crate::farm::Animal::Sheep,
            count: 1,
        }];
        let space = "build_rooms_or_stables";
        let room = CellId::new(2, 0).unwrap();
        let stable = CellId::new(4, 2).unwrap();
        let plan = FarmPlan::Build {
            rooms: vec![room],
            stables: vec![stable],
        };
        let two_rooms = FarmPlan::Build {
            rooms: vec![room, CellId::new(3, 0).unwrap()],
            stables: vec![],
        };
        let miser = cards::RoomCostChoice::Ordinary.with_miser();
        let discount = cards::RoomCostChoice::Ordinary
            .with_cat_lover_discount(cards::CatLoverDiscount {
                wood: 0,
                clay: 0,
                reed: 1,
                stone: 0,
            })
            .with_miser();
        let current_farm = &game.state.players[0].farm;
        let mut upgraded = current_farm.clone();
        for good in [Good::Clay, Good::Stone] {
            upgraded = upgraded
                .plan(FarmPlan::Renovate {
                    route: farm::RenovationRoute::NextMaterial,
                })
                .unwrap()
                .0;
            assert_eq!(
                game.room_build_cost(0, &upgraded, miser, None).unwrap(),
                goods(&[(good, 4), (Good::Reed, 1)])
            );
        }
        assert!(
            game.printed_farm_cost_choices(0, current_farm, plan.clone(), space)
                .iter()
                .any(|choice| choice.room_costs == [discount])
        );
        assert!(
            game.printed_farm_cost_choices(0, current_farm, plan.clone(), "day_laborer")
                .iter()
                .all(|choice| !choice
                    .room_costs
                    .iter()
                    .copied()
                    .any(cards::RoomCostChoice::uses_miser))
        );
        let grant = cards::GrantedAction::BuildRoomAtOrdinaryCost {
            forbidden_material: None,
        };
        assert!(
            game.room_build_cost(0, current_farm, miser, Some(&grant))
                .is_err()
        );
        assert!(
            game.quote_farm_cost(
                0,
                current_farm,
                &two_rooms,
                &[miser, miser],
                None,
                FarmCostContext::default(),
            )
            .is_err()
        );
        start(&mut game, space);
        let selected = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(
                    command,
                    Command::ChooseFarm { plan: actual, room_costs, .. }
                        if actual == &plan && room_costs == &[discount]
                )
            })
            .expect("one room plus one stable receiving two applicable discounts");
        game.apply("miser-and-cat-lover", selected).unwrap();
        finish(&mut game);
        assert_eq!(game.state.players[0].farm.room_count(), 3);
        assert!(game.state.players[0].farm.stables().contains(&stable));
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Sheep, 1)]));
    }

    #[test]
    fn fresco_painter_rewards_each_completed_building_reed_substitution() {
        let mut game = cost_reduction_fixture(
            goods(&[(Good::Wood, 10), (Good::Clay, 1), (Good::Stone, 3)]),
            &[CardId::FrescoPainter, CardId::ClayRoof],
        );
        start(&mut game, "build_rooms_or_stables");
        let command = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(command, Command::ChooseFarm {
                plan: FarmPlan::Build { rooms, stables }, room_costs, ..
            } if rooms.len() == 2 && stables.is_empty()
                && room_costs.iter().map(|cost| cost.fresco_replacements()).sum::<u32>() == 3)
            })
            .expect("one fresco-and-roof room plus one fully fresco room");
        game.apply("build-fresco-rooms", command).unwrap();
        assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
        finish(&mut game);
        assert_eq!(game.state.players[0].farm.room_count(), 4);
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 6)]));

        let mut renovation = cost_reduction_fixture(
            goods(&[(Good::Clay, 2), (Good::Stone, 1)]),
            &[CardId::FrescoPainter],
        );
        renovation
            .state
            .spaces
            .push(round_space("renovate_then_improvement"));
        start(&mut renovation, "renovate_then_improvement");
        let command = renovation
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(command, Command::ChooseFarm {
                plan: FarmPlan::Renovate { .. }, renovation_cost: Some(cost), ..
            } if cost.reed.fresco_replacements() == 1)
            })
            .expect("fresco renovation");
        renovation.apply("renovate-with-fresco", command).unwrap();
        finish(&mut renovation);
        assert_eq!(
            renovation.state.players[0].farm.material(),
            HouseMaterial::Clay
        );
        assert_eq!(
            renovation.state.players[0].inventory,
            goods(&[(Good::Food, 2)])
        );
    }

    #[test]
    fn mixed_house_paid_price_must_still_match_at_room_and_renovation_body() {
        for modified in [true, false] {
            for renovation in [false, true] {
                let stock = goods(&[(Good::Wood, 20), (Good::Clay, 20), (Good::Reed, 20)]);
                let mut game = cost_reduction_fixture(
                    stock.clone(),
                    &[CardId::FrameBuilder, CardId::Bricklayer],
                );
                let plan = if renovation {
                    game.state
                        .spaces
                        .push(round_space("renovate_then_improvement"));
                    FarmPlan::Renovate {
                        route: crate::farm::RenovationRoute::NextMaterial,
                    }
                } else {
                    game.state.players[0].farm = game.state.players[0]
                        .farm
                        .clone()
                        .plan(FarmPlan::Renovate {
                            route: crate::farm::RenovationRoute::NextMaterial,
                        })
                        .unwrap()
                        .0;
                    FarmPlan::Build {
                        rooms: vec![CellId::try_from(2).unwrap()],
                        stables: vec![],
                    }
                };
                start(
                    &mut game,
                    if renovation {
                        "renovate_then_improvement"
                    } else {
                        "build_rooms_or_stables"
                    },
                );
                let substitutions = cards::HouseCostPlan {
                    miser: false,
                    cat_lover: None,
                    spars: None,
                    designer: None,
                    construction_discount: None,
                    contractor_resource: None,
                    expert_builder: Default::default(),
                    reed: cards::ReedCostPlan::Ordinary,
                    frame: Some(cards::FrameMaterial::Clay),
                };
                let room_costs = if renovation {
                    vec![]
                } else {
                    vec![if modified {
                        cards::RoomCostChoice::Modified {
                            base_card: None,
                            substitutions,
                        }
                    } else {
                        cards::RoomCostChoice::Ordinary
                    }]
                };
                game.apply(
                    "select-house-price",
                    Command::ChooseFarm {
                        wood_substitution: None,
                        decline_hedge_keeper: false,
                        construction_payment: None,
                        wood_carver: None,
                        player: 0,
                        plan,
                        room_costs,
                        renovation_cost: (renovation && modified).then_some(substitutions),
                    },
                )
                .unwrap();
                for advance in 0..40 {
                    if game.state.pending.as_ref().unwrap().stage == Stage::FarmBody {
                        break;
                    }
                    game.apply(&format!("pay-house-price-{advance}"), Command::Advance)
                        .unwrap();
                }
                let pending = game.state.pending.as_ref().unwrap();
                assert_eq!(pending.stage, Stage::FarmBody);
                let FarmStep::Operation { fact, .. } =
                    pending.farm_steps[pending.farm_step_index].clone()
                else {
                    unreachable!()
                };
                let without_discount = cost_reduction_fixture(stock, &[CardId::FrameBuilder]);
                game.state.card_table = without_discount.state.card_table;
                let live_price = game
                    .quote_farm_cost(
                        0,
                        &game.state.players[0].farm,
                        &fact.plan,
                        &fact.room_costs,
                        fact.renovation_cost,
                        FarmCostContext {
                            wood_substitution: None,
                            decline_hedge_keeper: false,
                            grant: None,
                            work_turn: None,
                        },
                    )
                    .unwrap();
                assert!(
                    live_price.get(&Good::Clay).copied().unwrap_or(0)
                        > fact.cost.get(&Good::Clay).copied().unwrap_or(0)
                );
                let before = game.clone();
                assert!(
                    game.apply("stale-paid-house-price", Command::Advance)
                        .is_err(),
                    "modified={modified}, renovation={renovation}"
                );
                assert_eq!(game, before);
            }
        }
    }

    #[test]
    fn clay_roof_renovation_candidates_and_saved_actual_payment_use_clay() {
        for (route, owned, stock, expected) in [
            (
                crate::farm::RenovationRoute::NextMaterial,
                vec![CardId::Renovator, CardId::ClayRoof],
                goods(&[(Good::Clay, 1)]),
                goods(&[(Good::Clay, 1)]),
            ),
            (
                crate::farm::RenovationRoute::DirectToStone,
                vec![CardId::Conservator, CardId::ClayRoof, CardId::Thatcher],
                goods(&[(Good::Stone, 2), (Good::Clay, 1)]),
                goods(&[(Good::Stone, 2), (Good::Clay, 1)]),
            ),
        ] {
            let mut game = cost_reduction_fixture(stock.clone(), &owned);
            game.state.round = game
                .scheduled_space_round("renovate_then_improvement")
                .unwrap();
            game.state
                .spaces
                .push(round_space("renovate_then_improvement"));
            let plan = FarmPlan::Renovate { route };
            let selected = Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                player: 0,
                plan: plan.clone(),
                room_costs: vec![],
                renovation_cost: Some(clay_roof_substitution(1)),
            };
            assert!(
                game.has_farm_action(0, "renovate_then_improvement"),
                "substitution makes the placement affordable"
            );
            start(&mut game, "renovate_then_improvement");
            assert!(game.legal_actions().contains(&selected));
            let receipt = game.apply("clay-roof-renovate", selected.clone()).unwrap();
            assert_eq!(game.apply("clay-roof-renovate", selected).unwrap(), receipt);
            let mut restored: Game =
                serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
            fn finish_renovation(game: &mut Game) -> Vec<TraceEntry> {
                let mut events = Vec::new();
                for i in 0..100 {
                    if game.state.pending.is_none() {
                        return events;
                    }
                    let command = if game
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|p| p.stage == Stage::ActionChoice)
                    {
                        Command::FinishAction { player: 0 }
                    } else {
                        Command::Advance
                    };
                    let mut restored: Game =
                        serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
                    let id = format!("roof-reno-finish-{i}");
                    let result = game.apply(&id, command.clone()).unwrap();
                    assert_eq!(restored.apply(&id, command.clone()).unwrap(), result);
                    assert_eq!(&restored, game);
                    let completed = restored.clone();
                    assert_eq!(restored.apply(&id, command).unwrap(), result);
                    assert_eq!(restored, completed);
                    events.extend(result.events);
                }
                panic!("renovation continuation");
            }
            let events = finish_renovation(&mut game);
            assert_eq!(events, finish_renovation(&mut restored));
            assert_eq!(game, restored);
            let fact = events
                .iter()
                .find(|e| e.stage == Stage::PaymentBody)
                .unwrap()
                .farm
                .as_ref()
                .unwrap();
            assert_eq!(fact.renovation_cost, Some(clay_roof_substitution(1)));
            assert_eq!(fact.cost, expected);
            assert!(game.state.players[0].inventory.is_empty());
            game.apply("clay-roof-reno-undo", Command::Undo { player: 0 })
                .unwrap();
            assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Wood);
            assert_eq!(game.state.players[0].inventory, stock);
        }
    }

    #[test]
    fn clay_roof_room_choices_preserve_mixed_bases_and_payment_facts() {
        let stock = goods(&[
            (Good::Wood, 6),
            (Good::Stone, 1),
            (Good::Clay, 3),
            (Good::Reed, 1),
        ]);
        let mut game = cost_reduction_fixture(
            stock.clone(),
            &[CardId::Carpenter, CardId::Axe, CardId::ClayRoof],
        );
        let plan = FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()],
            stables: vec![],
        };
        let choices = vec![
            cards::RoomCostChoice::Modified {
                base_card: Some(CardId::Carpenter),
                substitutions: clay_roof_substitution(1),
            },
            cards::RoomCostChoice::Modified {
                base_card: Some(CardId::Axe),
                substitutions: clay_roof_substitution(2),
            },
        ];
        // Axe itself costs Wood1+Stone1 at activation; the fixture models only earned operation stock.
        game.state.players[0].inventory =
            goods(&[(Good::Wood, 5), (Good::Clay, 3), (Good::Reed, 1)]);
        let before = game.state.players[0].inventory.clone();
        start(&mut game, "build_rooms_or_stables");
        let command = Command::ChooseFarm {
            decline_hedge_keeper: false,
            construction_payment: None,
            wood_substitution: None,
            wood_carver: None,
            player: 0,
            plan: plan.clone(),
            room_costs: choices.clone(),
            renovation_cost: None,
        };
        assert!(
            game.farm_cost_choices(0, &game.state.players[0].farm, plan, None)
                .iter()
                .any(|candidate| candidate.room_costs == choices)
        );
        game.apply("mixed-clay-roof", command).unwrap();
        let events = finish(&mut game);
        assert_eq!(game.state.players[0].farm.room_count(), 4);
        assert!(game.state.players[0].inventory.is_empty());
        let facts: Vec<_> = events
            .iter()
            .filter(|e| e.stage == Stage::PaymentBody)
            .map(|e| e.farm.as_ref().unwrap())
            .collect();
        assert_eq!(facts.len(), 2);
        assert_eq!(
            facts[0].cost,
            goods(&[(Good::Wood, 3), (Good::Clay, 1), (Good::Reed, 1)])
        );
        assert_eq!(facts[1].cost, goods(&[(Good::Wood, 2), (Good::Clay, 2)]));
        assert_eq!(facts[0].room_costs, choices[..1]);
        assert_eq!(facts[1].room_costs, choices[1..]);
        let aggregate = events
            .iter()
            .find(|e| {
                e.boundary == Some(Boundary::After)
                    && e.operation
                        .as_ref()
                        .is_some_and(|o| o.target == "house-extend")
            })
            .unwrap()
            .farm
            .as_ref()
            .unwrap();
        assert_eq!(aggregate.room_costs, choices);
        assert_eq!(aggregate.renovation_cost, None);
        game.apply("mixed-clay-roof-undo", Command::Undo { player: 0 })
            .unwrap();
        assert_eq!(game.state.players[0].inventory, before);
    }

    #[test]
    fn clay_roof_invalid_source_scope_and_lost_payment_ownership_are_atomic() {
        let mut game = cost_reduction_fixture(
            goods(&[(Good::Wood, 5), (Good::Clay, 2)]),
            &[CardId::Carpenter, CardId::ClayRoof],
        );
        start(&mut game, "build_rooms_or_stables");
        let plan = FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap()],
            stables: vec![],
        };
        let valid = cards::RoomCostChoice::Modified {
            base_card: None,
            substitutions: clay_roof_substitution(2),
        };
        for (choice, renovation_cost) in [
            (valid, Some(clay_roof_substitution(1))),
            (
                cards::RoomCostChoice::Modified {
                    base_card: None,
                    substitutions: clay_roof_substitution(0),
                },
                None,
            ),
        ] {
            let before = game.clone();
            assert!(
                game.apply(
                    "bad-roof-choice",
                    Command::ChooseFarm {
                        decline_hedge_keeper: false,
                        construction_payment: None,
                        wood_substitution: None,
                        wood_carver: None,
                        player: 0,
                        plan: plan.clone(),
                        room_costs: vec![choice],
                        renovation_cost
                    }
                )
                .is_err()
            );
            assert_eq!(game, before);
        }
        game.state.pending.as_mut().unwrap().granted_action =
            Some(cards::GrantedAction::BuildRoom {
                cost: Inventory::new(),
                forbidden_material: None,
            });
        let before = game.clone();
        assert!(
            game.apply(
                "free-roof-choice",
                Command::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    player: 0,
                    plan: plan.clone(),
                    room_costs: vec![valid],
                    renovation_cost: None
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        assert!(
            game.granted_farm_choices(
                0,
                &cards::GrantedAction::BuildRoom {
                    cost: Inventory::new(),
                    forbidden_material: None
                }
            )
            .iter()
            .all(
                |choice| choice.room_costs == [cards::RoomCostChoice::Ordinary]
                    && choice.renovation_cost.is_none()
            )
        );
        game.state.pending.as_mut().unwrap().granted_action = None;
        game.apply(
            "valid-roof-choice",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                player: 0,
                plan,
                room_costs: vec![valid],
                renovation_cost: None,
            },
        )
        .unwrap();
        for i in 0..20 {
            if game.state.pending.as_ref().unwrap().stage == Stage::PaymentBody {
                break;
            }
            game.apply(&format!("roof-before-{i}"), Command::Advance)
                .unwrap();
        }
        let mut lost_at_payment = game.clone();
        lost_at_payment.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
        let before = lost_at_payment.clone();
        assert!(
            lost_at_payment
                .apply("lost-roof-source", Command::Advance)
                .is_err()
        );
        assert_eq!(lost_at_payment, before);
        for i in 0..20 {
            if game.state.pending.as_ref().unwrap().stage == Stage::FarmBody {
                break;
            }
            game.apply(&format!("roof-paid-{i}"), Command::Advance)
                .unwrap();
        }
        game.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
        let before = game.clone();
        assert!(
            game.apply("lost-roof-at-farm-body", Command::Advance)
                .is_err()
        );
        assert_eq!(game, before);
    }

    #[test]
    fn conservator_choices_require_permission_and_quote_destination_reductions() {
        let next = FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::NextMaterial,
        };
        let direct = FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::DirectToStone,
        };
        let stock = goods(&[(Good::Clay, 2), (Good::Stone, 2), (Good::Reed, 1)]);
        let mut without = cost_reduction_fixture(stock.clone(), &[]);
        without
            .state
            .spaces
            .push(round_space("renovate_then_improvement"));
        assert!(
            without
                .farm_choices(0, "renovate_then_improvement")
                .iter()
                .any(|c| c.plan == next)
        );
        assert!(
            !without
                .farm_choices(0, "renovate_then_improvement")
                .iter()
                .any(|c| c.plan == direct)
        );
        assert!(
            without
                .quote_farm_cost(
                    0,
                    &without.state.players[0].farm,
                    &direct,
                    &[],
                    None,
                    FarmCostContext::default()
                )
                .is_err()
        );
        let with = cost_reduction_fixture(stock, &[CardId::Conservator]);
        let choices = with.farm_choices(0, "renovate_then_improvement");
        assert!(choices.iter().any(|c| c.plan == next));
        assert!(choices.iter().any(|c| c.plan == direct));
        assert!(
            !with
                .farm_choices(0, "build_rooms_or_stables")
                .iter()
                .any(|c| c.plan == direct)
        );
        assert_eq!(
            with.quote_farm_cost(
                0,
                &with.state.players[0].farm,
                &direct,
                &[],
                None,
                FarmCostContext::default()
            )
            .unwrap(),
            goods(&[(Good::Stone, 2), (Good::Reed, 1)])
        );
        for (owned, expected) in [
            (
                vec![CardId::Conservator, CardId::Stonecutter],
                goods(&[(Good::Stone, 1), (Good::Reed, 1)]),
            ),
            (
                vec![CardId::Conservator, CardId::Renovator, CardId::Thatcher],
                Inventory::new(),
            ),
        ] {
            let game = cost_reduction_fixture(Inventory::new(), &owned);
            assert_eq!(
                game.quote_farm_cost(
                    0,
                    &game.state.players[0].farm,
                    &direct,
                    &[],
                    None,
                    FarmCostContext::default()
                )
                .unwrap(),
                expected
            );
        }
        let no_stone = cost_reduction_fixture(
            goods(&[(Good::Clay, 2), (Good::Reed, 1)]),
            &[CardId::Conservator],
        );
        assert!(
            !no_stone
                .farm_choices(0, "renovate_then_improvement")
                .iter()
                .any(|c| c.plan == direct)
        );
    }

    #[test]
    fn delta_expert_builder_and_pi_pitchfork_fund_different_parts_of_one_room() {
        let mut game = cost_reduction_fixture(
            goods(&[(Good::Wood, 3), (Good::Stone, 1)]),
            &[CardId::ExpertBuilder, CardId::Pitchfork],
        );
        let source = game
            .state
            .card_table
            .rule_source(0, CardId::ExpertBuilder)
            .unwrap();
        game.state
            .card_animal_states
            .push(crate::card_animals::CardAnimalState {
                source,
                holding: crate::card_animals::CardAnimalHolding::StoredGoods {
                    goods: goods(&[(Good::Wood, 2), (Good::Reed, 1)]),
                },
            });
        game.state.players[0].inventory.remove(&Good::Stone);
        for space in &mut game.state.spaces {
            space.accumulation.remove(&Good::Reed);
            if space.id == "reed_bank" {
                space.accumulation.insert(Good::Reed, 2);
            }
        }
        start(&mut game, "build_rooms_or_stables");
        let selected = cards::RoomCostChoice::Ordinary.with_expert_builder(
            expert_builder::ExpertBuilderMaterials {
                wood: 2,
                reed: 1,
                ..Default::default()
            },
        );
        let choice = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(
                    command,
                    Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, room_costs, .. }
                        if rooms.len() == 1 && stables.is_empty() && room_costs == &[selected]
                )
            })
            .expect("room can use both the stored and the board Reed");
        game.apply("mixed-farm-payment", choice).unwrap();
        crate::e_crop_tests::drive(&mut game, |g| {
            g.state.lifecycle.is_empty()
                && g.state
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.stage == Stage::PaymentBody)
        });
        let board_payment = Command::PayPitchforkReed {
            player: 0,
            piles: BTreeMap::from([("reed_bank".into(), 1)]),
        };
        assert_eq!(game.legal_actions(), vec![board_payment.clone()]);
        game.apply("mixed-board-reed", board_payment).unwrap();
        crate::e_crop_tests::drive(&mut game, |g| g.timing_observation().is_some());
        assert_eq!(game.state.players[0].farm.room_count(), 3);
        assert!(game.state.players[0].inventory.is_empty());
        assert!(game.expert_builder_balance(0).is_empty());
        assert_eq!(
            game.state
                .spaces
                .iter()
                .find(|space| space.id == "reed_bank")
                .unwrap()
                .accumulation,
            goods(&[(Good::Reed, 1)])
        );
    }

    #[test]
    fn pi_pitchfork_pays_room_and_renovation_reed_without_an_action_receipt() {
        for (renovate, fraudster) in [(false, false), (true, false), (false, true)] {
            let mut cards = vec![CardId::Pitchfork];
            if fraudster {
                cards.push(CardId::GoodsFraudster);
            }
            let mut game =
                cost_reduction_fixture(goods(&[(Good::Wood, 5), (Good::Stone, 1)]), &cards);
            let stored = game.state.card_table.rule_source(0, CardId::GoodsFraudster);
            if let Some(source) = stored {
                game.state
                    .card_animal_states
                    .push(crate::card_animals::CardAnimalState {
                        source,
                        holding: crate::card_animals::CardAnimalHolding::StoredGoods {
                            goods: goods(&[(Good::Reed, 2)]),
                        },
                    });
            }
            game.state.players[0].inventory = if renovate {
                goods(&[(Good::Clay, 2), (Good::Reed, 1)])
            } else {
                goods(&[(Good::Wood, 5)])
            };
            let space = if renovate {
                "renovate_then_improvement"
            } else {
                "build_rooms_or_stables"
            };
            if renovate {
                crate::set_current_round_space_for_test(&mut game, space);
            }
            for space in &mut game.state.spaces {
                space.accumulation.remove(&Good::Reed);
                if ["reed_bank", "forest", "grain_seeds"].contains(&space.id.as_str()) {
                    space.accumulation.insert(Good::Reed, 1);
                }
            }
            start(&mut game, space);
            let choose = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm {plan, ..} if
                if renovate { matches!(plan, FarmPlan::Renovate { .. }) } else { matches!(plan, FarmPlan::Build { rooms, stables } if rooms.len()==1 && stables.is_empty()) })).expect("board reed makes this project affordable");
            game.apply("farm", choose).unwrap();
            while game.state.pending.as_ref().unwrap().stage != Stage::PaymentBody
                || !game.state.lifecycle.is_empty()
            {
                let step = game.recommend().unwrap();
                game.apply(&format!("open-{}", game.ledger.len()), step)
                    .unwrap();
            }
            let choices = game.legal_actions();
            assert_eq!(choices.contains(&Command::Advance), renovate || fraudster);
            assert!(!choices.iter().any(|c|matches!(c,Command::PayPitchforkReed{piles,..} if piles.contains_key("grain_seeds"))));
            let draw = if renovate || fraudster {
                BTreeMap::from([("forest".into(), 1)])
            } else {
                BTreeMap::from([("forest".into(), 1), ("reed_bank".into(), 1)])
            };
            let chosen = Command::PayPitchforkReed {
                player: 0,
                piles: draw.clone(),
            };
            assert!(choices.contains(&chosen));
            let mut resumed: Game =
                serde_json::from_slice(&serde_json::to_vec(&game).unwrap()).unwrap();
            let before = resumed.clone();
            assert!(
                resumed
                    .apply(
                        "invalid",
                        Command::PayPitchforkReed {
                            player: 0,
                            piles: BTreeMap::from([("grain_seeds".into(), 1)])
                        }
                    )
                    .is_err()
            );
            assert_eq!(resumed, before);
            let paid = resumed.apply("pay", chosen.clone()).unwrap();
            assert_eq!(resumed.apply("pay", chosen).unwrap(), paid);
            let body = paid
                .events
                .iter()
                .find(|e| e.stage == Stage::PaymentBody)
                .unwrap();
            let fact = body.farm.as_ref().unwrap();
            assert_eq!(fact.pitchfork_reed, draw);
            assert_eq!(
                fact.cost.get(&Good::Reed).copied(),
                Some(if renovate { 1 } else { 2 })
            );
            assert_eq!(
                resumed.state.players[0]
                    .inventory
                    .get(&Good::Reed)
                    .copied()
                    .unwrap_or(0),
                u32::from(renovate)
            );
            if let Some(source) = stored {
                assert_eq!(
                    resumed.stored_materials(source),
                    Some(&goods(&[(Good::Reed, 1)]))
                );
            }
            assert!(draw.keys().all(|id| {
                !resumed
                    .state
                    .spaces
                    .iter()
                    .find(|space| space.id == *id)
                    .unwrap()
                    .accumulation
                    .contains_key(&Good::Reed)
            }));
            finish(&mut resumed);
            if renovate {
                assert_eq!(
                    resumed.state.players[0].farm.material(),
                    HouseMaterial::Clay
                );
            } else {
                assert_eq!(resumed.state.players[0].farm.room_count(), 3);
            }
            assert!(
                !resumed
                    .state
                    .trace
                    .iter()
                    .any(|e| matches!(e.stage, Stage::GoodsTakeBody | Stage::GoodsReceiveBody))
            );
        }
    }

    #[test]
    fn pi_spars_scores_each_completed_room_or_renovation_and_only_waives_required_reed() {
        use cards::SparsReed;
        let select = |waiver| cards::HouseCostPlan {
            miser: false,
            cat_lover: None,
            spars: Some(waiver),
            expert_builder: Default::default(),
            reed: cards::ReedCostPlan::Ordinary,
            frame: None,
            construction_discount: None,
            contractor_resource: None,
            designer: None,
        };
        let space = "build_rooms_or_stables";
        let mut game = cost_reduction_fixture(
            goods(&[(Good::Wood, 10), (Good::Reed, 1)]),
            &[CardId::Spars],
        );
        start(&mut game, space);
        let command = Command::ChooseFarm {
            player: 0,
            plan: FarmPlan::Build {
                rooms: vec![CellId::new(2, 0).unwrap(), CellId::new(2, 1).unwrap()],
                stables: vec![],
            },
            room_costs: [SparsReed::One, SparsReed::Two]
                .map(|w| cards::RoomCostChoice::Modified {
                    base_card: None,
                    substitutions: select(w),
                })
                .to_vec(),
            renovation_cost: None,
            wood_substitution: None,
            wood_carver: None,
            decline_hedge_keeper: false,
            construction_payment: None,
        };
        game.apply("build", command).unwrap();
        finish(&mut game);
        assert_eq!(game.state.players[0].farm.room_count(), 4);
        assert!(game.state.players[0].inventory.is_empty());
        assert_eq!(game.calculate_outcome().scores[0].cards, -2);

        let space = "renovate_then_improvement";
        let mut game = cost_reduction_fixture(goods(&[(Good::Clay, 2)]), &[CardId::Spars]);
        crate::set_current_round_space_for_test(&mut game, space);
        start(&mut game, space);
        let command = |w| Command::ChooseFarm {
            player: 0,
            plan: FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            },
            room_costs: vec![],
            renovation_cost: Some(select(w)),
            wood_substitution: None,
            wood_carver: None,
            decline_hedge_keeper: false,
            construction_payment: None,
        };
        assert!(!game.legal_actions().contains(&command(SparsReed::Two)));
        assert!(game.legal_actions().contains(&command(SparsReed::One)));
        game.apply("renovate", command(SparsReed::One)).unwrap();
        finish(&mut game);
        assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
        assert_eq!(game.calculate_outcome().scores[0].cards, -1);
        let mut no_reed = select(SparsReed::One);
        no_reed.reed = cards::ReedCostPlan::Collector;
        assert!(
            cards::quote_renovation_cost(
                goods(&[(Good::Clay, 2), (Good::Reed, 1)]),
                HouseMaterial::Clay,
                Some(no_reed),
                &[CardId::Spars, CardId::BrushwoodCollector]
            )
            .is_err()
        );
    }

    #[test]
    fn pi_altruist_last_reverse_renovation_pays_per_room_and_triggers_home_garden() {
        use crate::farm::RenovationRoute;
        let space = "renovate_then_improvement";
        let mut game = cost_reduction_fixture(
            goods(&[(Good::Wood, 3), (Good::Reed, 1)]),
            &[CardId::Altruist, CardId::HomeGarden],
        );
        let stone = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![CellId::new(2, 0).unwrap()],
                stables: vec![],
            })
            .unwrap()
            .0
            .plan(FarmPlan::Renovate {
                route: RenovationRoute::DirectToStone,
            })
            .unwrap()
            .0;
        game.state.players[0].farm = stone.clone();
        let source = game
            .state
            .card_table
            .rule_source(0, CardId::Altruist)
            .unwrap();
        game.record_source_use(source.use_key(), None).unwrap();
        game.state.spaces.push(round_space(space));
        start(&mut game, space);
        let plan = FarmPlan::Renovate {
            route: RenovationRoute::StoneToWood,
        };
        let command = game.legal_actions().into_iter().find(|cmd|
            matches!(cmd, Command::ChooseFarm { plan: selected, .. } if selected == &plan)
        ).expect("last available renovation");
        game.apply("reverse", command).unwrap();
        for step in 0..100 {
            if game
                .legal_actions()
                .contains(&Command::FinishAction { player: 0 })
            {
                break;
            }
            let command = game.recommend().unwrap();
            game.apply(&format!("reverse-{step}"), command).unwrap();
        }
        assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Wood);
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Clay, 3)]));
        assert_eq!(game.calculate_outcome().scores[0].cards, 9);
        assert_eq!(
            game.state
                .card_table
                .reservations()
                .filter(|r| r.source == CardId::HomeGarden)
                .count(),
            3
        );
        assert_eq!(game.source_uses(source.use_key()), 2);
        let mut restored: Game =
            serde_json::from_slice(&serde_json::to_vec(&game).unwrap()).unwrap();
        restored.state.players[0].farm = stone;
        assert!(!restored.simple_farm_plans(0).contains(&plan));
        assert!(restored.validate_renovation_permission(0, &plan).is_err());
    }

    #[test]
    fn conservator_normal_action_is_one_paid_wood_to_stone_operation() {
        let mut game = cost_reduction_fixture(
            goods(&[(Good::Clay, 2), (Good::Stone, 2), (Good::Reed, 1)]),
            &[
                CardId::Conservator,
                CardId::ClayHutBuilder,
                CardId::Manservant,
            ],
        );
        game.state
            .spaces
            .push(round_space("renovate_then_improvement"));
        start(&mut game, "renovate_then_improvement");
        let plan = FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::DirectToStone,
        };
        let selected = Command::ChooseFarm {
            decline_hedge_keeper: false,
            construction_payment: None,
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan: plan.clone(),
            room_costs: vec![],
        };
        assert!(game.legal_actions().contains(&selected));
        let transition = game.apply("direct-renovate", selected).unwrap();
        let mut events = transition.events;
        for i in 0..100 {
            if game
                .legal_actions()
                .contains(&Command::FinishAction { player: 0 })
            {
                break;
            }
            let command = game.recommend().expect("direct renovation continuation");
            events.extend(
                game.apply(&format!("direct-after-{i}"), command)
                    .unwrap()
                    .events,
            );
        }
        assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Stone);
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Clay, 2)]));
        assert!(
            game.state
                .card_table
                .reservations()
                .any(|r| r.source == CardId::ClayHutBuilder)
        );
        assert!(
            game.state
                .card_table
                .reservations()
                .any(|r| r.source == CardId::Manservant)
        );
        let afters: Vec<_> = events
            .iter()
            .filter(|e| {
                e.operation
                    .as_ref()
                    .is_some_and(|op| op.target == "house-renovate")
                    && e.boundary == Some(Boundary::After)
            })
            .collect();
        assert_eq!(afters.len(), 1);
        let result = afters[0].farm.as_ref().unwrap().result.as_ref().unwrap();
        assert_eq!(result.before.material(), HouseMaterial::Wood);
        assert_eq!(result.after.material(), HouseMaterial::Stone);
        assert_eq!(afters[0].farm.as_ref().unwrap().plan, plan);
        assert_eq!(
            afters[0].farm.as_ref().unwrap().cost,
            goods(&[(Good::Stone, 2), (Good::Reed, 1)])
        );
    }

    #[test]
    fn conservator_permission_is_checked_again_at_actual_payment() {
        let mut game = cost_reduction_fixture(
            goods(&[(Good::Stone, 2), (Good::Reed, 1)]),
            &[CardId::Conservator],
        );
        game.state
            .spaces
            .push(round_space("renovate_then_improvement"));
        start(&mut game, "renovate_then_improvement");
        game.apply(
            "direct-plan",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                player: 0,
                plan: FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::DirectToStone,
                },
                room_costs: vec![],
            },
        )
        .unwrap();
        for i in 0..20 {
            if game.state.pending.as_ref().unwrap().stage == Stage::PaymentBody {
                break;
            }
            game.apply(&format!("payment-before-{i}"), Command::Advance)
                .unwrap();
        }
        game.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
        let unchanged = game.clone();
        assert!(game.apply("lost-conservator", Command::Advance).is_err());
        assert_eq!(game, unchanged);
    }

    #[test]
    fn conservator_permission_is_checked_again_at_farm_body() {
        for free in [false, true] {
            let owned = if free {
                vec![CardId::Conservator, CardId::Renovator, CardId::Thatcher]
            } else {
                vec![CardId::Conservator]
            };
            let mut game =
                cost_reduction_fixture(goods(&[(Good::Stone, 2), (Good::Reed, 1)]), &owned);
            game.state
                .spaces
                .push(round_space("renovate_then_improvement"));
            start(&mut game, "renovate_then_improvement");
            game.apply(
                "body-plan",
                Command::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    renovation_cost: None,
                    player: 0,
                    plan: FarmPlan::Renovate {
                        route: crate::farm::RenovationRoute::DirectToStone,
                    },
                    room_costs: vec![],
                },
            )
            .unwrap();
            assert_eq!(
                game.state
                    .pending
                    .as_ref()
                    .unwrap()
                    .farm_steps
                    .iter()
                    .any(|step| {
                        matches!(
                            step,
                            FarmStep::Operation {
                                payment: Some(_),
                                ..
                            }
                        )
                    }),
                !free
            );
            for i in 0..20 {
                if game.state.pending.as_ref().unwrap().stage == Stage::FarmBody {
                    break;
                }
                game.apply(&format!("farm-before-{i}"), Command::Advance)
                    .unwrap();
            }
            assert_eq!(game.state.pending.as_ref().unwrap().stage, Stage::FarmBody);
            assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Wood);
            game.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
            let unchanged = game.clone();
            assert!(
                game.apply("lost-permission-at-body", Command::Advance)
                    .is_err()
            );
            assert_eq!(game, unchanged);
        }
    }

    #[test]
    fn fence_contracts_hedge_keeper_four_fences_cost_one_and_requires_a_first_piece() {
        let hedge = CardId::try_from(101175).unwrap();
        let mut game = cost_reduction_fixture(goods(&[(Good::Wood, 1)]), &[hedge]);
        let plan = FarmPlan::Fence {
            edges: CellId::new(4, 2)
                .unwrap()
                .edges()
                .into_iter()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        };
        assert!(game.has_farm_action(0, "fences"));
        assert!(
            game.farm_choices(0, "fences")
                .iter()
                .any(|choice| choice.plan == plan)
        );
        assert_eq!(
            game.quote_farm_cost(
                0,
                &game.state.players[0].farm,
                &plan,
                &[],
                None,
                FarmCostContext {
                    decline_hedge_keeper: false,
                    wood_substitution: None,
                    grant: None,
                    work_turn: None
                }
            )
            .unwrap(),
            goods(&[(Good::Wood, 1)])
        );
        game.state.players[0].inventory.clear();
        assert!(!game.has_farm_action(0, "fences"));
        assert!(game.farm_choices(0, "fences").is_empty());
    }

    #[test]
    fn pi_master_carpenter_encloses_one_room_and_a_real_pasture_with_seven_fences() {
        let mut game = fixture("fences", goods(&[(Good::Wood, 7)]));
        let carpenter = CardId::MasterCarpenter;
        game.state.card_table =
            CardTable::new([vec![carpenter], vec![], vec![], vec![], vec![]]).unwrap();
        activate(&mut game, carpenter);
        let room = CellId::new(0, 0).unwrap();
        let neighbor = CellId::new(1, 0).unwrap();
        let pasture = CellId::new(0, 1).unwrap();
        let plan = |cells: &[CellId]| FarmPlan::Fence {
            edges: cells
                .iter()
                .flat_map(|cell| cell.edges())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect(),
        };
        assert!(
            game.plan_farm_with_crops(
                0,
                &game.state.players[0].farm,
                &plan(&[room, neighbor]),
                None
            )
            .is_err()
        );
        start(&mut game, "fences");
        let mixed = plan(&[room, pasture]);
        let command = game
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command, Command::ChooseFarm {plan, ..} if *plan == mixed))
            .expect("combined room and pasture");
        game.apply("enclose-room-and-pasture", command).unwrap();
        finish(&mut game);
        let farm = &game.state.players[0].farm;
        assert_eq!(farm.used_fence_pieces(), 7);
        assert_eq!(farm.fenced_room_count(), 1);
        assert_eq!(farm.pastures().len(), 1);
        assert_eq!(farm.pastures()[0].cells, [pasture].into());
        assert_eq!(farm.score(&Inventory::new()).pastures, 1);
        assert_eq!(game.vacant_family_rooms(0), 1);
        assert!(game.state.players[0].inventory.is_empty());
        let next_room = FarmPlan::Fence {
            edges: neighbor
                .edges()
                .into_iter()
                .filter(|edge| !farm.fences().contains(edge))
                .collect(),
        };
        assert!(
            game.plan_farm_with_crops(0, farm, &next_room, None)
                .is_err()
        );
        let mut next_game: Game =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        next_game.state.round += 1;
        let (after, cost, _) = next_game
            .plan_farm_with_crops(0, farm, &next_room, None)
            .unwrap();
        assert_eq!(cost, goods(&[(Good::Wood, 3)]));
        assert_eq!(after.fenced_room_count(), 2);
        assert_eq!(after.pastures(), farm.pastures());
    }

    fn mini_pasture_grant() -> cards::GrantedAction {
        serde_json::from_value(serde_json::json!({"kind":"fence_single_space"})).unwrap()
    }

    #[test]
    fn fence_dealer_pairs_the_paid_prefix_after_concessions_and_caps_construction() {
        let active = [CardId::FenceDealer, CardId::Sawhorse, CardId::HedgeKeeper];
        let mut game = fixture("fences", goods(&[(Good::Wood, 5)]));
        game.state.card_table =
            CardTable::new([active.to_vec(), vec![], vec![], vec![], vec![]]).unwrap();
        for card in active {
            activate(&mut game, card);
        }
        game.state.players[0].inventory = goods(&[(Good::Wood, 1)]);
        let cell = CellId::new(2, 1).unwrap();
        let plan = FarmPlan::Fence {
            edges: cell.edges().to_vec(),
        };
        let (quotation, bonus) = game
            .fence_payment(0, &game.state.players[0].farm, &plan, None, None, false)
            .unwrap();
        assert_eq!(quotation.cost, goods(&[(Good::Wood, 1)]));
        assert_eq!(quotation.free_additional_used, 1);
        assert_eq!(bonus, Some(CardId::HedgeKeeper));
        start(&mut game, "fences");
        let build = Command::ChooseFarm {
            player: 0,
            plan,
            room_costs: vec![],
            construction_payment: None,
            renovation_cost: None,
            wood_carver: None,
            wood_substitution: None,
            decline_hedge_keeper: false,
        };
        assert!(game.legal_actions().iter().any(|command| {
            matches!(command, Command::ChooseFarm { plan: FarmPlan::Fence { edges }, .. } if edges.len() == 4)
        }));
        game.apply("paired-fences", build).unwrap();
        let events = finish(&mut game);
        assert_eq!(game.state.players[0].farm.fences().len(), 4);
        assert!(game.state.players[0].inventory.is_empty());
        assert!(events.iter().any(|event| {
            event.stage == Stage::PaymentBody
                && event
                    .farm
                    .as_ref()
                    .is_some_and(|fact| fact.cost == goods(&[(Good::Wood, 1)]))
        }));

        let grid = [(2, 1), (3, 1), (2, 2), (3, 2)];
        let edges = grid
            .into_iter()
            .flat_map(|(x, y)| CellId::new(x, y).unwrap().edges())
            .collect::<BTreeSet<_>>();
        assert_eq!(edges.len(), 12);
        let farm = Farm::new()
            .plan(FarmPlan::Fence {
                edges: edges.iter().copied().collect(),
            })
            .unwrap()
            .0;
        game.state.players[0].farm = farm;
        let extra = CellId::new(4, 2)
            .unwrap()
            .edges()
            .into_iter()
            .filter(|edge| !edges.contains(edge))
            .collect();
        let candidate = FarmPlan::Fence { edges: extra };
        assert!(game.state.players[0].farm.plan(candidate.clone()).is_ok());
        assert_eq!(game.available_fence_pieces(0, None), 3);
        assert_eq!(game.available_fence_builds(0, None), 0);
        assert!(
            game.fence_payment(
                0,
                &game.state.players[0].farm,
                &candidate,
                None,
                None,
                false
            )
            .is_err()
        );
        assert_eq!(
            z_animal_fences::FarmCardMovement::PlaceHopsField { cell, fences: 3 }.payment(true),
            goods(&[(Good::Wood, 2)])
        );
    }

    #[test]
    fn fence_contracts_mini_pasture_is_free_and_combines_bonus_in_one_plan() {
        let action = mini_pasture_grant();
        let single = FarmPlan::Fence {
            edges: CellId::new(4, 2)
                .unwrap()
                .edges()
                .into_iter()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        };
        let game = fixture("fences", Inventory::new());
        assert!(
            game.granted_farm_choices(0, &action)
                .iter()
                .any(|choice| choice.plan == single)
        );
        let edges: BTreeSet<_> = [CellId::new(4, 2).unwrap(), CellId::new(3, 2).unwrap()]
            .into_iter()
            .flat_map(|cell| cell.edges())
            .collect();
        assert_eq!(edges.len(), 7);
        let combined = FarmPlan::Fence {
            edges: edges.into_iter().collect(),
        };
        assert!(
            !game
                .granted_farm_choices(0, &action)
                .iter()
                .any(|choice| choice.plan == combined)
        );
        let game = cost_reduction_fixture(Inventory::new(), &[CardId::try_from(101175).unwrap()]);
        assert!(
            game.granted_farm_choices(0, &action)
                .iter()
                .any(|choice| choice.plan == combined)
        );
    }

    #[test]
    fn fence_contracts_mini_requires_unfenced_single_space_but_allows_stable() {
        let action = mini_pasture_grant();
        let cell = CellId::new(4, 2).unwrap();
        let mut game = fixture("fences", Inventory::new());
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![cell],
            })
            .unwrap()
            .0;
        let plan = FarmPlan::Fence {
            edges: cell
                .edges()
                .into_iter()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        };
        assert!(
            game.granted_farm_choices(0, &action)
                .iter()
                .any(|choice| choice.plan == plan)
        );
        game.state.players[0].farm = game.state.players[0].farm.plan(plan.clone()).unwrap().0;
        assert!(!game.granted_farm_plan_matches(0, &action, &plan));
        let distant = FarmPlan::Fence {
            edges: CellId::new(2, 0).unwrap().edges().to_vec(),
        };
        assert!(
            !game
                .granted_farm_choices(0, &action)
                .iter()
                .any(|choice| choice.plan == distant)
        );
    }

    #[test]
    fn fence_contracts_actual_payment_fact_and_bonus_usage_share_the_work_turn() {
        let mut game = fixture("fences", goods(&[(Good::Wood, 1)]));
        game.state.card_table =
            CardTable::new([vec![CardId::HedgeKeeper], vec![], vec![], vec![], vec![]]).unwrap();
        activate(&mut game, CardId::HedgeKeeper);
        let plan = FarmPlan::Fence {
            edges: CellId::new(4, 2)
                .unwrap()
                .edges()
                .into_iter()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        };
        start(&mut game, "fences");
        let turn = game.farm_work_turn().unwrap();
        let activation = game
            .state
            .card_table
            .activation(CardId::HedgeKeeper)
            .unwrap()
            .event_id;
        let command = Command::ChooseFarm {
            decline_hedge_keeper: false,
            construction_payment: None,
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan,
            room_costs: vec![],
        };
        game.apply("hedge-selected-plan", command.clone()).unwrap();
        let selected = game.clone();
        game.apply("hedge-selected-plan", command).unwrap();
        assert_eq!(game, selected);
        assert!(
            !game.source_used_in_turn(
                AbilityUseKey::Physical {
                    activation_event_id: activation
                },
                Some(turn)
            ),
            "quoting does not consume allowance"
        );
        let events = finish(&mut game);
        assert!(game.state.players[0].inventory.is_empty());
        let fact = events
            .iter()
            .find(|event| event.stage == Stage::FarmAfter)
            .unwrap()
            .farm
            .as_ref()
            .unwrap();
        assert_eq!(fact.cost, goods(&[(Good::Wood, 1)]));
        assert_eq!(
            fact.result.as_ref().unwrap().after.fences().len()
                - fact.result.as_ref().unwrap().before.fences().len(),
            4
        );
        assert!(game.source_used_in_turn(
            AbilityUseKey::Physical {
                activation_event_id: activation
            },
            Some(turn)
        ));
        assert_eq!(
            game.fence_piece_budget(0, &goods(&[(Good::Wood, 1)]), None, Some(turn)),
            1
        );
        assert_eq!(
            game.fence_piece_budget(0, &goods(&[(Good::Wood, 1)]), None, Some(turn + 1)),
            4
        );
    }

    #[test]
    fn fence_contracts_ordinary_fence_grant_gets_discount_and_foreign_owner_does_not() {
        let game = cost_reduction_fixture(goods(&[(Good::Wood, 1)]), &[CardId::HedgeKeeper]);
        assert!(
            game.granted_farm_choices(0, &cards::GrantedAction::Fence)
                .iter()
                .any(
                    |choice| matches!(&choice.plan, FarmPlan::Fence { edges } if edges.len() == 4)
                )
        );
        let plan = FarmPlan::Fence {
            edges: CellId::new(4, 2).unwrap().edges().to_vec(),
        };
        assert_eq!(
            game.quote_farm_cost(
                1,
                &game.state.players[1].farm,
                &plan,
                &[],
                None,
                FarmCostContext {
                    decline_hedge_keeper: false,
                    wood_substitution: None,
                    grant: None,
                    work_turn: None
                }
            )
            .unwrap(),
            goods(&[(Good::Wood, 4)])
        );
        let room = FarmPlan::Build {
            rooms: vec![],
            stables: vec![CellId::new(4, 2).unwrap()],
        };
        assert_eq!(
            game.quote_farm_cost(
                0,
                &game.state.players[0].farm,
                &room,
                &[],
                None,
                FarmCostContext {
                    decline_hedge_keeper: false,
                    wood_substitution: None,
                    grant: None,
                    work_turn: None
                }
            )
            .unwrap(),
            goods(&[(Good::Wood, 2)])
        );
    }

    #[test]
    fn fence_contracts_mini_excludes_paid_extras_and_retains_piece_limit() {
        let game = cost_reduction_fixture(goods(&[(Good::Wood, 50)]), &[CardId::HedgeKeeper]);
        let action = mini_pasture_grant();
        let edges: BTreeSet<_> = [
            CellId::new(2, 2).unwrap(),
            CellId::new(3, 2).unwrap(),
            CellId::new(4, 2).unwrap(),
        ]
        .into_iter()
        .flat_map(|cell| cell.edges())
        .collect();
        assert_eq!(edges.len(), 10);
        let plan = FarmPlan::Fence {
            edges: edges.into_iter().collect(),
        };
        assert!(
            game.quote_farm_cost(
                0,
                &game.state.players[0].farm,
                &plan,
                &[],
                None,
                FarmCostContext {
                    decline_hedge_keeper: false,
                    wood_substitution: None,
                    grant: Some(&action),
                    work_turn: None
                }
            )
            .is_err()
        );
        let plans = game.granted_farm_choices(0, &action);
        assert!(!plans.iter().any(|choice| choice.plan == plan));
        assert!(
            plans.iter().all(
                |choice| matches!(&choice.plan, FarmPlan::Fence { edges } if edges.len() <= 7)
            )
        );
        assert_eq!(
            game.fence_piece_budget(0, &goods(&[(Good::Wood, 50)]), None, None),
            15
        );
    }

    #[test]
    fn room_bases_legacy_command_keeps_ordinary_price_with_owned_cheaper_base() {
        let mut game = cost_reduction_fixture(
            goods(&[(Good::Wood, 5), (Good::Reed, 2)]),
            &[CardId::Carpenter],
        );
        let plan = FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap()],
            stables: vec![],
        };
        start(&mut game, "build_rooms_or_stables");
        let legacy = serde_json::json!({"type":"choose_farm", "player":0, "plan":plan});
        let command: Command = serde_json::from_value(legacy.clone()).unwrap();
        assert!(game.legal_actions().contains(&command));
        let mut invalid = legacy;
        invalid["room_costs"] = serde_json::json!([]);
        let before = game.clone();
        assert!(
            game.apply("explicit-empty", serde_json::from_value(invalid).unwrap())
                .is_err()
        );
        assert_eq!(game, before);
        game.apply("legacy-ordinary", command).unwrap();
        let facts = finish(&mut game);
        assert!(game.state.players[0].inventory.is_empty());
        let paid = facts
            .iter()
            .find(|event| event.stage == Stage::PaymentBody)
            .unwrap()
            .farm
            .as_ref()
            .unwrap();
        assert_eq!(paid.cost, goods(&[(Good::Wood, 5), (Good::Reed, 2)]));
        assert_eq!(paid.room_costs, vec![cards::RoomCostChoice::Ordinary]);
    }

    #[test]
    fn room_bases_mixed_two_rooms_use_real_remaining_stock() {
        let mut game = cost_reduction_fixture(
            goods(&[(Good::Wood, 2)]),
            &[CardId::Carpenter, CardId::ClaySupports],
        );
        game.state.players[0].inventory =
            goods(&[(Good::Clay, 5), (Good::Wood, 1), (Good::Reed, 3)]);
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap()
            .0;
        let plan = FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()],
            stables: vec![],
        };
        let selected = vec![
            cards::RoomCostChoice::Card {
                card: CardId::Carpenter,
            },
            cards::RoomCostChoice::Card {
                card: CardId::ClaySupports,
            },
        ];
        let choices = game.farm_choices(0, "build_rooms_or_stables");
        assert!(
            choices
                .iter()
                .any(|choice| choice.plan == plan && choice.room_costs == selected)
        );
        for repeated in [CardId::Carpenter, CardId::ClaySupports] {
            assert!(!choices.iter().any(|choice| choice.plan == plan
                && choice.room_costs == vec![cards::RoomCostChoice::Card { card: repeated }; 2]));
        }
        start(&mut game, "build_rooms_or_stables");
        let before_choice = game.clone();
        for invalid in [
            vec![],
            vec![cards::RoomCostChoice::Card { card: CardId::Axe }; 2],
            vec![
                cards::RoomCostChoice::Card {
                    card: CardId::Carpenter
                };
                2
            ],
        ] {
            assert!(
                game.apply(
                    "invalid-room-base",
                    Command::ChooseFarm {
                        decline_hedge_keeper: false,
                        construction_payment: None,
                        wood_substitution: None,
                        wood_carver: None,
                        renovation_cost: None,
                        player: 0,
                        plan: plan.clone(),
                        room_costs: invalid
                    }
                )
                .is_err()
            );
            assert_eq!(game, before_choice);
        }
        game.apply(
            "mixed-rooms",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                player: 0,
                plan: plan.clone(),
                room_costs: selected.clone(),
            },
        )
        .unwrap();
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        assert_eq!(
            restored.state.pending.as_ref().unwrap().farm_steps,
            game.state.pending.as_ref().unwrap().farm_steps
        );
        let events = finish(&mut game);
        assert_eq!(events, finish(&mut restored));
        assert_eq!(game, restored);
        assert!(game.state.players[0].inventory.is_empty());
        let facts: Vec<_> = events
            .iter()
            .filter(|event| event.stage == Stage::PaymentBody)
            .map(|event| event.farm.as_ref().unwrap())
            .collect();
        assert_eq!(facts.len(), 2);
        assert_eq!(facts[0].room_costs, selected[..1]);
        assert_eq!(facts[1].room_costs, selected[1..]);
        assert_eq!(facts[0].cost, goods(&[(Good::Clay, 3), (Good::Reed, 2)]));
        assert_eq!(
            facts[1].cost,
            goods(&[(Good::Clay, 2), (Good::Wood, 1), (Good::Reed, 1)])
        );
        let aggregate = events
            .iter()
            .find(|event| {
                event.boundary == Some(Boundary::After)
                    && event
                        .operation
                        .as_ref()
                        .is_some_and(|op| op.target == "house-extend")
            })
            .unwrap()
            .farm
            .as_ref()
            .unwrap();
        assert_eq!(aggregate.plan, plan);
        assert_eq!(aggregate.room_costs, selected);
        game.apply("undo-mixed-rooms", Command::Undo { player: 0 })
            .unwrap();
        assert_eq!(game.state.players[0].farm.room_count(), 2);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Clay, 5), (Good::Wood, 1), (Good::Reed, 3)])
        );
    }

    #[test]
    fn room_bases_payment_rejects_lost_ownership_and_grants_keep_their_cost_scope() {
        let mut game = cost_reduction_fixture(
            goods(&[(Good::Wood, 3), (Good::Reed, 2)]),
            &[CardId::Carpenter],
        );
        let plan = FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap()],
            stables: vec![],
        };
        let selected = vec![cards::RoomCostChoice::Card {
            card: CardId::Carpenter,
        }];
        start(&mut game, "build_rooms_or_stables");
        game.state.pending.as_mut().unwrap().granted_action =
            Some(cards::GrantedAction::BuildRoomAtOrdinaryCost {
                forbidden_material: None,
            });
        assert!(game.legal_actions().contains(&Command::ChooseFarm {
            decline_hedge_keeper: false,
            construction_payment: None,
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan: plan.clone(),
            room_costs: selected.clone()
        }));
        game.apply(
            "granted-room-base",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                player: 0,
                plan: plan.clone(),
                room_costs: selected,
            },
        )
        .unwrap();
        for step in 0..20 {
            if game.state.pending.as_ref().unwrap().stage == Stage::PaymentBody {
                break;
            }
            game.apply(&format!("to-base-payment-{step}"), Command::Advance)
                .unwrap();
        }
        assert_eq!(
            game.state.pending.as_ref().unwrap().stage,
            Stage::PaymentBody
        );
        let valid = game.state.card_table.clone();
        game.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
        let before = game.clone();
        assert!(game.apply("lost-room-base", Command::Advance).is_err());
        assert_eq!(game, before);
        game.state.card_table = valid;
        let facts = finish(&mut game);
        assert!(game.state.players[0].inventory.is_empty());
        assert!(facts.iter().any(|event| event.stage == Stage::PaymentBody
            && event.farm.as_ref().unwrap().cost == goods(&[(Good::Wood, 3), (Good::Reed, 2)])));

        let mut free = cost_reduction_fixture(
            goods(&[(Good::Wood, 3), (Good::Reed, 2)]),
            &[CardId::Carpenter],
        );
        start(&mut free, "build_rooms_or_stables");
        free.state.players[0].inventory.clear();
        free.state.pending.as_mut().unwrap().granted_action =
            Some(cards::GrantedAction::BuildRoom {
                cost: Inventory::new(),
                forbidden_material: None,
            });
        let before = free.clone();
        assert!(
            free.apply(
                "free-cannot-use-base",
                Command::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    renovation_cost: None,
                    player: 0,
                    plan: plan.clone(),
                    room_costs: vec![cards::RoomCostChoice::Card {
                        card: CardId::Carpenter
                    }]
                }
            )
            .is_err()
        );
        assert_eq!(free, before);
        free.apply(
            "free-room",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                player: 0,
                plan,
                room_costs: vec![cards::RoomCostChoice::Ordinary],
            },
        )
        .unwrap();
        let events = finish(&mut free);
        assert!(!events.iter().any(|event| event.stage == Stage::PaymentBody));
        assert_eq!(free.state.players[0].farm.room_count(), 3);
        assert!(free.state.players[0].inventory.is_empty());
    }

    #[test]
    fn cost_reductions_payment_requotes_current_owned_cards_from_unreduced_cost() {
        let mut game = cost_reduction_fixture(
            goods(&[(Good::Wood, 5), (Good::Reed, 2)]),
            &[CardId::Thatcher],
        );
        // Keep Thatcher in hand until after this operation's ordinary-cost choice.
        let table = CardTable::new(std::array::from_fn(|player| {
            if player == 0 {
                vec![CardId::Thatcher]
            } else {
                vec![]
            }
        }))
        .unwrap();
        game.state.card_table = table;
        start(&mut game, "build_rooms_or_stables");
        game.apply(
            "ordinary-room-choice",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                room_costs: vec![crate::cards::RoomCostChoice::Ordinary; 1],
                player: 0,
                plan: FarmPlan::Build {
                    rooms: vec![CellId::try_from(2).unwrap()],
                    stables: vec![],
                },
            },
        )
        .unwrap();
        for step in 0..20 {
            if game.state.pending.as_ref().unwrap().stage == Stage::PaymentBody {
                break;
            }
            game.apply(&format!("to-discount-pay-{step}"), Command::Advance)
                .unwrap();
        }
        assert_eq!(
            game.state.pending.as_ref().unwrap().stage,
            Stage::PaymentBody
        );
        activate(&mut game, CardId::Thatcher);
        let events = finish(&mut game);
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Reed, 1)]));
        for event in events.iter().filter(|event| {
            matches!(
                event.stage,
                Stage::PaymentBody | Stage::PaymentAfter | Stage::FarmBody | Stage::FarmAfter
            )
        }) {
            assert_eq!(
                event.farm.as_ref().unwrap().cost,
                goods(&[(Good::Wood, 5), (Good::Reed, 1)])
            );
        }
    }

    #[test]
    fn cost_reductions_renovation_free_at_choice_and_free_at_payment_complete() {
        for initially_owned in [false, true] {
            let reducers = [CardId::Renovator, CardId::Thatcher];
            let mut game = fixture(
                "build_rooms_or_stables",
                if initially_owned {
                    Inventory::new()
                } else {
                    goods(&[(Good::Clay, 2), (Good::Reed, 1)])
                },
            );
            game.state.card_table = CardTable::new(std::array::from_fn(|player| {
                if player == 0 {
                    reducers.to_vec()
                } else {
                    vec![]
                }
            }))
            .unwrap();
            if initially_owned {
                for card in reducers {
                    activate(&mut game, card);
                }
            }
            game.state
                .spaces
                .push(round_space("renovate_then_improvement"));
            start(&mut game, "renovate_then_improvement");
            game.apply(
                "renovate",
                Command::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    renovation_cost: None,
                    player: 0,
                    plan: FarmPlan::Renovate {
                        route: crate::farm::RenovationRoute::NextMaterial,
                    },
                    room_costs: vec![],
                },
            )
            .unwrap();
            for step in 0..20 {
                let stage = game.state.pending.as_ref().unwrap().stage;
                if stage == Stage::ActionChoice {
                    break;
                }
                if stage == Stage::PaymentBody && !initially_owned {
                    for card in reducers {
                        activate(&mut game, card);
                    }
                }
                game.apply(&format!("free-renovation-{step}"), Command::Advance)
                    .unwrap();
            }
            assert_eq!(
                game.state.pending.as_ref().unwrap().stage,
                Stage::ActionChoice
            );
            assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
            let expected = if initially_owned {
                Inventory::new()
            } else {
                goods(&[(Good::Clay, 2), (Good::Reed, 1)])
            };
            assert_eq!(game.state.players[0].inventory, expected);
            let body = game
                .state
                .trace
                .iter()
                .find(|event| event.stage == Stage::FarmBody)
                .unwrap();
            assert!(body.farm.as_ref().unwrap().cost.is_empty());
            // Existing convention: no payment child for a quote already free
            // at selection. This asserts trace behavior, not future pay reactions.
            if initially_owned {
                assert!(game.state.trace.iter().all(|event| !matches!(
                    event.stage,
                    Stage::PaymentBefore | Stage::PaymentBody | Stage::PaymentAfter
                )));
            }
            for card in reducers {
                let instance = game.state.card_table.activation(card).unwrap().event_id;
                assert!(game.state.card_table.pass_left(0, card, instance).is_err());
                assert!(game.state.card_table.owned(0).unwrap().contains(&card));
            }
        }
    }

    #[test]
    fn cost_reductions_preserve_explicit_room_grant_prices() {
        for cost in [
            Inventory::new(),
            goods(&[(Good::Stone, 1), (Good::Reed, 1)]),
        ] {
            let mut game = cost_reduction_fixture(
                goods(&[(Good::Stone, 4), (Good::Reed, 1)]),
                &[CardId::Stonecutter, CardId::Thatcher],
            );
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial,
                })
                .unwrap()
                .0
                .plan(FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial,
                })
                .unwrap()
                .0;
            start(&mut game, "build_rooms_or_stables");
            game.state.players[0].inventory = cost.clone();
            // Operation fixture supplies the granted action that a card's
            // continuation normally installs. Its cost is a final override.
            let pending = game.state.pending.as_mut().unwrap();
            pending.space = "farm_grant".into();
            pending.progress = ActionProgress::Single;
            pending.granted_action = Some(cards::GrantedAction::BuildRoom {
                cost: cost.clone(),
                forbidden_material: None,
            });
            let plan = FarmPlan::Build {
                rooms: vec![CellId::try_from(2).unwrap()],
                stables: vec![],
            };
            assert!(game.legal_actions().contains(&Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                player: 0,
                plan: plan.clone(),
                room_costs: vec![cards::RoomCostChoice::Ordinary],
            }));
            game.apply(
                "fixed-grant",
                Command::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    renovation_cost: None,
                    player: 0,
                    plan,
                    room_costs: vec![cards::RoomCostChoice::Ordinary],
                },
            )
            .unwrap();
            let events = finish(&mut game);
            assert!(game.state.players[0].inventory.is_empty());
            let body = events
                .iter()
                .find(|event| event.stage == Stage::FarmBody)
                .unwrap();
            assert_eq!(body.farm.as_ref().unwrap().cost, cost);
            assert_eq!(game.state.players[0].farm.room_count(), 3);
        }
    }

    #[test]
    fn i_cost_two_rooms_quote_and_pay_per_room_with_selected_base() {
        let owned = [CardId::Ladder, CardId::Bricklayer, CardId::Carpenter];
        let mut game = cost_reduction_fixture(
            goods(&[(Good::Wood, 2), (Good::Clay, 2), (Good::Reed, 2)]),
            &owned,
        );
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap()
            .0;
        let plan = FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()],
            stables: vec![],
        };
        let choice = cards::RoomCostChoice::Card {
            card: CardId::Carpenter,
        };
        assert!(
            game.farm_choices(0, "build_rooms_or_stables")
                .iter()
                .any(|c| c.plan == plan && c.room_costs == vec![choice; 2])
        );
        start(&mut game, "build_rooms_or_stables");
        game.apply(
            "i-two-rooms",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                player: 0,
                plan,
                room_costs: vec![choice; 2],
                renovation_cost: None,
            },
        )
        .unwrap();
        let facts = finish(&mut game);
        assert_eq!(game.state.players[0].farm.room_count(), 4);
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Wood, 2)]));
        let payments: Vec<_> = facts
            .iter()
            .filter(|e| e.stage == Stage::PaymentBody)
            .collect();
        assert_eq!(payments.len(), 2);
        assert!(
            payments.iter().all(
                |e| e.farm.as_ref().unwrap().cost == goods(&[(Good::Clay, 1), (Good::Reed, 1)])
            )
        );
    }

    fn i_cost_straw_fixture(stock: Inventory, extra: &[CardId]) -> Game {
        let mut game = fixture("build_rooms_or_stables", stock);
        let cells: Vec<_> = (7..=9).map(|n| CellId::try_from(n).unwrap()).collect();
        let farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: cells.clone(),
            })
            .unwrap()
            .0;
        game.state.players[0].farm = farm
            .plan(FarmPlan::Sow {
                plantings: cells
                    .into_iter()
                    .map(|cell| crate::farm::Planting {
                        site: crate::SowSite::FarmCell { cell },
                        crop: crate::farm::Crop::Grain,
                    })
                    .collect(),
            })
            .unwrap()
            .0;
        let cards: Vec<_> = [
            CardId::ClayRoof,
            CardId::Bricklayer,
            CardId::StrawThatchedRoof,
        ]
        .into_iter()
        .chain(extra.iter().copied())
        .collect();
        game.state.card_table = CardTable::new(std::array::from_fn(|p| {
            if p == 0 { cards.to_vec() } else { vec![] }
        }))
        .unwrap();
        for card in [CardId::Bricklayer, CardId::ClayRoof]
            .into_iter()
            .chain(extra.iter().copied())
        {
            activate(&mut game, card);
        }
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                CardId::StrawThatchedRoof,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                game.card_play_conditions(0, None),
                game.state.round,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        let farm_facts = game.card_farm_facts(0);
        game.state
            .card_table
            .commit_play_with_farm(
                prepared,
                event,
                farm_facts,
                crate::cards::CardPlayTiming::Ordinary,
            )
            .unwrap();
        game
    }

    #[test]
    fn i_cost_straw_renovation_candidates_payment_and_lost_exemption() {
        let mut game = i_cost_straw_fixture(goods(&[(Good::Clay, 1)]), &[]);
        let plan = FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::NextMaterial,
        };
        let choices = game.farm_choices(0, "renovate_then_improvement");
        assert!(choices.iter().any(|c| c.plan == plan));
        assert!(choices.iter().all(|c| c.renovation_cost.is_none()));
        game.state
            .spaces
            .push(round_space("renovate_then_improvement"));
        start(&mut game, "renovate_then_improvement");
        game.apply(
            "i-straw-renovate",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                player: 0,
                plan,
                room_costs: vec![],
                renovation_cost: None,
            },
        )
        .unwrap();
        for i in 0..20 {
            if game.state.pending.as_ref().unwrap().stage == Stage::PaymentBody {
                break;
            }
            game.apply(&format!("i-straw-before-{i}"), Command::Advance)
                .unwrap();
        }
        let mut lost = game.clone();
        lost.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
        let before = lost.clone();
        assert!(lost.apply("lost-i-straw", Command::Advance).is_err());
        assert_eq!(lost, before);
        let mut events = vec![];
        for i in 0..40 {
            let Some(pending) = &game.state.pending else {
                break;
            };
            let command = if pending.stage == Stage::ActionChoice {
                Command::FinishAction { player: 0 }
            } else {
                Command::Advance
            };
            events.extend(
                game.apply(&format!("i-straw-finish-{i}"), command)
                    .unwrap()
                    .events,
            );
        }
        assert!(game.state.pending.is_none());
        assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
        assert!(game.state.players[0].inventory.is_empty());
        assert!(events.iter().any(|e| e.stage == Stage::PaymentBody
            && e.farm.as_ref().unwrap().cost == goods(&[(Good::Clay, 1)])));
    }

    #[test]
    fn i_wave_clay_plasterer_straw_bricklayer_roof_candidates_and_payment() {
        let mut renovation =
            i_cost_straw_fixture(goods(&[(Good::Clay, 1)]), &[CardId::ClayPlasterer]);
        let plan = FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::NextMaterial,
        };
        let choices = renovation.farm_choices(0, "renovate_then_improvement");
        assert!(choices.iter().any(|c| c.plan == plan));
        assert!(choices.iter().all(|c| c.renovation_cost.is_none()));
        renovation
            .state
            .spaces
            .push(round_space("renovate_then_improvement"));
        start(&mut renovation, "renovate_then_improvement");
        let before = renovation.clone();
        assert!(
            renovation
                .apply(
                    "wave-invalid-reed",
                    Command::ChooseFarm {
                        decline_hedge_keeper: false,
                        construction_payment: None,
                        wood_substitution: None,
                        wood_carver: None,
                        player: 0,
                        plan: plan.clone(),
                        room_costs: vec![],
                        renovation_cost: Some(cards::HouseCostPlan {
                            miser: false,
                            cat_lover: None,
                            spars: None,
                            construction_discount: None,
                            contractor_resource: None,
                            expert_builder: Default::default(),
                            designer: None,
                            reed: cards::ReedCostPlan::Roofs { clay: 1, wood: 0 },
                            frame: None
                        })
                    }
                )
                .is_err()
        );
        assert_eq!(renovation, before);
        renovation
            .apply(
                "wave-free-renovation",
                Command::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    player: 0,
                    plan,
                    room_costs: vec![],
                    renovation_cost: None,
                },
            )
            .unwrap();
        for i in 0..40 {
            let Some(pending) = &renovation.state.pending else {
                break;
            };
            let command = if pending.stage == Stage::ActionChoice {
                Command::FinishAction { player: 0 }
            } else {
                Command::Advance
            };
            renovation
                .apply(&format!("wave-renovation-{i}"), command)
                .unwrap();
        }
        assert!(renovation.state.pending.is_none());
        assert_eq!(
            renovation.state.players[0].farm.material(),
            HouseMaterial::Clay
        );
        assert_eq!(
            renovation.state.players[0].inventory,
            goods(&[(Good::Clay, 1)])
        );
        assert!(
            renovation
                .state
                .trace
                .iter()
                .any(|e| e.stage == Stage::FarmBody
                    && e.farm.as_ref().is_some_and(|f| f.cost.is_empty()))
        );
        let mut room = i_cost_straw_fixture(goods(&[(Good::Clay, 1)]), &[CardId::ClayPlasterer]);
        room.state.players[0].farm = room.state.players[0]
            .farm
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap()
            .0;
        let plan = FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap()],
            stables: vec![],
        };
        let selected = cards::RoomCostChoice::Card {
            card: CardId::ClayPlasterer,
        };
        assert!(
            room.farm_choices(0, "build_rooms_or_stables")
                .iter()
                .any(|c| c.plan == plan && c.room_costs == vec![selected])
        );
        start(&mut room, "build_rooms_or_stables");
        room.apply(
            "wave-room",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                player: 0,
                plan,
                room_costs: vec![selected],
                renovation_cost: None,
            },
        )
        .unwrap();
        let events = finish(&mut room);
        assert_eq!(room.state.players[0].farm.room_count(), 3);
        assert!(room.state.players[0].inventory.is_empty());
        assert!(events.iter().any(|e| e.stage == Stage::PaymentBody
            && e.farm.as_ref().unwrap().cost == goods(&[(Good::Clay, 1)])));
    }

    #[test]
    fn cost_reductions_allow_two_stone_rooms_at_discounted_unit_prices() {
        let stonecutter = CardId::try_from(101211).unwrap();
        let thatcher = CardId::try_from(101157).unwrap();
        let mut game = cost_reduction_fixture(
            goods(&[(Good::Stone, 8), (Good::Reed, 2)]),
            &[stonecutter, thatcher],
        );
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap()
            .0
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap()
            .0;
        let plan = FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()],
            stables: vec![],
        };
        assert!(
            game.farm_choices(0, "build_rooms_or_stables")
                .iter()
                .any(|choice| choice.plan == plan)
        );
        assert!(game.has_farm_action(0, "build_rooms_or_stables"));
        start(&mut game, "build_rooms_or_stables");
        game.apply(
            "discount-rooms",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                room_costs: match &plan {
                    crate::farm::FarmPlan::Build { rooms, .. } => {
                        vec![crate::cards::RoomCostChoice::Ordinary; rooms.len()]
                    }
                    _ => vec![],
                },
                player: 0,
                plan,
            },
        )
        .unwrap();
        let events = finish(&mut game);
        assert!(game.state.players[0].inventory.is_empty());
        let rooms: Vec<_> = events
            .iter()
            .filter(|event| {
                event.boundary == Some(Boundary::After)
                    && event
                        .operation
                        .as_ref()
                        .is_some_and(|op| op.target == "room-build")
            })
            .collect();
        assert_eq!(rooms.len(), 2);
        for event in rooms {
            assert_eq!(
                event.farm.as_ref().unwrap().cost,
                goods(&[(Good::Stone, 4), (Good::Reed, 1)])
            );
        }
    }

    #[test]
    fn cost_reductions_allow_free_renovation_and_ordinary_cost_room_grants() {
        let renovator = CardId::try_from(101199).unwrap();
        let thatcher = CardId::try_from(101157).unwrap();
        let mut game = cost_reduction_fixture(Inventory::new(), &[renovator, thatcher]);
        assert!(
            game.farm_choices(0, "renovate_then_improvement")
                .iter()
                .any(|choice| choice.plan
                    == FarmPlan::Renovate {
                        route: crate::farm::RenovationRoute::NextMaterial
                    })
        );
        assert!(game.has_farm_action(0, "renovate_then_improvement"));
        game.state.players[0].inventory = goods(&[(Good::Wood, 5), (Good::Reed, 1)]);
        let action = cards::GrantedAction::BuildRoomAtOrdinaryCost {
            forbidden_material: None,
        };
        assert!(!game.granted_farm_choices(0, &action).is_empty());
        let free = cards::GrantedAction::BuildRoom {
            cost: Inventory::new(),
            forbidden_material: None,
        };
        game.state.players[0].inventory = Inventory::new();
        assert!(!game.granted_farm_choices(0, &free).is_empty());
    }

    #[test]
    fn attic_marks_only_new_rooms_and_preserves_the_queued_stable_payment() {
        let new_rooms = [2, 3].map(|cell| CellId::try_from(cell).unwrap());
        let stable = CellId::try_from(4).unwrap();
        for paid_markers in [1, 2] {
            let mut game = cost_reduction_fixture(
                goods(&[(Good::Wood, 12 + paid_markers), (Good::Reed, 4)]),
                &[CardId::Attic],
            );
            start(&mut game, "build_rooms_or_stables");
            game.apply(
                "attic-build",
                Command::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    renovation_cost: None,
                    room_costs: vec![cards::RoomCostChoice::Ordinary; 2],
                    player: 0,
                    plan: FarmPlan::Build {
                        rooms: new_rooms.into(),
                        stables: vec![stable],
                    },
                },
            )
            .unwrap();

            for step in 0..100 {
                if game.state.pending.is_none() {
                    break;
                }
                let action = if let Some(timing) = game.timing_observation() {
                    let choice = &timing.choices[0];
                    assert_eq!(choice.source_card, CardId::Attic);
                    let crate::rule_actions::TimingEffect::PlaceRoomMarker { material, rooms } =
                        &choice.effect
                    else {
                        panic!("expected room marker choices")
                    };
                    assert_eq!(*material, Good::Wood);
                    let marked = game.state.players[0].farm.room_markers().len();
                    assert_eq!(rooms, &new_rooms[marked..]);
                    Command::ChooseEffectOption {
                        player: 0,
                        key: choice.key,
                        option: crate::rule_actions::EffectOption::PlaceRoomMarker {
                            room: rooms[0],
                        },
                    }
                } else {
                    Command::Advance
                };
                game.apply(&format!("attic-{step}"), action).unwrap();
            }
            assert!(game.state.pending.is_none());
            let actor = &game.state.players[0];
            assert_eq!(actor.farm.stables(), [stable].into_iter().collect());
            assert_eq!(actor.farm.room_markers().len(), paid_markers as usize);
            assert!(actor.inventory.is_empty());
            assert_eq!(
                game.calculate_outcome().scores[0].cards,
                i64::from(paid_markers)
            );
            assert_eq!(
                serde_json::from_value::<Farm>(serde_json::to_value(&actor.farm).unwrap()).unwrap(),
                actor.farm
            );
        }
    }

    #[test]
    fn rooms_pay_and_complete_individually_inside_one_extension() {
        let mut game = fixture(
            "build_rooms_or_stables",
            [(Good::Wood, 12), (Good::Reed, 4)].into(),
        );
        start(&mut game, "build_rooms_or_stables");
        game.apply(
            "plan",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                room_costs: vec![crate::cards::RoomCostChoice::Ordinary; 2],
                player: 0,
                plan: FarmPlan::Build {
                    rooms: vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()],
                    stables: vec![CellId::try_from(4).unwrap()],
                },
            },
        )
        .unwrap();
        let events = finish(&mut game);
        let after: Vec<_> = events
            .iter()
            .filter(|e| e.boundary == Some(Boundary::After))
            .map(|e| e.operation.as_ref().unwrap().target.as_str())
            .collect();
        assert_eq!(
            after,
            [
                "goods-pay",
                "room-build",
                "goods-pay",
                "room-build",
                "house-extend",
                "goods-pay",
                "stable-build",
                "action-use"
            ]
        );
        let room_ops: Vec<_> = events
            .iter()
            .filter(|e| {
                e.operation
                    .as_ref()
                    .is_some_and(|op| op.target == "room-build")
                    && e.boundary == Some(Boundary::After)
            })
            .collect();
        assert_eq!(
            room_ops[0].operation.as_ref().unwrap().parent_event_id,
            room_ops[1].operation.as_ref().unwrap().parent_event_id
        );
        let extension = events
            .iter()
            .find(|event| {
                event.boundary == Some(Boundary::After)
                    && event
                        .operation
                        .as_ref()
                        .is_some_and(|operation| operation.target == "house-extend")
            })
            .expect("the completed extension is traced once");
        let result = extension
            .farm
            .as_ref()
            .and_then(|fact| fact.result.as_ref())
            .expect("the extension carries its immutable aggregate result");
        assert_eq!(
            extension.farm.as_ref().unwrap().plan,
            FarmPlan::Build {
                rooms: vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()],
                stables: vec![],
            }
        );
        assert_eq!(
            extension.farm.as_ref().unwrap().cost,
            goods(&[(Good::Wood, 10), (Good::Reed, 4)])
        );
        assert_eq!(result.before.room_count(), 2);
        assert_eq!(result.after.room_count(), 4);
        assert_eq!(game.state.players[0].farm.room_count(), 4);
        assert_eq!(game.state.players[0].farm.stables().len(), 1);
        assert!(game.state.players[0].inventory.is_empty());
    }
    #[test]
    fn extension_and_stable_timing_use_their_completed_operation_bundles() {
        let mut game = fixture(
            "build_rooms_or_stables",
            [(Good::Wood, 20), (Good::Reed, 6), (Good::Clay, 2)].into(),
        );
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[0] = vec![CardId::Architect, CardId::UnusualArchitecture];
        game.state.card_table = CardTable::new(hands).unwrap();
        activate(&mut game, CardId::Architect);
        activate(&mut game, CardId::UnusualArchitecture);
        start(&mut game, "build_rooms_or_stables");
        game.apply(
            "plan",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                room_costs: vec![crate::cards::RoomCostChoice::Ordinary; 2],
                player: 0,
                plan: FarmPlan::Build {
                    rooms: vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()],
                    stables: vec![CellId::try_from(4).unwrap()],
                },
            },
        )
        .unwrap();
        let saved = serde_json::to_string(&game).unwrap();
        let mut game = serde_json::from_str::<Game>(&saved).unwrap();
        for step in 0..40 {
            if game.timing_observation().is_some() {
                break;
            }
            game.apply(&format!("extension-{step}"), Command::Advance)
                .unwrap();
        }
        let extension = game.timing_observation().expect("extension timing");
        assert_eq!(extension.operation.target, "house-extend");
        assert_eq!(extension.choices.len(), 2);
        let saved = serde_json::to_string(&game).unwrap();
        let restored = serde_json::from_str::<Game>(&saved).unwrap();
        assert_eq!(restored.timing_observation(), Some(extension.clone()));
        game = restored;
        for card in [CardId::Architect, CardId::UnusualArchitecture] {
            assert!(extension.choices.iter().any(|choice| {
                choice.source_card == card
                    && choice.effect
                        == crate::TimingEffect::Receive {
                            goods: goods(&[(Good::Food, 4)]),
                        }
            }));
            for step in 0..10 {
                if game.timing_observation().is_some() {
                    break;
                }
                game.apply(&format!("resume-extension-{step}"), Command::Advance)
                    .unwrap();
            }
            let key = game
                .timing_observation()
                .expect("remaining extension choice")
                .choices
                .iter()
                .find(|choice| choice.source_card == card)
                .unwrap()
                .key;
            game.apply(
                &format!("choose-{card:?}"),
                Command::ChooseEffect { player: 0, key },
            )
            .unwrap();
        }
        for step in 0..40 {
            if game.timing_observation().is_some() {
                break;
            }
            game.apply(&format!("stable-{step}"), Command::Advance)
                .unwrap();
        }
        let stable = game.timing_observation().expect("stable timing");
        assert_eq!(stable.operation.target, "stable-build");
        assert_eq!(stable.choices.len(), 1);
        assert_eq!(stable.choices[0].source_card, CardId::Architect);
        assert_eq!(
            stable.choices[0].effect,
            crate::TimingEffect::Receive {
                goods: goods(&[(Good::Food, 1)]),
            }
        );
    }
    #[test]
    fn declared_room_order_must_be_legal_at_each_room_before_any_payment() {
        let mut game = fixture(
            "build_rooms_or_stables",
            [(Good::Wood, 10), (Good::Reed, 4)].into(),
        );
        start(&mut game, "build_rooms_or_stables");
        let before = game.clone();
        let plan = FarmPlan::Build {
            rooms: vec![CellId::try_from(3).unwrap(), CellId::try_from(2).unwrap()],
            stables: vec![],
        };
        assert!(
            game.apply(
                "bad-order",
                Command::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    renovation_cost: None,
                    room_costs: match &plan {
                        crate::farm::FarmPlan::Build { rooms, .. } =>
                            vec![crate::cards::RoomCostChoice::Ordinary; rooms.len()],
                        _ => vec![],
                    },
                    player: 0,
                    plan
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
    }
    #[test]
    fn legal_actions_include_complete_farm_plans_and_accept_them() {
        let mut build = fixture(
            "build_rooms_or_stables",
            [(Good::Wood, 12), (Good::Reed, 4)].into(),
        );
        start(&mut build, "build_rooms_or_stables");
        let build_plan = FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()],
            stables: vec![CellId::try_from(4).unwrap()],
        };
        let build_command = Command::ChooseFarm {
            decline_hedge_keeper: false,
            construction_payment: None,
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            room_costs: match &build_plan {
                crate::farm::FarmPlan::Build { rooms, .. } => {
                    vec![crate::cards::RoomCostChoice::Ordinary; rooms.len()]
                }
                _ => vec![],
            },
            player: 0,
            plan: build_plan,
        };
        assert!(build.legal_actions().contains(&build_command));
        build.apply("complete-build", build_command).unwrap();

        let mut sow = fixture(
            "sow_and_bake",
            [(Good::Grain, 1), (Good::Vegetable, 1)].into(),
        );
        let fields = vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()];
        sow.state.players[0].farm = sow.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: fields.clone(),
            })
            .unwrap()
            .0;
        start(&mut sow, "sow_and_bake");
        let sow_command = Command::ChooseFarm {
            decline_hedge_keeper: false,
            construction_payment: None,
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![],
            player: 0,
            plan: FarmPlan::Sow {
                plantings: vec![
                    Planting {
                        site: (fields[0]).into(),
                        crop: Crop::Grain,
                    },
                    Planting {
                        site: (fields[1]).into(),
                        crop: Crop::Vegetable,
                    },
                ],
            },
        };
        assert!(sow.legal_actions().contains(&sow_command));
        sow.apply("complete-sow", sow_command).unwrap();

        let fence_cells = [CellId::try_from(13).unwrap(), CellId::try_from(14).unwrap()];
        let mut edges = std::collections::BTreeSet::new();
        for cell in fence_cells {
            for edge in cell.edges() {
                if !edges.insert(edge) {
                    edges.remove(&edge);
                }
            }
        }
        let mut fences = fixture("fences", [(Good::Wood, edges.len() as u32)].into());
        start(&mut fences, "fences");
        let fence_command = Command::ChooseFarm {
            decline_hedge_keeper: false,
            construction_payment: None,
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![],
            player: 0,
            plan: FarmPlan::Fence {
                edges: edges.into_iter().collect(),
            },
        };
        assert!(fences.legal_actions().contains(&fence_command));
        fences.apply("complete-fence", fence_command).unwrap();
    }
    #[test]
    fn seed_consumption_belongs_to_sowing_and_does_not_generate_payment() {
        let mut game = fixture("sow_and_bake", [(Good::Grain, 2)].into());
        let cells = vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()];
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: cells.clone(),
            })
            .unwrap()
            .0;
        start(&mut game, "sow_and_bake");
        game.apply(
            "sow",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                room_costs: vec![],
                player: 0,
                plan: FarmPlan::Sow {
                    plantings: cells
                        .into_iter()
                        .map(|cell| Planting {
                            site: (cell).into(),
                            crop: Crop::Grain,
                        })
                        .collect(),
                },
            },
        )
        .unwrap();
        let events = finish(&mut game);
        assert!(!events.iter().any(|e| {
            e.operation
                .as_ref()
                .is_some_and(|op| op.target == "goods-pay")
        }));
        assert_eq!(
            events
                .iter()
                .filter(|e| e.boundary == Some(Boundary::After)
                    && e.operation
                        .as_ref()
                        .is_some_and(|op| op.target == "crop-sow"))
                .count(),
            1
        );
        assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 6);
        assert!(game.state.players[0].inventory.is_empty());
    }
    #[test]
    fn i_corn_storehouse_candidates_ignore_vegetable_stock_before_enumeration() {
        let mut game = fixture("sow_and_bake", goods(&[(Good::Grain, 1)]));
        let cells = (2..8)
            .map(|cell| CellId::try_from(cell).unwrap())
            .collect::<Vec<_>>();
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells,
            })
            .unwrap()
            .0;
        let action = cards::GrantedAction::SowReducedGrain;
        let grain_only =
            game.granted_farm_candidates_for_stock(0, &action, &goods(&[(Good::Grain, 1)]));
        assert_eq!(grain_only.len(), 6);
        let mixed = game.granted_farm_candidates_for_stock(
            0,
            &action,
            &goods(&[(Good::Grain, 1), (Good::Vegetable, 6)]),
        );
        assert_eq!(mixed.len(), grain_only.len());
        assert_eq!(
            mixed, grain_only,
            "irrelevant vegetables must not generate candidates for a grain-only grant"
        );
        assert!(
            game.granted_farm_candidates_for_stock(0, &action, &goods(&[(Good::Vegetable, 6)]))
                .is_empty()
        );
    }

    #[test]
    fn ordinary_sow_candidates_preserve_mixed_crop_assignments() {
        let mut game = fixture(
            "sow_and_bake",
            goods(&[(Good::Grain, 1), (Good::Vegetable, 1)]),
        );
        let cells = vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()];
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: cells.clone(),
            })
            .unwrap()
            .0;
        let candidates = game.granted_farm_candidates_for_stock(
            0,
            &cards::GrantedAction::Sow {
                maximum_plantings: None,
                crop: None,
            },
            &game.state.players[0].inventory,
        );
        for order in [cells.clone(), cells.into_iter().rev().collect()] {
            let mut plantings = vec![
                Planting {
                    site: order[0].into(),
                    crop: Crop::Grain,
                },
                Planting {
                    site: order[1].into(),
                    crop: Crop::Vegetable,
                },
            ];
            plantings.sort_by_key(|planting| planting.site);
            assert!(candidates.contains(&FarmPlan::Sow { plantings }));
        }
    }

    #[test]
    fn granted_sow_lists_full_or_single_planting_plans() {
        let mut game = fixture(
            "sow_and_bake",
            goods(&[(Good::Grain, 2), (Good::Vegetable, 1)]),
        );
        let cells = vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()];
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: cells.clone(),
            })
            .unwrap()
            .0;

        let full = game.granted_farm_choices(
            0,
            &cards::GrantedAction::Sow {
                maximum_plantings: None,
                crop: None,
            },
        );
        assert!(full.iter().any(|plan| {
            matches!(&plan.plan, FarmPlan::Sow { plantings } if plantings.len() == 2)
        }));

        let single = game.granted_farm_choices(
            0,
            &cards::GrantedAction::Sow {
                maximum_plantings: Some(1),
                crop: None,
            },
        );
        assert!(!single.is_empty());
        assert!(single.iter().all(|plan| {
            matches!(&plan.plan, FarmPlan::Sow { plantings } if plantings.len() == 1)
        }));
    }

    #[test]
    fn granted_fence_reuses_ordinary_legal_fence_plans() {
        let game = fixture("fences", goods(&[(Good::Wood, 6), (Good::Food, 1)]));
        let action = cards::GrantedAction::AfterPayingTriggerActor {
            payment: goods(&[(Good::Food, 1)]),
            action: Box::new(cards::GrantedAction::Fence),
        };
        let plans = game.granted_farm_choices(0, &action);
        assert!(!plans.is_empty());
        assert!(
            plans
                .iter()
                .all(|plan| matches!(&plan.plan, FarmPlan::Fence { edges } if !edges.is_empty()))
        );
    }

    #[test]
    fn fence_result_preserves_new_land_and_survives_later_farm_changes() {
        let mut game = fixture("fences", [(Good::Wood, 4)].into());
        let cell = CellId::try_from(2).unwrap();
        start(&mut game, "fences");
        game.apply(
            "plan",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                room_costs: vec![],
                player: 0,
                plan: FarmPlan::Fence {
                    edges: cell.edges().to_vec(),
                },
            },
        )
        .unwrap();
        let events = finish(&mut game);
        let before = events
            .iter()
            .find(|e| e.stage == Stage::FarmBefore)
            .unwrap();
        assert!(before.farm.as_ref().unwrap().result.is_none());
        let body = events.iter().find(|e| e.stage == Stage::FarmBody).unwrap();
        let after = events.iter().find(|e| e.stage == Stage::FarmAfter).unwrap();
        assert_eq!(body.farm, after.farm);
        let result = after.farm.as_ref().unwrap().result.as_ref().unwrap();
        let change = result.pasture_change.as_ref().unwrap();
        assert_eq!(change.newly_enclosed.len(), 1);
        assert!(change.newly_enclosed[0].cells.contains(&cell));
        assert!(change.previously_unused_cells.contains(&cell));
        assert!(result.before.fences().is_empty());
        assert_eq!(result.after.fences().len(), 4);
        game.state.players[0].farm = Farm::new();
        assert_eq!(result.after.fences().len(), 4);
    }
    #[test]
    fn stableman_mandatorily_builds_an_independent_free_stable_after_fences() {
        let mut game = fixture("fences", [(Good::Wood, 4)].into());
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[0] = vec![CardId::Stableman, CardId::Architect];
        game.state.card_table = CardTable::new(hands).unwrap();
        activate(&mut game, CardId::Stableman);
        activate(&mut game, CardId::Architect);

        let fenced_cell = CellId::try_from(2).unwrap();
        start(&mut game, "fences");
        game.apply(
            "fence-plan",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                room_costs: vec![],
                player: 0,
                plan: FarmPlan::Fence {
                    edges: fenced_cell.edges().to_vec(),
                },
            },
        )
        .unwrap();
        for step in 0..20 {
            if game.timing_observation().is_some() {
                break;
            }
            game.apply(&format!("fence-{step}"), Command::Advance)
                .unwrap();
        }
        let fence_timing = game.timing_observation().expect("Stableman timing");
        assert_eq!(fence_timing.operation.target, "fence-build");
        assert!(
            !game
                .legal_actions()
                .contains(&Command::FinishTiming { player: 0 })
        );
        assert!(
            game.apply("reject-finish-timing", Command::FinishTiming { player: 0 })
                .is_err()
        );
        let fence_event_id = fence_timing.operation.event_id;
        let stableman = fence_timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::Stableman)
            .expect("mandatory Stableman choice")
            .clone();
        assert_eq!(stableman.execution, crate::abilities::Execution::Mandatory);
        assert_eq!(
            stableman.effect,
            crate::TimingEffect::GrantAction {
                action: cards::GrantedAction::BuildStable {
                    cost: Inventory::new(),
                },
            }
        );

        game.apply(
            "choose-stableman",
            Command::ChooseEffect {
                player: 0,
                key: stableman.key,
            },
        )
        .unwrap();
        let granted_action = game.state.pending.as_ref().unwrap().action_operation();
        assert_eq!(granted_action.parent_event_id, Some(fence_event_id));
        assert_ne!(granted_action.event_id, fence_event_id);
        let stable_plan = game
            .legal_actions()
            .into_iter()
            .find_map(|command| match command {
                Command::ChooseFarm { plan, .. }
                    if matches!(&plan, FarmPlan::Build { rooms, stables } if rooms.is_empty() && stables.len() == 1) =>
                {
                    Some(plan)
                }
                _ => None,
            })
            .expect("free stable has a normal farm choice");
        game.apply(
            "free-stable-plan",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                room_costs: match &stable_plan {
                    crate::farm::FarmPlan::Build { rooms, .. } => {
                        vec![crate::cards::RoomCostChoice::Ordinary; rooms.len()]
                    }
                    _ => vec![],
                },
                player: 0,
                plan: stable_plan,
            },
        )
        .unwrap();
        for step in 0..20 {
            if game.timing_observation().is_some() {
                break;
            }
            game.apply(&format!("stable-{step}"), Command::Advance)
                .unwrap();
        }
        let stable_timing = game.timing_observation().expect("Architect stable timing");
        assert_eq!(stable_timing.operation.target, "stable-build");
        assert_ne!(stable_timing.operation.event_id, fence_event_id);
        assert_eq!(
            stable_timing.operation.parent_event_id,
            Some(granted_action.event_id)
        );
        let architect = stable_timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::Architect)
            .expect("Architect receives food for the independent stable");
        assert_eq!(
            architect.effect,
            crate::TimingEffect::Receive {
                goods: goods(&[(Good::Food, 1)]),
            }
        );
        game.apply(
            "choose-architect",
            Command::ChooseEffect {
                player: 0,
                key: architect.key,
            },
        )
        .unwrap();

        for step in 0..40 {
            if game.state.pending.is_none() {
                break;
            }
            if let Some(timing) = game.timing_observation() {
                assert_eq!(timing.operation.event_id, fence_event_id);
                assert!(
                    !timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::Stableman)
                );
            }
            game.apply(&format!("resume-fence-{step}"), Command::Advance)
                .unwrap();
        }
        assert_eq!(game.state.players[0].farm.stables().len(), 1);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
        let completed_stables: Vec<_> = game
            .state
            .trace
            .iter()
            .filter(|event| {
                event.boundary == Some(Boundary::After)
                    && event
                        .operation
                        .as_ref()
                        .is_some_and(|operation| operation.target == "stable-build")
            })
            .collect();
        assert_eq!(completed_stables.len(), 1);
        assert_ne!(
            completed_stables[0].operation.as_ref().unwrap().event_id,
            fence_event_id
        );
    }
    #[test]
    fn stable_batch_result_keeps_completed_cells_and_threshold_counts() {
        let mut game = fixture("build_rooms_or_stables", [(Good::Wood, 4)].into());
        start(&mut game, "build_rooms_or_stables");
        let cells = vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()];
        game.apply(
            "plan",
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                room_costs: vec![],
                player: 0,
                plan: FarmPlan::Build {
                    rooms: vec![],
                    stables: cells.clone(),
                },
            },
        )
        .unwrap();
        let events = finish(&mut game);
        let results: Vec<_> = events
            .iter()
            .filter(|e| e.stage == Stage::FarmAfter)
            .collect();
        assert_eq!(results.len(), 1);
        let fact = results[0].farm.as_ref().unwrap();
        assert_eq!(
            fact.plan,
            FarmPlan::Build {
                rooms: vec![],
                stables: cells
            }
        );
        let result = fact.result.as_ref().unwrap();
        assert_eq!(result.before.stables().len(), 0);
        assert_eq!(result.after.stables().len(), 2);
    }

    #[test]
    fn i_building_clay_plasterer_real_renovation_payment_save_retry_and_undo() {
        let plasterer = CardId::try_from(101241).unwrap();
        let mut game =
            cost_reduction_fixture(goods(&[(Good::Clay, 1), (Good::Reed, 1)]), &[plasterer]);
        game.state
            .spaces
            .push(round_space("renovate_then_improvement"));
        assert!(game.has_farm_action(0, "renovate_then_improvement"));
        let before = game.state.players[0].clone();
        start(&mut game, "renovate_then_improvement");
        let selected = Command::ChooseFarm {
            decline_hedge_keeper: false,
            construction_payment: None,
            wood_substitution: None,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            },
            room_costs: vec![],
            renovation_cost: None,
        };
        assert!(game.legal_actions().contains(&selected));
        let transition = game.apply("i-plasterer-choose", selected.clone()).unwrap();
        assert_eq!(
            game.apply("i-plasterer-choose", selected).unwrap(),
            transition
        );
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let left = finish(&mut game);
        let right = finish(&mut restored);
        assert_eq!(left, right);
        assert_eq!(game, restored);
        assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
        assert_eq!(game.state.players[0].inventory, Inventory::new());
        game.apply("i-plasterer-undo", Command::Undo { player: 0 })
            .unwrap();
        assert_eq!(game.state.players[0], before);
        assert!(game.state.card_table.owned(0).unwrap().contains(&plasterer));
    }

    #[test]
    fn i_building_clay_plasterer_substitution_candidates_use_new_base() {
        let plasterer = CardId::try_from(101241).unwrap();
        let game =
            cost_reduction_fixture(goods(&[(Good::Clay, 2)]), &[plasterer, CardId::ClayRoof]);
        let plan = FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::NextMaterial,
        };
        let choices = game.farm_cost_choices(0, &game.state.players[0].farm, plan, None);
        assert!(
            choices
                .iter()
                .any(|choice| choice.renovation_cost == Some(clay_roof_substitution(1)))
        );
    }
}
