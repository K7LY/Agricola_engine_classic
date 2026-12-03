//! Farm geometry and ordinary costs for the five-player 2007 rules.
//!
//! Plans are atomic previews: the caller validates/pays the returned inventory
//! before adopting the new farm. Card modifiers and animal ownership belong to
//! the game resolver, not this geometry module. See docs/02 sections 9–14.

use crate::{Good, Inventory, SowSite};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub(crate) const STABLE_PIECE_LIMIT: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", content = "detail", rename_all = "snake_case")]
pub enum FarmError {
    InvalidCell(u8),
    InvalidEdge(u8),
    InvalidPlan(String),
    InvalidState(String),
}
impl fmt::Display for FarmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for FarmError {}
fn invalid(message: &str) -> FarmError {
    FarmError::InvalidPlan(message.into())
}

const FARM_WIDTH: i8 = 5;
const FARM_HEIGHT: i8 = 3;
const ORIGINAL_CELLS: u8 = 15;
const ANNEX_ID_START: u8 = 64;
const ANNEX_MARGIN: i8 = 2;
const ANNEX_WIDTH: i8 = FARM_WIDTH + 2 * ANNEX_MARGIN;
const ANNEX_HEIGHT: i8 = FARM_HEIGHT + 2 * ANNEX_MARGIN;

/// Original cells keep their row-major wire IDs. Extra cells use reserved IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct CellId(u8);
impl TryFrom<u8> for CellId {
    type Error = FarmError;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        let cell = Self(value);
        if cell.is_original()
            || (ANNEX_ID_START..ANNEX_ID_START + (ANNEX_WIDTH * ANNEX_HEIGHT) as u8)
                .contains(&value)
                && Self::at(cell.x(), cell.y()) == Some(cell)
        {
            Ok(cell)
        } else {
            Err(FarmError::InvalidCell(value))
        }
    }
}
impl From<CellId> for u8 {
    fn from(value: CellId) -> Self {
        value.0
    }
}
impl CellId {
    pub fn new(x: u8, y: u8) -> Result<Self, FarmError> {
        if x < FARM_WIDTH as u8 && y < FARM_HEIGHT as u8 {
            Ok(Self(y * FARM_WIDTH as u8 + x))
        } else {
            Err(invalid("cell coordinates must be x<5 and y<3"))
        }
    }
    pub fn index(self) -> usize {
        usize::from(self.0)
    }
    pub fn is_original(self) -> bool {
        self.0 < ORIGINAL_CELLS
    }
    pub fn x(self) -> i8 {
        self.coordinates().0
    }
    pub fn y(self) -> i8 {
        self.coordinates().1
    }
    pub fn all() -> impl Iterator<Item = Self> {
        (0..ORIGINAL_CELLS).map(Self)
    }
    pub fn neighbors(self) -> Vec<Self> {
        self.adjacent_cells()
            .filter(|cell| !self.is_original() || cell.is_original())
            .collect()
    }
    fn coordinates(self) -> (i8, i8) {
        if self.is_original() {
            (
                (self.0 % FARM_WIDTH as u8) as i8,
                (self.0 / FARM_WIDTH as u8) as i8,
            )
        } else {
            let index = (self.0 - ANNEX_ID_START) as i8;
            (
                index % ANNEX_WIDTH - ANNEX_MARGIN,
                index / ANNEX_WIDTH - ANNEX_MARGIN,
            )
        }
    }
    pub(crate) fn at(x: i8, y: i8) -> Option<Self> {
        if (0..FARM_WIDTH).contains(&x) && (0..FARM_HEIGHT).contains(&y) {
            Some(Self((y * FARM_WIDTH + x) as u8))
        } else if (-ANNEX_MARGIN..FARM_WIDTH + ANNEX_MARGIN).contains(&x)
            && (-ANNEX_MARGIN..FARM_HEIGHT + ANNEX_MARGIN).contains(&y)
        {
            let index = (y + ANNEX_MARGIN) * ANNEX_WIDTH + x + ANNEX_MARGIN;
            Some(Self(ANNEX_ID_START + index as u8))
        } else {
            None
        }
    }
    fn adjacent_cells(self) -> impl Iterator<Item = Self> {
        let (x, y) = self.coordinates();
        [(x, y - 1), (x - 1, y), (x + 1, y), (x, y + 1)]
            .into_iter()
            .filter_map(|(x, y)| Self::at(x, y))
    }
    /// Top, right, bottom, left. Adjacent original and added cells share an edge ID.
    pub fn edges(self) -> [EdgeId; 4] {
        let (x, y) = self.coordinates();
        [
            EdgeId::horizontal(x, y),
            EdgeId::vertical(x + 1, y),
            EdgeId::horizontal(x, y + 1),
            EdgeId::vertical(x, y),
        ]
    }
}

/// Original horizontal edges use IDs 0–19 and vertical edges use 20–37.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct EdgeId(u8);
impl TryFrom<u8> for EdgeId {
    type Error = FarmError;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        let edge = Self(value);
        if value < Self::COUNT
            || (ANNEX_ID_START..Self::ANNEX_END).contains(&value)
                && edge
                    .adjacent_cells()
                    .any(|cell| cell.edges().contains(&edge))
        {
            Ok(edge)
        } else {
            Err(FarmError::InvalidEdge(value))
        }
    }
}
impl From<EdgeId> for u8 {
    fn from(value: EdgeId) -> Self {
        value.0
    }
}
impl EdgeId {
    pub(crate) const COUNT: u8 = 38;
    const ANNEX_VERTICAL: u8 = ANNEX_ID_START + (ANNEX_WIDTH * (ANNEX_HEIGHT + 1)) as u8;
    const ANNEX_END: u8 = Self::ANNEX_VERTICAL + ((ANNEX_WIDTH + 1) * ANNEX_HEIGHT) as u8;

    fn horizontal(x: i8, y: i8) -> Self {
        if (0..FARM_WIDTH).contains(&x) && (0..=FARM_HEIGHT).contains(&y) {
            Self((y * FARM_WIDTH + x) as u8)
        } else {
            Self(ANNEX_ID_START + ((y + ANNEX_MARGIN) * ANNEX_WIDTH + x + ANNEX_MARGIN) as u8)
        }
    }
    fn vertical(x: i8, y: i8) -> Self {
        if (0..=FARM_WIDTH).contains(&x) && (0..FARM_HEIGHT).contains(&y) {
            Self((20 + y * (FARM_WIDTH + 1) + x) as u8)
        } else {
            Self(
                Self::ANNEX_VERTICAL
                    + ((y + ANNEX_MARGIN) * (ANNEX_WIDTH + 1) + x + ANNEX_MARGIN) as u8,
            )
        }
    }
    fn adjacent_cells(self) -> impl Iterator<Item = CellId> {
        fn position(index: u8, width: i8, offset: i8) -> (i8, i8) {
            (
                (index % width as u8) as i8 - offset,
                (index / width as u8) as i8 - offset,
            )
        }
        let (vertical, (x, y)) = match self.0 {
            id @ 0..20 => (false, position(id, FARM_WIDTH, 0)),
            id @ 20..Self::COUNT => (true, position(id - 20, FARM_WIDTH + 1, 0)),
            id if id < Self::ANNEX_VERTICAL => (
                false,
                position(id - ANNEX_ID_START, ANNEX_WIDTH, ANNEX_MARGIN),
            ),
            id => (
                true,
                position(id - Self::ANNEX_VERTICAL, ANNEX_WIDTH + 1, ANNEX_MARGIN),
            ),
        };
        let other = if vertical { (x - 1, y) } else { (x, y - 1) };
        [other, (x, y)]
            .into_iter()
            .filter_map(|(x, y)| CellId::at(x, y))
    }
    pub fn cells(self) -> Vec<CellId> {
        self.adjacent_cells()
            .filter(|cell| self.0 >= Self::COUNT || cell.is_original())
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HouseMaterial {
    Wood,
    Clay,
    Stone,
}
impl HouseMaterial {
    pub fn good(self) -> Good {
        match self {
            Self::Wood => Good::Wood,
            Self::Clay => Good::Clay,
            Self::Stone => Good::Stone,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Crop {
    Grain,
    Vegetable,
    Wood,
    Food,
    Reed,
}
impl Crop {
    pub(crate) fn companion(self) -> Option<Self> {
        match self {
            Self::Grain => Some(Self::Vegetable),
            Self::Vegetable => Some(Self::Grain),
            _ => None,
        }
    }
    pub fn good(self) -> Good {
        match self {
            Self::Grain => Good::Grain,
            Self::Vegetable => Good::Vegetable,
            Self::Wood => Good::Wood,
            Self::Food => Good::Food,
            Self::Reed => Good::Reed,
        }
    }
    pub(crate) fn initial_count(self) -> u32 {
        match self {
            Self::Grain | Self::Wood | Self::Food | Self::Reed => 3,
            Self::Vegetable => 2,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FieldId(pub u64);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CropStackId(pub u64);
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CropStack {
    pub id: CropStackId,
    pub crop: Crop,
    pub count: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Cell {
    OutsideFarm,
    Maypole { standing: bool },
    Empty,
    Room,
    Field { id: FieldId, stacks: Vec<CropStack> },
}
impl<'de> Deserialize<'de> for Cell {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum Input {
            OutsideFarm {},
            Maypole { standing: bool },
            Empty {},
            Room {},
            Field { id: FieldId, stacks: Vec<CropStack> },
        }
        Ok(match Input::deserialize(deserializer)? {
            Input::OutsideFarm {} => Self::OutsideFarm,
            Input::Maypole { standing } => Self::Maypole { standing },
            Input::Empty {} => Self::Empty,
            Input::Room {} => Self::Room,
            Input::Field { id, stacks } => Self::Field { id, stacks },
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FarmSiteCard {
    ParkBench,
    FishPond,
    BackyardWell,
    Bonfire,
    LatitudeStone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FarmPurposeMarker {
    CardSite {
        card: FarmSiteCard,
    },
    ClaimedField {},
    FrankiStone {
        source: crate::occupation_sources::PhysicalRuleSource,
    },
    BeeStable {
        source: crate::occupation_sources::PhysicalRuleSource,
    },
    AppleTree {},
    TemporaryGrain {
        source: crate::occupation_sources::RuleSource,
    },
    WineCellar {},
    WagonFort {},
    HopsField {
        fences: u8,
    },
    TulipFood {
        remaining: u8,
    },
}
impl FarmPurposeMarker {
    fn fence_pieces(self) -> usize {
        match self {
            Self::CardSite { .. }
            | Self::WineCellar {}
            | Self::ClaimedField {}
            | Self::FrankiStone { .. }
            | Self::BeeStable { .. }
            | Self::TulipFood { .. }
            | Self::AppleTree {}
            | Self::TemporaryGrain { .. } => 0,
            Self::WagonFort {} => 1,
            Self::HopsField { fences } => usize::from(fences),
        }
    }
}

// Enum content buffering preserves JSON object keys as strings, unlike direct map-key parsing.
fn deserialize_purpose_markers<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<CellId, FarmPurposeMarker>, D::Error> {
    let wire = BTreeMap::<String, FarmPurposeMarker>::deserialize(deserializer)?;
    wire.into_iter()
        .map(|(key, marker)| {
            let index = key.parse::<u8>().map_err(serde::de::Error::custom)?;
            if key != index.to_string() {
                return Err(serde::de::Error::custom(
                    "purpose marker cell must use its canonical index",
                ));
            }
            let cell = CellId::try_from(index).map_err(serde::de::Error::custom)?;
            Ok((cell, marker))
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DetachedPasture {
    cells: BTreeSet<CellId>,
    source: crate::occupation_sources::PhysicalRuleSource,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoomMarker {
    pub room: CellId,
    pub source: crate::occupation_sources::PhysicalRuleSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SkybridgeMarker {
    edge: EdgeId,
    source: crate::occupation_sources::PhysicalRuleSource,
}
pub(crate) fn room_marker_material(card: crate::cards::CardId) -> Option<Good> {
    match card {
        crate::cards::CardId::Attic => Some(Good::Wood),
        crate::cards::CardId::Cookies | crate::cards::CardId::TapestryWeaver => Some(Good::Food),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum LandscapeFields {
    IndependentPlowing,
    ExistingGroups,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CosmographyMarkers {
    pub reed: Option<CellId>,
    pub stone: Option<CellId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FarmLandChange {
    Cover { cells: [CellId; 2] },
    Extend { cells: [CellId; 2] },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum FarmLandPatch {
    Covered { cells: [CellId; 2] },
    Added { cells: [(CellId, Cell); 2] },
}

impl FarmLandPatch {
    fn covered(&self) -> &[CellId] {
        match self {
            Self::Covered { cells } => cells,
            Self::Added { .. } => &[],
        }
    }

    fn added(&self) -> &[(CellId, Cell)] {
        match self {
            Self::Covered { .. } => &[],
            Self::Added { cells } => cells,
        }
    }

    fn added_mut(&mut self) -> &mut [(CellId, Cell)] {
        match self {
            Self::Covered { .. } => &mut [],
            Self::Added { cells } => cells,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FarmState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    landscape_fields: Option<LandscapeFields>,
    detached_pastures: Vec<DetachedPasture>,
    material: HouseMaterial,
    cells: [Cell; 15],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    land_patch: Option<FarmLandPatch>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    stone_rooms: BTreeSet<CellId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    fenced_rooms: BTreeSet<CellId>,
    stables: BTreeSet<CellId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    storage_shed_stables: BTreeSet<crate::occupation_sources::PhysicalRuleSource>,
    stable_family_room: Option<CellId>,
    #[serde(deserialize_with = "deserialize_purpose_markers")]
    purpose_markers: BTreeMap<CellId, FarmPurposeMarker>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    poppy_fields: BTreeSet<CellId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cosmography: Option<CosmographyMarkers>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    room_markers: BTreeSet<RoomMarker>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    skybridges: BTreeSet<SkybridgeMarker>,
    fences: BTreeSet<EdgeId>,
    shared_wall_source: Option<crate::occupation_sources::RuleSource>,
    incomplete_fences: BTreeSet<EdgeId>,
    next_field_id: u64,
    next_stack_id: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "FarmState", into = "FarmState")]
pub struct Farm(FarmState);
struct FenceCandidateContext<'a> {
    existing: &'a BTreeSet<EdgeId>,
    required: &'a BTreeSet<EdgeId>,
    separators: &'a [EdgeId],
}
impl From<Farm> for FarmState {
    fn from(farm: Farm) -> Self {
        farm.0
    }
}
impl TryFrom<FarmState> for Farm {
    type Error = FarmError;
    fn try_from(state: FarmState) -> Result<Self, Self::Error> {
        let farm = Self(state);
        farm.validate()?;
        Ok(farm)
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Planting {
    pub site: SowSite,
    pub crop: Crop,
}
impl<'de> Deserialize<'de> for Planting {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged, deny_unknown_fields)]
        enum Input {
            Current { site: SowSite, crop: Crop },
            LegacyPhysical { cell: CellId, crop: Crop },
        }
        Ok(match Input::deserialize(deserializer)? {
            Input::Current { site, crop } => Self { site, crop },
            Input::LegacyPhysical { cell, crop } => Self {
                site: cell.into(),
                crop,
            },
        })
    }
}
/// The selected material transition. Ownership permissions belong to Game;
/// the farm validates geometry and the transition itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenovationRoute {
    #[default]
    NextMaterial,
    DirectToStone,
    StoneToWood,
}
impl RenovationRoute {
    fn destination(self, from: HouseMaterial) -> Result<HouseMaterial, FarmError> {
        match (self, from) {
            (Self::StoneToWood, HouseMaterial::Stone) => Ok(HouseMaterial::Wood),
            (Self::NextMaterial, HouseMaterial::Wood) => Ok(HouseMaterial::Clay),
            (Self::NextMaterial, HouseMaterial::Clay)
            | (Self::DirectToStone, HouseMaterial::Wood) => Ok(HouseMaterial::Stone),
            _ => Err(invalid("invalid renovation transition")),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct StoredReedBudget<'a> {
    pub room_amounts: &'a [u32],
    pub available: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct ExpertBuilderBudget<'a> {
    pub room_amounts: &'a [crate::ExpertBuilderMaterials],
    pub available: crate::ExpertBuilderMaterials,
}

#[derive(Debug, Clone, Copy)]
pub struct BuildPlanOptions<'a> {
    pub wood_carver: bool,
    pub stable_stone_payment: bool,
    pub stable_wood_costs: Option<&'a [u32; 5]>,
    pub maximum_rooms: usize,
    pub single_room_costs: Option<&'a [bool]>,
    pub franki_room_costs: Option<&'a [bool]>,
    pub compact_designer: bool,
    pub stored_reed: Option<StoredReedBudget<'a>>,
    pub expert_builder: Option<ExpertBuilderBudget<'a>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum FarmPlan {
    Build {
        rooms: Vec<CellId>,
        stables: Vec<CellId>,
    },
    Renovate {
        /// Earlier commands had only the ordinary next-material transition.
        #[serde(default)]
        route: RenovationRoute,
    },
    Plow {
        cells: Vec<CellId>,
        // Earlier public records can describe only ordinary one-field actions.
        #[serde(default)]
        source: crate::PlowSource,
    },
    ReplaceStablesWithFields {
        stables: Vec<CellId>,
        cells: Vec<CellId>,
    },
    Sow {
        plantings: Vec<Planting>,
    },
    SowWithScarecrow {
        plantings: Vec<Planting>,
        cell: CellId,
        smallholder: bool,
    },
    /// Select the Smallholder bonus for the entire sowing operation.
    SowWithSmallholder {
        plantings: Vec<Planting>,
    },
    Fence {
        edges: Vec<EdgeId>,
    },
}
impl FarmPlan {
    pub(crate) fn scarecrow_cell(&self) -> Option<CellId> {
        if let Self::SowWithScarecrow { cell, .. } = self {
            Some(*cell)
        } else {
            None
        }
    }
    pub(crate) fn smallholder(&self) -> bool {
        matches!(
            self,
            Self::SowWithSmallholder { .. }
                | Self::SowWithScarecrow {
                    smallholder: true,
                    ..
                }
        )
    }

    pub(crate) fn sow_plantings_mut(&mut self) -> Option<&mut Vec<Planting>> {
        match self {
            Self::Sow { plantings }
            | Self::SowWithSmallholder { plantings }
            | Self::SowWithScarecrow { plantings, .. } => Some(plantings),
            _ => None,
        }
    }
    pub(crate) fn sow_plantings(&self) -> Option<&[Planting]> {
        match self {
            Self::Sow { plantings }
            | Self::SowWithSmallholder { plantings }
            | Self::SowWithScarecrow { plantings, .. } => Some(plantings),
            _ => None,
        }
    }
}

/// A connected enclosed region. Its anchor is only a current layout address;
/// it is not evidence that a newly allocated region is a newly built pasture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pasture {
    pub cells: BTreeSet<CellId>,
    pub stables: usize,
    pub capacity: u32,
}
impl Pasture {
    pub fn anchor(&self) -> CellId {
        *self.cells.first().expect("pastures are nonempty")
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Animal {
    Sheep,
    Boar,
    Cattle,
}
impl Animal {
    pub fn good(self) -> Good {
        match self {
            Self::Sheep => Good::Sheep,
            Self::Boar => Good::Boar,
            Self::Cattle => Good::Cattle,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnimalPen {
    House {},
    UnfencedStable { cell: CellId },
    Pasture { anchor: CellId },
    Card { card: crate::cards::CardId },
    FarmCell { cell: CellId },
    CowboyCell { cell: CellId },
    PlayedOccupation { position: usize },
    NonbreedingFarmCell { cell: CellId },
}
impl AnimalPen {
    pub(crate) fn is_farm_cell(self) -> bool {
        matches!(
            self,
            Self::FarmCell { .. } | Self::CowboyCell { .. } | Self::NonbreedingFarmCell { .. }
        )
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimalPlacement {
    pub pen: AnimalPen,
    pub animal: Animal,
    pub count: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnimalSharing {
    SingleSpecies,
    Mixed { shared_capacity: u32 },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedAnimalCapacity {
    pub source: crate::cards::CardId,
    pub animal: Animal,
    pub maximum: u32,
}

/// A capacity increase whose use is shared across the complete layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AnimalCapacityConstraint {
    AtMostTwoSpecies,
    SheepWithOneBoar,
    OneUnfencedStable {
        ordinary_capacities: [u32; 3],
    },
    SharedSpeciesCapacity {
        source: crate::cards::CardId,
        animal: Animal,
        maximum: u32,
    },
    #[serde(rename = "one_sheep_herder_cell")]
    DesignatedSheepCells {
        shared: Option<SharedAnimalCapacity>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        second_cell: bool,
    },
}
impl AnimalCapacityConstraint {
    pub(crate) fn shared_species_capacity(self) -> Option<SharedAnimalCapacity> {
        match self {
            Self::SharedSpeciesCapacity {
                source,
                animal,
                maximum,
            } => Some(SharedAnimalCapacity {
                source,
                animal,
                maximum,
            }),
            Self::DesignatedSheepCells { shared, .. } => shared,
            Self::OneUnfencedStable { .. } | Self::AtMostTwoSpecies | Self::SheepWithOneBoar => {
                None
            }
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimalCapacity {
    pub pen: AnimalPen,
    /// Sheep, boar, cattle, in that order.
    pub capacities: [u32; 3],
    pub sharing: AnimalSharing,
    pub constraint: Option<AnimalCapacityConstraint>,
}
impl AnimalCapacity {
    pub(crate) fn permits_species_mask(&self, mask: u8) -> bool {
        let count = mask.count_ones();
        if self.constraint == Some(AnimalCapacityConstraint::SheepWithOneBoar)
            && count > 1
            && mask != 0b011
        {
            return false;
        }
        match self.sharing {
            AnimalSharing::SingleSpecies => count <= 1,
            AnimalSharing::Mixed { shared_capacity } => {
                count <= shared_capacity
                    && (self.constraint != Some(AnimalCapacityConstraint::AtMostTwoSpecies)
                        || count <= 2)
            }
        }
    }
    pub(crate) fn species_capacity_in_mask(&self, mask: u8, species: usize) -> u32 {
        let capacity = self.capacities[species];
        if self.constraint == Some(AnimalCapacityConstraint::SheepWithOneBoar)
            && mask == 0b011
            && species == 1
        {
            capacity.min(1)
        } else {
            capacity
        }
    }
    pub fn uses_exclusive_capacity(&self, counts: [u32; 3]) -> bool {
        match self.constraint {
            Some(AnimalCapacityConstraint::OneUnfencedStable {
                ordinary_capacities,
            }) => counts
                .iter()
                .zip(ordinary_capacities)
                .any(|(&count, ordinary)| count > ordinary),
            _ => false,
        }
    }
    pub(crate) fn shared_species_capacity(&self) -> Option<SharedAnimalCapacity> {
        self.constraint
            .and_then(AnimalCapacityConstraint::shared_species_capacity)
    }
    pub(crate) fn designated_sheep_cell(&self) -> Option<CellId> {
        match (self.pen, self.constraint) {
            (
                AnimalPen::FarmCell { cell },
                Some(AnimalCapacityConstraint::DesignatedSheepCells { .. }),
            ) => Some(cell),
            _ => None,
        }
    }
    pub fn capacity_for(&self, animal: Animal) -> u32 {
        self.capacities[match animal {
            Animal::Sheep => 0,
            Animal::Boar => 1,
            Animal::Cattle => 2,
        }]
    }
    /// Exact attainable headcount, which can exceed one species' u32 quantity.
    pub fn maximum(&self) -> u64 {
        self.attainable_maximum([0; 3])
    }
    /// Exact additional headcount while retaining the existing animals.
    /// An invalid existing layout has no additional capacity.
    pub fn spare_capacity(&self, counts: [u32; 3]) -> u64 {
        if !self.fits(counts) {
            return 0;
        }
        self.attainable_maximum(counts) - counts.into_iter().map(u64::from).sum::<u64>()
    }
    fn attainable_maximum(&self, counts: [u32; 3]) -> u64 {
        let AnimalSharing::Mixed { shared_capacity } = self.sharing else {
            return counts.iter().position(|&n| n > 0).map_or_else(
                || u64::from(*self.capacities.iter().max().expect("three species")),
                |i| u64::from(self.capacities[i]),
            );
        };
        let shared = u64::from(shared_capacity);
        let mut best = 0;
        // Each nonempty species needs one shared slot before its bonus slots.
        // Fix its presence, then fill free slots and the remaining shared slots.
        for mask in 0u8..8 {
            if !self.permits_species_mask(mask) {
                continue;
            }
            let mut base = 0;
            let mut demand = 0;
            let mut free = 0;
            let mut shared_room = 0;
            let mut possible = true;
            for (i, &count) in counts.iter().enumerate() {
                if mask & (1 << i) == 0 {
                    possible &= count == 0;
                    continue;
                }
                let capacity = u64::from(self.species_capacity_in_mask(mask, i));
                let minimum = u64::from(count.max(1));
                if shared == 0 || minimum > capacity {
                    possible = false;
                    break;
                }
                let bonus = capacity.saturating_sub(shared);
                let used = minimum.saturating_sub(bonus).max(1);
                let extra_free = (bonus + 1).saturating_sub(minimum).min(capacity - minimum);
                base += minimum;
                demand += used;
                free += extra_free;
                shared_room += capacity - minimum - extra_free;
            }
            if possible && demand <= shared {
                best = best.max(base + free + (shared - demand).min(shared_room));
            }
        }
        best
    }
    /// A species bonus requires one ordinary shared place for that species.
    pub fn fits(&self, counts: [u32; 3]) -> bool {
        let mask = counts
            .iter()
            .enumerate()
            .fold(0, |mask, (i, &count)| mask | (u8::from(count > 0) << i));
        if !self.permits_species_mask(mask)
            || counts
                .iter()
                .enumerate()
                .any(|(i, &count)| count > self.species_capacity_in_mask(mask, i))
        {
            return false;
        }
        match self.sharing {
            AnimalSharing::SingleSpecies => true,
            AnimalSharing::Mixed { shared_capacity } => {
                counts
                    .iter()
                    .zip(self.capacities)
                    .map(|(&count, capacity)| {
                        if count == 0 {
                            0
                        } else {
                            count
                                .saturating_sub(capacity.saturating_sub(shared_capacity))
                                .max(1)
                        }
                    })
                    .map(u64::from)
                    .sum::<u64>()
                    <= u64::from(shared_capacity)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PastureChange {
    pub before: Vec<Pasture>,
    pub after: Vec<Pasture>,
    /// Regions disjoint from all previously fenced land.
    pub newly_enclosed: Vec<Pasture>,
    pub previously_unused_cells: BTreeSet<CellId>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FarmScore {
    pub fields: i32,
    pub pastures: i32,
    pub grain: i32,
    pub vegetables: i32,
    pub rooms: i32,
    pub unused_cells: i32,
    pub fenced_stables: i32,
}
impl FarmScore {
    pub fn total(&self) -> i32 {
        self.fields
            + self.pastures
            + self.grain
            + self.vegetables
            + self.rooms
            + self.unused_cells
            + self.fenced_stables
    }
}

impl Default for Farm {
    fn default() -> Self {
        Self::new()
    }
}
impl Farm {
    pub fn new() -> Self {
        let mut cells = std::array::from_fn(|_| Cell::Empty);
        cells[0] = Cell::Room;
        cells[1] = Cell::Room;
        Self(FarmState {
            landscape_fields: None,
            material: HouseMaterial::Wood,
            cells,
            land_patch: None,
            stone_rooms: BTreeSet::new(),
            fenced_rooms: BTreeSet::new(),
            stables: BTreeSet::new(),
            storage_shed_stables: BTreeSet::new(),
            stable_family_room: None,
            purpose_markers: BTreeMap::new(),
            poppy_fields: BTreeSet::new(),
            cosmography: None,
            room_markers: BTreeSet::new(),
            skybridges: BTreeSet::new(),
            fences: BTreeSet::new(),
            shared_wall_source: None,
            detached_pastures: vec![],
            incomplete_fences: BTreeSet::new(),
            next_field_id: 1,
            next_stack_id: 1,
        })
    }
    /// A Maypole consumes its cell and one physical piece for the rest of the game.
    pub fn maypole(&self) -> Option<(CellId, bool)> {
        self.active_cells().find_map(|cell| match self.cell(cell) {
            Cell::Maypole { standing } => Some((cell, *standing)),
            _ => None,
        })
    }
    pub fn purpose_markers(&self) -> &BTreeMap<CellId, FarmPurposeMarker> {
        &self.0.purpose_markers
    }
    pub fn card_site(&self, card: FarmSiteCard) -> Option<CellId> {
        self.0.purpose_markers.iter().find_map(|(&cell, &marker)| {
            (marker == FarmPurposeMarker::CardSite { card }).then_some(cell)
        })
    }
    pub fn cosmography(&self) -> Option<CosmographyMarkers> {
        self.0.cosmography
    }

    pub(crate) fn place_cosmography(&self, markers: CosmographyMarkers) -> Result<Self, FarmError> {
        let cells = self.empty_cells();
        if self.0.cosmography.is_some()
            || markers
                .reed
                .is_some_and(|cell| !cells.contains(&cell) || Some(cell) == markers.stone)
            || markers.stone.is_some_and(|cell| !cells.contains(&cell))
            || usize::from(markers.reed.is_some()) + usize::from(markers.stone.is_some())
                != cells.len().min(2)
            || cells.is_empty()
        {
            return Err(invalid(
                "Cosmographer requires distinct unused farmyard spaces",
            ));
        }
        let mut next = self.clone();
        next.0.cosmography = Some(markers);
        Ok(next)
    }

    pub(crate) fn take_cosmography_good(&self, good: Good) -> Result<Self, FarmError> {
        let mut next = self.clone();
        let markers = next
            .0
            .cosmography
            .as_mut()
            .ok_or_else(|| invalid("no Cosmographer markers"))?;
        let cell = match good {
            Good::Reed => markers.reed.take(),
            Good::Stone => markers.stone.take(),
            _ => None,
        };
        if cell.is_none() {
            return Err(invalid("no Cosmographer good on the farm"));
        }
        if markers.reed.is_none() && markers.stone.is_none() {
            next.0.cosmography = None;
        }
        Ok(next)
    }

    pub fn poppy_fields(&self) -> &BTreeSet<CellId> {
        &self.0.poppy_fields
    }
    pub(crate) fn mark_poppy_field(&self, cell: CellId) -> Result<Self, FarmError> {
        if !self.empty_cells().contains(&cell) {
            return Err(invalid("Poppy Field requires one unused cell"));
        }
        let mut next = self.clone();
        next.0.poppy_fields.insert(cell);
        Ok(next)
    }
    fn validate_poppy_transition(&self, next: &mut Self) -> Result<(), FarmError> {
        if !self.0.poppy_fields.is_empty() {
            let unused = next.unused_cells();
            let mut consumed = self.0.poppy_fields.difference(&unused);
            if let Some(&cell) = consumed.next() {
                if consumed.next().is_some() || self.unused_cells() != BTreeSet::from([cell]) {
                    return Err(invalid("Poppy Field must be the last unused cell"));
                }
                next.0.poppy_fields.remove(&cell);
            }
        }
        next.validate()
    }
    pub(crate) fn franki_stone(
        &self,
        cell: CellId,
    ) -> Option<crate::occupation_sources::PhysicalRuleSource> {
        match self.0.purpose_markers.get(&cell) {
            Some(FarmPurposeMarker::FrankiStone { source }) => Some(*source),
            _ => None,
        }
    }

    pub(crate) fn place_franki_stone(
        &self,
        cell: CellId,
        source: crate::occupation_sources::PhysicalRuleSource,
    ) -> Result<Self, FarmError> {
        if !self.construction_empty_cells().contains(&cell) {
            return Err(invalid("Franki Pile requires an unused open cell"));
        }
        let mut next = self.clone();
        next.0
            .purpose_markers
            .insert(cell, FarmPurposeMarker::FrankiStone { source });
        next.validate()?;
        Ok(next)
    }

    pub fn place_card_site(&self, card: FarmSiteCard, cell: CellId) -> Result<Self, FarmError> {
        if self.card_site(card).is_some() || !self.empty_cells().contains(&cell) {
            return Err(invalid("card site requires one unused cell"));
        }
        let mut next = self.clone();
        next.0
            .purpose_markers
            .insert(cell, FarmPurposeMarker::CardSite { card });
        self.validate_poppy_transition(&mut next)?;
        Ok(next)
    }
    pub fn remove_card_site(&self, card: FarmSiteCard) -> Result<Self, FarmError> {
        let cell = self
            .card_site(card)
            .ok_or_else(|| invalid("missing card site"))?;
        let mut next = self.clone();
        next.0.purpose_markers.remove(&cell);
        self.validate_poppy_transition(&mut next)?;
        Ok(next)
    }
    pub fn place_wagon_fort(&self, cells: &[CellId]) -> Result<Self, FarmError> {
        unique(cells)?;
        if cells.is_empty() || cells.iter().any(|cell| !self.empty_cells().contains(cell)) {
            return Err(invalid("Wagon Fort requires distinct unused cells"));
        }
        let mut next = self.clone();
        for &cell in cells {
            next.0
                .purpose_markers
                .insert(cell, FarmPurposeMarker::WagonFort {});
        }
        self.validate_poppy_transition(&mut next)?;
        Ok(next)
    }
    pub fn return_wagon_fort(&self, cells: &[CellId]) -> Result<Self, FarmError> {
        unique(cells)?;
        if cells.is_empty()
            || cells.iter().any(|cell| {
                !matches!(
                    self.0.purpose_markers.get(cell),
                    Some(FarmPurposeMarker::WagonFort {})
                )
            })
        {
            return Err(invalid("only actual Wagon Fort pieces may return"));
        }
        let mut next = self.clone();
        for cell in cells {
            next.0.purpose_markers.remove(cell);
        }
        self.validate_poppy_transition(&mut next)?;
        Ok(next)
    }
    pub fn place_hops_field(&self, cell: CellId, fences: u8) -> Result<Self, FarmError> {
        if !self.empty_fields().contains(&cell)
            || !(1..=4).contains(&fences)
            || self
                .0
                .purpose_markers
                .values()
                .any(|m| matches!(m, FarmPurposeMarker::HopsField { .. }))
        {
            return Err(invalid(
                "Hops requires one empty physical field and one to four pieces",
            ));
        }
        let mut next = self.clone();
        next.0
            .purpose_markers
            .insert(cell, FarmPurposeMarker::HopsField { fences });
        self.validate_poppy_transition(&mut next)?;
        Ok(next)
    }
    pub fn hops_fence_count(&self) -> u32 {
        self.0
            .purpose_markers
            .values()
            .filter_map(|m| match m {
                FarmPurposeMarker::HopsField { fences } => Some(u32::from(*fences)),
                _ => None,
            })
            .sum()
    }
    pub fn used_fence_pieces(&self) -> usize {
        self.fences().len()
            + usize::from(self.maypole().is_some())
            + self
                .0
                .purpose_markers
                .values()
                .map(|m| m.fence_pieces())
                .sum::<usize>()
    }
    pub fn claimed_field(&self) -> Option<CellId> {
        self.0.purpose_markers.iter().find_map(|(&cell, marker)| {
            matches!(marker, FarmPurposeMarker::ClaimedField {}).then_some(cell)
        })
    }
    pub(crate) fn place_apple_tree(&self, cell: CellId) -> Result<Self, FarmError> {
        if !self.empty_fields().contains(&cell)
            || self
                .0
                .purpose_markers
                .values()
                .any(|marker| matches!(marker, FarmPurposeMarker::AppleTree {}))
        {
            return Err(invalid(
                "Apple Tree requires an unmarked empty physical field",
            ));
        }
        let mut next = self.clone();
        next.0
            .purpose_markers
            .insert(cell, FarmPurposeMarker::AppleTree {});
        next.validate()?;
        Ok(next)
    }
    pub fn claim_field(&self, cell: CellId) -> Result<Self, FarmError> {
        if self.claimed_field().is_some() || !self.empty_fields().contains(&cell) {
            return Err(invalid("Five Year Plan requires one empty physical field"));
        }
        let mut next = self.clone();
        next.0
            .purpose_markers
            .insert(cell, FarmPurposeMarker::ClaimedField {});
        self.validate_poppy_transition(&mut next)?;
        Ok(next)
    }
    pub(crate) fn place_tulip_food(&mut self, cell: CellId) -> Result<(), FarmError> {
        if !self.empty_fields().contains(&cell) {
            return Err(invalid("Tulip Field requires an empty physical field"));
        }
        self.0
            .purpose_markers
            .insert(cell, FarmPurposeMarker::TulipFood { remaining: 4 });
        Ok(())
    }

    pub(crate) fn tulip_food_fields(&self) -> Vec<CellId> {
        self.0
            .purpose_markers
            .iter()
            .filter_map(|(&cell, marker)| {
                matches!(marker, FarmPurposeMarker::TulipFood { .. }).then_some(cell)
            })
            .collect()
    }

    pub(crate) fn take_tulip_food(&mut self, cell: CellId) -> bool {
        let Some(FarmPurposeMarker::TulipFood { remaining }) =
            self.0.purpose_markers.get_mut(&cell)
        else {
            return false;
        };
        *remaining -= 1;
        if *remaining == 0 {
            self.0.purpose_markers.remove(&cell);
        }
        true
    }

    fn is_bee_stable(&self, cell: CellId) -> bool {
        matches!(
            self.0.purpose_markers.get(&cell),
            Some(FarmPurposeMarker::BeeStable { .. })
        )
    }
    pub(crate) fn has_bee_stable(
        &self,
        source: crate::occupation_sources::PhysicalRuleSource,
    ) -> bool {
        self.0
            .purpose_markers
            .values()
            .any(|marker| *marker == FarmPurposeMarker::BeeStable { source })
    }
    pub(crate) fn mark_bee_stable(
        &mut self,
        cell: CellId,
        source: crate::occupation_sources::PhysicalRuleSource,
    ) -> Result<(), FarmError> {
        if source.card != crate::CardId::BeeKeeper
            || source.validate().is_err()
            || !self.0.stables.contains(&cell)
            || self.0.purpose_markers.contains_key(&cell)
            || self
                .0
                .purpose_markers
                .values()
                .any(|marker| matches!(marker, FarmPurposeMarker::BeeStable { .. }))
        {
            return Err(invalid("Bee Keeper requires a new unmarked stable"));
        }
        self.0
            .purpose_markers
            .insert(cell, FarmPurposeMarker::BeeStable { source });
        Ok(())
    }
    pub fn used_stable_pieces(&self) -> usize {
        self.0.stables.len() + self.0.storage_shed_stables.len()
    }
    pub(crate) fn stored_stable_sources(
        &self,
    ) -> impl Iterator<Item = crate::occupation_sources::PhysicalRuleSource> + '_ {
        self.0.storage_shed_stables.iter().copied()
    }
    pub fn built_stable_count(&self) -> usize {
        self.stables().len() + self.0.storage_shed_stables.len()
    }
    pub(crate) fn removable_stables(&self) -> impl Iterator<Item = CellId> + '_ {
        self.stables()
            .into_iter()
            .filter(|&cell| Some(cell) != self.stable_family_room())
    }
    pub(crate) fn move_stable_to_shed(
        &self,
        cell: CellId,
        source: crate::occupation_sources::PhysicalRuleSource,
    ) -> Result<Self, FarmError> {
        if source.card != crate::CardId::StorageShed
            || !self.removable_stables().any(|stable| cell == stable)
            || self.0.storage_shed_stables.contains(&source)
        {
            return Err(invalid("Storage Shed requires a removable farmyard stable"));
        }
        let mut next = self.clone();
        next.0.stables.remove(&cell);
        next.0.storage_shed_stables.insert(source);
        next.validate()?;
        Ok(next)
    }
    pub fn wine_cellar(&self) -> Option<CellId> {
        self.0.purpose_markers.iter().find_map(|(&cell, marker)| {
            matches!(marker, FarmPurposeMarker::WineCellar {}).then_some(cell)
        })
    }
    pub fn convert_stable_to_wine_cellar(&self, cell: CellId) -> Result<Self, FarmError> {
        if self.wine_cellar().is_some()
            || !self.stables().contains(&cell)
            || Some(cell) == self.0.stable_family_room
            || self.is_pasture_cell(cell)
        {
            return Err(invalid(
                "Wine Cellar requires one unconverted unfenced stable",
            ));
        }
        let mut next = self.clone();
        next.0
            .purpose_markers
            .insert(cell, FarmPurposeMarker::WineCellar {});
        self.validate_poppy_transition(&mut next)?;
        Ok(next)
    }
    pub fn place_maypole(&self, cell: CellId) -> Result<Self, FarmError> {
        if self.maypole().is_some()
            || !self.empty_cells().contains(&cell)
            || self.used_fence_pieces() >= 15
        {
            return Err(invalid(
                "Maypole requires an unused cell and an unbuilt fence piece",
            ));
        }
        let mut next = self.clone();
        *next.cell_mut(cell) = Cell::Maypole { standing: true };
        self.validate_poppy_transition(&mut next)?;
        Ok(next)
    }
    pub fn tip_maypole(&self) -> Result<Self, FarmError> {
        let Some((cell, true)) = self.maypole() else {
            return Err(invalid("Maypole must be standing"));
        };
        let mut next = self.clone();
        *next.cell_mut(cell) = Cell::Maypole { standing: false };
        Ok(next)
    }
    /// Rearrangement conserves real fences and validates the final geometry atomically.
    pub fn rearrange_fences(&self, edges: &[EdgeId]) -> Result<Self, FarmError> {
        let fences: BTreeSet<_> = edges.iter().copied().collect();
        if fences.len() != edges.len()
            || fences.len() != self.fences().len()
            || fences == *self.fences()
        {
            return Err(invalid(
                "rearrangement must conserve and change physical fences",
            ));
        }
        let mut next = self.clone();
        next.0.fences = fences;
        next.0
            .fenced_rooms
            .retain(|room| room.edges().iter().all(|edge| next.0.fences.contains(edge)));
        self.validate_poppy_transition(&mut next)?;
        Ok(next)
    }
    pub(crate) fn fence_rearrangements(&self) -> Vec<Vec<EdgeId>> {
        let count = self.fences().len();
        if count == 0 {
            return vec![];
        }
        let mut empty = self.clone();
        empty.0.fences.clear();
        empty.0.fenced_rooms.clear();
        let mut layouts = vec![empty];
        for &room in &self.0.fenced_rooms {
            let retained: Vec<_> = layouts
                .iter()
                .map(|base| {
                    let mut base = base.clone();
                    base.0.fenced_rooms.insert(room);
                    base.0.fences.extend(room.edges());
                    base
                })
                .collect();
            layouts.extend(retained);
        }
        let mut moves = BTreeSet::new();
        for base in layouts {
            let remaining = count - base.fences().len();
            if remaining == 0 {
                let edges: Vec<_> = base.fences().iter().copied().collect();
                if self.rearrange_fences(&edges).is_ok() {
                    moves.insert(edges);
                }
                continue;
            }
            for plan in base.legal_fence_plans(remaining as u32) {
                if let FarmPlan::Fence { mut edges } = plan
                    && edges.len() == remaining
                {
                    edges.extend(base.fences());
                    edges.sort_unstable();
                    if self.rearrange_fences(&edges).is_ok() {
                        moves.insert(edges);
                    }
                }
            }
        }
        moves.into_iter().collect()
    }
    pub fn material(&self) -> HouseMaterial {
        self.0.material
    }
    fn covered_cells(&self) -> &[CellId] {
        self.0
            .land_patch
            .as_ref()
            .map_or(&[], FarmLandPatch::covered)
    }

    fn added_cells(&self) -> &[(CellId, Cell)] {
        self.0.land_patch.as_ref().map_or(&[], FarmLandPatch::added)
    }

    pub fn original_cells(&self) -> impl Iterator<Item = CellId> + '_ {
        CellId::all().filter(|cell| !self.covered_cells().contains(cell))
    }

    pub fn active_cells(&self) -> impl Iterator<Item = CellId> + '_ {
        self.original_cells()
            .chain(self.added_cells().iter().map(|(cell, _)| *cell))
    }

    pub fn has_cell(&self, cell: CellId) -> bool {
        if cell.is_original() {
            !self.covered_cells().contains(&cell)
        } else {
            self.added_cells()
                .iter()
                .any(|(candidate, _)| *candidate == cell)
        }
    }

    pub fn neighbors(&self, cell: CellId) -> impl Iterator<Item = CellId> + '_ {
        cell.adjacent_cells()
            .filter(move |&neighbor| self.has_cell(neighbor))
    }

    pub fn edge_cells(&self, edge: EdgeId) -> impl Iterator<Item = CellId> + '_ {
        edge.adjacent_cells()
            .filter(move |&cell| self.has_cell(cell))
    }

    pub(crate) fn farm_edges(&self) -> impl Iterator<Item = EdgeId> + '_ {
        (0..EdgeId::COUNT)
            .map(EdgeId)
            .filter(|&edge| self.0.land_patch.is_none() || self.edge_cells(edge).next().is_some())
            .chain(self.added_cells().iter().flat_map(move |(cell, _)| {
                cell.edges().into_iter().filter(move |&edge| {
                    edge.0 >= EdgeId::COUNT && self.edge_cells(edge).next() == Some(*cell)
                })
            }))
    }

    fn room_edge(&self, edge: EdgeId) -> bool {
        let mut cells = self.edge_cells(edge);
        cells
            .next()
            .is_some_and(|cell| matches!(self.cell(cell), Cell::Room))
            && cells
                .next()
                .is_some_and(|cell| matches!(self.cell(cell), Cell::Room))
    }

    pub fn cell(&self, cell: CellId) -> &Cell {
        if cell.is_original() {
            if self.covered_cells().contains(&cell) {
                &Cell::OutsideFarm
            } else {
                &self.0.cells[cell.index()]
            }
        } else {
            self.added_cells()
                .iter()
                .find_map(|(id, state)| (*id == cell).then_some(state))
                .unwrap_or(&Cell::OutsideFarm)
        }
    }

    fn cell_mut(&mut self, cell: CellId) -> &mut Cell {
        if cell.is_original() {
            debug_assert!(!self.covered_cells().contains(&cell));
            &mut self.0.cells[cell.index()]
        } else {
            self.0
                .land_patch
                .as_mut()
                .expect("added farmyard cell")
                .added_mut()
                .iter_mut()
                .find(|(id, _)| *id == cell)
                .map(|(_, state)| state)
                .expect("validated added farmyard cell")
        }
    }

    fn cell_states_mut(&mut self) -> impl Iterator<Item = &mut Cell> {
        self.0.cells.iter_mut().chain(
            self.0
                .land_patch
                .iter_mut()
                .flat_map(FarmLandPatch::added_mut)
                .map(|(_, cell)| cell),
        )
    }

    fn legal_annex(cells: &[CellId; 2]) -> bool {
        cells[0] < cells[1]
            && cells.iter().all(|cell| !cell.is_original())
            && cells[0].adjacent_cells().any(|cell| cell == cells[1])
            && cells
                .iter()
                .any(|cell| cell.adjacent_cells().any(CellId::is_original))
    }

    pub(crate) fn farm_land_changes(&self) -> Vec<FarmLandChange> {
        if self.0.land_patch.is_some() {
            return vec![];
        }
        let unused = self.unused_cells();
        let mut options: Vec<_> = unused
            .iter()
            .flat_map(|&first| {
                let unused = &unused;
                first
                    .neighbors()
                    .into_iter()
                    .filter(move |&second| second > first && unused.contains(&second))
                    .map(move |second| FarmLandChange::Cover {
                        cells: [first, second],
                    })
            })
            .collect();
        let extensions: BTreeSet<_> = CellId::all()
            .flat_map(CellId::adjacent_cells)
            .filter(|first| !first.is_original())
            .flat_map(|first| {
                first.adjacent_cells().map(move |second| {
                    let mut cells = [first, second];
                    cells.sort_unstable();
                    cells
                })
            })
            .filter(Self::legal_annex)
            .collect();
        options.extend(
            extensions
                .into_iter()
                .map(|cells| FarmLandChange::Extend { cells }),
        );
        options
    }

    pub(crate) fn change_farm_land(&self, change: FarmLandChange) -> Result<Self, FarmError> {
        let mut after = self.clone();
        if after.0.land_patch.is_some() {
            return Err(invalid("farm land was already changed"));
        }
        after.0.land_patch = Some(match change {
            FarmLandChange::Cover { cells } => {
                let unused = self.unused_cells();
                if cells[0] >= cells[1]
                    || !cells.iter().all(|cell| unused.contains(cell))
                    || !self.neighbors(cells[0]).any(|cell| cell == cells[1])
                {
                    return Err(invalid("cover two adjacent unused farm spaces"));
                }
                after
                    .0
                    .purpose_markers
                    .retain(|cell, _| !cells.contains(cell));
                after.0.poppy_fields.retain(|cell| !cells.contains(cell));
                if let Some(markers) = &mut after.0.cosmography {
                    markers.reed = markers.reed.filter(|cell| !cells.contains(cell));
                    markers.stone = markers.stone.filter(|cell| !cells.contains(cell));
                    if markers.reed.is_none() && markers.stone.is_none() {
                        after.0.cosmography = None;
                    }
                }
                FarmLandPatch::Covered { cells }
            }
            FarmLandChange::Extend { cells } if Self::legal_annex(&cells) => FarmLandPatch::Added {
                cells: cells.map(|cell| (cell, Cell::Empty)),
            },
            FarmLandChange::Extend { .. } => {
                return Err(invalid("add two adjacent farm spaces beside the farm"));
            }
        });
        if matches!(change, FarmLandChange::Cover { .. }) {
            let active_edges: BTreeSet<_> = after.farm_edges().collect();
            after.0.fences.retain(|edge| active_edges.contains(edge));
            after
                .0
                .incomplete_fences
                .retain(|edge| active_edges.contains(edge));
        }
        after.validate()?;
        Ok(after)
    }

    pub fn room_material(&self, cell: CellId) -> Option<HouseMaterial> {
        matches!(self.cell(cell), Cell::Room).then(|| {
            if self.0.stone_rooms.contains(&cell) {
                HouseMaterial::Stone
            } else {
                self.material()
            }
        })
    }
    pub(crate) fn convert_room_to_stone(&self, cell: CellId) -> Result<Self, FarmError> {
        if !matches!(
            self.room_material(cell),
            Some(HouseMaterial::Wood | HouseMaterial::Clay)
        ) {
            return Err(invalid("Parlor requires a wooden or clay room"));
        }
        let mut next = self.clone();
        next.0.stone_rooms.insert(cell);
        if next.0.stone_rooms.len() == next.room_count() {
            next.0.material = HouseMaterial::Stone;
            next.0.stone_rooms.clear();
        }
        self.validate_poppy_transition(&mut next)?;
        Ok(next)
    }

    pub fn room_markers(&self) -> &BTreeSet<RoomMarker> {
        &self.0.room_markers
    }
    pub(crate) fn skybridge_count(
        &self,
        source: crate::occupation_sources::PhysicalRuleSource,
    ) -> u32 {
        self.0
            .skybridges
            .iter()
            .filter(|marker| marker.source == source)
            .count() as u32
    }
    pub(crate) fn available_skybridge_edges(&self) -> impl Iterator<Item = EdgeId> + '_ {
        self.farm_edges().filter(|&edge| {
            self.room_edge(edge) && !self.0.skybridges.iter().any(|marker| marker.edge == edge)
        })
    }
    pub(crate) fn place_skybridge(
        &self,
        edge: EdgeId,
        source: crate::occupation_sources::PhysicalRuleSource,
    ) -> Result<Self, FarmError> {
        if source.card != crate::CardId::Skybridge
            || source.validate().is_err()
            || !self
                .available_skybridge_edges()
                .any(|candidate| candidate == edge)
        {
            return Err(invalid("Skybridge needs a new shared edge between rooms"));
        }
        let mut next = self.clone();
        next.0.skybridges.insert(SkybridgeMarker { edge, source });
        Ok(next)
    }
    pub(crate) fn can_mark_room(&self, room: CellId, card: crate::cards::CardId) -> bool {
        matches!(self.cell(room), Cell::Room)
            && !self
                .0
                .room_markers
                .iter()
                .any(|mark| mark.room == room && mark.source.card == card)
    }
    pub(crate) fn mark_room(&self, marker: RoomMarker) -> Result<Self, FarmError> {
        if marker.source.validate().is_err()
            || room_marker_material(marker.source.card).is_none()
            || !self.can_mark_room(marker.room, marker.source.card)
        {
            return Err(invalid(
                "room marker requires an unmarked room and valid source",
            ));
        }
        let mut next = self.clone();
        next.0.room_markers.insert(marker);
        Ok(next)
    }
    pub fn room_count(&self) -> usize {
        self.0
            .cells
            .iter()
            .chain(self.added_cells().iter().map(|(_, cell)| cell))
            .filter(|c| matches!(c, Cell::Room))
            .count()
    }
    pub(crate) fn fenced_room_count(&self) -> usize {
        self.0.fenced_rooms.len()
    }
    fn without_added_wooden_room(&self, room: CellId) -> Result<Self, FarmError> {
        if self.room_material(room) != Some(HouseMaterial::Wood)
            || matches!(room, CellId(0) | CellId(1))
            || !matches!(self.cell(room), Cell::Room)
        {
            return Err(invalid("requires an added wooden room"));
        }
        let mut next = self.clone();
        *next.cell_mut(room) = Cell::Empty;
        next.0.fenced_rooms.remove(&room);
        next.0
            .skybridges
            .retain(|marker| !room.edges().contains(&marker.edge));
        next.0.room_markers.retain(|marker| marker.room != room);
        if !connected(
            &next
                .active_cells()
                .filter(|&cell| matches!(next.cell(cell), Cell::Room))
                .collect(),
        ) {
            return Err(invalid("the house must remain connected"));
        }
        Ok(next)
    }
    pub(crate) fn downsize_wooden_room(
        &self,
        room: CellId,
        fences: &[EdgeId],
    ) -> Result<Self, FarmError> {
        let next = self.without_added_wooden_room(room)?;
        if fences.is_empty() {
            next.validate()?;
            return Ok(next);
        }
        next.plan(FarmPlan::Fence {
            edges: fences.to_vec(),
        })
        .map(|(farm, _)| farm)
    }
    pub(crate) fn downsizing_choices(&self, maximum_fences: u32) -> Vec<(CellId, Vec<EdgeId>)> {
        let mut choices = Vec::new();
        for room in self.active_cells() {
            let Ok(next) = self.without_added_wooden_room(room) else {
                continue;
            };
            if next.validate().is_ok() {
                choices.push((room, vec![]));
            }
            if maximum_fences > 0 {
                choices.extend(
                    next.legal_fence_plans(maximum_fences)
                        .into_iter()
                        .map(|plan| {
                            let FarmPlan::Fence { edges } = plan else {
                                unreachable!("fence enumerator only produces fence plans");
                            };
                            (room, edges)
                        }),
                );
            }
        }
        choices
    }
    pub fn family_room_count(&self) -> usize {
        self.room_count() + usize::from(self.0.stable_family_room.is_some())
    }
    pub fn stable_family_room(&self) -> Option<CellId> {
        self.0.stable_family_room
    }
    pub fn convert_stable_to_family_room(&self, cell: CellId) -> Result<Self, FarmError> {
        if self.0.stable_family_room.is_some() || !self.stables().contains(&cell) {
            return Err(invalid("family room requires an unconverted built stable"));
        }
        let mut next = self.clone();
        next.0.stable_family_room = Some(cell);
        self.validate_poppy_transition(&mut next)?;
        Ok(next)
    }
    pub(crate) fn without_returned_stables(&self, stables: &[CellId]) -> Result<Self, FarmError> {
        unique(stables)?;
        let removable = self.stables();
        if stables
            .iter()
            .any(|cell| !removable.contains(cell) || self.stable_family_room() == Some(*cell))
        {
            return Err(invalid("requires existing stables available for return"));
        }
        let mut next = self.clone();
        for cell in stables {
            next.0.stables.remove(cell);
            next.0.purpose_markers.remove(cell);
        }
        Ok(next)
    }
    pub fn remodel_stable_to_room(&self, stable: CellId, room: CellId) -> Result<Self, FarmError> {
        if self.material() != HouseMaterial::Wood {
            return Err(invalid(
                "remodeling requires a removable stable and wooden house",
            ));
        }
        self.without_returned_stables(&[stable])?
            .plan(FarmPlan::Build {
                rooms: vec![room],
                stables: vec![],
            })
            .map(|(farm, _)| farm)
    }
    pub fn fields(&self) -> Vec<CellId> {
        self.active_cells()
            .filter(|c| matches!(self.cell(*c), Cell::Field { .. }))
            .collect()
    }
    pub(crate) fn temporary_grain_source(
        &self,
        cell: CellId,
    ) -> Option<crate::occupation_sources::RuleSource> {
        match self.0.purpose_markers.get(&cell) {
            Some(FarmPurposeMarker::TemporaryGrain { source }) => Some(*source),
            _ => None,
        }
    }
    pub(crate) fn temporary_grain_fields(
        &self,
    ) -> impl Iterator<Item = (CellId, crate::occupation_sources::RuleSource)> + '_ {
        self.0.purpose_markers.keys().filter_map(|&cell| {
            self.temporary_grain_source(cell)
                .map(|source| (cell, source))
        })
    }
    pub(crate) fn discard_temporary_grain(
        &mut self,
        mut remove: impl FnMut(crate::occupation_sources::RuleSource) -> bool,
    ) {
        let cells: Vec<_> = self
            .temporary_grain_fields()
            .filter_map(|(cell, source)| remove(source).then_some(cell))
            .collect();
        for cell in cells {
            self.0.purpose_markers.remove(&cell);
            self.0.cells[cell.index()] = Cell::Empty;
        }
    }
    fn permanent_fields(&self) -> BTreeSet<CellId> {
        self.fields()
            .into_iter()
            .filter(|&cell| self.temporary_grain_source(cell).is_none())
            .collect()
    }
    pub fn field_stacks(&self, cell: CellId) -> &[CropStack] {
        match self.cell(cell) {
            Cell::Field { stacks, .. } => stacks,
            _ => &[],
        }
    }
    pub(crate) fn has_grain_square(&self) -> bool {
        self.fields().into_iter().any(|anchor| {
            let (x, y) = (anchor.x(), anchor.y());
            [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)]
                .into_iter()
                .all(|(x, y)| {
                    CellId::at(x, y).is_some_and(|cell| {
                        self.field_stacks(cell)
                            .iter()
                            .any(|stack| stack.crop == Crop::Grain)
                    })
                })
        })
    }

    pub fn planted_field_count(&self, crop: Crop) -> u32 {
        self.fields()
            .iter()
            .filter(|&&cell| {
                self.field_stacks(cell)
                    .iter()
                    .any(|stack| stack.crop == crop)
            })
            .count() as u32
    }
    pub fn planted_crop_stack_count(&self, crop: Crop) -> u32 {
        self.fields()
            .iter()
            .flat_map(|&cell| self.field_stacks(cell))
            .filter(|stack| stack.crop == crop)
            .count() as u32
    }
    pub(crate) fn crop_field_equivalent_count(&self) -> u32 {
        self.fields()
            .iter()
            .map(|&cell| {
                let paired_grain = matches!(self.field_stacks(cell), [a,b] if a.crop == Crop::Grain && b.crop == Crop::Grain);
                1 + u32::from(paired_grain)
            })
            .sum()
    }
    pub(crate) fn return_empty_field(&self, field: CellId) -> Result<Self, FarmError> {
        if !matches!(self.cell(field), Cell::Field{stacks,..} if stacks.is_empty())
            || self.0.purpose_markers.contains_key(&field)
        {
            return Err(invalid("only an empty ordinary field can be returned"));
        }
        let mut next = self.clone();
        *next.cell_mut(field) = Cell::Empty;
        self.validate_poppy_transition(&mut next)?;
        Ok(next)
    }
    pub(crate) fn single_cell_fence_plans(
        &self,
        maximum: u32,
    ) -> impl Iterator<Item = FarmPlan> + '_ {
        self.active_cells().filter_map(move |cell| {
            if !matches!(self.cell(cell), Cell::Empty)
                || self.0.purpose_markers.contains_key(&cell)
                || self.is_pasture_cell(cell)
            {
                return None;
            }
            let mut edges: Vec<_> = cell
                .edges()
                .into_iter()
                .filter(|e| !self.fences().contains(e))
                .collect();
            edges.sort();
            if edges.is_empty() || edges.len() as u32 > maximum {
                return None;
            }
            let plan = FarmPlan::Fence { edges };
            let after = self.plan(plan.clone()).ok()?.0;
            let change = self.pasture_change(&after);
            (change.newly_enclosed.len() == 1 && change.newly_enclosed[0].cells.len() == 1)
                .then_some(plan)
        })
    }
    pub fn empty_fields(&self) -> Vec<CellId> {
        self.fields()
            .into_iter()
            .filter(|&cell| {
                self.field_stacks(cell).is_empty() && !self.0.purpose_markers.contains_key(&cell)
            })
            .collect()
    }
    pub(crate) fn unfenced_stable_count(&self) -> u32 {
        self.stables()
            .into_iter()
            .filter(|&cell| Some(cell) != self.stable_family_room() && !self.is_pasture_cell(cell))
            .count() as u32
    }
    pub fn stables(&self) -> BTreeSet<CellId> {
        self.0
            .stables
            .iter()
            .copied()
            .filter(|cell| {
                !matches!(
                    self.0.purpose_markers.get(cell),
                    Some(FarmPurposeMarker::WineCellar {})
                )
            })
            .collect()
    }
    pub(crate) fn largest_adjacent_stable_group(&self) -> u32 {
        let mut remaining = self.stables();
        let mut largest = 0;
        while let Some(first) = remaining.pop_first() {
            let mut group = 1;
            let mut visit = vec![first];
            while let Some(cell) = visit.pop() {
                for neighbor in self.neighbors(cell) {
                    if remaining.remove(&neighbor) {
                        group += 1;
                        visit.push(neighbor);
                    }
                }
            }
            largest = largest.max(group);
        }
        largest
    }
    pub fn shared_wall_source(&self) -> Option<crate::occupation_sources::RuleSource> {
        self.0.shared_wall_source
    }
    pub(crate) fn set_shared_wall_source(
        &mut self,
        source: Option<crate::occupation_sources::RuleSource>,
    ) -> Result<(), FarmError> {
        if self.0.shared_wall_source == source {
            return Ok(());
        }
        if source.is_some_and(|source| {
            source.card() != crate::CardId::SharedWall
                || source.activation_event_id() == 0
                || source.user() >= crate::PLAYER_COUNT
        }) {
            return Err(invalid("invalid Shared Wall source"));
        }
        let mut next = self.clone();
        let removed = next.0.shared_wall_source.is_some() && source.is_none();
        let original_source = next.0.shared_wall_source;
        let former_islands: Vec<_> = next
            .pastures()
            .into_iter()
            .filter(|pasture| {
                boundary_edges(&pasture.cells)
                    .iter()
                    .all(|edge| next.house_wall(*edge))
            })
            .collect();
        next.0.shared_wall_source = source;
        if removed {
            // Physical completion survives card loss; free house boundaries do not.
            for island in former_islands {
                if boundary_edges(&island.cells).is_subset(&next.0.fences)
                    && !next
                        .0
                        .detached_pastures
                        .iter()
                        .any(|old| old.cells == island.cells)
                {
                    next.0.detached_pastures.push(DetachedPasture {
                        cells: island.cells,
                        source: original_source.expect("removed wall source").physical(),
                    });
                }
            }
        }
        let bound = next.pasture_boundary_fences();
        if removed {
            next.0
                .incomplete_fences
                .extend(next.0.fences.difference(&bound).copied());
        }
        next.0
            .incomplete_fences
            .retain(|edge| !bound.contains(edge));
        self.validate_poppy_transition(&mut next)?;
        *self = next;
        Ok(())
    }
    fn house_wall(&self, edge: EdgeId) -> bool {
        self.0.shared_wall_source.is_some()
            && self
                .edge_cells(edge)
                .any(|cell| matches!(self.cell(cell), Cell::Room))
    }
    fn pasture_boundary_fences(&self) -> BTreeSet<EdgeId> {
        let pastures = self.pastures();
        self.0
            .fences
            .iter()
            .copied()
            .filter(|edge| {
                self.edge_cells(*edge).any(|cell| {
                    self.0.fenced_rooms.contains(&cell)
                        || pastures.iter().any(|pasture| pasture.cells.contains(&cell))
                })
            })
            .collect()
    }
    pub(crate) fn detached_pasture_sources(
        &self,
    ) -> impl Iterator<Item = crate::occupation_sources::PhysicalRuleSource> + '_ {
        self.0
            .detached_pastures
            .iter()
            .map(|pasture| pasture.source)
    }
    fn detached_pasture(&self, cells: &BTreeSet<CellId>) -> bool {
        boundary_edges(cells)
            .iter()
            .all(|edge| self.house_wall(*edge))
            || self
                .0
                .detached_pastures
                .iter()
                .any(|pasture| cells.is_subset(&pasture.cells))
    }
    fn detached_pasture_cells(&self) -> BTreeSet<CellId> {
        self.pastures()
            .into_iter()
            .filter(|pasture| self.detached_pasture(&pasture.cells))
            .flat_map(|pasture| pasture.cells)
            .collect()
    }
    fn connected_pasture_cells(&self) -> BTreeSet<CellId> {
        self.pastures()
            .into_iter()
            .filter(|pasture| !self.detached_pasture(&pasture.cells))
            .flat_map(|pasture| pasture.cells)
            .collect()
    }
    pub fn fences(&self) -> &BTreeSet<EdgeId> {
        &self.0.fences
    }
    fn empty_cell_iter(&self) -> impl Iterator<Item = CellId> + '_ {
        let pastures = self.pastures();
        self.active_cells().filter(move |cell| {
            matches!(self.cell(*cell), Cell::Empty)
                && !self.0.stables.contains(cell)
                && !self.0.purpose_markers.contains_key(cell)
                && !pastures.iter().any(|pasture| pasture.cells.contains(cell))
        })
    }
    pub(crate) fn fully_used(&self) -> bool {
        self.unused_cell_iter().next().is_none()
    }
    pub fn empty_cells(&self) -> Vec<CellId> {
        self.empty_cell_iter().collect()
    }
    pub(crate) fn construction_empty_cells(&self) -> Vec<CellId> {
        let mut cells = self.empty_cells();
        if !self.0.poppy_fields.is_empty() && self.unused_cells().len() > 1 {
            cells.retain(|cell| !self.0.poppy_fields.contains(cell));
        }
        cells
    }
    fn adjacent_to_room(&self, cell: CellId) -> bool {
        self.neighbors(cell)
            .any(|neighbor| matches!(self.cell(neighbor), Cell::Room))
    }

    pub(crate) fn unused_house_neighbors(&self) -> u32 {
        self.empty_cells()
            .into_iter()
            .filter(|&cell| self.adjacent_to_room(cell))
            .count() as u32
    }

    pub(crate) fn room_construction_cells(&self) -> Vec<CellId> {
        let mut cells = self.construction_empty_cells();
        cells.extend(
            self.0
                .purpose_markers
                .keys()
                .copied()
                .filter(|&cell| self.franki_stone(cell).is_some()),
        );
        cells.sort_unstable();
        cells
    }
    pub fn legal_room_cells(&self) -> Vec<CellId> {
        self.room_construction_cells()
            .into_iter()
            .filter(|&cell| self.adjacent_to_room(cell))
            .collect()
    }
    pub(crate) fn independent_field_plowing(&self) -> bool {
        self.0.landscape_fields == Some(LandscapeFields::IndependentPlowing)
    }
    pub(crate) fn set_independent_field_plowing(&mut self, active: bool) {
        if active {
            self.0.landscape_fields = Some(LandscapeFields::IndependentPlowing);
        } else if self.independent_field_plowing() {
            self.0.landscape_fields = (!connected(&self.fields().into_iter().collect()))
                .then_some(LandscapeFields::ExistingGroups);
        }
    }
    pub fn legal_field_cells(&self) -> Vec<CellId> {
        if self.independent_field_plowing() {
            return self.construction_empty_cells();
        }
        let fields = self.permanent_fields();
        self.construction_empty_cells()
            .into_iter()
            .filter(|c| fields.is_empty() || self.neighbors(*c).any(|n| fields.contains(&n)))
            .collect()
    }
    pub fn legal_stable_cells(&self) -> Vec<CellId> {
        if self.used_stable_pieces() >= STABLE_PIECE_LIMIT {
            return vec![];
        }
        let locked = !self.0.poppy_fields.is_empty() && self.unused_cells().len() > 1;
        self.active_cells()
            .filter(|cell| !locked || !self.0.poppy_fields.contains(cell))
            .filter(|c| {
                matches!(self.cell(*c), Cell::Empty)
                    && !self.0.stables.contains(c)
                    && !self.0.purpose_markers.contains_key(c)
            })
            .collect()
    }
    /// Small deterministic candidates for CLI/Bot policies. Full multi-cell
    /// plans remain accepted by `plan`; this helper is not exhaustive.
    pub fn legal_single_plans(&self) -> Vec<FarmPlan> {
        let mut result = Vec::new();
        result.extend(
            self.legal_room_cells()
                .into_iter()
                .map(|cell| FarmPlan::Build {
                    rooms: vec![cell],
                    stables: vec![],
                }),
        );
        result.extend(
            self.legal_stable_cells()
                .into_iter()
                .map(|cell| FarmPlan::Build {
                    rooms: vec![],
                    stables: vec![cell],
                }),
        );
        result.extend(
            self.legal_field_cells()
                .into_iter()
                .map(|cell| FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells: vec![cell],
                }),
        );
        if self.material() != HouseMaterial::Stone {
            result.push(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            });
        }
        result
    }
    pub(crate) fn payment_enumeration_may_be_large(
        stock: &Inventory,
        room_costs: &[Inventory],
        stable_costs: &[Vec<Inventory>],
        maximum_rooms: usize,
    ) -> bool {
        let stock_total: u64 = [Good::Wood, Good::Clay, Good::Stone, Good::Reed]
            .into_iter()
            .map(|good| u64::from(stock.get(&good).copied().unwrap_or(0)))
            .sum();
        let cheapest = room_costs
            .iter()
            .map(|cost| cost.values().map(|&n| u64::from(n)).sum::<u64>())
            .min()
            .unwrap_or(u64::MAX);
        let affordable_rooms = if cheapest <= 1 {
            maximum_rooms
        } else {
            maximum_rooms.min(
                usize::try_from(stock_total.saturating_add(1) / (cheapest - 1))
                    .unwrap_or(usize::MAX),
            )
        };
        let stable_count = stable_costs.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let mut combinations = stable_count;
        for _ in 0..affordable_rooms {
            combinations = combinations.saturating_mul(room_costs.len().max(1));
            if combinations > 64 {
                return true;
            }
        }
        combinations > 64
    }

    /// All affordable build plans. Room order is meaningful to the staged
    /// resolver, which builds one room at a time, so every executable room
    /// sequence is retained. Stable sets are sorted because they are one
    /// atomic operation.
    /// Each result retains one index into the quoted base alternatives per room.
    /// Affordability is checked after each selected room against remaining stock.
    pub fn legal_build_plans(
        &self,
        stock: &Inventory,
        room_costs: &[Inventory],
        stable_costs: &[Vec<Inventory>],
        options: BuildPlanOptions<'_>,
    ) -> Vec<(
        FarmPlan,
        Vec<usize>,
        usize,
        Option<crate::wood_carver::FarmDiscount>,
    )> {
        self.legal_build_plans_with_room_wood(stock, room_costs, stable_costs, options, false)
    }

    pub(crate) fn legal_build_plans_with_room_wood(
        &self,
        stock: &Inventory,
        room_costs: &[Inventory],
        stable_costs: &[Vec<Inventory>],
        options: BuildPlanOptions<'_>,
        branch_collector: bool,
    ) -> Vec<(
        FarmPlan,
        Vec<usize>,
        usize,
        Option<crate::wood_carver::FarmDiscount>,
    )> {
        use crate::wood_carver::FarmDiscount;
        let BuildPlanOptions {
            wood_carver,
            stable_stone_payment,
            stable_wood_costs,
            maximum_rooms,
            single_room_costs,
            franki_room_costs,
            compact_designer,
            stored_reed,
            expert_builder,
        } = options;
        let stored_available = stored_reed.map_or(0, |budget| budget.available);
        let builder_available =
            expert_builder.map_or_else(Default::default, |budget| budget.available);
        let mut total_stock = stock.clone();
        if branch_collector {
            crate::branch_collector::supply_wood(&mut total_stock);
        }
        for (good, amount) in builder_available.goods() {
            let quantity = total_stock.entry(good).or_default();
            *quantity = quantity.saturating_add(amount);
        }
        if stored_available > 0 {
            *total_stock.entry(Good::Reed).or_default() = total_stock
                .get(&Good::Reed)
                .copied()
                .unwrap_or(0)
                .saturating_add(stored_available);
        }
        let compact = compact_designer
            && Self::payment_enumeration_may_be_large(
                &total_stock,
                room_costs,
                stable_costs,
                maximum_rooms,
            );
        let mut states = std::collections::VecDeque::from([(
            Vec::new(),
            Vec::new(),
            stock.clone(),
            stored_available,
            builder_available,
            None,
            branch_collector,
        )]);
        let mut farms = BTreeMap::from([(Vec::new(), self.clone())]);
        let mut stable_geometry = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let mut per_geometry = BTreeMap::new();
        let mut plans = BTreeSet::new();
        while let Some((
            rooms,
            choices,
            remaining,
            stored_remaining,
            builder_remaining,
            selected,
            wood_receipt_available,
        )) = states.pop_front()
        {
            let farm = farms.get(&rooms).expect("planned farm").clone();
            let stable_plans = stable_geometry.entry(rooms.clone()).or_insert_with(|| {
                let possible = if stable_wood_costs.is_some() {
                    stable_subsets(&farm, stable_costs.len().saturating_sub(1))
                } else {
                    vec![Vec::new()]
                };
                possible
                    .into_iter()
                    .filter(|stables| {
                        (!rooms.is_empty() || !stables.is_empty())
                            && self
                                .plan(FarmPlan::Build {
                                    rooms: rooms.clone(),
                                    stables: stables.clone(),
                                })
                                .is_ok()
                    })
                    .collect::<Vec<_>>()
            });
            for stables in stable_plans.iter() {
                let geometry = (rooms.clone(), stables.clone());
                if compact && per_geometry.get(&geometry).copied().unwrap_or(0) >= 4 {
                    continue;
                }
                let Some(payments) = stable_costs.get(stables.len()) else {
                    continue;
                };
                'payments: for (stable_choice, base) in payments.iter().enumerate() {
                    let mut discounts = vec![selected];
                    if wood_carver
                        && selected.is_none()
                        && !stables.is_empty()
                        && base.get(&Good::Wood).is_some_and(|amount| *amount > 0)
                    {
                        discounts.push(Some(FarmDiscount::Stables {}));
                    }
                    for discount in discounts {
                        let mut cost = base.clone();
                        if discount == Some(FarmDiscount::Stables {}) {
                            *cost.get_mut(&Good::Wood).expect("positive stable Wood") -= 1;
                        }
                        let wood = cost.remove(&Good::Wood).unwrap_or(0);
                        if !affordable_inventory(&remaining, &cost) {
                            continue;
                        }
                        let available_wood = remaining.get(&Good::Wood).copied().unwrap_or(0);
                        let available_stone = remaining
                            .get(&Good::Stone)
                            .copied()
                            .unwrap_or(0)
                            .saturating_sub(cost.get(&Good::Stone).copied().unwrap_or(0));
                        let covered = if stable_stone_payment {
                            available_stone.saturating_mul(2)
                        } else {
                            0
                        };
                        if wood > available_wood.saturating_add(covered) {
                            continue;
                        }
                        if plans.insert((
                            rooms.clone(),
                            stables.clone(),
                            choices.clone(),
                            stable_choice,
                            discount,
                        )) {
                            let count = per_geometry.entry(geometry.clone()).or_insert(0usize);
                            *count += 1;
                            if compact && *count >= 4 {
                                break 'payments;
                            }
                        }
                    }
                }
            }
            if rooms.len() >= maximum_rooms
                || single_room_costs.is_some_and(|flags| choices.iter().any(|&index| flags[index]))
            {
                continue;
            }
            let room_cells = farm.legal_room_cells();
            for (index, cost) in room_costs.iter().enumerate() {
                if !rooms.is_empty() && single_room_costs.is_some_and(|flags| flags[index]) {
                    continue;
                }
                for &cell in &room_cells {
                    let franki = farm.franki_stone(cell).is_some();
                    if franki_room_costs.is_some_and(|flags| flags[index]) && !franki {
                        continue;
                    }
                    let mut discounts = vec![selected];
                    if wood_carver
                        && selected.is_none()
                        && self.material() == HouseMaterial::Wood
                        && cost.get(&Good::Wood).is_some_and(|n| *n > 0)
                    {
                        discounts.push(Some(FarmDiscount::Room { cell }));
                    }
                    for discount in discounts {
                        let mut payment = cost.clone();
                        if discount == Some(FarmDiscount::Room { cell }) {
                            *payment.get_mut(&Good::Wood).expect("positive quoted wood") -= 1;
                        }
                        let card_reed = stored_reed
                            .and_then(|budget| budget.room_amounts.get(index).copied())
                            .unwrap_or(0);
                        if card_reed > stored_remaining
                            || card_reed > payment.get(&Good::Reed).copied().unwrap_or(0)
                        {
                            continue;
                        }
                        if card_reed > 0 {
                            *payment.get_mut(&Good::Reed).expect("positive room Reed") -= card_reed;
                        }
                        let earns_wood = wood_receipt_available
                            && crate::branch_collector::uses_clay_or_stone(&payment);
                        let stock =
                            crate::branch_collector::projected_stock(&remaining, earns_wood);
                        let materials = expert_builder
                            .and_then(|budget| budget.room_amounts.get(index).copied())
                            .unwrap_or_default();
                        let Some(next_builder) = builder_remaining.checked_sub(materials) else {
                            continue;
                        };
                        if !materials.is_empty()
                            && crate::farm_actions::pay_inventory(&mut payment, &materials.goods())
                                .is_err()
                        {
                            continue;
                        }
                        if !affordable_inventory(&stock, &payment) {
                            continue;
                        }
                        let next_stored = stored_remaining - card_reed;
                        let mut after_pay = stock.into_owned();
                        for (&good, &amount) in &payment {
                            *after_pay.entry(good).or_default() -= amount;
                        }
                        after_pay.retain(|_, amount| *amount > 0);
                        if franki {
                            let stone = after_pay.entry(Good::Stone).or_default();
                            let Some(total) = stone.checked_add(1) else {
                                continue;
                            };
                            *stone = total;
                        }
                        let mut next_rooms = rooms.clone();
                        next_rooms.push(cell);
                        let wood_receipt_available = wood_receipt_available && !earns_wood;
                        if compact
                            && !seen.insert((
                                next_rooms.clone(),
                                after_pay.clone(),
                                next_stored,
                                next_builder,
                                discount,
                                wood_receipt_available,
                            ))
                        {
                            continue;
                        }
                        if !farms.contains_key(&next_rooms) {
                            let next = farm
                                .plan(FarmPlan::Build {
                                    rooms: vec![cell],
                                    stables: vec![],
                                })
                                .expect("legal room cell builds");
                            farms.insert(next_rooms.clone(), next.0);
                        }
                        let mut next_choices = choices.clone();
                        next_choices.push(index);
                        states.push_back((
                            next_rooms,
                            next_choices,
                            after_pay,
                            next_stored,
                            next_builder,
                            discount,
                            wood_receipt_available,
                        ));
                    }
                }
            }
        }
        plans
            .into_iter()
            .map(|(rooms, stables, choices, stable_choice, discount)| {
                (
                    FarmPlan::Build { rooms, stables },
                    choices,
                    stable_choice,
                    discount,
                )
            })
            .collect()
    }

    /// One canonical candidate per affordable site-to-crop assignment.
    /// Explicit commands retain their planting order and crop-stack ID allocation;
    /// listing equivalent orders would multiply choices without changing the crops.
    pub fn legal_sow_plans(&self, stock: &Inventory) -> Vec<FarmPlan> {
        let sites = self
            .empty_fields()
            .into_iter()
            .map(|cell| crate::crop_fields::SowCandidate {
                site: cell.into(),
                crops: vec![Crop::Grain, Crop::Vegetable],
            })
            .collect::<Vec<_>>();
        crate::crop_fields::sow_plans(&sites, stock, None, None)
    }

    /// Cheap exact existence check used while listing worker-placement spaces.
    pub fn has_legal_sow_plan(&self, stock: &Inventory) -> bool {
        !self.empty_fields().is_empty()
            && (stock.get(&Good::Grain).copied().unwrap_or(0) > 0
                || stock.get(&Good::Vegetable).copied().unwrap_or(0) > 0)
    }

    /// Complete fence plans within the caller's new-piece budget. Instead of
    /// selecting from all 38 board edges, this enumerates connected empty-cell pasture regions, their
    /// required outer boundary, and optional internal separators. `plan` is
    /// still the final oracle for the completed edge set.
    pub fn legal_fence_plans(&self, maximum_new_fences: u32) -> Vec<FarmPlan> {
        let eligible: Vec<_> = self
            .active_cells()
            .filter(|&cell| {
                matches!(self.cell(cell), Cell::Empty)
                    && !matches!(
                        self.0.purpose_markers.get(&cell),
                        Some(FarmPurposeMarker::WagonFort {} | FarmPurposeMarker::CardSite { .. })
                    )
            })
            .collect();
        let existing = self.fences().clone();
        let required_cells = self.connected_pasture_cells();
        let detached_cells = self.detached_pasture_cells();
        let max_new = maximum_new_fences.min(15) as usize;
        let mut unique = BTreeSet::new();

        for mask in 1usize..(1usize << eligible.len()) {
            let region: BTreeSet<_> = eligible
                .iter()
                .enumerate()
                .filter_map(|(index, &cell)| (mask & (1usize << index) != 0).then_some(cell))
                .collect();
            if !required_cells.is_subset(&region)
                || !connected(&region.difference(&detached_cells).copied().collect())
            {
                continue;
            }
            let boundary: BTreeSet<_> = boundary_edges(&region)
                .into_iter()
                .filter(|edge| !self.house_wall(*edge))
                .collect();
            let required: BTreeSet<_> = existing.union(&boundary).copied().collect();
            if required.len() > 15 {
                continue;
            }
            let separators: Vec<_> = self
                .farm_edges()
                .filter(|edge| {
                    if required.contains(edge) {
                        return false;
                    }
                    let mut cells = self.edge_cells(*edge);
                    let (Some(left), Some(right)) = (cells.next(), cells.next()) else {
                        return false;
                    };
                    let left = region.contains(&left);
                    let right = region.contains(&right);
                    left && right || self.house_wall(*edge) && (left || right)
                })
                .collect();
            let mandatory_new = required.difference(&existing).count();
            if mandatory_new > max_new {
                continue;
            }
            let remaining = (15 - required.len()).min(max_new - mandatory_new);
            let context = FenceCandidateContext {
                existing: &existing,
                required: &required,
                separators: &separators,
            };
            self.collect_fence_plans(&context, 0, remaining, &mut BTreeSet::new(), &mut unique);
        }

        unique
            .into_iter()
            .map(|edges| FarmPlan::Fence { edges })
            .collect()
    }

    pub(crate) fn room_fence_plans(
        &self,
        maximum: u32,
    ) -> impl Iterator<Item = (Vec<EdgeId>, Farm)> + '_ {
        self.active_cells().filter_map(move |room| {
            if !matches!(self.cell(room), Cell::Room) || self.0.fenced_rooms.contains(&room) {
                return None;
            }
            let mut edges: Vec<_> = room
                .edges()
                .into_iter()
                .filter(|edge| !self.0.fences.contains(edge))
                .collect();
            if edges.is_empty() || edges.len() > maximum as usize {
                return None;
            }
            edges.sort_unstable();
            let (after, _) = self
                .plan_with_room_fencing(
                    FarmPlan::Fence {
                        edges: edges.clone(),
                    },
                    true,
                )
                .ok()?;
            Some((edges, after))
        })
    }

    pub(crate) fn carpenter_fence_plans(&self, maximum: u32) -> Vec<FarmPlan> {
        let mut all = BTreeSet::new();
        for plan in self.legal_fence_plans(maximum) {
            if let FarmPlan::Fence { edges } = plan {
                all.insert(edges);
            }
        }
        for (perimeter, after) in self.room_fence_plans(maximum) {
            let remaining = maximum - perimeter.len() as u32;
            if remaining > 0 {
                for plan in after.legal_fence_plans(remaining) {
                    if let FarmPlan::Fence { mut edges } = plan {
                        edges.extend(&perimeter);
                        edges.sort_unstable();
                        all.insert(edges);
                    }
                }
            }
            all.insert(perimeter);
        }
        all.into_iter()
            .map(|edges| FarmPlan::Fence { edges })
            .collect()
    }

    /// Exact short-circuiting existence check used while listing action spaces.
    pub fn has_legal_fence_plan(&self, maximum_new_fences: u32) -> bool {
        let eligible: Vec<_> = self
            .active_cells()
            .filter(|&cell| {
                matches!(self.cell(cell), Cell::Empty)
                    && !matches!(
                        self.0.purpose_markers.get(&cell),
                        Some(FarmPurposeMarker::WagonFort {} | FarmPurposeMarker::CardSite { .. })
                    )
            })
            .collect();
        let existing = self.fences().clone();
        let required_cells = self.connected_pasture_cells();
        let detached_cells = self.detached_pasture_cells();
        let max_new = maximum_new_fences.min(15) as usize;

        for mask in 1usize..(1usize << eligible.len()) {
            let region: BTreeSet<_> = eligible
                .iter()
                .enumerate()
                .filter_map(|(index, &cell)| (mask & (1usize << index) != 0).then_some(cell))
                .collect();
            if !required_cells.is_subset(&region)
                || !connected(&region.difference(&detached_cells).copied().collect())
            {
                continue;
            }
            let boundary: BTreeSet<_> = boundary_edges(&region)
                .into_iter()
                .filter(|edge| !self.house_wall(*edge))
                .collect();
            let required: BTreeSet<_> = existing.union(&boundary).copied().collect();
            if required.len() > 15 {
                continue;
            }
            let separators: Vec<_> = self
                .farm_edges()
                .filter(|edge| {
                    if required.contains(edge) {
                        return false;
                    }
                    let mut cells = self.edge_cells(*edge);
                    let (Some(left), Some(right)) = (cells.next(), cells.next()) else {
                        return false;
                    };
                    let left = region.contains(&left);
                    let right = region.contains(&right);
                    left && right || self.house_wall(*edge) && (left || right)
                })
                .collect();
            let mandatory_new = required.difference(&existing).count();
            if mandatory_new > max_new {
                continue;
            }
            let remaining = (15 - required.len()).min(max_new - mandatory_new);
            let context = FenceCandidateContext {
                existing: &existing,
                required: &required,
                separators: &separators,
            };
            if self.has_fence_plan(&context, 0, remaining, &mut BTreeSet::new()) {
                return true;
            }
        }
        false
    }

    fn collect_fence_plans(
        &self,
        context: &FenceCandidateContext<'_>,
        index: usize,
        remaining: usize,
        selected: &mut BTreeSet<EdgeId>,
        result: &mut BTreeSet<Vec<EdgeId>>,
    ) {
        let final_edges: BTreeSet<_> = context.required.union(selected).copied().collect();
        let edges: Vec<_> = final_edges.difference(context.existing).copied().collect();
        if !edges.is_empty() {
            let plan = FarmPlan::Fence {
                edges: edges.clone(),
            };
            if self.plan(plan).ok().is_some() {
                result.insert(edges);
            }
        }
        if index == context.separators.len() || selected.len() == remaining {
            return;
        }

        self.collect_fence_plans(context, index + 1, remaining, selected, result);
        selected.insert(context.separators[index]);
        self.collect_fence_plans(context, index + 1, remaining, selected, result);
        selected.remove(&context.separators[index]);
    }

    fn has_fence_plan(
        &self,
        context: &FenceCandidateContext<'_>,
        index: usize,
        remaining: usize,
        selected: &mut BTreeSet<EdgeId>,
    ) -> bool {
        let final_edges: BTreeSet<_> = context.required.union(selected).copied().collect();
        let edges: Vec<_> = final_edges.difference(context.existing).copied().collect();
        if !edges.is_empty()
            && self
                .plan(FarmPlan::Fence {
                    edges: edges.clone(),
                })
                .ok()
                .is_some()
        {
            return true;
        }
        if index == context.separators.len() || selected.len() == remaining {
            return false;
        }

        if self.has_fence_plan(context, index + 1, remaining, selected) {
            return true;
        }
        selected.insert(context.separators[index]);
        let found = self.has_fence_plan(context, index + 1, remaining, selected);
        selected.remove(&context.separators[index]);
        found
    }
    pub fn room_cost(&self, count: u32) -> Result<Inventory, FarmError> {
        if count > 15 {
            return Err(invalid("room count exceeds farm size"));
        }
        Ok(
            [(self.material().good(), count * 5), (Good::Reed, count * 2)]
                .into_iter()
                .filter(|(_, n)| *n > 0)
                .collect(),
        )
    }
    pub fn renovation_cost(&self, route: RenovationRoute) -> Result<Inventory, FarmError> {
        let good = route.destination(self.material())?.good();
        let rooms = self.room_count() - self.0.stone_rooms.len();
        Ok([(good, rooms as u32), (Good::Reed, 1)].into())
    }
    pub fn cost(&self, plan: FarmPlan) -> Result<Inventory, FarmError> {
        self.plan(plan).map(|(_, cost)| cost)
    }
    pub fn plan(&self, plan: FarmPlan) -> Result<(Self, Inventory), FarmError> {
        self.plan_with_room_fencing(plan, false)
    }

    pub(crate) fn plan_with_room_fencing(
        &self,
        plan: FarmPlan,
        may_fence_room: bool,
    ) -> Result<(Self, Inventory), FarmError> {
        let mut next = self.clone();
        let mut cost = Inventory::new();
        match plan {
            FarmPlan::Build { rooms, stables } => {
                if rooms.is_empty() && stables.is_empty() {
                    return Err(invalid("build requires at least one room or stable"));
                }
                unique(&rooms)?;
                unique(&stables)?;
                if self.used_stable_pieces() + stables.len() > STABLE_PIECE_LIMIT {
                    return Err(invalid("at most four stables"));
                }
                let empty = self.unused_cells();
                for cell in &rooms {
                    if !empty.contains(cell) {
                        return Err(invalid(
                            "room requires an empty unfenced cell without a stable",
                        ));
                    }
                    *next.cell_mut(*cell) = Cell::Room;
                    next.0.purpose_markers.remove(cell);
                }
                if !connected(
                    &self
                        .active_cells()
                        .filter(|c| matches!(next.cell(*c), Cell::Room))
                        .collect(),
                ) {
                    return Err(invalid("all new rooms must connect to the house"));
                }
                for cell in &stables {
                    if !matches!(next.cell(*cell), Cell::Empty)
                        || next.0.purpose_markers.contains_key(cell)
                        || !next.0.stables.insert(*cell)
                    {
                        return Err(invalid(
                            "stable requires an empty cell or pasture without another stable",
                        ));
                    }
                }
                cost = self.room_cost(rooms.len() as u32)?;
                add(&mut cost, Good::Wood, stables.len() as u32 * 2);
            }
            FarmPlan::Renovate { route } => {
                cost = self.renovation_cost(route)?;
                next.0.material = route.destination(self.material())?;
                if next.material() == HouseMaterial::Stone {
                    next.0.stone_rooms.clear();
                }
            }
            FarmPlan::Plow { cells, source } => {
                if matches!(
                    source,
                    crate::PlowSource::Card {
                        card: crate::CardId::RotherhamPlow
                    }
                ) && !matches!(cells.as_slice(), [a,b] if a.x().abs_diff(b.x()) > 1 || a.y().abs_diff(b.y()) > 1)
                {
                    return Err(invalid(
                        "Rotherham Plow requires two non-neighboring fields",
                    ));
                }
                if cells.is_empty() {
                    return Err(invalid("plowing requires a cell"));
                }
                unique(&cells)?;
                let empty = self.empty_cells();
                for &cell in &cells {
                    if !empty.contains(&cell) {
                        return Err(invalid(
                            "field requires an empty unfenced cell without a stable",
                        ));
                    }
                    let id = FieldId(next.0.next_field_id);
                    next.0.next_field_id = next
                        .0
                        .next_field_id
                        .checked_add(1)
                        .ok_or_else(|| invalid("field IDs exhausted"))?;
                    *next.cell_mut(cell) = Cell::Field { id, stacks: vec![] };
                }
                let legal = match self.0.landscape_fields {
                    Some(LandscapeFields::IndependentPlowing) => {
                        connected(&cells.into_iter().collect())
                    }
                    Some(LandscapeFields::ExistingGroups)
                        if !self.permanent_fields().is_empty() =>
                    {
                        connected_from(
                            &next.permanent_fields(),
                            self.permanent_fields().into_iter().collect(),
                        )
                    }
                    _ => connected(&next.permanent_fields()),
                };
                if !legal {
                    return Err(invalid("new fields must satisfy field adjacency"));
                }
            }
            FarmPlan::ReplaceStablesWithFields { stables, cells } => {
                if !(1..=2).contains(&stables.len()) || stables.len() != cells.len() {
                    return Err(invalid(
                        "return one or two stables and plow the same number of fields",
                    ));
                }
                return self
                    .without_returned_stables(&stables)?
                    .plan(FarmPlan::Plow {
                        cells,
                        source: crate::PlowSource::Ordinary,
                    });
            }
            FarmPlan::Sow { plantings } | FarmPlan::SowWithSmallholder { plantings } => {
                return self.plan_sow(
                    &plantings,
                    crate::crop_fields::SowBase::Ordinary,
                    None,
                    false,
                    None,
                    None,
                );
            }
            FarmPlan::SowWithScarecrow {
                plantings, cell, ..
            } => {
                return self.plan_sow(
                    &plantings,
                    crate::crop_fields::SowBase::Ordinary,
                    Some(cell),
                    false,
                    None,
                    None,
                );
            }
            FarmPlan::Fence { edges } => {
                if edges.is_empty() {
                    return Err(invalid("fencing requires a new fence"));
                }
                unique(&edges)?;
                if next.used_fence_pieces() + edges.len() > 15 {
                    return Err(invalid("at most fifteen fences"));
                }
                for edge in &edges {
                    if !next.0.fences.insert(*edge) {
                        return Err(invalid("cannot rebuild an existing fence"));
                    }
                }
                if may_fence_room {
                    let room = {
                        let mut completed = next.active_cells().filter(|&room| {
                            matches!(self.cell(room), Cell::Room)
                                && !self.0.fenced_rooms.contains(&room)
                                && room.edges().iter().any(|edge| edges.contains(edge))
                                && room.edges().iter().all(|edge| next.0.fences.contains(edge))
                        });
                        let room = completed.next();
                        if completed.next().is_some() {
                            return Err(invalid("at most one room may be fenced in a round"));
                        }
                        room
                    };
                    next.0.fenced_rooms.extend(room);
                }
                let bound = next.pasture_boundary_fences();
                if edges.iter().any(|edge| !bound.contains(edge)) {
                    return Err(invalid("new fences must bound a complete pasture"));
                }
                next.0
                    .incomplete_fences
                    .retain(|edge| !bound.contains(edge));
                next.validate_fences()?;
                cost.insert(Good::Wood, edges.len() as u32);
            }
        }
        let room_markers = std::mem::take(&mut next.0.room_markers);
        next.0.room_markers = room_markers
            .into_iter()
            .filter(|marker| matches!(next.cell(marker.room), Cell::Room))
            .collect();
        let skybridges = std::mem::take(&mut next.0.skybridges);
        next.0.skybridges = skybridges
            .into_iter()
            .filter(|marker| next.room_edge(marker.edge))
            .collect();
        self.validate_poppy_transition(&mut next)?;
        Ok((next, cost))
    }
    pub(crate) fn plan_sow(
        &self,
        plantings: &[Planting],
        base: crate::crop_fields::SowBase,
        scarecrow: Option<CellId>,
        resow: bool,
        mixed_field: Option<CellId>,
        permaculturist: Option<crate::occupation_sources::RuleSource>,
    ) -> Result<(Self, Inventory), FarmError> {
        let mut next = self.clone();
        let mut cost = Inventory::new();
        if plantings.is_empty() {
            return Err(invalid("sowing requires an empty field"));
        }
        unique(
            &plantings
                .iter()
                .map(|p| p.site.cultivation_site())
                .collect::<Vec<_>>(),
        )?;
        if let Some(cell) = scarecrow {
            if !matches!(self.cell(cell), Cell::Field { stacks, .. } if stacks.is_empty()) {
                return Err(invalid("Scarecrow requires an empty physical field"));
            }
            if !plantings
                .iter()
                .any(|p| p.site == cell.into() && p.crop == Crop::Grain)
            {
                return Err(invalid(
                    "Scarecrow requires a newly sown physical grain field",
                ));
            }
        }
        for planting in plantings {
            if matches!(planting.crop, Crop::Wood | Crop::Food) {
                return Err(invalid("wood and food can only be sown on a card site"));
            }
            let cell = planting
                .site
                .farm_cell()
                .map_err(|message| invalid(&message))?;
            if next.0.purpose_markers.contains_key(&cell)
                && self.temporary_grain_source(cell).is_none()
            {
                return Err(invalid("a purpose-marked field cannot be sown"));
            }
            if matches!(planting.site, SowSite::FarmStack { .. })
                && (!resow || self.field_stacks(cell).is_empty())
            {
                return Err(invalid(
                    "stack resow requires a planted field and active permission",
                ));
            }
            if let Some(source) = permaculturist
                && planting.site == cell.into()
                && planting.crop == Crop::Grain
                && matches!(self.cell(cell), Cell::Empty)
                && self.empty_cells().contains(&cell)
            {
                let id = FieldId(next.0.next_field_id);
                next.0.next_field_id = next
                    .0
                    .next_field_id
                    .checked_add(1)
                    .ok_or_else(|| invalid("field IDs exhausted"))?;
                *next.cell_mut(cell) = Cell::Field { id, stacks: vec![] };
                next.0
                    .purpose_markers
                    .insert(cell, FarmPurposeMarker::TemporaryGrain { source });
            }
            if !next.has_cell(cell) {
                return Err(invalid("sowing requires a farm space"));
            }
            let mut next_stack_id = next.0.next_stack_id;
            let mixed = mixed_field == Some(cell) && next.temporary_grain_source(cell).is_none();
            match next.cell_mut(cell) {
                Cell::Field { stacks, .. }
                    if stacks.is_empty()
                        || (mixed
                            && matches!(stacks.as_slice(), [stack] if stack.crop.companion() == Some(planting.crop))) =>
                {
                    stacks.push(create_crop_stack(
                        &mut next_stack_id,
                        planting.crop,
                        base.initial_count(planting.crop),
                    )?);
                    add(&mut cost, planting.crop.good(), 1);
                }
                Cell::Field { stacks, .. } if resow => {
                    let stack_index = match planting.site {
                        SowSite::FarmStack { stack_index, .. } => stack_index,
                        _ if stacks.len() == 1 => 0,
                        _ => return Err(invalid("multiple planted stacks require a chosen stack")),
                    };
                    let stack = stacks
                        .get_mut(stack_index)
                        .filter(|stack| stack.crop == planting.crop)
                        .ok_or_else(|| invalid("resowing requires a stack of the selected crop"))?;
                    stack.count = stack
                        .count
                        .checked_add(base.initial_count(planting.crop))
                        .ok_or_else(|| invalid("crop count overflow"))?;
                    add(&mut cost, planting.crop.good(), 1);
                }
                _ => {
                    return Err(invalid(
                        "sowing requires a distinct empty field for every seed",
                    ));
                }
            }
            next.0.next_stack_id = next_stack_id;
        }
        if let Some(cell) = scarecrow {
            let new = create_crop_stack(
                &mut next.0.next_stack_id,
                Crop::Grain,
                base.initial_count(Crop::Grain),
            )?;
            let Cell::Field { stacks, .. } = next.cell_mut(cell) else {
                unreachable!("validated field")
            };
            stacks.push(new);
            add(&mut cost, Good::Grain, 1);
            add(&mut cost, Good::Wood, 1);
        }
        self.validate_poppy_transition(&mut next)?;
        Ok((next, cost))
    }
    pub(crate) fn plant_supply_grain(&mut self) -> Result<Vec<crate::CropStackRef>, FarmError> {
        self.empty_fields()
            .into_iter()
            .map(|cell| {
                let new = create_crop_stack(&mut self.0.next_stack_id, Crop::Grain, 1)?;
                let Cell::Field { id: field, stacks } = self.cell_mut(cell) else {
                    unreachable!("empty field was enumerated")
                };
                let reference = crate::CropStackRef::Farm {
                    cell,
                    field: *field,
                    stack: new.id,
                };
                stacks.push(new);
                Ok(reference)
            })
            .collect()
    }

    /// Removes one crop from each occupied field; the resolver owns the receive
    /// events. Depleted stacks disappear while the field identity remains.
    pub fn harvest_fields(&mut self) -> Inventory {
        let stacks: Vec<_> = self
            .fields()
            .iter()
            .flat_map(|&cell| self.field_stacks(cell))
            .map(|stack| stack.id)
            .collect();
        let mut harvest = Inventory::new();
        for id in stacks {
            for (good, count) in self.harvest_stack(id).expect("collected live stack") {
                add(&mut harvest, good, count);
            }
        }
        harvest
    }
    /// Stack identities survive depletion of a sibling in the same field.
    pub fn harvest_stack(&mut self, id: CropStackId) -> Result<Inventory, FarmError> {
        self.withdraw_crop_stack(id, 1)
    }
    pub fn withdraw_crop_stack(
        &mut self,
        id: CropStackId,
        amount: u32,
    ) -> Result<Inventory, FarmError> {
        if amount == 0 {
            return Err(invalid("crop withdrawal must be positive"));
        }
        let (id_cell, index) = self
            .active_cells()
            .find_map(|cell| {
                self.field_stacks(cell)
                    .iter()
                    .position(|stack| stack.id == id)
                    .map(|index| (cell, index))
            })
            .ok_or_else(|| invalid("crop stack no longer exists"))?;
        let temporary = self.temporary_grain_source(id_cell).is_some();
        let cell = self.cell_mut(id_cell);
        let Cell::Field { stacks, .. } = cell else {
            unreachable!("located crop stack requires an existing field");
        };
        if stacks[index].count < amount {
            return Err(invalid("crop withdrawal exceeds live stack"));
        }
        let harvest = [(stacks[index].crop.good(), amount)].into();
        stacks[index].count -= amount;
        if stacks[index].count == 0 {
            stacks.remove(index);
            if temporary {
                *cell = Cell::Empty;
                self.0.purpose_markers.remove(&id_cell);
            }
        }
        Ok(harvest)
    }
    /// RUL033 and later additions place goods directly on each live stack.
    pub fn add_to_crop_stack(&mut self, id: CropStackId, amount: u32) -> Result<(), FarmError> {
        let totals = self.crops();
        for cell in self.cell_states_mut() {
            if let Cell::Field { stacks, .. } = cell
                && let Some(stack) = stacks.iter_mut().find(|stack| stack.id == id)
            {
                totals
                    .get(&stack.crop.good())
                    .copied()
                    .unwrap_or(0)
                    .checked_add(amount)
                    .ok_or_else(|| invalid("total crop count overflow"))?;
                stack.count = stack
                    .count
                    .checked_add(amount)
                    .ok_or_else(|| invalid("crop count overflow"))?;
                return Ok(());
            }
        }
        Err(invalid("crop stack no longer exists"))
    }
    pub fn crops(&self) -> Inventory {
        let mut result = Inventory::new();
        for &cell in &self.fields() {
            for stack in self.field_stacks(cell) {
                add(&mut result, stack.crop.good(), stack.count);
            }
        }
        result
    }
    pub fn pastures(&self) -> Vec<Pasture> {
        if self.0.fences.is_empty() && self.0.shared_wall_source.is_none() {
            return Vec::new();
        }
        let ordinary_stables = self.stables();
        let mut unseen: BTreeSet<_> = self
            .active_cells()
            .filter(|cell| {
                !self.0.fenced_rooms.contains(cell)
                    && (self.0.shared_wall_source.is_none()
                        || !matches!(self.cell(*cell), Cell::Room))
            })
            .collect();
        let mut result = vec![];
        while let Some(first) = unseen.pop_first() {
            let mut cells = BTreeSet::from([first]);
            let mut pending = vec![first];
            let mut closed = true;
            while let Some(cell) = pending.pop() {
                for edge in cell.edges() {
                    if self.0.fences.contains(&edge) || self.house_wall(edge) {
                        continue;
                    }
                    let adjacent: Vec<_> = self.edge_cells(edge).collect();
                    if adjacent.len() == 1 {
                        closed = false;
                    }
                    for neighbor in adjacent {
                        if unseen.remove(&neighbor) {
                            cells.insert(neighbor);
                            pending.push(neighbor);
                        }
                    }
                }
            }
            if closed
                && (self.0.shared_wall_source.is_none()
                    || cells.iter().all(|cell| {
                        matches!(self.cell(*cell), Cell::Empty)
                            && !matches!(
                                self.0.purpose_markers.get(cell),
                                Some(
                                    FarmPurposeMarker::WagonFort {}
                                        | FarmPurposeMarker::CardSite { .. }
                                )
                            )
                    }))
            {
                let stables = cells.intersection(&ordinary_stables).count();
                let animal_stables = cells
                    .intersection(&ordinary_stables)
                    .filter(|&&cell| {
                        Some(cell) != self.0.stable_family_room && !self.is_bee_stable(cell)
                    })
                    .count();
                result.push(Pasture {
                    capacity: cells.len() as u32 * 2 * (1 << animal_stables),
                    cells,
                    stables,
                });
            }
        }
        result
    }
    pub fn animal_capacities(&self) -> Vec<AnimalCapacity> {
        let pastures = self.pastures();
        let mut result = vec![AnimalCapacity {
            pen: AnimalPen::House {},
            capacities: [1; 3],
            sharing: AnimalSharing::SingleSpecies,
            constraint: None,
        }];
        result.extend(
            self.stables()
                .iter()
                .filter(|&&cell| {
                    Some(cell) != self.0.stable_family_room && !self.is_bee_stable(cell)
                })
                .filter(|cell| !pastures.iter().any(|p| p.cells.contains(cell)))
                .map(|&cell| AnimalCapacity {
                    pen: AnimalPen::UnfencedStable { cell },
                    capacities: [1; 3],
                    sharing: AnimalSharing::SingleSpecies,
                    constraint: None,
                }),
        );
        result.extend(pastures.iter().map(|p| AnimalCapacity {
            pen: AnimalPen::Pasture { anchor: p.anchor() },
            capacities: [p.capacity; 3],
            sharing: AnimalSharing::SingleSpecies,
            constraint: None,
        }));
        result
    }
    pub fn is_pasture_cell(&self, cell: CellId) -> bool {
        self.pastures().iter().any(|p| p.cells.contains(&cell))
    }
    fn unused_cell_iter(&self) -> impl Iterator<Item = CellId> + '_ {
        self.empty_cell_iter()
            .chain(self.0.purpose_markers.iter().filter_map(|(&cell, marker)| {
                matches!(marker, FarmPurposeMarker::FrankiStone { .. }).then_some(cell)
            }))
    }
    pub fn unused_cells(&self) -> BTreeSet<CellId> {
        self.unused_cell_iter().collect()
    }
    pub fn pasture_change(&self, after: &Farm) -> PastureChange {
        let before = self.pastures();
        let after = after.pastures();
        let old_cells: BTreeSet<_> = before
            .iter()
            .flat_map(|p| p.cells.iter().copied())
            .collect();
        let newly_enclosed = after
            .iter()
            .filter(|p| p.cells.is_disjoint(&old_cells))
            .cloned()
            .collect();
        PastureChange {
            before,
            after,
            newly_enclosed,
            previously_unused_cells: self.unused_cells(),
        }
    }
    pub fn scoring_field_count(&self) -> usize {
        self.fields().len() - usize::from(self.claimed_field().is_some())
    }
    /// Farm categories only; personal grain/vegetables are included. Families,
    /// livestock, cards, and begging are intentionally scored by their owners.
    pub fn score(&self, personal_stock: &Inventory) -> FarmScore {
        let crops = self.crops();
        let grain = u64::from(crops.get(&Good::Grain).copied().unwrap_or(0))
            + u64::from(personal_stock.get(&Good::Grain).copied().unwrap_or(0));
        let vegetables = u64::from(crops.get(&Good::Vegetable).copied().unwrap_or(0))
            + u64::from(personal_stock.get(&Good::Vegetable).copied().unwrap_or(0));
        let pastures = self.pastures();
        FarmScore {
            fields: match self.scoring_field_count() {
                0 | 1 => -1,
                n => (n as i32 - 1).min(4),
            },
            pastures: count_score(pastures.len() as u64),
            grain: match grain {
                0 => -1,
                1..=3 => 1,
                4..=5 => 2,
                6..=7 => 3,
                _ => 4,
            },
            vegetables: count_score(vegetables),
            rooms: self
                .active_cells()
                .filter_map(|cell| self.room_material(cell))
                .map(|material| match material {
                    HouseMaterial::Wood => 0,
                    HouseMaterial::Clay => 1,
                    HouseMaterial::Stone => 2,
                })
                .sum(),
            unused_cells: -(self.unused_cells().len() as i32),
            fenced_stables: pastures.iter().map(|p| p.stables as i32).sum(),
        }
    }
    pub fn validate(&self) -> Result<(), FarmError> {
        match &self.0.land_patch {
            Some(FarmLandPatch::Covered { cells })
                if cells[0] >= cells[1]
                    || cells.iter().any(|cell| {
                        !cell.is_original() || !matches!(self.0.cells[cell.index()], Cell::Empty)
                    })
                    || !cells[0].neighbors().contains(&cells[1]) =>
            {
                return Err(invalid("invalid covered farm spaces"));
            }
            Some(FarmLandPatch::Added { cells })
                if !Self::legal_annex(&[cells[0].0, cells[1].0]) =>
            {
                return Err(invalid("invalid added farm spaces"));
            }
            _ => {}
        }
        if self
            .0
            .cells
            .iter()
            .chain(self.added_cells().iter().map(|(_, cell)| cell))
            .any(|cell| matches!(cell, Cell::OutsideFarm))
        {
            return Err(invalid("unavailable farm space cannot be stored as a cell"));
        }
        if self
            .0
            .fences
            .iter()
            .chain(&self.0.incomplete_fences)
            .any(|&edge| self.edge_cells(edge).next().is_none())
        {
            return Err(invalid("fences must border a farm space"));
        }

        if self
            .0
            .cosmography
            .is_some_and(|markers| markers.reed == markers.stone)
        {
            return Err(invalid("invalid Cosmographer marker sites"));
        }
        if !self.0.poppy_fields.is_empty() && !self.0.poppy_fields.is_subset(&self.unused_cells()) {
            return Err(FarmError::InvalidState(
                "Poppy Field markers require unused cells".into(),
            ));
        }
        if !self.0.stone_rooms.is_empty()
            && (self.material() == HouseMaterial::Stone
                || self.0.stone_rooms.len() >= self.room_count()
                || self
                    .0
                    .stone_rooms
                    .iter()
                    .any(|&cell| !matches!(self.cell(cell), Cell::Room)))
        {
            return Err(invalid(
                "individual stone rooms must belong to a mixed-material home",
            ));
        }
        let mut marks = BTreeSet::new();
        if self.0.room_markers.iter().any(|marker| {
            marker.source.validate().is_err()
                || room_marker_material(marker.source.card).is_none()
                || !matches!(self.cell(marker.room), Cell::Room)
                || !marks.insert((marker.room, marker.source.card))
        }) {
            return Err(FarmError::InvalidState("invalid room marker".into()));
        }
        let mut bridge_edges = BTreeSet::new();
        if self.0.skybridges.iter().any(|marker| {
            marker.source.card != crate::CardId::Skybridge
                || marker.source.validate().is_err()
                || !bridge_edges.insert(marker.edge)
                || !self.room_edge(marker.edge)
        }) {
            return Err(FarmError::InvalidState("invalid Skybridge marker".into()));
        }
        let mut sites = BTreeSet::new();
        for (&cell, marker) in &self.0.purpose_markers {
            let valid = match marker {
                FarmPurposeMarker::CardSite { card } => {
                    sites.insert(*card)
                        && matches!(self.cell(cell), Cell::Empty)
                        && !self.0.stables.contains(&cell)
                        && !self.is_pasture_cell(cell)
                }
                FarmPurposeMarker::ClaimedField {} | FarmPurposeMarker::AppleTree {} => {
                    matches!(self.cell(cell), Cell::Field { stacks, .. } if stacks.is_empty())
                }
                FarmPurposeMarker::FrankiStone { source } => {
                    source.card == crate::CardId::FrankiPile
                        && source.validate().is_ok()
                        && matches!(self.cell(cell), Cell::Empty)
                        && !self.0.stables.contains(&cell)
                        && !self.is_pasture_cell(cell)
                }
                FarmPurposeMarker::BeeStable { source } => {
                    source.card == crate::CardId::BeeKeeper
                        && source.validate().is_ok()
                        && self.0.stables.contains(&cell)
                }
                FarmPurposeMarker::TemporaryGrain { source } => {
                    source.card() == crate::CardId::Permaculturist
                        && match source {
                            crate::occupation_sources::RuleSource::Physical { source } => {
                                source.validate().is_ok()
                            }
                            crate::occupation_sources::RuleSource::Borrowed { source } => {
                                source.validate().is_ok()
                            }
                        }
                        && matches!(self.cell(cell), Cell::Field { stacks, .. }
                            if matches!(stacks.as_slice(), [CropStack { crop: Crop::Grain, count, .. }] if *count > 0))
                }
                FarmPurposeMarker::WineCellar {} => {
                    matches!(self.cell(cell), Cell::Empty)
                        && self.0.stables.contains(&cell)
                        && Some(cell) != self.0.stable_family_room
                }
                FarmPurposeMarker::WagonFort {} => {
                    matches!(self.cell(cell), Cell::Empty)
                        && !self.0.stables.contains(&cell)
                        && !self.is_pasture_cell(cell)
                }
                FarmPurposeMarker::TulipFood { remaining } => {
                    (1..=4).contains(remaining)
                        && matches!(self.cell(cell), Cell::Field { stacks, .. } if stacks.is_empty())
                }
                FarmPurposeMarker::HopsField { fences } => {
                    (1..=4).contains(fences)
                        && matches!(self.cell(cell), Cell::Field { stacks, .. } if stacks.is_empty())
                }
            };
            if !valid {
                return Err(FarmError::InvalidState(
                    "invalid purpose marker site or pieces".into(),
                ));
            }
        }
        if self
            .0
            .purpose_markers
            .values()
            .filter(|m| matches!(m, FarmPurposeMarker::WineCellar {}))
            .count()
            > 1
        {
            return Err(FarmError::InvalidState(
                "only one Wine Cellar may occupy a farm".into(),
            ));
        }
        if self
            .0
            .purpose_markers
            .values()
            .filter(|m| matches!(m, FarmPurposeMarker::HopsField { .. }))
            .count()
            > 1
        {
            return Err(FarmError::InvalidState(
                "only one Hops Field may occupy a farm".into(),
            ));
        }

        if self
            .0
            .purpose_markers
            .values()
            .filter(|m| matches!(m, FarmPurposeMarker::AppleTree {}))
            .count()
            > 1
        {
            return Err(FarmError::InvalidState(
                "only one Apple Tree may occupy a farm".into(),
            ));
        }
        if self
            .0
            .purpose_markers
            .values()
            .filter(|m| matches!(m, FarmPurposeMarker::ClaimedField {}))
            .count()
            > 1
        {
            return Err(FarmError::InvalidState(
                "only one Five Year Plan claim may occupy a farm".into(),
            ));
        }
        if self
            .0
            .purpose_markers
            .values()
            .filter(|marker| matches!(marker, FarmPurposeMarker::BeeStable { .. }))
            .count()
            > 1
        {
            return Err(FarmError::InvalidState(
                "only one Bee Keeper stable may occupy a farm".into(),
            ));
        }
        let rooms: BTreeSet<_> = self
            .active_cells()
            .filter(|c| matches!(self.cell(*c), Cell::Room))
            .collect();
        if rooms.len() < 2
            || !rooms.contains(&CellId(0))
            || !rooms.contains(&CellId(1))
            || !connected(&rooms)
        {
            return Err(FarmError::InvalidState(
                "house must contain the two original rooms and remain connected".into(),
            ));
        }
        if self.0.landscape_fields.is_none() && !connected(&self.permanent_fields()) {
            return Err(FarmError::InvalidState(
                "fields must remain connected".into(),
            ));
        }
        if self.used_stable_pieces() > STABLE_PIECE_LIMIT
            || self.0.storage_shed_stables.iter().any(|source| {
                source.card != crate::CardId::StorageShed || source.validate().is_err()
            })
            || self
                .0
                .stables
                .iter()
                .any(|c| !matches!(self.cell(*c), Cell::Empty))
        {
            return Err(FarmError::InvalidState("invalid stable placement".into()));
        }
        if self
            .0
            .stable_family_room
            .is_some_and(|cell| !self.0.stables.contains(&cell))
        {
            return Err(FarmError::InvalidState(
                "family room must occupy a built stable".into(),
            ));
        }
        let mut fields = BTreeSet::new();
        let mut identities = BTreeSet::new();
        let mut totals = BTreeMap::<Good, u64>::new();
        if self.0.next_field_id == 0 || self.0.next_stack_id == 0 {
            return Err(FarmError::InvalidState(
                "ID counters must be positive".into(),
            ));
        }
        for cell in self.active_cells().map(|cell| self.cell(cell)) {
            if let Cell::Field { id, stacks } = cell {
                if id.0 == 0 || id.0 >= self.0.next_field_id || !fields.insert(*id) {
                    return Err(FarmError::InvalidState(
                        "invalid or duplicate field identity".into(),
                    ));
                }
                if stacks.len() > 2
                    || matches!(stacks.as_slice(), [a,b] if !(a.crop == Crop::Grain && b.crop == Crop::Grain || a.crop.companion() == Some(b.crop)))
                {
                    return Err(FarmError::InvalidState(
                        "invalid pair of field crops".into(),
                    ));
                }
                for stack in stacks {
                    if stack.id.0 == 0
                        || stack.id.0 >= self.0.next_stack_id
                        || !identities.insert(stack.id)
                        || stack.count == 0
                        || matches!(stack.crop, Crop::Wood | Crop::Food)
                    {
                        return Err(FarmError::InvalidState("invalid crop stack".into()));
                    }
                    *totals.entry(stack.crop.good()).or_default() += u64::from(stack.count);
                }
            }
        }
        if totals.values().any(|&total| total > u64::from(u32::MAX)) {
            return Err(FarmError::InvalidState("total crop count overflow".into()));
        }
        if self
            .active_cells()
            .filter(|&cell| matches!(self.cell(cell), Cell::Maypole { .. }))
            .count()
            > 1
        {
            return Err(FarmError::InvalidState(
                "only one Maypole may occupy a farm".into(),
            ));
        }
        self.validate_fences()
    }
    fn validate_fences(&self) -> Result<(), FarmError> {
        if !self.0.incomplete_fences.is_subset(&self.0.fences)
            || self.0.shared_wall_source.is_some_and(|source| {
                source.card() != crate::CardId::SharedWall
                    || source.activation_event_id() == 0
                    || source.user() >= crate::PLAYER_COUNT
            })
        {
            return Err(invalid("invalid pasture boundary provenance"));
        }
        if self.0.fenced_rooms.iter().any(|&cell| {
            !matches!(self.cell(cell), Cell::Room)
                || !cell.edges().iter().all(|edge| self.0.fences.contains(edge))
        }) {
            return Err(invalid("a fenced room requires four physical fences"));
        }
        let mut detached_cells = BTreeSet::new();
        for pasture in &self.0.detached_pastures {
            if pasture.cells.is_empty()
                || !connected(&pasture.cells)
                || pasture.source.card != crate::CardId::SharedWall
                || pasture.source.validate().is_err()
                || !boundary_edges(&pasture.cells).is_subset(&self.0.fences)
                || pasture.cells.iter().any(|cell| {
                    !matches!(self.cell(*cell), Cell::Empty) || !detached_cells.insert(*cell)
                })
            {
                return Err(invalid("invalid retained detached pasture"));
            }
        }
        if self.used_fence_pieces() > 15 {
            return Err(invalid("at most fifteen fences"));
        }
        let pastures = self.pastures();
        let pasture_cells: BTreeSet<_> = pastures
            .iter()
            .flat_map(|p| p.cells.iter().copied())
            .collect();
        if pasture_cells
            .iter()
            .any(|c| !matches!(self.cell(*c), Cell::Empty))
        {
            return Err(invalid("pastures cannot enclose rooms or fields"));
        }
        if !connected(&self.connected_pasture_cells()) {
            return Err(invalid("pasture network must connect along cell edges"));
        }
        for edge in &self.0.fences {
            if !self
                .edge_cells(*edge)
                .any(|c| pasture_cells.contains(&c) || self.0.fenced_rooms.contains(&c))
                && !self.0.incomplete_fences.contains(edge)
            {
                return Err(invalid("every new fence must bound a complete pasture"));
            }
            let mut cells = self.edge_cells(*edge);
            if let (Some(left), Some(right)) = (cells.next(), cells.next())
                && pastures
                    .iter()
                    .any(|pasture| pasture.cells.contains(&left) && pasture.cells.contains(&right))
            {
                return Err(invalid("a fence cannot dangle inside a pasture"));
            }
        }
        Ok(())
    }
}
fn stable_subsets(farm: &Farm, maximum: usize) -> Vec<Vec<CellId>> {
    fn collect(
        cells: &[CellId],
        index: usize,
        remaining: usize,
        selected: &mut Vec<CellId>,
        result: &mut Vec<Vec<CellId>>,
    ) {
        result.push(selected.clone());
        if index == cells.len() || remaining == 0 {
            return;
        }
        for next in index..cells.len() {
            selected.push(cells[next]);
            collect(cells, next + 1, remaining - 1, selected, result);
            selected.pop();
        }
    }

    let cells = farm.legal_stable_cells();
    let mut result = Vec::new();
    collect(
        &cells,
        0,
        maximum.min(STABLE_PIECE_LIMIT.saturating_sub(farm.used_stable_pieces())),
        &mut Vec::new(),
        &mut result,
    );
    result
}

fn boundary_edges(cells: &BTreeSet<CellId>) -> BTreeSet<EdgeId> {
    cells
        .iter()
        .flat_map(|cell| cell.edges())
        .filter(|edge| {
            let mut adjacent = edge.adjacent_cells();
            match (adjacent.next(), adjacent.next()) {
                (Some(left), Some(right)) => !cells.contains(&left) || !cells.contains(&right),
                _ => true,
            }
        })
        .collect()
}

fn affordable_inventory(stock: &Inventory, cost: &Inventory) -> bool {
    cost.iter()
        .all(|(good, amount)| stock.get(good).copied().unwrap_or(0) >= *amount)
}

fn create_crop_stack(next_id: &mut u64, crop: Crop, count: u32) -> Result<CropStack, FarmError> {
    let id = CropStackId(*next_id);
    *next_id = next_id
        .checked_add(1)
        .ok_or_else(|| invalid("crop stack IDs exhausted"))?;
    Ok(CropStack { id, crop, count })
}

fn add(stock: &mut Inventory, good: Good, amount: u32) {
    if amount > 0 {
        *stock.entry(good).or_default() += amount;
    }
}
fn unique<T: Ord>(items: &[T]) -> Result<(), FarmError> {
    if items.iter().collect::<BTreeSet<_>>().len() != items.len() {
        Err(invalid("duplicate target"))
    } else {
        Ok(())
    }
}
fn connected(cells: &BTreeSet<CellId>) -> bool {
    let Some(first) = cells.first() else {
        return true;
    };
    connected_from(cells, vec![*first])
}
fn connected_from(cells: &BTreeSet<CellId>, mut pending: Vec<CellId>) -> bool {
    let mut seen = pending.iter().copied().collect::<BTreeSet<_>>();
    while let Some(cell) = pending.pop() {
        for next in cell.adjacent_cells() {
            if cells.contains(&next) && seen.insert(next) {
                pending.push(next);
            }
        }
    }
    seen.len() == cells.len()
}
fn count_score(count: u64) -> i32 {
    if count == 0 { -1 } else { count.min(4) as i32 }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(x: u8, y: u8) -> CellId {
        CellId::new(x, y).unwrap()
    }
    fn build(rooms: &[(u8, u8)], stables: &[(u8, u8)]) -> FarmPlan {
        FarmPlan::Build {
            rooms: rooms.iter().map(|&(x, y)| c(x, y)).collect(),
            stables: stables.iter().map(|&(x, y)| c(x, y)).collect(),
        }
    }
    fn plow(cells: &[(u8, u8)]) -> FarmPlan {
        FarmPlan::Plow {
            source: crate::PlowSource::Ordinary,
            cells: cells.iter().map(|&(x, y)| c(x, y)).collect(),
        }
    }
    fn boundary(cells: &[CellId]) -> Vec<EdgeId> {
        let mut edges = BTreeSet::new();
        for cell in cells {
            for edge in cell.edges() {
                if !edges.insert(edge) {
                    edges.remove(&edge);
                }
            }
        }
        edges.into_iter().collect()
    }
    fn fenced(farm: &Farm, cells: &[CellId]) -> Farm {
        let edges = boundary(cells)
            .into_iter()
            .filter(|e| !farm.fences().contains(e))
            .collect();
        farm.plan(FarmPlan::Fence { edges }).unwrap().0
    }
    #[test]
    fn fr_witches_dance_ground_adds_real_connected_spaces_for_construction_and_harvest() {
        let original = Farm::new();
        let original_wire = serde_json::to_value(&original).unwrap();
        assert!(original_wire.get("land_patch").is_none());
        let legacy: Farm = serde_json::from_value(original_wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&legacy).unwrap(), original_wire);
        let added = [CellId::at(1, -1).unwrap(), CellId::at(2, -1).unwrap()];
        let extended = original
            .change_farm_land(FarmLandChange::Extend { cells: added })
            .unwrap();
        assert_eq!(extended.active_cells().count(), 17);
        assert_eq!(
            extended.unused_cells().len(),
            original.unused_cells().len() + 2
        );
        assert_eq!(added[1].edges()[2], c(2, 0).edges()[0]);
        assert!(
            extended
                .edge_cells(c(2, 0).edges()[0])
                .any(|cell| cell == added[1])
        );

        let (built, _) = extended
            .plan(FarmPlan::Build {
                rooms: vec![added[0]],
                stables: vec![added[1]],
            })
            .unwrap();
        assert_eq!(built.room_count(), 3);
        assert!(built.stables().contains(&added[1]));
        assert!(
            built
                .animal_capacities()
                .iter()
                .any(|pen| { pen.pen == (AnimalPen::UnfencedStable { cell: added[1] }) })
        );

        let mut cultivated = extended
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![added[1], c(2, 0)],
            })
            .unwrap()
            .0;
        let plan = FarmPlan::Sow {
            plantings: vec![Planting {
                site: SowSite::FarmCell { cell: added[1] },
                crop: Crop::Grain,
            }],
        };
        cultivated = cultivated.plan(plan).unwrap().0;
        assert_eq!(cultivated.harvest_fields()[&Good::Grain], 1);
        assert_eq!(cultivated.crops()[&Good::Grain], 2);

        let paddock = FarmPlan::Fence {
            edges: boundary_edges(&added.into_iter().collect())
                .into_iter()
                .collect(),
        };
        assert!(extended.legal_fence_plans(6).contains(&paddock));
        let (fenced, _) = extended.plan(paddock).unwrap();
        assert_eq!(fenced.pastures()[0].capacity, 4);
        let saved = serde_json::to_value(&fenced).unwrap();
        let restored: Farm = serde_json::from_value(saved).unwrap();
        assert_eq!(restored, fenced);

        assert!(
            original
                .plan(FarmPlan::Build {
                    rooms: vec![added[0]],
                    stables: vec![]
                })
                .is_err()
        );
    }

    #[test]
    fn z_maypole_cell_remains_occupied_when_fallen() {
        for standing in [true, false] {
            let mut saved = serde_json::to_value(Farm::new()).unwrap();
            saved["cells"][2] = serde_json::json!({"kind":"maypole","standing":standing});
            let farm: Farm = serde_json::from_value(saved).unwrap();
            assert!(
                farm.plan(FarmPlan::Plow {
                    cells: vec![CellId::new(2, 0).unwrap()],
                    source: Default::default()
                })
                .is_err()
            );
            assert!(
                farm.plan(FarmPlan::Fence {
                    edges: CellId::new(2, 0).unwrap().edges().to_vec()
                })
                .is_err()
            );
        }
    }

    #[test]
    fn initial_geometry_and_typed_wire_indices() {
        let farm = Farm::new();
        assert_eq!(farm.room_count(), 2);
        assert_eq!(farm.material(), HouseMaterial::Wood);
        assert_eq!(farm.legal_room_cells(), vec![c(2, 0), c(0, 1), c(1, 1)]);
        assert_eq!(farm.empty_cells().len(), 13);
        assert_eq!(farm.legal_field_cells().len(), 13);
        assert!(serde_json::from_str::<CellId>("15").is_err());
        assert!(serde_json::from_str::<CellId>("-1").is_err());
        assert!(serde_json::from_str::<EdgeId>("38").is_err());
        assert_eq!(serde_json::from_str::<CellId>("14").unwrap(), c(4, 2));
        assert!(farm.room_cost(u32::MAX).is_err());
    }
    #[test]
    fn legacy_physical_planting_preserves_canonical_site_and_rejects_ambiguity() {
        let legacy: Planting = serde_json::from_value(serde_json::json!({
            "cell":14,"crop":"grain"
        }))
        .expect("old physical planting is unambiguous");
        assert_eq!(legacy.site, SowSite::FarmCell { cell: c(4, 2) });
        assert_eq!(
            serde_json::to_value(legacy).unwrap(),
            serde_json::json!({
                "site":{"kind":"farm_cell","cell":14},"crop":"grain"
            })
        );
        for value in [
            serde_json::json!({"cell":14,"site":{"kind":"farm_cell","cell":14},"crop":"grain"}),
            serde_json::json!({"cell":null,"site":{"kind":"card","card":"101018"},"crop":"vegetable"}),
            serde_json::json!({"cell":14,"site":null,"crop":"grain"}),
            serde_json::json!({"cell":14,"crop":"grain","extra":true}),
            serde_json::json!({"crop":"grain"}),
            serde_json::json!({"cell":15,"crop":"grain"}),
        ] {
            assert!(serde_json::from_value::<Planting>(value).is_err());
        }
    }

    #[test]
    fn conservator_renovation_routes_validate_material_and_destination_cost() {
        let wood = Farm::new();
        let next = FarmPlan::Renovate {
            route: RenovationRoute::NextMaterial,
        };
        let direct = FarmPlan::Renovate {
            route: RenovationRoute::DirectToStone,
        };
        let (clay, clay_cost) = wood.plan(next.clone()).unwrap();
        let (stone, stone_cost) = wood.plan(direct.clone()).unwrap();
        assert_eq!(clay.material(), HouseMaterial::Clay);
        assert_eq!(clay_cost, [(Good::Clay, 2), (Good::Reed, 1)].into());
        assert_eq!(stone.material(), HouseMaterial::Stone);
        assert_eq!(stone_cost, [(Good::Stone, 2), (Good::Reed, 1)].into());
        assert_eq!(clay.plan(next.clone()).unwrap().1, stone_cost);
        assert!(clay.plan(direct.clone()).is_err());
        assert!(stone.plan(next).is_err());
        assert!(stone.plan(direct.clone()).is_err());
        let wire = serde_json::to_string(&direct).unwrap();
        assert_eq!(serde_json::from_str::<FarmPlan>(&wire).unwrap(), direct);
        assert_eq!(wood.material(), HouseMaterial::Wood);
    }

    #[test]
    fn conservator_legacy_renovation_json_selects_only_next_material() {
        let next = FarmPlan::Renovate {
            route: RenovationRoute::NextMaterial,
        };
        assert_eq!(
            serde_json::from_str::<FarmPlan>(r#"{"type":"renovate"}"#).unwrap(),
            next
        );
        for route in ["null", "\"stone\"", "{}"] {
            let json = format!(r#"{{"type":"renovate","route":{route}}}"#);
            assert!(serde_json::from_str::<FarmPlan>(&json).is_err());
        }
        assert!(
            serde_json::from_str::<FarmPlan>(r#"{"type":"renovate","destination":"stone"}"#)
                .is_err()
        );
        let legacy =
            serde_json::json!({"type":"choose_farm","player":0,"plan":{"type":"renovate"}});
        assert_eq!(
            serde_json::from_value::<crate::Command>(legacy.clone()).unwrap(),
            crate::Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                player: 0,
                plan: next.clone(),
                room_costs: vec![]
            }
        );
        assert_eq!(
            serde_json::from_value::<crate::RecordDecision>(legacy).unwrap(),
            crate::RecordDecision::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                player: 0,
                plan: next,
                room_costs: vec![]
            }
        );
    }

    #[test]
    fn build_is_atomic_and_accepts_connected_batch_regardless_of_order() {
        let original = Farm::new();
        let (farm, cost) = original.plan(build(&[(3, 0), (2, 0)], &[(4, 2)])).unwrap();
        assert_eq!(cost, [(Good::Wood, 12), (Good::Reed, 4)].into());
        assert_eq!(farm.room_count(), 4);
        assert_eq!(farm.stables().len(), 1);
        assert_eq!(original.room_count(), 2);
        assert!(original.plan(build(&[(3, 0)], &[])).is_err());
        assert!(original.plan(build(&[(2, 0)], &[(2, 0)])).is_err());
        assert!(original.plan(build(&[(2, 0), (2, 0)], &[])).is_err());
        assert!(original.plan(build(&[], &[])).is_err());
    }
    #[test]
    fn renovations_advance_once_and_use_new_material_for_new_rooms() {
        let (clay, cost) = Farm::new()
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap();
        assert_eq!(cost, [(Good::Clay, 2), (Good::Reed, 1)].into());
        let (clay, cost) = clay.plan(build(&[(2, 0)], &[])).unwrap();
        assert_eq!(cost, [(Good::Clay, 5), (Good::Reed, 2)].into());
        let (stone, cost) = clay
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap();
        assert_eq!(stone.material(), HouseMaterial::Stone);
        assert_eq!(cost, [(Good::Stone, 3), (Good::Reed, 1)].into());
        assert!(
            stone
                .plan(FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial
                })
                .is_err()
        );
    }
    #[test]
    fn stables_have_physical_limit_and_cannot_share_rooms_or_fields() {
        let (farm, cost) = Farm::new()
            .plan(build(&[], &[(2, 0), (3, 0), (4, 0), (4, 1)]))
            .unwrap();
        assert_eq!(cost, [(Good::Wood, 8)].into());
        assert!(farm.legal_stable_cells().is_empty());
        assert!(farm.plan(build(&[], &[(4, 2)])).is_err());
        assert!(farm.plan(plow(&[(2, 0)])).is_err());
        assert!(Farm::new().plan(build(&[], &[(0, 0)])).is_err());
    }
    #[test]
    fn harvesting_one_stack_preserves_other_stacks_and_field_identity() {
        let (farm, _) = Farm::new().plan(plow(&[(2, 0), (3, 0)])).unwrap();
        let (mut farm, _) = farm
            .plan(FarmPlan::Sow {
                plantings: vec![
                    Planting {
                        site: (c(2, 0)).into(),
                        crop: Crop::Vegetable,
                    },
                    Planting {
                        site: (c(3, 0)).into(),
                        crop: Crop::Grain,
                    },
                ],
            })
            .unwrap();
        let (field_id, stack_id) = match farm.cell(c(2, 0)) {
            Cell::Field { id, stacks } => (*id, stacks[0].id),
            _ => unreachable!(),
        };
        let other = farm.cell(c(3, 0)).clone();
        for _ in 0..2 {
            assert_eq!(
                farm.harvest_stack(stack_id).unwrap(),
                [(Good::Vegetable, 1)].into()
            );
            assert_eq!(farm.cell(c(3, 0)), &other);
        }
        assert_eq!(
            farm.cell(c(2, 0)),
            &Cell::Field {
                id: field_id,
                stacks: vec![]
            }
        );
        let before = farm.clone();
        assert!(farm.harvest_stack(stack_id).is_err());
        assert_eq!(farm, before);
    }
    #[test]
    fn fields_require_adjacency_and_sowing_keeps_field_identity() {
        let (farm, _) = Farm::new().plan(plow(&[(4, 2)])).unwrap();
        assert!(farm.plan(plow(&[(2, 2)])).is_err());
        let (farm, _) = farm.plan(plow(&[(2, 2), (3, 2)])).unwrap();
        let field_id = match farm.cell(c(4, 2)) {
            Cell::Field { id, .. } => *id,
            _ => unreachable!(),
        };
        let (mut planted, cost) = farm
            .plan(FarmPlan::Sow {
                plantings: vec![
                    Planting {
                        site: (c(4, 2)).into(),
                        crop: Crop::Grain,
                    },
                    Planting {
                        site: (c(3, 2)).into(),
                        crop: Crop::Vegetable,
                    },
                ],
            })
            .unwrap();
        assert_eq!(cost, [(Good::Grain, 1), (Good::Vegetable, 1)].into());
        assert_eq!(planted.planted_field_count(Crop::Vegetable), 1);
        assert_eq!(planted.planted_field_count(Crop::Grain), 1);
        let stack_id = match planted.cell(c(4, 2)) {
            Cell::Field { stacks, .. } => stacks[0].id,
            _ => unreachable!(),
        };
        assert_eq!(
            planted.harvest_fields(),
            [(Good::Grain, 1), (Good::Vegetable, 1)].into()
        );
        assert_eq!(planted.planted_field_count(Crop::Vegetable), 1);
        assert_eq!(
            planted.harvest_fields(),
            [(Good::Grain, 1), (Good::Vegetable, 1)].into()
        );
        assert_eq!(planted.planted_field_count(Crop::Vegetable), 0);
        assert_eq!(planted.harvest_fields(), [(Good::Grain, 1)].into());
        assert_eq!(planted.planted_field_count(Crop::Vegetable), 0);
        assert!(planted.harvest_fields().is_empty());
        assert_eq!(
            planted.cell(c(4, 2)),
            &Cell::Field {
                id: field_id,
                stacks: vec![]
            }
        );
        let (planted, _) = planted
            .plan(FarmPlan::Sow {
                plantings: vec![Planting {
                    site: (c(4, 2)).into(),
                    crop: Crop::Vegetable,
                }],
            })
            .unwrap();
        match planted.cell(c(4, 2)) {
            Cell::Field { id, stacks } => {
                assert_eq!(*id, field_id);
                assert_ne!(stacks[0].id, stack_id);
            }
            _ => unreachable!(),
        }
    }
    #[test]
    fn sowing_rejects_duplicate_occupied_or_absent_fields_atomically() {
        let (farm, _) = Farm::new().plan(plow(&[(4, 2)])).unwrap();
        let p = Planting {
            site: (c(4, 2)).into(),
            crop: Crop::Grain,
        };
        assert!(
            farm.plan(FarmPlan::Sow {
                plantings: vec![p.clone(), p.clone()]
            })
            .is_err()
        );
        assert!(farm.plan(FarmPlan::Sow { plantings: vec![] }).is_err());
        assert!(
            Farm::new()
                .plan(FarmPlan::Sow {
                    plantings: vec![p.clone()]
                })
                .is_err()
        );
        let (planted, _) = farm
            .plan(FarmPlan::Sow {
                plantings: vec![p.clone()],
            })
            .unwrap();
        assert!(planted.plan(FarmPlan::Sow { plantings: vec![p] }).is_err());
        assert_eq!(farm.crops(), Inventory::new());
    }
    #[test]
    fn outer_boundary_needs_fences_and_no_dangling_or_disconnected_pastures() {
        let farm = Farm::new();
        let cell = c(4, 2);
        assert!(
            farm.plan(FarmPlan::Fence {
                edges: cell.edges()[..3].to_vec()
            })
            .is_err()
        );
        let (farm, cost) = farm
            .plan(FarmPlan::Fence {
                edges: cell.edges().to_vec(),
            })
            .unwrap();
        assert_eq!(cost, [(Good::Wood, 4)].into());
        assert_eq!(farm.pastures()[0].capacity, 2);
        assert!(!farm.empty_cells().contains(&cell));
        assert!(farm.plan(plow(&[(4, 2)])).is_err());
        assert!(
            farm.plan(FarmPlan::Fence {
                edges: boundary(&[c(2, 2)])
            })
            .is_err()
        );
        assert!(
            farm.plan(FarmPlan::Fence {
                edges: vec![c(0, 2).edges()[0]]
            })
            .is_err()
        );
        assert!(
            Farm::new()
                .plan(FarmPlan::Fence {
                    edges: boundary(&[c(0, 0)])
                })
                .is_err()
        );
    }
    #[test]
    fn fences_cannot_dangle_inside_an_enclosed_region() {
        let cells = [c(3, 1), c(4, 1), c(3, 2), c(4, 2)];
        let mut edges = boundary(&cells);
        edges.push(c(3, 1).edges()[1]);
        assert!(Farm::new().plan(FarmPlan::Fence { edges }).is_err());
    }
    #[test]
    fn splitting_existing_pasture_is_not_newly_enclosed_land() {
        let farm = fenced(&Farm::new(), &[c(3, 2), c(4, 2)]);
        let (split, cost) = farm
            .plan(FarmPlan::Fence {
                edges: vec![c(3, 2).edges()[1]],
            })
            .unwrap();
        assert_eq!(cost, [(Good::Wood, 1)].into());
        assert_eq!(split.pastures().len(), 2);
        assert!(farm.pasture_change(&split).newly_enclosed.is_empty());
        assert_eq!(Farm::new().pasture_change(&farm).newly_enclosed.len(), 1);
    }
    #[test]
    fn multiple_stables_multiply_whole_pasture_capacity_and_score() {
        let (farm, _) = Farm::new()
            .plan(build(&[], &[(3, 2), (4, 2), (2, 1)]))
            .unwrap();
        let before = farm.clone();
        let farm = fenced(&farm, &[c(3, 2), c(4, 2)]);
        assert_eq!(farm.pastures()[0].capacity, 16);
        assert_eq!(farm.score(&Inventory::new()).fenced_stables, 2);
        let change = before.pasture_change(&farm);
        assert!(!change.previously_unused_cells.contains(&c(3, 2)));
        assert!(!change.previously_unused_cells.contains(&c(4, 2)));
        assert_eq!(change.newly_enclosed.len(), 1);
    }
    #[test]
    fn fence_stock_limit_and_existing_edges_cannot_be_reused() {
        let farm = fenced(&Farm::new(), &[c(4, 2)]);
        assert!(
            farm.plan(FarmPlan::Fence {
                edges: vec![c(4, 2).edges()[0]]
            })
            .is_err()
        );
        assert!(
            Farm::new()
                .plan(FarmPlan::Fence {
                    edges: (0..16).map(EdgeId).collect()
                })
                .is_err()
        );
    }
    #[test]
    fn score_counts_field_crops_plus_stock_and_used_land() {
        let (farm, _) = Farm::new().plan(plow(&[(4, 2), (3, 2)])).unwrap();
        let (farm, _) = farm
            .plan(FarmPlan::Sow {
                plantings: vec![
                    Planting {
                        site: (c(4, 2)).into(),
                        crop: Crop::Grain,
                    },
                    Planting {
                        site: (c(3, 2)).into(),
                        crop: Crop::Vegetable,
                    },
                ],
            })
            .unwrap();
        let (farm, _) = farm
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap();
        let score = farm.score(&[(Good::Grain, 2), (Good::Vegetable, 1)].into());
        assert_eq!(
            score,
            FarmScore {
                fields: 1,
                pastures: -1,
                grain: 2,
                vegetables: 3,
                rooms: 2,
                unused_cells: -11,
                fenced_stables: 0
            }
        );
        assert_eq!(score.total(), -4);
        assert_eq!(Farm::new().score(&Inventory::new()).unused_cells, -13);
    }
    #[test]
    fn serde_round_trip_validates_geometry_ids_and_stacks() {
        let (farm, _) = Farm::new().plan(plow(&[(4, 2)])).unwrap();
        let (farm, _) = farm
            .plan(FarmPlan::Sow {
                plantings: vec![Planting {
                    site: (c(4, 2)).into(),
                    crop: Crop::Grain,
                }],
            })
            .unwrap();
        let json = serde_json::to_value(&farm).unwrap();
        assert_eq!(serde_json::from_value::<Farm>(json.clone()).unwrap(), farm);
        let mut bad = json.clone();
        bad["cells"][14]["stacks"][0]["count"] = 0.into();
        assert!(serde_json::from_value::<Farm>(bad).is_err());
        let mut bad = json.clone();
        bad["cells"][14]["id"] = 0.into();
        assert!(serde_json::from_value::<Farm>(bad).is_err());
        let mut bad = json.clone();
        bad["stables"] = serde_json::json!([0]);
        assert!(serde_json::from_value::<Farm>(bad).is_err());
        let mut bad = json.clone();
        bad["fences"] = serde_json::json!([38]);
        assert!(serde_json::from_value::<Farm>(bad).is_err());
        let mut bad = json.clone();
        bad["cells"][0]["unexpected"] = true.into();
        assert!(serde_json::from_value::<Farm>(bad).is_err());
        let mut bad = json;
        bad["unexpected"] = true.into();
        assert!(serde_json::from_value::<Farm>(bad).is_err());
    }
    #[test]
    fn candidates_are_valid_and_sow_candidates_use_available_seed() {
        for plan in Farm::new().legal_single_plans() {
            assert!(Farm::new().plan(plan).is_ok());
        }
        let (farm, _) = Farm::new().plan(plow(&[(4, 2)])).unwrap();
        assert!(farm.legal_sow_plans(&Inventory::new()).is_empty());
        assert_eq!(farm.legal_sow_plans(&[(Good::Grain, 1)].into()).len(), 1);
        assert_eq!(
            farm.legal_sow_plans(&[(Good::Grain, 1), (Good::Vegetable, 1)].into())
                .len(),
            2
        );
    }
    #[test]
    fn quoted_room_cost_cannot_overflow_when_combined_with_stables() {
        let farm = Farm::new();
        let stock = [(Good::Wood, u32::MAX)].into();
        let unit: Inventory = [(Good::Wood, u32::MAX)].into();
        let stable_costs: Vec<Vec<Inventory>> = (0..=4)
            .map(|count| vec![[(Good::Wood, count * 2)].into()])
            .collect();
        let plans = farm.legal_build_plans(
            &stock,
            &[unit],
            &stable_costs,
            BuildPlanOptions {
                wood_carver: false,
                stable_stone_payment: false,
                stable_wood_costs: Some(&[0, 2, 4, 6, 8]),
                maximum_rooms: 13,
                franki_room_costs: None,
                compact_designer: false,
                single_room_costs: None,
                stored_reed: None,
                expert_builder: None,
            },
        );
        assert!(plans.contains(&(
            FarmPlan::Build {
                rooms: vec![c(2, 0)],
                stables: vec![]
            },
            vec![0],
            0,
            None
        )));
        assert!(plans.iter().all(|(plan, _, _, _)| matches!(plan, FarmPlan::Build { rooms, stables } if rooms.is_empty() || stables.is_empty())));
    }

    #[test]
    fn wood_carver_room_scope_cannot_spend_a_stable_wood_cost() {
        use crate::wood_carver::FarmDiscount;
        let farm = Farm::new();
        let stock = [(Good::Wood, 1), (Good::Reed, 2)].into();
        let no_wood_room = [(Good::Reed, 2)].into();
        let plans = farm.legal_build_plans(
            &stock,
            &[no_wood_room],
            &(0..=4)
                .map(|count| vec![[(Good::Wood, count * 2)].into()])
                .collect::<Vec<_>>(),
            BuildPlanOptions {
                wood_carver: true,
                stable_stone_payment: false,
                stable_wood_costs: Some(&[0, 2, 4, 6, 8]),
                maximum_rooms: 13,
                franki_room_costs: None,
                compact_designer: false,
                single_room_costs: None,
                stored_reed: None,
                expert_builder: None,
            },
        );
        assert!(plans.iter().any(|(plan, _, _, discount)| {
            matches!(plan, FarmPlan::Build { rooms, stables } if rooms.len() == 1 && stables.len() == 1)
                && *discount == Some(FarmDiscount::Stables {})
        }));
        assert!(
            plans
                .iter()
                .all(|(_, _, _, discount)| !matches!(discount, Some(FarmDiscount::Room { .. })))
        );
    }

    #[test]
    fn fence_candidates_cover_bounded_complete_regions_and_splits() {
        let farm = Farm::new();
        let cells = [c(3, 2), c(4, 2)];
        let mut permitted = boundary(&cells);
        let separator = c(3, 2).edges()[1];
        permitted.push(separator);
        permitted.sort();
        permitted.dedup();
        let stock: Inventory = [(Good::Wood, permitted.len() as u32)].into();
        let candidates = farm.legal_fence_plans(stock.get(&Good::Wood).copied().unwrap_or(0));

        for mask in 1usize..(1usize << permitted.len()) {
            let edges = permitted
                .iter()
                .enumerate()
                .filter_map(|(index, &edge)| (mask & (1 << index) != 0).then_some(edge))
                .collect();
            let plan = FarmPlan::Fence { edges };
            if farm.plan(plan.clone()).is_ok() {
                assert!(candidates.contains(&plan), "missing {plan:?}");
            }
        }

        let existing = fenced(&farm, &cells);
        let split = FarmPlan::Fence {
            edges: vec![separator],
        };
        assert!(existing.legal_fence_plans(1).contains(&split));

        let one_cell = fenced(&farm, &[cells[0]]);
        let mut extension_edges: Vec<_> = cells[1]
            .edges()
            .into_iter()
            .filter(|edge| !one_cell.fences().contains(edge))
            .collect();
        extension_edges.sort();
        let extension = FarmPlan::Fence {
            edges: extension_edges,
        };
        assert!(one_cell.legal_fence_plans(3).contains(&extension));
    }
    #[test]
    fn adding_to_stack_neither_resows_nor_changes_field_identity() {
        let (farm, _) = Farm::new().plan(plow(&[(4, 2)])).unwrap();
        let (mut farm, _) = farm
            .plan(FarmPlan::Sow {
                plantings: vec![Planting {
                    site: (c(4, 2)).into(),
                    crop: Crop::Grain,
                }],
            })
            .unwrap();
        let id = match farm.cell(c(4, 2)) {
            Cell::Field { stacks, .. } => stacks[0].id,
            _ => unreachable!(),
        };
        farm.add_to_crop_stack(id, 2).unwrap();
        assert_eq!(farm.crops(), [(Good::Grain, 5)].into());
        let before = farm.clone();
        assert!(farm.add_to_crop_stack(id, u32::MAX).is_err());
        assert_eq!(farm, before);
        assert!(farm.add_to_crop_stack(CropStackId(999), 1).is_err());
    }
    #[test]
    fn mixed_capacity_exact_results_cover_quantity_boundaries() {
        let mut pen = AnimalCapacity {
            constraint: None,
            pen: AnimalPen::House {},
            capacities: [u32::MAX; 3],
            sharing: AnimalSharing::Mixed { shared_capacity: 3 },
        };
        assert_eq!(pen.maximum(), 3 * u64::from(u32::MAX) - 6);
        assert_eq!(pen.spare_capacity([1, 0, 0]), 3 * u64::from(u32::MAX) - 7);
        assert_eq!(pen.spare_capacity([u32::MAX - 2; 3]), 0);
        pen.sharing = AnimalSharing::Mixed { shared_capacity: 1 };
        assert_eq!(pen.maximum(), u64::from(u32::MAX));
        pen.capacities = [4; 3];
        assert_eq!(pen.maximum(), 4);
        assert_eq!(pen.spare_capacity([0, 1, 0]), 3);
    }

    #[test]
    fn mixed_capacity_exact_results_match_exhaustive_small_layouts() {
        for sheep in 0..=4 {
            for boar in 0..=4 {
                for cattle in 0..=4 {
                    for sharing in std::iter::once(AnimalSharing::SingleSpecies).chain(
                        (0..=4).map(|shared_capacity| AnimalSharing::Mixed { shared_capacity }),
                    ) {
                        let pen = AnimalCapacity {
                            constraint: None,
                            pen: AnimalPen::House {},
                            capacities: [sheep, boar, cattle],
                            sharing,
                        };
                        let mut legal = Vec::new();
                        for a in 0..=sheep {
                            for b in 0..=boar {
                                for c in 0..=cattle {
                                    let counts = [a, b, c];
                                    if pen.fits(counts) {
                                        legal.push(counts);
                                    }
                                }
                            }
                        }
                        let headcount =
                            |counts: &[u32; 3]| counts.iter().map(|&n| u64::from(n)).sum::<u64>();
                        assert_eq!(
                            pen.maximum(),
                            legal.iter().map(headcount).max().unwrap(),
                            "{pen:?}"
                        );
                        for counts in &legal {
                            let best = legal
                                .iter()
                                .filter(|candidate| {
                                    candidate.iter().zip(counts).all(|(a, b)| a >= b)
                                })
                                .map(headcount)
                                .max()
                                .unwrap();
                            assert_eq!(
                                pen.spare_capacity(*counts),
                                best - headcount(counts),
                                "{pen:?}/{counts:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn mixed_shared_occupancy_cannot_wrap_into_acceptance() {
        let pen = AnimalCapacity {
            constraint: None,
            pen: AnimalPen::House {},
            capacities: [u32::MAX; 3],
            sharing: AnimalSharing::Mixed {
                shared_capacity: u32::MAX,
            },
        };
        assert!(!pen.fits([u32::MAX, 1, 0]));
        assert!(!pen.fits([u32::MAX; 3]));
        assert!(pen.fits([u32::MAX, 0, 0]));
    }

    #[test]
    fn animal_layout_respects_one_species_per_pen_pet_limit_and_stable_capacity() {
        let (farm, _) = Farm::new()
            .plan(build(&[], &[(3, 2), (4, 2), (2, 1)]))
            .unwrap();
        let farm = fenced(&farm, &[c(3, 2), c(4, 2)]);
        let layout = vec![
            AnimalPlacement {
                pen: AnimalPen::House {},
                animal: Animal::Sheep,
                count: 1,
            },
            AnimalPlacement {
                pen: AnimalPen::UnfencedStable { cell: c(2, 1) },
                animal: Animal::Boar,
                count: 1,
            },
            AnimalPlacement {
                pen: AnimalPen::Pasture { anchor: c(3, 2) },
                animal: Animal::Cattle,
                count: 16,
            },
        ];
        assert_eq!(
            crate::livestock::validate_animal_layout(&farm.animal_capacities(), &layout).unwrap(),
            [(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 16)].into()
        );
        let mut invalid = layout.clone();
        invalid[0].count = 2;
        assert!(
            crate::livestock::validate_animal_layout(&farm.animal_capacities(), &invalid).is_err()
        );
        let mut invalid = layout.clone();
        invalid[2].count = 17;
        assert!(
            crate::livestock::validate_animal_layout(&farm.animal_capacities(), &invalid).is_err()
        );
        let mut invalid = layout.clone();
        invalid.push(AnimalPlacement {
            pen: AnimalPen::Pasture { anchor: c(3, 2) },
            animal: Animal::Sheep,
            count: 1,
        });
        assert!(
            crate::livestock::validate_animal_layout(&farm.animal_capacities(), &invalid).is_err()
        );
        let mut invalid = layout;
        invalid[1].pen = AnimalPen::UnfencedStable { cell: c(3, 2) };
        assert!(
            crate::livestock::validate_animal_layout(&farm.animal_capacities(), &invalid).is_err()
        );
    }
}
