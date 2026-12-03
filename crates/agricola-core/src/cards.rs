//! Source-backed card rules, independent of game mutation and the command adapter.
//!
//! Quotes do not consume stock, return cards, use limits, or emit events. The
//! resolver must commit them atomically and retain their source and opportunity.
use crate::abilities::Execution;
use crate::farm::{
    Animal, AnimalCapacity, AnimalCapacityConstraint, AnimalPen, AnimalPlacement, AnimalSharing,
    Farm, FarmScore, HouseMaterial,
};
use crate::{ActionBranch, Boundary, Good, Inventory};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

pub(crate) const DISTANT_PRINCESS_POINTS: u32 = 2;
pub(crate) const MINK_BREEDER_FIRST_ROUND: u8 = 5;
pub(crate) const FISHING_NEIGHBORHOOD: [&str; 3] = ["fishing", "day_laborer", "reed_bank"];

pub use crate::card_metadata::{
    CardId, CardKind, CardMetadata, Deck, all_metadata, has_bread_icon, has_pan_icon, metadata,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CardCost {
    PerFamilyMember {
        goods: Inventory,
    },
    Resources {
        goods: Inventory,
    },
    /// One complete printed cost must be selected. These options are base costs,
    /// not reductions or substitutions applied by a card-play.before modifier.
    ResourceAlternatives {
        options: Vec<Inventory>,
    },
    ResourcesOrReturn {
        goods: Inventory,
        one_of: ImprovementGroup,
    },
    /// The action's occupation fee is a distinct cost supplied by its caller.
    OccupationActionFee,
}
impl CardCost {
    pub(crate) fn contains_printed_resource(&self, good: Good) -> bool {
        match self {
            Self::Resources { goods }
            | Self::ResourcesOrReturn { goods, .. }
            | Self::PerFamilyMember { goods } => goods.get(&good).is_some_and(|amount| *amount > 0),
            Self::ResourceAlternatives { options } => options
                .iter()
                .any(|goods| goods.get(&good).is_some_and(|amount| *amount > 0)),
            Self::OccupationActionFee => false,
        }
    }
    fn for_family_size(self, family: u32) -> Result<Self, CardError> {
        let Self::PerFamilyMember { mut goods } = self else {
            return Ok(self);
        };
        for amount in goods.values_mut() {
            *amount = amount
                .checked_mul(family)
                .ok_or(CardError::QuantityOverflow)?;
        }
        goods.retain(|_, amount| *amount > 0);
        Ok(Self::Resources { goods })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImprovementGroup {
    CookingImprovement,
    Fireplace,
    Oven,
    GrainMillOven,
    Well,
    AnyWell,
    Pottery,
    Joinery,
    BasketmakersWorkshop,
    CookingHearth,
    OvenOrCookingHearth,
}
impl ImprovementGroup {
    pub(crate) const COOKING_HEARTHS: [CardId; 3] = [
        CardId::CookingHearth4,
        CardId::CookingHearth5,
        CardId::MinorCookingHearth,
    ];

    pub fn contains(self, card: CardId) -> bool {
        match self {
            Self::Fireplace => matches!(card, CardId::Fireplace2 | CardId::Fireplace3),
            Self::Oven => matches!(
                card,
                CardId::ClayOven
                    | CardId::StoneOven
                    | CardId::WoodFiredOven
                    | CardId::BakersOven
                    | CardId::BeehiveOven
                    | CardId::ErrantOven
                    | CardId::CastIronOven
                    | CardId::GrainMillOven
            ),
            Self::GrainMillOven => card == CardId::GrainMillOven,
            Self::Well => matches!(card, CardId::Well | CardId::BackyardWell),
            Self::AnyWell => is_well_improvement(card),
            Self::Pottery => card == CardId::Pottery,
            Self::Joinery => card == CardId::Joinery,
            Self::BasketmakersWorkshop => card == CardId::BasketmakersWorkshop,
            Self::OvenOrCookingHearth => {
                Self::Oven.contains(card) || Self::CookingHearth.contains(card)
            }
            Self::CookingHearth => Self::COOKING_HEARTHS.contains(&card),
            Self::CookingImprovement => {
                metadata(card).kind != CardKind::Occupation && has_pan_icon(card)
            }
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Prerequisite {
    OwnedBielefeldCard,
    RightNeighborUsedAccumulation,
    UnusedTopFarmRowWithAvailableStable,
    OccupationsAndBakingImprovement {
        occupations: u32,
    },
    OccupationsAndPlantedFields {
        occupations: u32,
        fields: u32,
    },
    UnfencedStables {
        minimum: u32,
    },
    ReturnableFieldAndSinglePasture,
    RevealedFamilyGrowthAndAvailablePerson,
    AvailableExtraPersonPlacement,
    PlacedFamilyMembers {
        minimum: u32,
    },
    WoodenHouseAndRemovableStable,
    FamilyMembers {
        minimum: u32,
    },
    ExactFamilyMembersUsingFamily {
        count: u32,
    },
    None,
    BuiltStables {
        minimum: u32,
    },
    UnusedFarmCells {
        maximum: u32,
    },
    OpponentOwnsWell,
    PrintedImprovementPoints {
        minimum: i32,
    },
    OwnedMajorImprovements {
        minimum: u32,
    },
    PlayedCardsIncludingBegging {
        minimum: u32,
    },
    MinimumUnusedFarmCells {
        minimum: u32,
    },
    UnbuiltFences {
        minimum: u32,
    },
    NoOccupations,
    AtMostOccupations {
        maximum: u32,
    },
    VacantFamilyRoom,
    MinimumVacantFamilyRooms {
        minimum: u32,
    },
    OtherPlayerOccupationsBelow {
        maximum_exclusive: u32,
    },
    NoInventoryGood {
        good: Good,
    },
    NoOwnedGrain,
    InventoryGood {
        good: Good,
        minimum: u32,
    },
    OwnedGrain {
        minimum: u32,
    },
    Occupations {
        minimum: u32,
    },
    OccupationsAndImprovements {
        occupations: u32,
        improvements: u32,
    },
    VegetableFields {
        minimum: u32,
    },
    /// Positive grain plantings on physical and card fields.
    GrainFields {
        minimum: u32,
    },
    OccupationsAndPastures {
        occupations: u32,
        pastures: u32,
    },
    OccupationsAndEmptyPhysicalFields {
        occupations: u32,
        fields: u32,
    },
    EmptyPhysicalFields {
        minimum: u32,
    },
    EmptyCropFields {
        minimum: u32,
    },
    Fields {
        minimum: u32,
    },
    PhysicalFields {
        minimum: u32,
    },
    Pastures {
        minimum: u32,
    },
    PlantedFields {
        minimum: u32,
    },
    CultivatedFields {
        minimum: u32,
    },
    PlantedCropFields {
        grain: u32,
        vegetable: u32,
    },
    TotalAnimals {
        minimum: u32,
    },
    AnimalSpecies {
        minimum: u32,
    },
    HouseMaterial {
        material: HouseMaterial,
    },
    HouseRooms {
        minimum: u32,
        maximum: Option<u32>,
        material: Option<HouseMaterial>,
    },
    HouseMaterialAtLeast {
        material: HouseMaterial,
    },
    /// One of the owner's family members is currently placed on Fishing.
    NonHarvestRound,
    OwnerFamilyOnFishing,
    SaxophoneFirstPerson,
    NormalGrowthSpaceInPlay,
    RemainingHarvestsAtMostPlayers,
    RoundAtMost {
        maximum: u8,
    },
    RoundAtLeast {
        minimum: u8,
    },
    ResourceStockAndRound {
        maximum_resources: u32,
        maximum_round: u8,
    },
    RoundRange {
        first: u8,
        last: u8,
    },
    OwnedImprovement {
        one_of: ImprovementGroup,
    },
    ReturnOwnedImprovement {
        one_of: ImprovementGroup,
    },
    ReturnOwnedImprovements {
        count: u8,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Target {
    ActionReceiptSettlement,
    BreedingSettlement,
    Game,
    FinalScoring,
    Harvest,
    HarvestField,
    HarvestFeeding,
    HarvestBreeding,
    BreadBake,
    CardPlay,
    GoodsConvert,
    GoodsPay,
    GoodsTake,
    GoodsReceive,
    WorkerPlace,
    ActionUse,
    CropSow,
    CropHarvest,
    FieldPlow,
    FenceBuild,
    HouseExtend,
    RoomBuild,
    StableBuild,
    HouseRenovate,
    FamilyGrowth,
    FamilyFeed,
    Round,
    RoundStartPhase,
    ReplenishPhase,
    WorkPhase,
    ReturnHome,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Trigger {
    pub target: Target,
    pub boundary: Boundary,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Selector {
    Owner,
    OwnerMarkedFenceActionSpace,
    OwnerAdjacentToOccupiedFamilyGrowth,
    OwnerActionFoodReceipt {
        spaces: &'static [&'static str],
    },
    OwnerActionSpace {
        space: &'static str,
    },
    /// The owner used one of a fixed, source-defined collection of spaces.
    OwnerActionSpaceAny {
        spaces: Vec<&'static str>,
    },
    /// The owner used one of the named spaces or the action printed on a
    /// specific round card. The round-card identity is supplied by the game,
    /// rather than inferred from the current round.
    OwnerActionSpaceOrRoundCard {
        spaces: Vec<&'static str>,
        round: u8,
    },
    OtherPlayerActionSpace {
        space: &'static str,
    },
    AnyPlayerActionSpace {
        space: &'static str,
    },
    OwnerMinorImprovementPlay,
    OwnerImprovementPlay,
    OwnerMinorImprovementOpportunityPlay,
    OwnerImprovementOpportunityPlay,
    /// Only Junk Room may join its own completed card-play.after window.
    OwnerImprovementPlayIncludingSelf,
    OwnerSourcePlay,
    OwnerCardWorkerPlacement,
    OwnerPositiveGrainHarvest,
    OwnerReceiptFromSource,
    OwnerEmptiedCropFields,
    OwnerFamilyGrowthSpace,
    OwnerVegetableReceiptOutsideFullHarvest,
    OwnerVegetableReceiptFromActionOrMinor,
    /// The owner used the action printed on the round card revealed for the
    /// current round. The space identity comes from the shuffled round order.
    OwnerCurrentRoundActionSpace,
    OwnerOccupationPlay,
    OtherPlayerOccupationPlay,
    OtherPlayerOccupationFeeDiscount,
    OtherPlayerCardPlay {
        card: CardId,
    },
    OwnerActionBranch {
        space: &'static str,
        branch: ActionBranch,
    },
    OtherPlayerActionBranch {
        space: &'static str,
        branch: ActionBranch,
    },
    AnyPlayerActionBranch {
        space: &'static str,
        branch: ActionBranch,
    },
    OwnerTakeFromAction {
        good: Good,
    },
    OwnerTakeFromActionAny {
        goods: Vec<Good>,
    },
    OwnerTakeFromActionSpace {
        good: Good,
    },
    OwnerTakeOrRetainedFromAction {
        good: Good,
    },
    OwnerTakeOrRetainedFromActionSpace {
        good: Good,
    },
    OwnerTakeFromActionSpaceAny {
        goods: Vec<Good>,
    },
    OtherPlayer,
    OtherPlayerPositiveBreadBake,
    OwnerPositiveBreadBake,
    OwnerBreadBakeWithoutEquipment {
        card: CardId,
    },
    OwnerBreadBakeExceptSource {
        card: CardId,
    },
    AnyPlayer,
    AnyPlayerCardPlay {
        cards: Vec<CardId>,
    },
    OwnerCardPlay {
        cards: Vec<CardId>,
    },
    AnyBreadIconImprovementPlayed,
    OwnerBreadIconImprovementPlayed,
    OwnerConversionByPanIconImprovement,
    OwnerBuildingResourceToFoodByImprovement,
    OwnerGoodToFoodConversion {
        good: Good,
    },
    OwnerAnimalToFoodConversion,
    OtherPlayerAnimalToFoodConversion,
    OwnerCropToFoodConversion,
    OwnerGoodToFoodConversionByCards {
        good: Good,
        cards: Vec<CardId>,
    },
    OtherPlayerGoodToFoodConversionByCards {
        good: Good,
        cards: Vec<CardId>,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Condition {
    OriginalAccumulationReceipt {
        good: Good,
    },
    ActorRoundPosition {
        position: u8,
    },
    FromAccumulationSpace,
    CanPayWillowWood,
    SuccessfulFamilyGrowth,
    SuccessfulFamilyGrowthAction,
    FoodReceivedFromWellAtRoundStart,
    FamilyFedNormallyInRound {
        round: u8,
    },
    BakingOnOwnerMarkedActionSpace,
    BorrowedRoundGrant {
        played_by: u8,
        due_round: u8,
    },
    FamilyGrowthFromActionSpace,
    FamilyGrowthAction,
    OwnerLastPersonPlacement,
    PersonUsedActionSpace,
    OwnerFinalPlacementAction,
    OwnerFinalMovementAction,
    LoveGardenGrowth,
    OwnerOnLowestOccupiedRoundSpace,
    OwnerHasGrainFieldSquare,
    OwnerUsedFamilyGrowthSpaceThisRound,
    NewPastureWithPreviouslyUnusedCell,
    OwnerActionStoneAdvanceAvailable,
    OwnerActionAdvanceFeeDue,
    OwnerOnlyTwoRoomHome,
    OwnerHasBeeStable,
    OnActionSpace {
        spaces: Vec<&'static str>,
    },
    Always,
    DuringHarvestFeeding,
    OwnerHasBreadIconImprovement,
    NoFaceUpOccupations,
    OwnerHasAtLeast {
        good: Good,
        amount: u32,
    },
    OwnerLacksGood {
        good: Good,
    },
    ActualTakenAtLeast {
        good: Good,
        amount: u32,
    },
    ActualTakenAtLeastEach {
        goods: Vec<Good>,
        amount: u32,
    },
    ActualTakenOnly {
        good: Good,
        amount: u32,
    },
    ActualTakenAtLeastAny {
        goods: Vec<Good>,
        amount: u32,
    },
    TakenFromActionSpaceAtLeast {
        good: Good,
        amount: u32,
    },
    TakenFromActionSpaceAtLeastAny {
        goods: Vec<Good>,
        amount: u32,
    },
    TakenFromActionSpaceOnly {
        good: Good,
        amount: u32,
    },
    TakenFromActionSpaceExactly {
        good: Good,
        amount: u32,
    },
    TakenFromActionSpaceRange {
        good: Good,
        minimum: u32,
        maximum: u32,
    },
    ActualConvertedAtLeast {
        good: Good,
        amount: u32,
    },
    ActualConvertedAtLeastAny {
        goods: Vec<Good>,
        amount: u32,
    },
    ActualFencesBuiltAtLeast {
        amount: u32,
    },
    CompletedPloughUpgrade,
    CompletedSourcePlough,
    ActualFieldsPlowedAtLeast {
        amount: u32,
    },
    ActualStablesBuiltAtLeast {
        amount: u32,
    },
    StableCountCrossed {
        count: u32,
    },
    ActorFamilyExceedsOwner,
    HouseMaterialReached {
        material: HouseMaterial,
    },
    HouseMaterialChanged {
        from: HouseMaterial,
        to: HouseMaterial,
    },
    OwnerRenovatedThisRound,
    OwnerHouseMaterial {
        material: HouseMaterial,
    },
    /// A live opportunity outside an unfinished action; material is the owner's
    /// current house, rather than a completed renovation's event facts.
    OwnerHouseMaterialBetweenActions {
        material: HouseMaterial,
    },
    OwnerRoomsExactly {
        rooms: u32,
        material: Option<HouseMaterial>,
    },
    OwnerRoomsExactlyAndCompletedFarmOperation {
        rooms: u32,
        fences_built_at_least: u32,
        fields_plowed_at_least: u32,
    },
    HouseMaterialChangedAndOwnerNotWood {
        from: HouseMaterial,
        to: HouseMaterial,
    },
    OwnerFarmCountAtLeast {
        fact: FarmCountFact,
        minimum: u32,
    },
    OwnerHasNoEmptyField,
    OwnerHasEmptyHomeRoom,
    OwnerCenterThreeUnusedOnOddRound,
    OwnerHasAnimalDivisor {
        sheep_per: u32,
        cattle_per: u32,
    },
    OwnerCheeseHerdMeetsRound,
    RoundAtLeastAndSharedCardNotPlayed {
        minimum: u8,
        card: CardId,
    },
    OvenBuilt {
        permit_earlier_play: bool,
    },
    RoundIn {
        rounds: Vec<u8>,
    },
    PlannedCardPrintedCostIncludes {
        good: Good,
    },
    PlannedCardPrintedCostExcludes {
        good: Good,
    },
    OwnerGoodExactly {
        good: Good,
        amount: u32,
    },
    CardStockCount {
        minimum: u32,
        maximum: Option<u32>,
    },
    FamilyTookOneAccumulatedBuildingResource,
    OwnerUnusedPeopleAtHome {
        minimum: usize,
    },
    OwnerHarvestedGrainExactly {
        amount: u32,
    },
    OwnerFamilyExactly {
        count: u32,
    },
    WorkFamilySameBoardCount {
        minimum: usize,
        maximum: Option<usize>,
    },
    WorkFamilyOnAllBoards,
    WorkUsedFirstAndLastRoundCards,
    WorkBuildingResourcesGained {
        minimum: u64,
    },
    WorkVerticalColumn,
    WorkOrthogonallyAdjacent,
    WorkUsedStableAndFenceSpaces,
    WorkUnusedFarmSpacesDecreased {
        minimum: u32,
    },
    WorkAccumulationExactly {
        good: Good,
        amounts: [u32; 3],
    },
    WorkPrintedForestAtLeastInRounds {
        amount: u32,
        rounds: Vec<u8>,
    },
    WorkPrintedForestBelowInRounds {
        amount: u32,
        rounds: Vec<u8>,
    },
    OwnerHoldsGoods {
        goods: Inventory,
    },
    OwnerHasAtLeastAny {
        goods: Vec<Good>,
        amount: u32,
    },
    OwnerUsedFarmSpacesStrictlyGreatest,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FarmCountFact {
    FamilyMembers,
    Rooms,
    StoneRooms,
    VegetableFields,
    Pastures,
    GrainFields,
    PlantedGrain,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FarmChangeFacts {
    pub fences_built: u32,
    /// Disjoint newly enclosed pastures with at least four physical cells.
    pub new_large_pastures: u32,
    /// Fields created by this completed plow operation. This is immutable
    /// operation evidence, never inferred from the current farm.
    pub fields_plowed: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub paid_stone_for_room: bool,
    pub plough_card: Option<CardId>,
    pub rooms_before: u32,
    pub rooms_after: u32,
    pub stables_before: u32,
    pub stables_after: u32,
    pub house_material_before: Option<HouseMaterial>,
    pub house_material_after: Option<HouseMaterial>,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FamilyCountFacts {
    pub actor_after: Option<u32>,
    pub owner_current: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Limit {
    None,
    InputPerOpportunity {
        maximum: u32,
    },
    /// Shared across every conversion recipe of this card in the opportunity.
    InputPerCardOpportunity {
        maximum: u32,
    },
    OncePerSource,
    TimesPerSource {
        maximum: u32,
    },
    OncePerWorkTurn,
    OncePerBoundary,
    OncePerFullHarvest,
    OncePerRound,
    OncePerFeedingOpportunity,
}
impl Limit {
    pub(crate) fn input_maximum(self) -> Option<u32> {
        match self {
            Self::InputPerOpportunity { maximum } | Self::InputPerCardOpportunity { maximum } => {
                Some(maximum)
            }
            Self::None
            | Self::OncePerSource
            | Self::TimesPerSource { .. }
            | Self::OncePerWorkTurn
            | Self::OncePerBoundary
            | Self::OncePerFeedingOpportunity
            | Self::OncePerFullHarvest
            | Self::OncePerRound => None,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Duration {
    WhileOwned,
    WhileInHand,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Quantity {
    ByOwnedBielefeldCardPairs,
    BySourceStock,
    ByOccupiedFishingNeighborhood,
    TakeMinimumShortfall {
        good: Good,
        minimum: u32,
    },
    /// Stone reward for the first three distinct successful renovators.
    ByRenovationRank,
    ByRoundsAfterPlay {
        first_three: [u32; 3],
    },
    BySourceUses {
        first: u32,
        later: u32,
    },
    Fixed {
        amount: u32,
    },
    ByRound {
        from: u8,
        earlier: u32,
        later: u32,
    },
    ByTakeBundle {
        good: Good,
        only: u32,
        with_other: u32,
    },
    ByConversionInput {
        good: Good,
        per_input: u32,
    },
    ByConversionInputPairs,
    ByCropToFoodInput,
    ByConversionInputAny {
        goods: [Good; 3],
        per_input: u32,
    },
    ByFenceCount {
        from: u32,
        fewer: u32,
        at_least: u32,
    },
    ByFieldsPlowed,
    ByEmptiedCropFields,
    ByNewLargePastures {
        each: u32,
    },
    ByFarmChange {
        change: FarmChangeKind,
        per_change: u32,
    },
    ByFamilyDifference {
        from: u32,
        smaller: u32,
        at_least: u32,
    },
    ByAnimalCount {
        animal: Animal,
        thresholds: [QuantityThreshold; 3],
    },
    ByOwnedGoodCount {
        good: Good,
        thresholds: [QuantityThreshold; 2],
    },
    ByOwnedGoodCountTimes {
        good: Good,
        per_count: u32,
    },
    ByFarmCountTimes {
        fact: FarmCountFact,
        per_count: u32,
    },
    ByHarvestOrdinal,
    ByRemainingFullHarvests,
    BySkybridges,
    ByFarmCount {
        fact: FarmCountFact,
        thresholds: [QuantityThreshold; 4],
    },
    ByAnimalDivisors {
        sheep_per: u32,
        cattle_per: u32,
    },
    ByOwnedMajorPrintedPoints {
        minimum: i32,
    },
    ByOtherPlayersSheepOwnersCeilingPlusCattleOwners,
    ByAllPlayersAnimalDivisors {
        sheep_per: u32,
        cattle_per: u32,
    },
    ByOtherPlayersUnusedFarmSpacesAtMost {
        thresholds: [u32; 5],
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FarmChangeKind {
    Rooms,
    Stables,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct QuantityThreshold {
    pub minimum: u32,
    pub amount: u32,
}
impl Quantity {
    fn resolve(self, ctx: &TriggerContext<'_>) -> u32 {
        match self {
            Self::BySourceStock => ctx.card_facts.finite_stock_remaining,
            Self::ByOccupiedFishingNeighborhood => ctx.card_facts.occupied_fishing_neighborhood,
            Self::Fixed { amount } => amount,
            Self::ByRoundsAfterPlay { first_three } => ctx
                .card_facts
                .source_play
                .and_then(|(_, played)| ctx.round.checked_sub(played)?.checked_sub(1))
                .and_then(|offset| first_three.get(usize::from(offset)).copied())
                .unwrap_or(0),
            Self::ByRenovationRank => ctx
                .card_facts
                .renovation_rank
                .filter(|&rank| (1..=3).contains(&rank))
                .map_or(0, |rank| 4 - rank),
            Self::BySourceUses { first, later } => {
                if ctx.card_facts.source_uses == 0 {
                    first
                } else {
                    later
                }
            }
            Self::ByRound {
                from,
                earlier,
                later,
            } => {
                if ctx.round >= from {
                    later
                } else {
                    earlier
                }
            }
            Self::TakeMinimumShortfall { good, minimum } => {
                minimum.saturating_sub(ctx.taken.get(&good).copied().unwrap_or(0))
            }
            Self::ByTakeBundle {
                good,
                only,
                with_other,
            } => {
                if ctx
                    .taken
                    .iter()
                    .any(|(taken_good, amount)| *taken_good != good && *amount > 0)
                {
                    with_other
                } else {
                    only
                }
            }
            Self::ByConversionInput { good, per_input } => ctx
                .actual_conversion_input
                .get(&good)
                .copied()
                .unwrap_or(0)
                .saturating_mul(per_input),
            Self::ByCropToFoodInput => u32::try_from(
                [Good::Grain, Good::Vegetable]
                    .into_iter()
                    .map(|crop| u64::from(ctx.food_conversion_input(crop, true)))
                    .sum::<u64>(),
            )
            .unwrap_or(u32::MAX),
            Self::ByConversionInputPairs => {
                let amount: u64 = ctx
                    .actual_conversion_input
                    .values()
                    .map(|&n| u64::from(n))
                    .sum();
                u32::try_from(amount / 2).unwrap_or(u32::MAX)
            }
            Self::ByConversionInputAny { goods, per_input } => goods
                .into_iter()
                .map(|good| ctx.actual_conversion_input.get(&good).copied().unwrap_or(0))
                .sum::<u32>()
                .saturating_mul(per_input),
            Self::ByFenceCount {
                from,
                fewer,
                at_least,
            } => {
                if ctx.farm_change.fences_built >= from {
                    at_least
                } else {
                    fewer
                }
            }
            Self::ByFieldsPlowed => ctx.farm_change.fields_plowed,
            Self::ByEmptiedCropFields => ctx.card_facts.owner_emptied_crop_fields,
            Self::ByNewLargePastures { each } => {
                ctx.farm_change.new_large_pastures.saturating_mul(each)
            }
            Self::ByFarmChange { change, per_change } => {
                let change = match change {
                    FarmChangeKind::Rooms => ctx
                        .farm_change
                        .rooms_after
                        .saturating_sub(ctx.farm_change.rooms_before),
                    FarmChangeKind::Stables => ctx
                        .farm_change
                        .stables_after
                        .saturating_sub(ctx.farm_change.stables_before),
                };
                change.saturating_mul(per_change)
            }
            Self::ByFamilyDifference {
                from,
                smaller,
                at_least,
            } => {
                let difference = ctx
                    .family_counts
                    .actor_after
                    .unwrap_or(0)
                    .saturating_sub(ctx.family_counts.owner_current);
                if difference >= from {
                    at_least
                } else {
                    smaller
                }
            }
            Self::ByAnimalCount { animal, thresholds } => thresholds
                .into_iter()
                .filter(|threshold| {
                    ctx.owner_inventory
                        .get(&animal.good())
                        .copied()
                        .unwrap_or(0)
                        >= threshold.minimum
                })
                .map(|threshold| threshold.amount)
                .max()
                .unwrap_or(0),
            Self::ByOwnedGoodCount { good, thresholds } => thresholds
                .into_iter()
                .filter(|threshold| {
                    ctx.owner_inventory.get(&good).copied().unwrap_or(0) >= threshold.minimum
                })
                .map(|threshold| threshold.amount)
                .max()
                .unwrap_or(0),
            Self::ByOwnedGoodCountTimes { good, per_count } => ctx
                .owner_inventory
                .get(&good)
                .copied()
                .unwrap_or(0)
                .saturating_mul(per_count),
            Self::ByFarmCountTimes { fact, per_count } => {
                ctx.owner_farm.count(fact).saturating_mul(per_count)
            }
            Self::ByRemainingFullHarvests => ctx.card_facts.remaining_full_harvests,
            Self::BySkybridges => ctx.card_facts.skybridges,
            Self::ByHarvestOrdinal => match ctx.round {
                4 => 1,
                7 => 2,
                9 => 3,
                11 => 4,
                13 => 5,
                14 => 6,
                _ => 0,
            },
            Self::ByFarmCount { fact, thresholds } => {
                let count = ctx.owner_farm.count(fact);
                thresholds
                    .into_iter()
                    .filter(|threshold| count >= threshold.minimum)
                    .map(|threshold| threshold.amount)
                    .max()
                    .unwrap_or(0)
            }
            Self::ByAnimalDivisors {
                sheep_per,
                cattle_per,
            } => ctx
                .owner_inventory
                .get(&Good::Sheep)
                .copied()
                .unwrap_or(0)
                .checked_div(sheep_per)
                .unwrap_or(0)
                .saturating_add(
                    ctx.owner_inventory
                        .get(&Good::Cattle)
                        .copied()
                        .unwrap_or(0)
                        .checked_div(cattle_per)
                        .unwrap_or(0),
                ),
            Self::ByOwnedBielefeldCardPairs => {
                ctx.owner_farm.owned_bielefeld_cards.unwrap_or(0) / 2
            }
            Self::ByOwnedMajorPrintedPoints { minimum } => ctx
                .card_facts
                .owner_cards
                .iter()
                .filter(|&&owned_card| {
                    (metadata(owned_card).kind == CardKind::MajorImprovement
                        || owned_card == CardId::GlassblowersShop)
                        && card(owned_card).is_ok_and(|definition| {
                            i64::from(definition.printed_points) >= i64::from(minimum)
                        })
                })
                .count() as u32,
            Self::ByOtherPlayersSheepOwnersCeilingPlusCattleOwners => {
                let (sheep_owners, cattle_owners) = ctx
                    .card_facts
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(player, _)| *player != ctx.card_facts.owner)
                    .fold((0_u32, 0_u32), |(sheep, cattle), (_, facts)| {
                        (
                            sheep
                                + u32::from(
                                    facts.inventory.get(&Good::Sheep).copied().unwrap_or(0) > 0,
                                ),
                            cattle
                                + u32::from(
                                    facts.inventory.get(&Good::Cattle).copied().unwrap_or(0) > 0,
                                ),
                        )
                    });
                sheep_owners.saturating_add(1) / 2 + cattle_owners
            }
            Self::ByAllPlayersAnimalDivisors {
                sheep_per,
                cattle_per,
            } => {
                let (sheep, cattle) =
                    ctx.card_facts
                        .players
                        .iter()
                        .fold((0_u32, 0_u32), |(sheep, cattle), facts| {
                            (
                                sheep.saturating_add(
                                    facts.inventory.get(&Good::Sheep).copied().unwrap_or(0),
                                ),
                                cattle.saturating_add(
                                    facts.inventory.get(&Good::Cattle).copied().unwrap_or(0),
                                ),
                            )
                        });
                sheep / sheep_per + cattle / cattle_per
            }
            Self::ByOtherPlayersUnusedFarmSpacesAtMost { thresholds } => {
                let ordinal = match ctx.round {
                    4 => Some(0),
                    7 => Some(1),
                    9 => Some(2),
                    11 => Some(3),
                    13 => Some(4),
                    _ => None,
                };
                ordinal
                    .map(|i| {
                        ctx.card_facts
                            .players
                            .iter()
                            .enumerate()
                            .filter(|(player, facts)| {
                                *player != ctx.card_facts.owner
                                    && facts.unused_farm_spaces <= thresholds[i]
                            })
                            .count() as u32
                    })
                    .unwrap_or(0)
            }
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gain {
    pub good: Good,
    pub quantity: Quantity,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GainOptionCondition {
    Always,
    RoundAtLeast { minimum: u8 },
}
impl GainOptionCondition {
    fn applies(self, round: u8) -> bool {
        match self {
            Self::Always => true,
            Self::RoundAtLeast { minimum } => round >= minimum,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GainOption {
    pub condition: GainOptionCondition,
    pub gains: Vec<Gain>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorehouseOperation {
    Seed,
    Replenish,
    Withdraw,
    AccumulateWood,
    AccumulateStone,
    WithdrawForRenovation,
    PayCooperativeGrowth,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversionStoreRule {
    BasinWood,
    PeltFood,
    BirdcageFood,
}
impl ConversionStoreRule {
    pub fn good(self) -> Good {
        match self {
            Self::BasinWood => Good::Wood,
            Self::PeltFood | Self::BirdcageFood => Good::Food,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CropBonusRule {
    Bathroom,
    NewlySown,
    OnePlantedStack,
    PlantedByAnimalSpecies,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FoodPointsPayer {
    Owner,
    TriggerActor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoodPointTrade {
    pub payer: usize,
    pub recipient: usize,
    pub food: u32,
    pub bonus_points: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoodsExchange {
    pub input: Inventory,
    pub output: Inventory,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AbilityEffect {
    HoldBackpacker,
    Footman {
        resume: bool,
    },
    ReturnRoundFence,
    RetainOneAnimalOrResource,
    BankOneStone,
    RowToFishing,
    MoveToBothy,
    CollectDisasterDues,
    ExtraOffspringFromPlantedGrain,
    GrowFromHousedOffspring,
    RewardDairyAnimalLeader,
    KnightHarvest,
    RewardChiselArrow,
    RewardWoodenRenovation,
    AidFoodlessPlayer {
        rewards: [Good; 5],
    },
    MarkGrandPensionarySpaces,
    PlowPerRemainingHarvest,
    SowVegetablesInPlowedFields,
    ScheduleWine,
    BuyMail,
    VillageSchoolDiscount,
    MixSownField,
    ResourceLender,
    WoodWorkerTrade,
    GoldenHelmetMarker,
    GemHunter,
    RemodelBeforeRenovation,
    CovetousFarmer,
    PawnImprovement,
    StablemanBeforeAnimalTake,
    RotateCrops,
    ChooseMoochPeer,
    RewardRoundCardPlayer,
    CollectDistinctGoods,
    MoveAfterFamilyGrowth,
    MoveToTravelingPlayers,
    CrownPrinceActions,
    UseSpaceAfterHarvest {
        cost: Inventory,
    },
    ClaimMinerStone,
    SeekOccupation,
    ChooseNewActionResource,
    ChooseConversion {
        options: Vec<GoodsExchange>,
    },
    ChooseConversionOutput {
        input: Inventory,
        outputs: Vec<Inventory>,
    },
    ExchangeEqualQuantity {
        input: Good,
        output: Good,
        maximum: u32,
    },
    ScheduleAlternatingCrops,
    ScheduleEvenRoundGoods {
        goods: [Good; 2],
    },
    WithdrawPlantedCrops,
    ClaimMajorFoodMarker,
    TradeDiamondStone,
    DepositPineForest,
    AccountantTrade,
    ElderAction,
    AdditionalPersonPlacement,
    DistributeVirtuousFences,
    ReclaimVirtuousFence,
    DepositSupplyToCardStock {
        good: Good,
        amount: std::num::NonZeroU32,
    },
    RemoveFromCardStock {
        good: Good,
        destination: crate::stored_goods::CardStockDestination,
        maximum: Option<std::num::NonZeroU32>,
    },
    PayForPointsWithGoods {
        costs: Vec<Inventory>,
        points: u32,
        #[serde(skip_serializing_if = "Inventory::is_empty")]
        other_receipt: Inventory,
    },
    ExchangeNurseryReed,
    ChooseCropBonus {
        rule: CropBonusRule,
    },
    CopyExtension,
    CopyRenovation,
    ChooseZeroStockReward,
    StockpileRoundGoods,
    PoorhouseDraw,
    EastIndiaCompanyDraw,
    DrawContortionistResources,
    ChooseMissingBuildingResources,
    TakeMatchedAccumulation {
        minimum_round: u8,
    },
    BorrowOccupation,
    BuildRoomAfterRenovation,
    PayForBornFamilyPoints {
        good: Good,
        retroactive: bool,
    },
    ReturnPriceMarker,
    BuyPriceMarkerStock,
    CollectGrowthFood,
    CollectTravelingFood,
    ClaimActionSpace,
    MoveBadgerMarker,
    AwardEqualSizeLinePoints,
    PlaceRoomMarker {
        material: Good,
    },
    AwardPoints {
        points: u32,
    },
    AwardPointsBySourceUses {
        first: u32,
        later: u32,
    },
    PayPlayerFoodForPoints {
        payer: FoodPointsPayer,
        food: u32,
        points: u32,
    },
    AwardPointsForRemainingRounds,
    ReceiveMissingFarmGood,
    PlaceSaxophoneFamily,
    PlaceStreetChansonnierPerson,
    PayForPoints {
        good: Good,
        cost_per_point: std::num::NonZeroU32,
        maximum: u32,
    },
    HaveTwins,
    FarmCardAction {
        action: crate::z_animal_fences::FarmCardAction,
    },
    FinalPlacementFood,
    FenceNewStable,
    BuyActionGoods,
    EducateOccupation,
    DrawAnimals,
    BuyActionAnimals,
    BuyHarvestAnimals,
    BuyReceivedAnimal,
    RevealFutureRoundActions,
    RevealNextRoundForOwner,
    DeactivateOccupation,
    ReplaceOccupation,
    OfferGrainSale,
    TakeFirstWorkTurn {
        fee: u32,
    },
    BuyActionGood {
        terms: crate::action_purchases::ActionPurchaseTerms,
    },
    AddPlantedCropBonus {
        crops: Vec<crate::farm::Crop>,
        amount: u32,
    },
    DivertActionSpaceGoods {
        good: Good,
        amount: u32,
    },
    ClaimFishingFood,
    HouseBoatFishing,
    UndertakeMonasticVow,
    TakeBuildingResourceFromOtherSpace,
    TradeAtMarketSquare,
    ExchangeReceivedGood,
    DraisineRoute,
    JoyHouseLodging,
    JoyHouseLowerSpace,
    Irrigate,
    GroundPickaxePlow,
    RockPyramidPlow,
    WoodSawBuildRooms,
    HarvestOneField,
    HarvestWinterRoom,
    ExtraFieldHarvest,
    HarvestOtherGrainField,
    HarvestOwnField,
    SowReceivedVegetables,
    SowReceivedCrop,
    ExtraBreeding {
        animal: Animal,
    },
    AddSownCropBonus,
    BuyActionResource {
        good: Good,
        food_per_good: std::num::NonZeroU32,
    },
    StoreFishingFood,
    StoreReedForAnimalFood,
    StoreSupplyGood {
        good: Good,
        amount: std::num::NonZeroU32,
    },
    StoreConvertedCrop {
        crop: Good,
    },
    BuyFishingItems,
    DoubleActionFood,
    ReturnAnimals {
        animals: Vec<Good>,
    },
    WithdrawStoredCrop,
    StoreStockCrop {
        crop: crate::farm::Crop,
        food: u32,
        maximum: u32,
    },
    StoreDistinctMarker {
        good: Good,
    },
    HoldStablePiece,
    StorePersonalBuildingResource,
    StorehouseStock {
        operation: StorehouseOperation,
    },
    StoreConvertedAnimals {
        animal: Good,
    },
    RedeemConvertedAnimals,
    GrowFamilyAfterRoomBuild,
    AdoptNewborns,
    StoreSheepConversionFood,
    StoreBountifulHarvestFood,
    RewardConversionInput {
        good: Good,
        food_per_input: u32,
        points_per_input: u32,
    },
    StoreConversionGoods {
        rule: ConversionStoreRule,
    },
    DiscardBegging {
        maximum: u32,
    },
    RepayBegging {
        food_cost: u32,
    },
    PayUnusedCells,
    ArchiveHandCard,
    DiscardMinorForBuildingMaterial,
    ExchangeMinorForOccupation,
    RepeatWorkerAction,
    ReceiveLastNeighborAccumulation,
    AdvanceActionStone,
    SettleActionAdvance,
    RetainTravelingFoodForMaterials,
    LeaveGoodsOnActionSpace {
        left: Inventory,
        reward: Inventory,
    },
    BakeOpportunity,
    PayToBake {
        cost: Inventory,
    },
    Receive {
        gains: Vec<Gain>,
    },
    ChooseReceive {
        options: Vec<GainOption>,
    },
    CollectPaidMajorResource {
        additional: bool,
    },
    BuyLargestActionSpaceGood,
    ExtraAccumulationOnPlacement {
        ordinal: u32,
    },
    ReceiveTriggerActor {
        gains: Vec<Gain>,
    },
    ReceiveOwnerAndOthers {
        owner_gains: Vec<Gain>,
        other_gains: Vec<Gain>,
    },
    PayThenReceive {
        cost: Inventory,
        gains: Vec<Gain>,
    },
    ReceiveGoodsSequence {
        top_first: &'static [Good],
    },
    BuyCardStock {
        good: Good,
        quantity: u32,
        food_cost: u32,
    },
    BuyGoodsSequence {
        top_first: &'static [Good],
    },
    TakeOrderedCardGoods {
        top_first: &'static [(Good, u32)],
        after_depleted: Option<(Good, u32)>,
    },
    ChoosePayOrReceive {
        free_gains: Vec<Gain>,
        cost: Inventory,
        paid_gains: Vec<Gain>,
    },
    Convert {
        bonus_points: u32,
        input: Inventory,
        output: Inventory,
    },
    ScheduleReceive {
        goods: Inventory,
        rounds: ScheduleRounds,
        repeat: ScheduleRepeat,
    },
    DistributeActionSpaceGoods {
        good: Good,
        from: &'static str,
        destinations: Vec<&'static str>,
    },
    PlaceGoodsOnActionSpace {
        goods: Inventory,
        #[serde(skip_serializing_if = "Inventory::is_empty")]
        payment: Inventory,
        #[serde(skip_serializing_if = "Inventory::is_empty")]
        reward: Inventory,
    },
    GrantAction {
        action: GrantedAction,
    },
    ChooseAdditionalPlacement,
    ChooseGrantAction {
        actions: Vec<GrantedAction>,
    },
    GrantFamilyGrowthToActor,
    ContinueOriginalImprovements,
    RepeatImprovement {
        food_cost: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FamilyGrowthRoomRule {
    WithoutRoom,
    Ordinary,
    VacantRoomsOnly,
}
impl FamilyGrowthRoomRule {
    pub(crate) fn requires_room(self) -> bool {
        self != Self::WithoutRoom
    }
}

/// An ordinary engine action granted by a card at a timing boundary.
///
/// The grant only constrains the available branch and its printed override;
/// the chosen farm or card command still runs through the normal resolver.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GrantedAction {
    RepeatWorkerAction,
    ReclaimStableSites,
    BuildBeeStable,
    DevelopFarmCell {
        cell: crate::farm::CellId,
    },
    BuildFoundingFatherStable,
    PlowThenSowGrain,
    PlowOneOf {
        cells: Vec<crate::farm::CellId>,
        cost: Inventory,
    },
    SowInFields {
        cells: Vec<crate::farm::CellId>,
        crop: crate::farm::Crop,
    },
    SowGrainInNewField {
        cell: crate::farm::CellId,
    },
    RotateCrops {
        sites: Vec<(crate::SowSite, crate::farm::Crop)>,
    },
    Barbecue {
        maximum_animals: u32,
    },
    FamilyGrowth {
        source: CardId,
        room_rule: FamilyGrowthRoomRule,
        count: u32,
    },
    Plow {
        maximum_fields: u32,
        cost: Inventory,
    },
    PlowExactly {
        fields: u8,
        cost: Inventory,
    },
    PlowAfterParkCemetery,
    GroundPickaxePlow {
        slots: Vec<crate::ploughs::PickaxeSlot>,
        cost: Inventory,
    },
    BuildStable {
        cost: Inventory,
    },
    WhiteBrazilianStable,
    BuildStablesAtOrdinaryCost,
    StableDelivery {
        cost: Inventory,
    },
    BuildUpToTwoStables {
        wood_each: u8,
    },
    CopyExtension {
        maximum_rooms: u32,
        material: HouseMaterial,
    },
    BuildRoomsAtOrdinaryCost {
        maximum_rooms: u32,
        material: HouseMaterial,
    },
    CopyRenovation {
        from: HouseMaterial,
    },
    BuildRoom {
        cost: Inventory,
        forbidden_material: Option<HouseMaterial>,
    },
    BuildRoomAfterRenovation {
        from: HouseMaterial,
        to: HouseMaterial,
    },
    BuildRoomAtMaterialDiscount {
        material: HouseMaterial,
        discount: u32,
    },
    BuildRoomAtOrdinaryCost {
        forbidden_material: Option<HouseMaterial>,
    },
    BuildRoomWithReedDiscount {
        discount: u32,
    },
    /// A paid next-material renovation, constrained to the printed starting
    /// material. Direct-to-stone permissions cannot widen this opportunity.
    RenovateAtOrdinaryCost {
        from: HouseMaterial,
    },
    RenovateAtFixedCost {
        from: HouseMaterial,
        rooms: u32,
        cost: Inventory,
    },
    Sow {
        maximum_plantings: Option<u32>,
        /// Restrict a card opportunity to its printed crop, independently of
        /// the owner's stock. The maximum bounds the received seed allowance.
        #[serde(default)]
        crop: Option<crate::farm::Crop>,
    },
    /// Sow grain on empty fields with two crops per new stack before bonuses.
    SowReducedGrain,
    /// Five Year Plan: grain/vegetable sowing after its actual field claim.
    SowFiveYearPlan,
    Fence,
    PlaceFishingGuest,
    PlacePersonOnBoard {
        worker: crate::WorkerRef,
        space: String,
    },
    PlacePersonOnCard {
        worker: crate::WorkerRef,
        card: CardId,
    },
    /// A separate ordinary fence action after the completed marked action.
    FenceAfterAction,
    FenceAfterCrate,
    FenceWithDiscount {
        minimum: u32,
        maximum: u32,
        wood_discount: u32,
    },
    SplitPastures {
        maximum_fences: u32,
    },
    /// Reserved physical fences delivered at round start; no wood cost.
    FenceDelivery {
        maximum: u32,
    },
    /// Mini Pasture: a free new one-cell pasture, with any additional free fences.
    FenceSingleSpaceOnly,
    FenceSingleSpace,
    FenceNewStable {
        eligible_cells: Vec<crate::farm::CellId>,
    },
    /// Pay the general supply through the ordinary goods-pay lifecycle before
    /// opening the wrapped action. Sowing still consumes seeds separately.
    AfterPayingSupply {
        payment: Inventory,
        action: Box<GrantedAction>,
    },
    AfterPayingSourceOwner {
        payment: Inventory,
        action: Box<GrantedAction>,
    },
    AfterPayingTriggerActor {
        payment: Inventory,
        action: Box<GrantedAction>,
    },
    PlayCard {
        occupation_food_cost: u32,
        allow_occupation: bool,
        allow_minor: bool,
    },
    PlayGeodeMinor {
        activation_event_id: u64,
        position: u8,
    },
    GovernorOccupations {
        activation_event_id: u64,
        draw_event_id: u64,
        cards: Vec<CardId>,
    },
    /// A reaction can play only this physical hand card at the stated fee.
    PlayHandCard {
        card: CardId,
        occupation_food_cost: u32,
    },
    PlayImprovement {
        opportunity: ImprovementOpportunity,
        required_printed_resource: Option<Good>,
    },
    PlayMajorImprovement {
        major_food_cost: u32,
    },
    HeatwaveCooking,
    SundaySchoolLessons {
        remaining: u8,
    },
    InvestorMajors {
        purchased: u8,
    },
    OriginalImprovementSequence {
        opportunities: Vec<ImprovementOpportunity>,
        index: usize,
    },
    /// Ordered additional opportunities from one original success boundary.
    /// These leaves never create another Businessman or Merchant offer.
    AdditionalImprovementSequence {
        opportunities: Vec<ImprovementOpportunity>,
        index: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImprovementOpportunity {
    Minor,
    Major { major_food_cost: u32 },
    MajorOrMinor { major_food_cost: u32 },
}

/// Selected permission for one real action use. The first successful purchase
/// determines whether Businessman's conditional tail is earned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OriginalImprovementPlan {
    pub source: crate::occupation_sources::RuleSource,
    pub businessman_source: Option<crate::occupation_sources::RuleSource>,
    pub opportunities: Vec<ImprovementOpportunity>,
    pub replacement_start: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OriginalImprovementOrigin {
    ReplacementPlan,
    ImmediateCardGrant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OriginalImprovementFact {
    pub origin: OriginalImprovementOrigin,
    pub plan: OriginalImprovementPlan,
    pub sequence_complete: bool,
    pub merchant_source: Option<crate::occupation_sources::RuleSource>,
}
pub(crate) fn replace_improvement_opportunity(
    base: &[ImprovementOpportunity],
    index: usize,
) -> Option<(Vec<ImprovementOpportunity>, usize, usize)> {
    let replacement = match *base.get(index)? {
        ImprovementOpportunity::Minor => vec![ImprovementOpportunity::Major { major_food_cost: 0 }],
        ImprovementOpportunity::MajorOrMinor { .. } => {
            vec![ImprovementOpportunity::Minor, ImprovementOpportunity::Minor]
        }
        ImprovementOpportunity::Major { .. } => return None,
    };
    let first_len = if index == 0 { replacement.len() } else { 1 };
    let mut opportunities = base[..index].to_vec();
    let replacement_start = opportunities.len();
    opportunities.extend(replacement);
    opportunities.extend_from_slice(&base[index + 1..]);
    Some((opportunities, first_len, replacement_start))
}

/// Build the ordered original permissions; additional leaves are never originals.
pub(crate) fn base_improvement_opportunities(
    space: Option<&str>,
    grant: Option<&GrantedAction>,
    businessman: bool,
) -> Vec<ImprovementOpportunity> {
    let first = match space {
        Some("starting_player" | "family_growth_then_minor") => ImprovementOpportunity::Minor,
        Some("major_or_minor" | "renovate_then_improvement") => {
            ImprovementOpportunity::MajorOrMinor { major_food_cost: 0 }
        }
        _ => match grant.map(GrantedAction::base_action) {
            Some(GrantedAction::PlayCard {
                allow_minor: true, ..
            }) => ImprovementOpportunity::Minor,
            Some(GrantedAction::PlayImprovement { opportunity, .. }) => *opportunity,
            Some(GrantedAction::PlayMajorImprovement { major_food_cost }) => {
                ImprovementOpportunity::Major {
                    major_food_cost: *major_food_cost,
                }
            }
            Some(GrantedAction::OriginalImprovementSequence {
                opportunities,
                index,
            }) => {
                return opportunities.get(*index).copied().into_iter().collect();
            }
            _ => return vec![],
        },
    };
    let mut opportunities = vec![first];
    if space == Some("starting_player") && businessman {
        opportunities.push(ImprovementOpportunity::MajorOrMinor { major_food_cost: 0 });
    }
    opportunities
}

impl GrantedAction {
    pub(crate) fn room_group_limit(&self) -> Option<(u32, HouseMaterial)> {
        match self.base_action() {
            Self::CopyExtension {
                maximum_rooms,
                material,
            }
            | Self::BuildRoomsAtOrdinaryCost {
                maximum_rooms,
                material,
            } => Some((*maximum_rooms, *material)),
            _ => None,
        }
    }

    pub(crate) fn opportunity_space(&self) -> &'static str {
        match self.base_action() {
            Self::PlayGeodeMinor { .. }
            | Self::GovernorOccupations { .. }
            | Self::PlayHandCard { .. }
            | Self::PlayCard { .. }
            | Self::PlayImprovement { .. }
            | Self::PlayMajorImprovement { .. }
            | Self::HeatwaveCooking
            | Self::SundaySchoolLessons { .. }
            | Self::InvestorMajors { .. }
            | Self::OriginalImprovementSequence { .. }
            | Self::AdditionalImprovementSequence { .. } => "card_grant",
            _ => "farm_grant",
        }
    }

    pub(crate) fn fixed_cost(&self) -> Option<&Inventory> {
        static FREE: Inventory = Inventory::new();
        match self.base_action() {
            Self::BuildBeeStable
            | Self::BuildFoundingFatherStable
            | Self::PlowAfterParkCemetery
            | Self::DevelopFarmCell { .. }
            | Self::WhiteBrazilianStable => Some(&FREE),
            Self::Plow { cost, .. }
            | Self::PlowExactly { cost, .. }
            | Self::GroundPickaxePlow { cost, .. }
            | Self::PlowOneOf { cost, .. }
            | Self::BuildStable { cost }
            | Self::StableDelivery { cost }
            | Self::BuildRoom { cost, .. }
            | Self::RenovateAtFixedCost { cost, .. } => Some(cost),
            _ => None,
        }
    }
    pub(crate) fn room_discount(&self) -> RoomDiscount {
        match self.base_action() {
            Self::BuildRoomAtMaterialDiscount { discount, .. } => RoomDiscount {
                material: *discount,
                ..RoomDiscount::default()
            },
            Self::BuildRoomWithReedDiscount { discount } => RoomDiscount {
                reed: *discount,
                ..RoomDiscount::default()
            },
            _ => RoomDiscount::default(),
        }
    }
    pub(crate) fn advance_granted_card_sequence(&mut self) -> bool {
        match self {
            Self::AfterPayingSupply { action, .. }
            | Self::AfterPayingTriggerActor { action, .. }
            | Self::AfterPayingSourceOwner { action, .. } => action.advance_granted_card_sequence(),
            Self::SundaySchoolLessons { remaining } if *remaining > 1 => {
                *remaining -= 1;
                true
            }
            Self::InvestorMajors { purchased } if *purchased == 0 => {
                *purchased = 1;
                true
            }
            Self::OriginalImprovementSequence {
                opportunities,
                index,
            }
            | Self::AdditionalImprovementSequence {
                opportunities,
                index,
            } if *index + 1 < opportunities.len() => {
                *index += 1;
                true
            }
            _ => false,
        }
    }

    pub(crate) fn base_action(&self) -> &GrantedAction {
        match self {
            Self::AfterPayingTriggerActor { action, .. }
            | Self::AfterPayingSupply { action, .. }
            | Self::AfterPayingSourceOwner { action, .. } => action.base_action(),
            _ => self,
        }
    }

    pub(crate) fn supply_payment(&self) -> Option<&Inventory> {
        match self {
            Self::AfterPayingSupply { payment, .. } => Some(payment),
            _ => None,
        }
    }

    pub(crate) fn source_owner_payment(&self) -> Option<&Inventory> {
        match self {
            Self::AfterPayingSourceOwner { payment, .. } => Some(payment),
            _ => None,
        }
    }

    pub(crate) fn trigger_actor_payment(&self) -> Option<&Inventory> {
        match self {
            Self::AfterPayingTriggerActor { payment, .. } => Some(payment),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScheduleRounds {
    AllFuture,
    Next { count: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleRepeat {
    OncePerSource,
    PerTrigger,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReservationResolution {
    PlaceNextVisitorFood,
    Auction,
    MatureWine,
    Receive,
    PayThenReceive { cost: Inventory },
    AdmitAdult { food: u32 },
    GrantAction { action: GrantedAction },
}

impl ReservationResolution {
    pub fn execution(&self) -> Execution {
        match self {
            Self::Receive
            | Self::PlaceNextVisitorFood
            | Self::Auction
            | Self::MatureWine
            | Self::GrantAction {
                action: GrantedAction::FenceAfterCrate,
            } => Execution::Mandatory,
            Self::PayThenReceive { .. } | Self::GrantAction { .. } | Self::AdmitAdult { .. } => {
                Execution::Optional
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduledReceipt {
    pub round: u8,
    pub goods: Inventory,
    pub resolution: ReservationResolution,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EndScoreRule {
    RectangularFieldsAndPastures,
    MissingCropBonus {
        points: u32,
    },
    Fixed {
        points: u32,
    },
    FieldsWithOneNeighbor,
    EmptyFieldsAdjacentToSite {
        site: crate::farm::FarmSiteCard,
    },
    IsolatedFields,
    ReturnedRoundFences,
    GovernorGeneral,
    UnusedRectangle,
    EmptyHomeRooms,
    OneFamilyMemberPerRoom {
        points: u32,
    },
    OccupiedHouseAdjacentFields {
        points_per_field: u32,
    },
    HopsFencePieces,
    UniformFarmColumns,
    RemainingHandPenalty,
    UnusedHomeNeighbors,
    UnusedStoneHouseNeighbors {
        points_per_cell: u32,
    },
    SheepAndBoarPairsWithAllAnimals,
    RoomMarkers,
    Skybridges,
    LargestAdjacentStableGroup,
    OwnedCardBonus {
        any_of: &'static [CardId],
        points: u32,
    },
    PlowedCropThresholds {
        fields: u32,
        grain: u32,
        vegetables: u32,
        points: u32,
    },
    ScribblerStoredFood,
    CosmographyHousing,
    StoredFoodByPlayerCount {
        four: std::num::NonZeroU32,
        five: std::num::NonZeroU32,
    },
    DistinctCardMarkers,
    ExactStoredGoods {
        good: Good,
        quantity: u32,
        points: u32,
    },
    StoredBuildingResourceTypes {
        points_by_count: [u32; 5],
    },
    FamilyMembersExactly {
        count: u32,
        points: u32,
    },
    FamilyMemberCount,
    StandingMaypole {
        points: u32,
    },
    AnimalLoanPenalty {
        animals: [Animal; 3],
        suppressed_by: Option<CardId>,
    },
    StoredConversionGoods {
        rule: ConversionStoreRule,
    },
    FishPondFood,
    StoredFoodFamilyBonus,
    StoredFoodThresholds {
        thresholds: &'static [u32],
    },
    StoredAnimalThresholds {
        animal: Animal,
        thresholds: [u32; 3],
    },
    StoneRoomBonus {
        points_per_room: u32,
        suppressed_by: Option<CardId>,
    },
    IdealLandscape,
    PastureAreaThresholds {
        thresholds: [u32; 4],
    },
    HouseMaterialBonus {
        clay: u32,
        stone: u32,
    },
    FieldMinimum {
        ordinary_minimum: u32,
        conflicting_cards: [CardId; 12],
        conflicting_minimum: u32,
        points: u32,
    },
    HighestRankedRoad {
        rank: u8,
        points: u32,
    },
    RoomCountThresholds {
        thresholds: [(u32, u32); 2],
    },
    RoomCountMaximums {
        thresholds: [(u32, u32); 2],
    },
    StableCountThresholds {
        thresholds: [(u32, u32); 2],
    },
    NegativeAnimalCategoryBonus {
        minimum: u32,
        points: u32,
    },
    UnfencedStablePoints,
    MissingAnimalTypeBonus {
        points: u32,
    },
    IgnoreNegativeCategoriesExceptUnusedAndBegging,
    MostOfEveryAnimal {
        points_by_player_count: [u32; 3],
    },
    OccupationsPlayedAfterThis {
        points_per_card: u32,
    },
    WoodRoomBonus {
        points_per_room: u32,
    },
    MaximumStandardCategories {
        points_per_category: u32,
    },
    ImprovementCountThresholds {
        thresholds: [(u32, u32); 5],
    },
    PrintedResourceImprovementPairs {
        resource: Good,
    },
    ImprovementCountPoints {
        points_by_count: [u32; 4],
    },
    OccupiedPasturesWithSpareCapacity {
        minimum_spare_capacity: u32,
        points_per_pasture: u32,
    },
    FullPastures {
        points_per_pasture: u32,
        all_full_points: u32,
    },
    InventoryThresholdRange {
        good: Good,
        first: u32,
        last: u32,
        points_per_threshold: u32,
    },
    AnimalGroupBonus {
        animal: Animal,
        animals_per_point: u32,
    },
    OccupationCardCount {
        count: u32,
        points: u32,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EndScoreProviderRule {
    PlayedDeckThresholds {
        deck: Deck,
        thresholds: [u32; 3],
    },
    Most {
        category: EndScoreComparison,
        points: u32,
    },
    FewestPlayedCards {
        points: u32,
    },
    FewestFamily {
        points: u32,
    },
    NoNegativeCategories {
        points: u32,
    },
    HouseMaterial {
        material: HouseMaterial,
        points: u32,
    },
    WorkedPeople {
        minimum: u32,
        points: u32,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EndScoreComparison {
    Grain,
    Occupations,
    Improvements,
    Rooms,
    BuildingResources,
    Animals,
    PhysicalFields,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Modifier {
    FoodWhenEmptyOncePerRound,
    PayOneFoodPerPlowedField,
    ChooseRoundLatePlacement,
    TemporaryGuest {
        rule: crate::temporary_guests::TemporaryGuestRule,
    },
    BreedingBeforeField,
    AdultsForCourtyardHouse,
    AdultFamilyGrowthBelowAllOthers,
    ReturnPersonalResources,
    ReturnPersonalFood,
    ForbidAnimalToFoodConversion,
    VegetableFoodReductionUntilGameEnd,
    WoodConstructionSubstitution,
    NoRenovation,
    BibleFeedingDiscount,
    BackyardResidence,
    VegetableFeedingDiscount,
    ProtectSoleFoodInputs,
    FoieGrasPairedActions,
    StoredResourceEndBonus {
        good: Good,
        resources_per_point: u32,
    },
    SameBoardPersonPair,
    FirstTurnDifferentBoardPair {
        food_cost: u32,
    },
    CardWorkerPlacement {
        points: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        food_cost: Option<std::num::NonZeroU32>,
    },
    ImprovementResourceSubstitution {
        from: &'static [Good],
        to: &'static [Good],
        #[serde(skip_serializing_if = "Option::is_none")]
        kind: Option<CardKind>,
        #[serde(skip_serializing_if = "Option::is_none")]
        whole_resource_food_cost: Option<u32>,
    },
    DelayOtherActionGoods,
    PrivateRoundOrder,
    SkipWorkTurn,
    FamilyGrowthFoodToll,
    SameBoardSecondPlacementToll {
        minimum_round: u8,
    },
    LastFifthFamilyBonus {
        points: u32,
    },
    PrivateNextRound,
    PairedGrainSow,
    StoredCropEndBonus {
        crop: crate::farm::Crop,
        points: u32,
    },
    EndWorkMovement {
        rule: crate::work_movements::EndWorkMovementRule,
    },
    FreeNextStable,
    FreeEveryThirdFence,
    EarlyRoundActions {
        first_round: u8,
    },
    ActionSpaceFoodFee {
        space: &'static str,
        amount: u32,
    },
    PersonPlacementPair {
        required_spaces: &'static [&'static str],
    },
    SkipNextFullHarvest,
    SharedAnytimeConversion,
    SkipFullHarvestRounds {
        rounds: &'static [u8],
    },
    SharedFieldConversion {
        rule: crate::shared_conversions::SharedFieldConversionRule,
    },
    KeepFamilyHome {
        round: u8,
        minimum: u8,
    },
    /// The owner does not place any people in these rounds, including guests.
    OwnerPeopleRestriction {
        rounds: &'static [u8],
    },
    PreserveHarvestedVegetables,
    StableWoodDiscount {
        amount: u32,
        maximum_per_round: u32,
    },
    OtherPlayerWorkerRestriction {
        rule: crate::worker_availability::WorkerRestrictionRule,
    },
    MixTwoSpeciesInStabledPastures,
    MixSheepWithOneBoar,
    MixedPastures,
    OneUnfencedStable {
        capacity: u32,
    },
    WoodStoneConstructionPayment,
    SecondFamilyOnOwnSpace,
    FirstPersonOccupiedAccess {
        forbidden_space: &'static str,
    },
    CompanionAccess,
    OccupiedOtherSpacesUntilNextHarvest,
    OccupiedActionSpaces {
        spaces: &'static [&'static str],
        minimum_round: u8,
    },
    FinalRoundForeignFamilyAccess,
    OccupiedRoundSpace {
        round: u8,
    },
    FirstPersonFamilyGrowthReservation,
    AdditionalActionSpace {
        rule: crate::action_spaces::AdditionalActionSpaceRule,
    },
    CardAnimalPen {
        rule: CardAnimalPenRule,
    },
    HouseAnimalPen {
        rule: HouseAnimalPenRule,
    },
    HouseAnimalSpecies {
        animal: Animal,
    },
    FarmCellAnimalPen {
        rule: FarmCellAnimalPenRule,
    },
    AdditionalFeedingFood {
        amount: u32,
    },
    IncompatibleCard {
        card: CardId,
    },
    PastureCapacity {
        bonus: u32,
    },
    AnimalCapacity {
        animal: Animal,
        pasture_bonus: u32,
        unfenced_stable_capacity: u32,
    },
    BreedingYield {
        animal: Animal,
        minimum_parents: u32,
        offspring: u32,
    },
    DirectStoneRenovation,
    FamilyRoomCapacity {
        materials: &'static [HouseMaterial],
        additional: u32,
    },
    NextFamilyGrowthWithoutRoom,
    /// A plough that grants its own action and counts for Yoke.
    PloughIdentity,
    PlowUpgrade {
        rule: crate::ploughs::PlowUpgradeRule,
    },
    FeedLast,
    FreeAdditionalFences {
        amount: u32,
    },
    FeedAllButTwoAtOne,
    FryCookFeeding,
    FeedFourthAndFifthFamilyAtOne,
    ReduceBeggingWhenFoodExhausted {
        amount: u32,
    },
    CostReduction {
        rule: CostReduction,
    },
    RoomBaseCost {
        rule: RoomBaseCostRule,
    },
    RenovationBaseCost {
        to: HouseMaterial,
        material_amount: u32,
    },
    HouseReedExemption,
    RenovationReedExemption,
    ReplaceOriginalImprovementOpportunity,
    WholeReedForWood,
    ExchangeRoomConstructionAndRenovation,
    FrameMaterialSubstitution {
        room_material: u32,
        renovation_material: u32,
        wood: u32,
    },
    ReedSubstitution {
        replacement: Good,
        maximum: u32,
    },
    ResowExistingCrops,
    HouseBoundaryForPastures,
    RoomCropCultivation,
    VegetableFieldGaps,
    GrainOrVegetableCardField,
    CardCropField {
        crop: crate::farm::Crop,
        slots: u8,
    },
    FewFieldsSowBonus,
    RoomAdjacentSowBonus,
    StableAdjacentSowBonus,
    SmallPastureCapacity {
        ordinary_capacity: u32,
        extra_capacity: u32,
    },
    FewOwnedFieldsSowBonus {
        maximum_fields: u32,
        extra_crops: u32,
    },
    ExtraCropOnSow {
        amount: u32,
    },
    ExtraVegetableOnSow {
        amount: u32,
    },
    MinorImprovementPermission {
        cards: &'static [CardId],
        house_materials: Option<&'static [HouseMaterial]>,
    },
    ChooseResourceReduction {
        eligibility: ResourceReductionEligibility,
        amount: u32,
        house_materials: Option<&'static [HouseMaterial]>,
    },
    FreeImprovement {
        card: CardId,
    },
    EndScore {
        rule: EndScoreRule,
    },
    EndScoreProvider {
        rule: EndScoreProviderRule,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResourceReductionEligibility {
    Cards { cards: &'static [CardId] },
    PrintedResourceTotal { minimum: u32 },
}

/// An animal in the house occupies one room; House Goat excludes all livestock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HouseAnimalPenRule {
    NoAnimals,
    OnePerRoom,
    OneExtra,
}
/// A card container has interchangeable slots, species quotas, or one species.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CardAnimalPenRule {
    Mixed { capacity: u32 },
    SpeciesSeparated { capacity_per_species: u32 },
    SingleSpecies { animal: Animal, capacity: u32 },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FarmCellAnimalPenRule {
    UnusedOneAnimalNoBreeding,
    EmptyHouseAdjacentFields {
        capacity: u32,
    },
    UnusedCells {
        animal: Animal,
        capacity: u32,
        maximum: Option<u32>,
    },
}
fn empty_house_adjacent_fields(farm: &Farm) -> Vec<crate::farm::CellId> {
    farm.empty_fields()
        .into_iter()
        .filter(|cell| {
            farm.neighbors(*cell)
                .any(|neighbor| matches!(farm.cell(neighbor), crate::farm::Cell::Room))
        })
        .collect()
}
/// Effective species capacities derived from geometry and current ownership.
pub fn animal_capacities(
    farm: &Farm,
    owned_cards: &[CardId],
) -> Result<Vec<AnimalCapacity>, CardError> {
    let mut capacities = farm.animal_capacities();
    let ordinary_capacities = capacities.clone();
    // Apply the source's pasture bonus against the physical base, before Trough/Pipe.
    for &id in owned_cards {
        for modifier in card(id)?.modifiers {
            if let Modifier::SmallPastureCapacity {
                ordinary_capacity,
                extra_capacity,
            } = modifier
            {
                for (pen, ordinary) in capacities.iter_mut().zip(&ordinary_capacities) {
                    if matches!(ordinary.pen, AnimalPen::Pasture { .. })
                        && ordinary.capacities == [ordinary_capacity; 3]
                    {
                        for capacity in &mut pen.capacities {
                            *capacity = capacity
                                .checked_add(extra_capacity)
                                .ok_or(CardError::QuantityOverflow)?;
                        }
                    }
                }
            }
        }
    }

    let mut house_rule = None;
    let mut house_extra = 0;
    for &id in owned_cards {
        for modifier in card(id)?.modifiers {
            match modifier {
                Modifier::HouseAnimalPen {
                    rule: HouseAnimalPenRule::OneExtra,
                } => house_extra += 1,
                Modifier::HouseAnimalPen { rule } => {
                    if house_rule != Some(HouseAnimalPenRule::NoAnimals) {
                        house_rule = Some(rule);
                    }
                }
                Modifier::CardAnimalPen { rule } => {
                    let (species_capacities, sharing) = match rule {
                        CardAnimalPenRule::Mixed { capacity } => (
                            [capacity; 3],
                            AnimalSharing::Mixed {
                                shared_capacity: capacity,
                            },
                        ),
                        CardAnimalPenRule::SpeciesSeparated {
                            capacity_per_species,
                        } => (
                            [capacity_per_species; 3],
                            AnimalSharing::Mixed {
                                shared_capacity: capacity_per_species * 3,
                            },
                        ),
                        CardAnimalPenRule::SingleSpecies { animal, capacity } => (
                            [Animal::Sheep, Animal::Boar, Animal::Cattle]
                                .map(|species| if species == animal { capacity } else { 0 }),
                            AnimalSharing::SingleSpecies,
                        ),
                    };
                    capacities.push(AnimalCapacity {
                        pen: AnimalPen::Card { card: id },
                        capacities: species_capacities,
                        constraint: None,
                        sharing,
                    });
                }
                Modifier::FarmCellAnimalPen { rule } => {
                    let (cells, species_capacities, constraint) = match rule {
                        FarmCellAnimalPenRule::UnusedOneAnimalNoBreeding => {
                            capacities.extend(farm.empty_cells().into_iter().map(|cell| {
                                AnimalCapacity {
                                    pen: AnimalPen::NonbreedingFarmCell { cell },
                                    capacities: [1; 3],
                                    constraint: None,
                                    sharing: AnimalSharing::SingleSpecies,
                                }
                            }));
                            continue;
                        }
                        FarmCellAnimalPenRule::EmptyHouseAdjacentFields { capacity } => {
                            (empty_house_adjacent_fields(farm), [capacity; 3], None)
                        }
                        FarmCellAnimalPenRule::UnusedCells {
                            animal,
                            capacity,
                            maximum,
                        } => (
                            farm.empty_cells(),
                            [Animal::Sheep, Animal::Boar, Animal::Cattle]
                                .map(|species| if species == animal { capacity } else { 0 }),
                            maximum.map(|maximum| {
                                AnimalCapacityConstraint::SharedSpeciesCapacity {
                                    source: id,
                                    animal,
                                    maximum,
                                }
                            }),
                        ),
                    };
                    for cell in cells {
                        let pen = AnimalPen::FarmCell { cell };
                        if let Some(existing) =
                            capacities.iter_mut().find(|capacity| capacity.pen == pen)
                        {
                            for (current, added) in
                                existing.capacities.iter_mut().zip(species_capacities)
                            {
                                *current = (*current).max(added);
                            }
                            if existing
                                .capacities
                                .iter()
                                .filter(|&&capacity| capacity > 0)
                                .count()
                                > 1
                            {
                                existing.sharing = AnimalSharing::Mixed {
                                    shared_capacity: existing.capacities.iter().sum(),
                                };
                            }
                            if constraint.is_some() {
                                existing.constraint = constraint;
                            }
                        } else {
                            capacities.push(AnimalCapacity {
                                pen,
                                capacities: species_capacities,
                                constraint,
                                sharing: AnimalSharing::SingleSpecies,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
    }
    if house_rule.is_some() || house_extra > 0 {
        let house = capacities
            .iter_mut()
            .find(|p| matches!(p.pen, AnimalPen::House {}))
            .expect("farm has a house pen");
        let capacity = match house_rule {
            Some(HouseAnimalPenRule::NoAnimals) => 0,
            Some(HouseAnimalPenRule::OnePerRoom) => {
                u32::try_from(farm.room_count()).expect("farm room count fits u32") + house_extra
            }
            _ => house.capacities[0] + house_extra,
        };
        house.capacities = [capacity; 3];
        house.sharing = AnimalSharing::Mixed {
            shared_capacity: capacity,
        };
    }
    for &id in owned_cards {
        for modifier in card(id)?.modifiers {
            if let Modifier::HouseAnimalSpecies { animal } = modifier {
                let house = capacities
                    .iter_mut()
                    .find(|capacity| matches!(capacity.pen, AnimalPen::House {}))
                    .expect("farm has a house pen");
                for (index, species) in [Animal::Sheep, Animal::Boar, Animal::Cattle]
                    .into_iter()
                    .enumerate()
                {
                    if species != animal {
                        house.capacities[index] = 0;
                    }
                }
            }
        }
    }
    let mut stabled_mixing = false;
    let mut sheep_with_boar = false;
    for &id in owned_cards {
        let modifiers = card(id)?.modifiers;
        stabled_mixing |= modifiers.contains(&Modifier::MixTwoSpeciesInStabledPastures);
        sheep_with_boar |= modifiers.contains(&Modifier::MixSheepWithOneBoar);
        if modifiers.contains(&Modifier::MixedPastures) {
            for pen in &mut capacities {
                if matches!(pen.pen, AnimalPen::Pasture { .. }) {
                    pen.sharing = AnimalSharing::Mixed {
                        shared_capacity: pen.capacities[0],
                    };
                }
            }
        }
    }
    if stabled_mixing {
        for pasture in farm
            .pastures()
            .into_iter()
            .filter(|pasture| pasture.stables > 0)
        {
            let location = AnimalPen::Pasture {
                anchor: pasture.anchor(),
            };
            if let Some(pen) = capacities
                .iter_mut()
                .find(|pen| pen.pen == location && pen.sharing == AnimalSharing::SingleSpecies)
            {
                pen.sharing = AnimalSharing::Mixed {
                    shared_capacity: pen.capacities[0],
                };
                pen.constraint = Some(AnimalCapacityConstraint::AtMostTwoSpecies);
            }
        }
    }
    if sheep_with_boar {
        for pen in &mut capacities {
            if matches!(pen.pen, AnimalPen::Pasture { .. })
                && pen.sharing == AnimalSharing::SingleSpecies
            {
                pen.sharing = AnimalSharing::Mixed {
                    shared_capacity: pen.capacities[0],
                };
                pen.constraint = Some(AnimalCapacityConstraint::SheepWithOneBoar);
            }
        }
    }
    for &id in owned_cards {
        for modifier in card(id)?.modifiers {
            for pen in &mut capacities {
                let pipe_eligible = matches!(
                    pen.pen,
                    AnimalPen::Pasture { .. }
                        | AnimalPen::Card {
                            card: CardId::AnimalYard | CardId::WildlifeReserve
                        }
                );
                match modifier {
                    Modifier::PastureCapacity { bonus }
                        if matches!(pen.pen, AnimalPen::Pasture { .. }) =>
                    {
                        for capacity in &mut pen.capacities {
                            *capacity += bonus;
                        }
                        if let AnimalSharing::Mixed { shared_capacity } = &mut pen.sharing {
                            *shared_capacity += bonus;
                        }
                    }
                    Modifier::AnimalCapacity {
                        animal,
                        pasture_bonus,
                        unfenced_stable_capacity,
                    } => {
                        let index = match animal {
                            Animal::Sheep => 0,
                            Animal::Boar => 1,
                            Animal::Cattle => 2,
                        };
                        if pipe_eligible {
                            pen.capacities[index] += pasture_bonus;
                            // Wildlife Reserve's species quota and total capacity both
                            // gain the dedicated slots; Animal Yard keeps its shared slots.
                            if matches!(
                                pen.pen,
                                AnimalPen::Card {
                                    card: CardId::WildlifeReserve
                                }
                            ) && let AnimalSharing::Mixed { shared_capacity } = &mut pen.sharing
                            {
                                *shared_capacity += pasture_bonus;
                            }
                        } else if matches!(pen.pen, AnimalPen::UnfencedStable { .. }) {
                            pen.capacities[index] =
                                pen.capacities[index].max(unfenced_stable_capacity);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    for &id in owned_cards {
        for modifier in card(id)?.modifiers {
            if let Modifier::OneUnfencedStable { capacity } = modifier {
                for pen in &mut capacities {
                    if matches!(pen.pen, AnimalPen::UnfencedStable { .. }) {
                        pen.constraint = Some(AnimalCapacityConstraint::OneUnfencedStable {
                            ordinary_capacities: pen.capacities,
                        });
                        pen.capacities = [capacity; 3];
                    }
                }
            }
        }
    }
    let sheep_herder = owned_cards.contains(&CardId::SheepHerder);
    let shepherd = owned_cards.contains(&CardId::BelgianShepherd);
    if (sheep_herder || shepherd) && !owned_cards.contains(&CardId::Sheepdog) {
        let second_cell = sheep_herder && shepherd;
        for cell in farm.empty_cells() {
            let pen = AnimalPen::FarmCell { cell };
            if let Some(existing) = capacities.iter_mut().find(|capacity| capacity.pen == pen) {
                let shared = existing.shared_species_capacity();
                existing.capacities[0] = existing.capacities[0].max(2);
                existing.sharing = AnimalSharing::Mixed {
                    shared_capacity: existing.capacities.iter().sum(),
                };
                existing.constraint = Some(AnimalCapacityConstraint::DesignatedSheepCells {
                    shared,
                    second_cell,
                });
            } else {
                capacities.push(AnimalCapacity {
                    pen,
                    capacities: [2, 0, 0],
                    sharing: AnimalSharing::SingleSpecies,
                    constraint: Some(AnimalCapacityConstraint::DesignatedSheepCells {
                        shared: None,
                        second_cell,
                    }),
                });
            }
        }
    }
    if owned_cards.contains(&CardId::Cowboy) {
        capacities.extend(farm.empty_cells().into_iter().map(|cell| AnimalCapacity {
            pen: AnimalPen::CowboyCell { cell },
            capacities: [2; 3],
            constraint: None,
            sharing: AnimalSharing::SingleSpecies,
        }));
    }
    Ok(capacities)
}

pub fn breeding_yields(
    parents: &Inventory,
    owned_cards: &[CardId],
) -> Result<Inventory, CardError> {
    let mut yields = [Animal::Sheep, Animal::Boar, Animal::Cattle]
        .into_iter()
        .filter(|animal| parents.get(&animal.good()).copied().unwrap_or(0) >= 2)
        .map(|animal| (animal.good(), 1))
        .collect::<Inventory>();
    for &id in owned_cards {
        for modifier in card(id)?.modifiers {
            if let Modifier::BreedingYield {
                animal,
                minimum_parents,
                offspring,
            } = modifier
                && parents.get(&animal.good()).copied().unwrap_or(0) >= minimum_parents
            {
                yields
                    .entry(animal.good())
                    .and_modify(|n| *n = (*n).max(offspring));
            }
        }
    }
    Ok(yields)
}

pub fn permits_direct_stone_renovation(owned: &[CardId]) -> bool {
    owned.iter().any(|&id| {
        card(id).is_ok_and(|definition| {
            definition
                .modifiers
                .contains(&Modifier::DirectStoneRenovation)
        })
    })
}

/// A base piece must be built before free additional pieces. A printed free
/// perimeter also supplies that first piece; no unused allowance is banked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FencePayment {
    pub cost: Inventory,
    pub free_additional_used: u32,
}

/// Printed free-perimeter pieces already cover ordinals within their prefix.
pub fn sawhorse_fence_discount(existing: u32, new: u32, free_base: u32) -> u32 {
    let end = existing.saturating_add(new).min(15);
    let start = existing.saturating_add(free_base.min(new)).min(15);
    end / 3 - start / 3
}

pub fn fence_payment(
    new_fences: u32,
    free_base: u32,
    free_additional: u32,
    sawhorse_existing: Option<u32>,
    paired_fences: bool,
) -> FencePayment {
    let base = free_base.min(new_fences);
    let maximum_additional = free_additional.min(new_fences.saturating_sub(base.max(1)));
    // Hedge Keeper's suffix cannot create the prefix whose Sawhorse discount
    // funds the construction. Ties keep an unnecessary Hedge use unspent.
    let (wood, free_additional_used) = (0..=maximum_additional)
        .map(|additional| {
            let prefix = new_fences - additional;
            let ordinal = sawhorse_existing.map_or(0, |existing| {
                sawhorse_fence_discount(existing, prefix, base)
            });
            (
                prefix
                    .saturating_sub(base)
                    .saturating_sub(ordinal)
                    .div_ceil(if paired_fences { 2 } else { 1 }),
                additional,
            )
        })
        .min()
        .expect("zero additional fences is always an allocation");
    FencePayment {
        cost: if wood == 0 {
            Inventory::new()
        } else {
            goods(&[(Good::Wood, wood)])
        },
        free_additional_used,
    }
}

/// Exactly one base is selected for each paid room, before fixed reductions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RoomCostChoice {
    Franki {
        base_card: Option<CardId>,
        substitutions: HouseCostPlan,
        resource: Good,
    },
    Ordinary,
    Card {
        card: CardId,
    },
    Modified {
        base_card: Option<CardId>,
        substitutions: HouseCostPlan,
    },
}
/// One plan for one room or one whole renovation. Source ownership is checked
/// at quote time; roof amounts share the original reed quantity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HouseCostPlan {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spars: Option<SparsReed>,
    pub reed: ReedCostPlan,
    pub frame: Option<FrameMaterial>,
    pub construction_discount: Option<Good>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contractor_resource: Option<Good>,
    pub designer: Option<DesignerRoomPlan>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReedCostPlan {
    Ordinary,
    Roofs {
        clay: u32,
        wood: u32,
    },
    PeltRoof {
        clay: u32,
        wood: u32,
        amount: std::num::NonZeroU32,
    },
    Fresco {
        stone: std::num::NonZeroU32,
        clay: u32,
        wood: u32,
        stored: Option<std::num::NonZeroU32>,
    },
    Collector,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameMaterial {
    Clay,
    Stone,
}
impl FrameMaterial {
    fn good(self) -> Good {
        match self {
            Self::Clay => Good::Clay,
            Self::Stone => Good::Stone,
        }
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WoodReplacement {
    pub clay: u32,
    pub stone: u32,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignerRoomPlan {
    pub before_frame: WoodReplacement,
    pub after_frame: WoodReplacement,
}
impl WoodReplacement {
    fn total(self) -> Result<u32, CardError> {
        self.clay
            .checked_add(self.stone)
            .ok_or(CardError::QuantityOverflow)
    }
}
pub fn quote_wood_replacement(
    mut cost: Inventory,
    replacement: Option<WoodReplacement>,
    owned: &[CardId],
) -> Result<Inventory, CardError> {
    let Some(replacement) = replacement else {
        return Ok(cost);
    };
    let total = replacement.total()?;
    if total == 0 || !owned.contains(&CardId::AlternativeDesigner) {
        return Err(CardError::InvalidCostChoice);
    }
    let wood = cost
        .get_mut(&Good::Wood)
        .ok_or(CardError::InvalidCostChoice)?;
    *wood = wood
        .checked_sub(total)
        .ok_or(CardError::InvalidCostChoice)?;
    for (good, amount) in [
        (Good::Clay, replacement.clay),
        (Good::Stone, replacement.stone),
    ] {
        if amount > 0 {
            let entry = cost.entry(good).or_default();
            *entry = entry
                .checked_add(amount)
                .ok_or(CardError::QuantityOverflow)?;
        }
    }
    cost.retain(|_, amount| *amount > 0);
    Ok(cost)
}
pub(crate) fn wood_replacement_choices(
    cost: &Inventory,
    owned: &[CardId],
) -> Vec<(Option<WoodReplacement>, Inventory)> {
    let mut choices = vec![(None, cost.clone())];
    if !owned.contains(&CardId::AlternativeDesigner) {
        return choices;
    }
    let wood = cost.get(&Good::Wood).copied().unwrap_or(0);
    for clay in 0..=wood {
        for stone in 0..=wood - clay {
            if clay + stone > 0 {
                let replacement = WoodReplacement { clay, stone };
                if let Ok(cost) = quote_wood_replacement(cost.clone(), Some(replacement), owned) {
                    choices.push((Some(replacement), cost));
                }
            }
        }
    }
    choices
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SparsReed {
    One,
    Two,
}
impl SparsReed {
    fn amount(self) -> u32 {
        match self {
            Self::One => 1,
            Self::Two => 2,
        }
    }
}
impl ReedCostPlan {
    pub(crate) fn stored_reed(self) -> u32 {
        match self {
            Self::PeltRoof { amount, .. }
            | Self::Fresco {
                stored: Some(amount),
                ..
            } => amount.get(),
            _ => 0,
        }
    }
}
impl ReedCostPlan {
    pub(crate) fn fresco_replacements(self) -> u32 {
        match self {
            Self::Fresco { stone, .. } => stone.get(),
            _ => 0,
        }
    }
}
impl RoomCostChoice {
    pub(crate) fn franki_resource(self) -> Option<Good> {
        match self {
            Self::Franki { resource, .. } => Some(resource),
            _ => None,
        }
    }

    pub(crate) fn without_franki_discount(self) -> Self {
        let Self::Franki {
            base_card,
            substitutions,
            ..
        } = self
        else {
            return self;
        };
        if substitutions.is_ordinary() {
            base_card.map_or(Self::Ordinary, |card| Self::Card { card })
        } else {
            Self::Modified {
                base_card,
                substitutions,
            }
        }
    }

    pub(crate) fn with_franki_discount(self, resource: Good) -> Self {
        let (base_card, substitutions) = match self {
            Self::Ordinary | Self::Card { .. } => (
                match self {
                    Self::Card { card } => Some(card),
                    _ => None,
                },
                HouseCostPlan {
                    spars: None,
                    reed: ReedCostPlan::Ordinary,
                    frame: None,
                    construction_discount: None,
                    contractor_resource: None,
                    designer: None,
                },
            ),
            Self::Modified {
                base_card,
                substitutions,
            }
            | Self::Franki {
                base_card,
                substitutions,
                ..
            } => (base_card, substitutions),
        };
        Self::Franki {
            base_card,
            substitutions,
            resource,
        }
    }

    pub(crate) fn fresco_replacements(self) -> u32 {
        match self {
            Self::Modified { substitutions, .. } | Self::Franki { substitutions, .. } => {
                substitutions.reed.fresco_replacements()
            }
            _ => 0,
        }
    }
    pub(crate) fn stored_reed(self) -> u32 {
        match self {
            Self::Modified { substitutions, .. } | Self::Franki { substitutions, .. } => {
                substitutions.reed.stored_reed()
            }
            _ => 0,
        }
    }
}
impl HouseCostPlan {
    pub(crate) fn is_ordinary(self) -> bool {
        self.spars.is_none()
            && self.reed == ReedCostPlan::Ordinary
            && self.frame.is_none()
            && self.construction_discount.is_none()
            && self.contractor_resource.is_none()
            && self.designer.is_none()
    }
}
impl<'de> Deserialize<'de> for RoomCostChoice {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum Input {
            Ordinary {},
            Card {
                card: CardId,
            },
            Franki {
                base_card: Option<CardId>,
                substitutions: HouseCostPlan,
                resource: Good,
            },
            Modified {
                base_card: Option<CardId>,
                substitutions: HouseCostPlan,
            },
        }
        Ok(match Input::deserialize(deserializer)? {
            Input::Ordinary {} => Self::Ordinary,
            Input::Card { card } => Self::Card { card },
            Input::Franki {
                base_card,
                substitutions,
                resource,
            } => Self::Franki {
                base_card,
                substitutions,
                resource,
            },
            Input::Modified {
                base_card,
                substitutions,
            } => Self::Modified {
                base_card,
                substitutions,
            },
        })
    }
}
// Legacy farm commands used the ordinary base. Only an absent field gets
// that default; explicit empty, null, or invalid selections remain distinguishable.
#[derive(Default)]
pub(crate) enum RoomCostInput {
    #[default]
    Missing,
    Explicit(Vec<RoomCostChoice>),
}
impl<'de> Deserialize<'de> for RoomCostInput {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<RoomCostChoice>::deserialize(deserializer).map(Self::Explicit)
    }
}
impl RoomCostInput {
    pub(crate) fn for_plan(self, plan: &crate::farm::FarmPlan) -> Vec<RoomCostChoice> {
        match self {
            Self::Explicit(choices) => choices,
            Self::Missing => match plan {
                crate::farm::FarmPlan::Build { rooms, .. } => {
                    vec![RoomCostChoice::Ordinary; rooms.len()]
                }
                _ => vec![],
            },
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct RoomBaseCostRule {
    pub material: Option<HouseMaterial>,
    pub material_amount: u32,
    pub wood: u32,
    pub reed: u32,
    pub additional: &'static [(Good, u32)],
}
impl RoomBaseCostRule {
    fn matches(self, material: HouseMaterial) -> bool {
        self.material.is_none_or(|required| required == material)
    }
    fn cost(self, material: HouseMaterial) -> Inventory {
        let mut cost = goods(&[
            (material.good(), self.material_amount),
            (Good::Reed, self.reed),
        ]);
        if self.wood > 0 {
            *cost.entry(Good::Wood).or_default() += self.wood;
        }
        crate::add_goods(&mut cost, &goods(self.additional));
        cost
    }
}
fn room_base_cost(
    material: HouseMaterial,
    base_card: Option<CardId>,
    owned: &[CardId],
) -> Result<Inventory, CardError> {
    let Some(id) = base_card else {
        return Ok(goods(&[(material.good(), 5), (Good::Reed, 2)]));
    };
    if !owned.contains(&id) {
        return Err(CardError::InvalidCostChoice);
    }
    card(id)?
        .modifiers
        .iter()
        .find_map(|modifier| match modifier {
            Modifier::RoomBaseCost { rule } if rule.matches(material) => Some(rule.cost(material)),
            _ => None,
        })
        .ok_or(CardError::InvalidCostChoice)
}

/// House-only exemption precedes reed substitution; no replacement is payable
/// when the house no longer requires reed.
#[derive(Clone, Copy, Default)]
pub(crate) struct RoomDiscount {
    material: u32,
    reed: u32,
}

fn house_reed_base(
    mut base: Inventory,
    operation: CostOperation,
    owned: &[CardId],
    reed_discount: u32,
) -> Result<Inventory, CardError> {
    for &id in owned {
        let modifiers = card(id)?.modifiers;
        if modifiers.contains(&Modifier::HouseReedExemption)
            || (matches!(operation, CostOperation::Renovation { .. })
                && modifiers.contains(&Modifier::RenovationReedExemption))
        {
            base.remove(&Good::Reed);
        }
    }
    if let Some(reed) = base.get_mut(&Good::Reed) {
        *reed = reed.saturating_sub(reed_discount);
        if *reed == 0 {
            base.remove(&Good::Reed);
        }
    }
    Ok(base)
}

fn roof_maximum(replacement: Good, owned: &[CardId]) -> Result<u32, CardError> {
    let source = match replacement {
        Good::Clay => CardId::ClayRoof,
        Good::Wood => CardId::BrushwoodRoof,
        _ => return Err(CardError::InvalidCostChoice),
    };
    if !owned.contains(&source) {
        return Ok(0);
    }
    card(source)?
        .modifiers
        .iter()
        .find_map(|modifier| match modifier {
            Modifier::ReedSubstitution {
                replacement: good,
                maximum,
            } if *good == replacement => Some(*maximum),
            _ => None,
        })
        .ok_or(CardError::InvalidCostChoice)
}
fn fresco_reed_limit(operation: CostOperation, owned: &[CardId]) -> u32 {
    if !owned.contains(&CardId::FrescoPainter) {
        return 0;
    }
    match operation {
        CostOperation::Room { .. } => 2,
        CostOperation::Renovation { .. } => 1,
        _ => 0,
    }
}

fn replace_reed(
    mut base: Inventory,
    plan: ReedCostPlan,
    operation: CostOperation,
    owned: &[CardId],
) -> Result<Inventory, CardError> {
    let reed = base.get(&Good::Reed).copied().unwrap_or(0);
    let (clay, wood) = match plan {
        ReedCostPlan::Ordinary => return Ok(base),
        ReedCostPlan::Roofs { clay, wood }
        | ReedCostPlan::PeltRoof { clay, wood, .. }
        | ReedCostPlan::Fresco { clay, wood, .. } => (clay, wood),
        ReedCostPlan::Collector => {
            if reed == 0 || !owned.contains(&CardId::BrushwoodCollector) {
                return Err(CardError::InvalidCostChoice);
            }
            base.remove(&Good::Reed);
            let wood = base.entry(Good::Wood).or_default();
            *wood = wood.checked_add(1).ok_or(CardError::QuantityOverflow)?;
            return Ok(base);
        }
    };
    let stone = plan.fresco_replacements();
    let stored = plan.stored_reed();
    let total = clay
        .checked_add(wood)
        .and_then(|count| count.checked_add(stone))
        .ok_or(CardError::QuantityOverflow)?;
    if (total == 0 && stored == 0)
        || (stored > 0
            && (!owned.contains(&CardId::PeltRoof) || stored > reed.saturating_sub(total)))
        || total > reed
        || clay > roof_maximum(Good::Clay, owned)?
        || wood > roof_maximum(Good::Wood, owned)?
        || stone > fresco_reed_limit(operation, owned)
    {
        return Err(CardError::InvalidCostChoice);
    }
    base.insert(Good::Reed, reed - total);
    for (good, amount) in [(Good::Clay, clay), (Good::Wood, wood), (Good::Stone, stone)] {
        if amount > 0 {
            let entry = base.entry(good).or_default();
            *entry = entry
                .checked_add(amount)
                .ok_or(CardError::QuantityOverflow)?;
        }
    }
    Ok(base)
}
fn frame_terms(operation: CostOperation, owned: &[CardId]) -> Result<(u32, u32), CardError> {
    if !owned.contains(&CardId::FrameBuilder) {
        return Err(CardError::InvalidCostChoice);
    }
    card(CardId::FrameBuilder)?
        .modifiers
        .iter()
        .find_map(|modifier| match modifier {
            Modifier::FrameMaterialSubstitution {
                room_material,
                renovation_material,
                wood,
            } => match operation {
                CostOperation::Room { .. } => Some((*room_material, *wood)),
                CostOperation::Renovation { .. } => Some((*renovation_material, *wood)),
                _ => None,
            },
            _ => None,
        })
        .ok_or(CardError::InvalidCostChoice)
}
fn quote_house_cost(
    base: Inventory,
    operation: CostOperation,
    plan: Option<HouseCostPlan>,
    owned: &[CardId],
    room_discount: RoomDiscount,
) -> Result<Inventory, CardError> {
    if plan.is_some_and(|plan| plan.is_ordinary() || plan.construction_discount.is_some()) {
        return Err(CardError::InvalidCostChoice);
    }
    let mut cost = replace_reed(
        house_reed_base(base, operation, owned, room_discount.reed)?,
        plan.map_or(ReedCostPlan::Ordinary, |p| p.reed),
        operation,
        owned,
    )?;
    let mut budgets = cost_reduction_budgets(operation, owned)?;
    if let CostOperation::Room { material } = operation
        && room_discount.material > 0
    {
        budgets.push(CostReductionBudget {
            source: CardId::Heiress,
            rule: CostReduction {
                scope: CostReductionScope::Room {
                    material: Some(material),
                },
                good: material.good(),
                amount: room_discount.material,
            },
            remaining: room_discount.material,
        });
    }
    apply_cost_reductions(&mut cost, &mut budgets);
    let designer = plan.and_then(|p| p.designer);
    if let Some(designer) = designer {
        if !matches!(operation, CostOperation::Room { .. })
            || designer
                .before_frame
                .clay
                .checked_add(designer.after_frame.clay)
                .is_none_or(|total| total > 2)
            || designer
                .before_frame
                .stone
                .checked_add(designer.after_frame.stone)
                .is_none_or(|total| total > 2)
            || designer.before_frame.total()? + designer.after_frame.total()? == 0
        {
            return Err(CardError::InvalidCostChoice);
        }
        if designer.before_frame.total()? > 0 {
            cost = quote_wood_replacement(cost, Some(designer.before_frame), owned)?;
            apply_cost_reductions(&mut cost, &mut budgets);
        }
    }
    if let Some(material) = plan.and_then(|p| p.frame) {
        let (quantity, wood_quantity) = frame_terms(operation, owned)?;
        let amount = cost
            .get_mut(&material.good())
            .ok_or(CardError::InvalidCostChoice)?;
        *amount = amount
            .checked_sub(quantity)
            .ok_or(CardError::InvalidCostChoice)?;
        let wood = cost.entry(Good::Wood).or_default();
        *wood = wood
            .checked_add(wood_quantity)
            .ok_or(CardError::QuantityOverflow)?;
        apply_cost_reductions(&mut cost, &mut budgets);
    }
    if let Some(designer) = designer
        && designer.after_frame.total()? > 0
    {
        cost = quote_wood_replacement(cost, Some(designer.after_frame), owned)?;
        apply_cost_reductions(&mut cost, &mut budgets);
    }
    cost.retain(|_, amount| *amount > 0);
    if let Some(resource) = plan.and_then(|choice| choice.contractor_resource) {
        if !owned.contains(&CardId::Contractor) || !is_building_resource(resource) {
            return Err(CardError::InvalidCostChoice);
        }
        cost = substitute_inventory_resource(cost, resource, Good::Food, None)?;
    }
    if let Some(waiver) = plan.and_then(|p| p.spars) {
        if !owned.contains(&CardId::Spars) {
            return Err(CardError::InvalidCostChoice);
        }
        let reed = cost
            .get_mut(&Good::Reed)
            .ok_or(CardError::InvalidCostChoice)?;
        *reed = reed
            .checked_sub(waiver.amount())
            .ok_or(CardError::InvalidCostChoice)?;
        if *reed == 0 {
            cost.remove(&Good::Reed);
        }
    }
    if plan
        .is_some_and(|plan| plan.reed.stored_reed() > cost.get(&Good::Reed).copied().unwrap_or(0))
    {
        return Err(CardError::InvalidCostChoice);
    }
    Ok(cost)
}
/// Canonical choices are generated from the same pure quote used for payment.
pub fn house_cost_plans(
    base: &Inventory,
    operation: CostOperation,
    owned: &[CardId],
) -> Result<Vec<Option<HouseCostPlan>>, CardError> {
    house_cost_plans_with_room_discount(base, operation, owned, RoomDiscount::default())
}
fn house_cost_plans_with_room_discount(
    base: &Inventory,
    operation: CostOperation,
    owned: &[CardId],
    room_discount: RoomDiscount,
) -> Result<Vec<Option<HouseCostPlan>>, CardError> {
    if matches!(operation, CostOperation::Improvement { .. }) {
        return Err(CardError::InvalidCostChoice);
    }
    let reed = house_reed_base(base.clone(), operation, owned, room_discount.reed)?
        .get(&Good::Reed)
        .copied()
        .unwrap_or(0);
    let mut reeds = vec![ReedCostPlan::Ordinary];
    for clay in 0..=reed.min(roof_maximum(Good::Clay, owned)?) {
        for wood in 0..=reed.min(roof_maximum(Good::Wood, owned)?) {
            if clay + wood > 0 && clay + wood <= reed {
                reeds.push(ReedCostPlan::Roofs { clay, wood });
            }
        }
    }
    if owned.contains(&CardId::PeltRoof) {
        for clay in 0..=reed.min(roof_maximum(Good::Clay, owned)?) {
            for wood in 0..=reed
                .saturating_sub(clay)
                .min(roof_maximum(Good::Wood, owned)?)
            {
                for amount in 1..=reed - clay - wood {
                    reeds.push(ReedCostPlan::PeltRoof {
                        clay,
                        wood,
                        amount: std::num::NonZeroU32::new(amount).unwrap(),
                    });
                }
            }
        }
    }
    for stone in 1..=reed.min(fresco_reed_limit(operation, owned)) {
        let remaining = reed - stone;
        let stone = std::num::NonZeroU32::new(stone).expect("positive stone substitution");
        for clay in 0..=remaining.min(roof_maximum(Good::Clay, owned)?) {
            for wood in 0..=(remaining - clay).min(roof_maximum(Good::Wood, owned)?) {
                let max_stored = if owned.contains(&CardId::PeltRoof) {
                    remaining - clay - wood
                } else {
                    0
                };
                for stored in 0..=max_stored {
                    reeds.push(ReedCostPlan::Fresco {
                        stone,
                        clay,
                        wood,
                        stored: std::num::NonZeroU32::new(stored),
                    });
                }
            }
        }
    }
    if reed > 0 && owned.contains(&CardId::BrushwoodCollector) {
        reeds.push(ReedCostPlan::Collector);
    }
    let mut designers = vec![None];
    if matches!(operation, CostOperation::Room { .. })
        && owned.contains(&CardId::AlternativeDesigner)
    {
        for before_clay in 0..=2 {
            for after_clay in 0..=2 - before_clay {
                for before_stone in 0..=2 {
                    for after_stone in 0..=2 - before_stone {
                        if before_clay + after_clay + before_stone + after_stone > 0 {
                            designers.push(Some(DesignerRoomPlan {
                                before_frame: WoodReplacement {
                                    clay: before_clay,
                                    stone: before_stone,
                                },
                                after_frame: WoodReplacement {
                                    clay: after_clay,
                                    stone: after_stone,
                                },
                            }));
                        }
                    }
                }
            }
        }
    }
    let mut plans = vec![None];
    let mut costs = std::collections::BTreeSet::from([(
        quote_house_cost(base.clone(), operation, None, owned, room_discount)?,
        0,
        0,
    )]);
    for reed in reeds {
        for frame in [None, Some(FrameMaterial::Clay), Some(FrameMaterial::Stone)] {
            for &designer in &designers {
                let plan = HouseCostPlan {
                    spars: None,
                    reed,
                    frame,
                    designer,
                    construction_discount: None,
                    contractor_resource: None,
                };
                if !plan.is_ordinary()
                    && let Ok(cost) =
                        quote_house_cost(base.clone(), operation, Some(plan), owned, room_discount)
                    && costs.insert((cost, reed.stored_reed(), reed.fresco_replacements()))
                {
                    plans.push(Some(plan));
                }
            }
        }
    }
    if owned.contains(&CardId::Contractor) {
        let choices = plans.clone();
        for choice in choices {
            let cost = quote_house_cost(base.clone(), operation, choice, owned, room_discount)?;
            let mut plan = choice.unwrap_or(HouseCostPlan {
                spars: None,
                reed: ReedCostPlan::Ordinary,
                frame: None,
                construction_discount: None,
                contractor_resource: None,
                designer: None,
            });
            for resource in cost
                .keys()
                .copied()
                .filter(|good| is_building_resource(*good))
            {
                plan.contractor_resource = Some(resource);
                if let Ok(cost) =
                    quote_house_cost(base.clone(), operation, Some(plan), owned, room_discount)
                    && costs.insert((
                        cost,
                        plan.reed.stored_reed(),
                        plan.reed.fresco_replacements(),
                    ))
                {
                    plans.push(Some(plan));
                }
            }
        }
    }
    if owned.contains(&CardId::Spars) {
        let mut waived_costs = std::collections::BTreeSet::new();
        for ordinary in plans.clone() {
            let mut plan = ordinary.unwrap_or(HouseCostPlan {
                spars: None,
                reed: ReedCostPlan::Ordinary,
                frame: None,
                designer: None,
                contractor_resource: None,
                construction_discount: None,
            });
            for waiver in [SparsReed::One, SparsReed::Two] {
                plan.spars = Some(waiver);
                if let Ok(cost) =
                    quote_house_cost(base.clone(), operation, Some(plan), owned, room_discount)
                    && waived_costs.insert((cost, plan.reed.stored_reed()))
                {
                    plans.push(Some(plan));
                }
            }
        }
    }
    Ok(plans)
}

pub fn room_cost_choices(
    material: HouseMaterial,
    owned: &[CardId],
) -> Result<Vec<RoomCostChoice>, CardError> {
    room_cost_choices_with_discount(material, owned, RoomDiscount::default())
}
pub(crate) fn room_cost_choices_with_discount(
    material: HouseMaterial,
    owned: &[CardId],
    room_discount: RoomDiscount,
) -> Result<Vec<RoomCostChoice>, CardError> {
    let mut bases = vec![None];
    for &id in owned {
        if card(id)?.modifiers.iter().any(|modifier| matches!(modifier, Modifier::RoomBaseCost { rule } if rule.matches(material))) { bases.push(Some(id)); }
    }
    let mut choices = vec![];
    for base_card in bases {
        let base = room_base_cost(material, base_card, owned)?;
        for substitutions in house_cost_plans_with_room_discount(
            &base,
            CostOperation::Room { material },
            owned,
            room_discount,
        )? {
            choices.push(match substitutions {
                Some(substitutions) => RoomCostChoice::Modified {
                    base_card,
                    substitutions,
                },
                None => base_card.map_or(RoomCostChoice::Ordinary, |card| RoomCostChoice::Card {
                    card,
                }),
            });
        }
    }
    Ok(choices)
}
/// A successful renovation freezes both materials; current house costs must
/// not replace the printed old-material component.
pub(crate) fn weekend_room_base(
    from: HouseMaterial,
    to: HouseMaterial,
) -> Result<Inventory, CardError> {
    if house_material_rank(from) >= house_material_rank(to) {
        return Err(CardError::InvalidCostChoice);
    }
    Ok(goods(&[(from.good(), 1), (to.good(), 2), (Good::Reed, 1)]))
}
pub(crate) fn room_cost_choices_with_base(
    material: HouseMaterial,
    base: &Inventory,
    owned: &[CardId],
) -> Result<Vec<RoomCostChoice>, CardError> {
    house_cost_plans(base, CostOperation::Room { material }, owned).map(|plans| {
        plans
            .into_iter()
            .map(|plan| match plan {
                None => RoomCostChoice::Ordinary,
                Some(substitutions) => RoomCostChoice::Modified {
                    base_card: None,
                    substitutions,
                },
            })
            .collect()
    })
}
pub(crate) fn quote_room_cost_with_base(
    material: HouseMaterial,
    base: Inventory,
    choice: RoomCostChoice,
    owned: &[CardId],
) -> Result<Inventory, CardError> {
    let plan = match choice {
        RoomCostChoice::Ordinary => None,
        RoomCostChoice::Modified {
            base_card: None,
            substitutions,
        } => Some(substitutions),
        _ => return Err(CardError::InvalidCostChoice),
    };
    quote_house_cost(
        base,
        CostOperation::Room { material },
        plan,
        owned,
        RoomDiscount::default(),
    )
}
pub fn quote_room_cost(
    material: HouseMaterial,
    choice: RoomCostChoice,
    owned: &[CardId],
) -> Result<Inventory, CardError> {
    quote_room_cost_with_discount(material, choice, owned, RoomDiscount::default())
}
pub(crate) fn quote_room_cost_with_discount(
    material: HouseMaterial,
    choice: RoomCostChoice,
    owned: &[CardId],
    room_discount: RoomDiscount,
) -> Result<Inventory, CardError> {
    let (base_card, plan) = match choice {
        RoomCostChoice::Ordinary => (None, None),
        RoomCostChoice::Card { card } => (Some(card), None),
        RoomCostChoice::Modified {
            base_card,
            substitutions,
        } => (base_card, Some(substitutions)),
        RoomCostChoice::Franki { .. } => return Err(CardError::InvalidCostChoice),
    };
    quote_house_cost(
        room_base_cost(material, base_card, owned)?,
        CostOperation::Room { material },
        plan,
        owned,
        room_discount,
    )
}
pub fn quote_renovation_cost(
    base: Inventory,
    to: HouseMaterial,
    plan: Option<HouseCostPlan>,
    owned: &[CardId],
) -> Result<Inventory, CardError> {
    quote_house_cost(
        renovation_base_cost(base, to, owned)?,
        CostOperation::Renovation { to },
        plan,
        owned,
        RoomDiscount::default(),
    )
}

/// Set the material base for a whole renovation before substitutions and
/// reductions. The ordinary reed base remains independent of room count.
pub fn renovation_base_cost(
    mut base: Inventory,
    to: HouseMaterial,
    owned: &[CardId],
) -> Result<Inventory, CardError> {
    for &id in owned {
        for modifier in card(id)?.modifiers {
            if let Modifier::RenovationBaseCost {
                to: required,
                material_amount,
            } = modifier
                && to == required
            {
                base.insert(to.good(), material_amount);
            }
        }
    }
    Ok(base)
}

/// A subtraction stage applied after selecting the base cost and substitutions. It never changes a printed alternative or a fee.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CostReduction {
    pub scope: CostReductionScope,
    pub good: Good,
    pub amount: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CostReductionScope {
    AnyImprovement,
    Improvements { cards: &'static [CardId] },
    Room { material: Option<HouseMaterial> },
    Renovation { to: Option<HouseMaterial> },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostOperation {
    Improvement { card: CardId },
    Room { material: HouseMaterial },
    Renovation { to: HouseMaterial },
}
impl CostReductionScope {
    fn matches(self, operation: CostOperation) -> bool {
        match (self, operation) {
            (Self::AnyImprovement, CostOperation::Improvement { card }) => {
                metadata(card).kind != CardKind::Occupation
            }
            (Self::Improvements { cards }, CostOperation::Improvement { card }) => {
                cards.contains(&card)
            }
            (Self::Room { material }, CostOperation::Room { material: actual }) => {
                material.is_none_or(|required| required == actual)
            }
            (Self::Renovation { to }, CostOperation::Renovation { to: actual }) => {
                to.is_none_or(|required| required == actual)
            }
            _ => false,
        }
    }
}
/// Each matching source owns one reduction quantity for this quote.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CostReductionBudget {
    pub source: CardId,
    pub rule: CostReduction,
    pub remaining: u32,
}
pub(crate) fn cost_reduction_budgets(
    operation: CostOperation,
    owned: &[CardId],
) -> Result<Vec<CostReductionBudget>, CardError> {
    let mut budgets = vec![];
    for &source in owned {
        for modifier in card(source)?.modifiers {
            if let Modifier::CostReduction { rule } = modifier
                && rule.scope.matches(operation)
            {
                budgets.push(CostReductionBudget {
                    source,
                    rule,
                    remaining: rule.amount,
                });
            }
        }
    }
    Ok(budgets)
}
pub(crate) fn apply_cost_reductions(cost: &mut Inventory, budgets: &mut [CostReductionBudget]) {
    for budget in budgets {
        if let Some(amount) = cost.get_mut(&budget.rule.good) {
            debug_assert!(CardId::IMPLEMENTED.contains(&budget.source));
            let used = (*amount).min(budget.remaining);
            *amount -= used;
            budget.remaining -= used;
        }
    }
}
/// Quote one improvement, one room, or one whole renovation from its unreduced
/// base cost. Remaining quantities are nonnegative and zero entries are absent.
pub fn quote_cost(
    mut base: Inventory,
    operation: CostOperation,
    owned_cards: &[CardId],
) -> Result<Inventory, CardError> {
    if matches!(
        operation,
        CostOperation::Room { .. } | CostOperation::Renovation { .. }
    ) {
        base = house_reed_base(base, operation, owned_cards, 0)?;
    }
    let mut budgets = cost_reduction_budgets(operation, owned_cards)?;
    apply_cost_reductions(&mut base, &mut budgets);
    base.retain(|_, amount| *amount > 0);
    Ok(base)
}

/// Adult food before allocating individual discounts and alternate payments.
pub fn feeding_food_required(mature: u32, newborns: u32, modifiers: &[Modifier]) -> u32 {
    let full_price = if modifiers.contains(&Modifier::FeedAllButTwoAtOne) {
        mature.min(2)
    } else if modifiers.contains(&Modifier::FeedFourthAndFifthFamilyAtOne) {
        mature - mature.saturating_sub(3).min(2)
    } else {
        mature
    };
    let mature_food = mature + full_price;
    let mature_food = if modifiers.contains(&Modifier::FryCookFeeding) {
        mature_food - mature.min(2) + mature.saturating_sub(2)
    } else {
        mature_food
    };
    mature_food + newborns
}

pub(crate) fn feeding_begging(
    required: u32,
    paid: u32,
    remaining_food: u32,
    modifiers: &[Modifier],
) -> u32 {
    let shortage = required - paid;
    if remaining_food > 0 {
        return shortage;
    }
    let relief = modifiers
        .iter()
        .filter_map(|modifier| match modifier {
            Modifier::ReduceBeggingWhenFoodExhausted { amount } => Some(*amount),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    shortage.saturating_sub(relief)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ability {
    pub trigger: Trigger,
    pub selector: Selector,
    pub condition: Condition,
    pub execution: Execution,
    pub limit: Limit,
    pub duration: Duration,
    pub effect: AbilityEffect,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConversionRecipe {
    pub deferred_output_per_unit: Inventory,
    pub bonus_points_per_unit: u32,
    /// Goods consumed by one explicitly chosen conversion batch.
    pub input_per_unit: Inventory,
    /// Goods produced by one explicitly chosen conversion batch.
    pub output_per_unit: Inventory,
    pub trigger: Trigger,
    pub selector: Selector,
    pub condition: ConversionCondition,
    pub execution: Execution,
    pub limit: Limit,
    pub duration: Duration,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConversionCondition {
    Always,
    OutsideBreeding,
    OwnerOwnsAny { cards: Vec<CardId> },
    OwnerOwnsGroup { group: ImprovementGroup },
    AnyPlayerOwnsAny { cards: Vec<CardId> },
    NoPlayerOwnsAny { cards: Vec<CardId> },
    OwnerOwnsPanIcon,
    OwnerInventoryGood { good: Good, minimum: u32 },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BonusPoints {
    pub good: Good,
    pub thresholds: Vec<u32>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayDisposition {
    ReturnOwnHand,
    Keep,
    PassLeft,
    PassToChosenNeighbor,
    PassLeftAfterUse,
    PassToChosenPlayerWithOccupationMarker,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReturnedReservationPolicy {
    Keep,
    CancelCurrentActivation,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CardDefinition {
    pub id: CardId,
    pub source_id: &'static str,
    pub kind: CardKind,
    pub cost: CardCost,
    /// Printed cost paid in addition to the ordinary card or action cost.
    pub additional_play_cost: Inventory,
    /// Printed receipt resolved while the chosen card is still in its own hand.
    pub self_before_payment_receipt: Inventory,
    pub prerequisite: Prerequisite,
    pub printed_points: i32,
    pub play_disposition: PlayDisposition,
    pub returned_reservations: ReturnedReservationPolicy,
    pub bonus_points: Option<BonusPoints>,
    pub conversions: Vec<ConversionRecipe>,
    pub abilities: Vec<Ability>,
    pub modifiers: Vec<Modifier>,
    /// Source-specific cases this implementation deliberately refuses to decide.
    pub unresolved_clauses: Vec<&'static str>,
}
pub(crate) const SIXTH_SENSE_GOODS: [Good; 6] = [
    Good::Grain,
    Good::Vegetable,
    Good::Wood,
    Good::Clay,
    Good::Reed,
    Good::Stone,
];

fn goods(entries: &[(Good, u32)]) -> Inventory {
    entries.iter().copied().collect()
}
fn inventory_recipe(
    input_per_unit: Inventory,
    output_per_unit: Inventory,
    target: Target,
    maximum: Option<u32>,
    condition: ConversionCondition,
) -> ConversionRecipe {
    ConversionRecipe {
        deferred_output_per_unit: Inventory::new(),
        bonus_points_per_unit: 0,
        input_per_unit,
        output_per_unit,
        trigger: Trigger {
            target,
            boundary: Boundary::During,
        },
        selector: Selector::Owner,
        condition,
        execution: Execution::Optional,
        limit: maximum.map_or(Limit::None, |maximum| Limit::InputPerOpportunity {
            maximum,
        }),
        duration: Duration::WhileOwned,
    }
}
fn recipe(input: Good, rate: u32, target: Target, maximum: Option<u32>) -> ConversionRecipe {
    inventory_recipe(
        goods(&[(input, 1)]),
        goods(&[(Good::Food, rate)]),
        target,
        maximum,
        ConversionCondition::Always,
    )
}
pub(crate) fn accountant_offers(food: u32) -> Vec<GoodsExchange> {
    [
        (Good::Sheep, 2),
        (Good::Stone, 2),
        (Good::Boar, 3),
        (Good::Grain, 3),
        (Good::Cattle, 4),
        (Good::Vegetable, 4),
    ]
    .into_iter()
    .filter(|&(_, cost)| food >= cost)
    .map(|(product, cost)| GoodsExchange {
        input: goods(&[(Good::Food, cost)]),
        output: goods(&[(product, 1)]),
    })
    .collect()
}

pub(crate) fn cockaigne_requirements() -> Inventory {
    use Good::*;

    goods(&[(Food, 1), (Grain, 1), (Vegetable, 1), (Sheep, 1), (Boar, 1)])
}

fn gain(good: Good, amount: u32) -> Gain {
    Gain {
        good,
        quantity: Quantity::Fixed { amount },
    }
}
fn ability(target: Target, selector: Selector, gains: Vec<Gain>) -> Ability {
    Ability {
        trigger: Trigger {
            target,
            boundary: Boundary::After,
        },
        selector,
        condition: Condition::Always,
        execution: Execution::Mandatory,
        limit: Limit::None,
        duration: Duration::WhileOwned,
        effect: AbilityEffect::Receive { gains },
    }
}
fn harvest_animal_ability(animal: Animal, thresholds: [QuantityThreshold; 3]) -> Ability {
    let minimum = thresholds
        .iter()
        .map(|threshold| threshold.minimum)
        .min()
        .expect("the fixed-size threshold list is non-empty");
    Ability {
        trigger: Trigger {
            target: Target::HarvestField,
            boundary: Boundary::During,
        },
        selector: Selector::Owner,
        condition: Condition::OwnerHasAtLeast {
            good: animal.good(),
            amount: minimum,
        },
        execution: Execution::Mandatory,
        limit: Limit::None,
        duration: Duration::WhileOwned,
        effect: AbilityEffect::Receive {
            gains: vec![Gain {
                good: Good::Food,
                quantity: Quantity::ByAnimalCount { animal, thresholds },
            }],
        },
    }
}
fn gain_option(good: Good, condition: GainOptionCondition) -> GainOption {
    GainOption {
        condition,
        gains: vec![gain(good, 1)],
    }
}
fn receive_choice_ability(target: Target, selector: Selector, options: Vec<GainOption>) -> Ability {
    Ability {
        trigger: Trigger {
            target,
            boundary: Boundary::After,
        },
        selector,
        condition: Condition::Always,
        execution: Execution::Mandatory,
        limit: Limit::None,
        duration: Duration::WhileOwned,
        effect: AbilityEffect::ChooseReceive { options },
    }
}
fn schedule_ability(
    target: Target,
    selector: Selector,
    condition: Condition,
    goods: Inventory,
    rounds: ScheduleRounds,
    repeat: ScheduleRepeat,
) -> Ability {
    Ability {
        trigger: Trigger {
            target,
            boundary: Boundary::After,
        },
        selector,
        condition,
        execution: Execution::Mandatory,
        limit: Limit::None,
        duration: Duration::WhileOwned,
        effect: AbilityEffect::ScheduleReceive {
            goods,
            rounds,
            repeat,
        },
    }
}
fn granted_action_ability(
    target: Target,
    boundary: Boundary,
    selector: Selector,
    condition: Condition,
    action: GrantedAction,
) -> Ability {
    Ability {
        trigger: Trigger { target, boundary },
        selector,
        condition,
        execution: Execution::Optional,
        limit: Limit::None,
        duration: Duration::WhileOwned,
        effect: AbilityEffect::GrantAction { action },
    }
}
pub fn catalog() -> Vec<CardDefinition> {
    CardId::IMPLEMENTED
        .into_iter()
        .map(|id| card(id).expect("implemented catalog ID"))
        .collect()
}
pub fn card(id: CardId) -> Result<CardDefinition, CardError> {
    use Good::*;
    let (kind, cost, prerequisite, printed_points) = match id {
        CardId::Mooch => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Miner => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::JobSeeker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::TaxCollector => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::HiredHelpers => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::AnimalFarm => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::PearlSeeker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BackDoor => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::WildBreeding => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Raspberries => (CardKind::MinorImprovement, Inventory::new(), 2, 1),
        CardId::GoldMedal => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::ResourceCollector => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Birthstone => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::VillageSchool => (
            CardKind::MinorImprovement,
            goods(&[(Stone, 1), (Reed, 1)]),
            1,
            1,
        ),
        CardId::WheelbarrowPusher => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::GrainSilo => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0),
        CardId::OakCask => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::WineCloset => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 2)]),
            0,
            0,
        ),
        CardId::GardenersBothy => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 2), (Reed, 1)]),
            0,
            1,
        ),
        CardId::FertilityShrine => (CardKind::MinorImprovement, goods(&[(Stone, 2)]), 0, -1),
        CardId::Pitchfork => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Stone, 1)]),
            0,
            0,
        ),
        CardId::Spars | CardId::Geode => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Retirement => (CardKind::MinorImprovement, Inventory::new(), 1, 1),
        CardId::AngryDuck | CardId::LandscapeDesign => {
            (CardKind::MinorImprovement, Inventory::new(), 0, 0)
        }
        CardId::Alchemist
        | CardId::SunriseHerder
        | CardId::Contortionist
        | CardId::Backpacker
        | CardId::Footman
        | CardId::ChiselMaker
        | CardId::Altruist
        | CardId::Professor
        | CardId::PestExterminator
        | CardId::MarriageCounselor
        | CardId::WoundedVeteran => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ShelterInTheField => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::WitchesDanceGround => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::MasterCarpenter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::MeetingPost => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::MarketSquare => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 1),
        CardId::FishingPier => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 1, 1),
        CardId::WoodenDraisine => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0),
        CardId::GiftTable => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::DiamondTradingPost => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 3), (Clay, 3)]),
            3,
            1,
        ),
        CardId::JeneverDistillery => (
            CardKind::MinorImprovement,
            goods(&[(Clay, 3), (Stone, 1)]),
            0,
            1,
        ),
        CardId::Towhead => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::StuckCart => (CardKind::MinorImprovement, goods(&[(Food, 2)]), 0, 0),
        CardId::JeannekePis => (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 0, 1),
        CardId::LoversTryst => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::BielefeldCards => (CardKind::MinorImprovement, Inventory::new(), 0, 5),
        CardId::BakingPowder => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Spielwiese => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::Conspiracy => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Custard => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Alm => (CardKind::MinorImprovement, goods(&[(Sheep, 1)]), 0, 1),
        CardId::Skybridge => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::WoodenButtons => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::LinenWeaver => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Vampire => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::InstituteFounder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WhiteBrazilian => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::AppleMan => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Survivalist => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ChiefEditor => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ProtestSinger => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SystemsTheorist => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::MemberOfCooperative => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SchlachterChurch => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1), (Stone, 1)]),
            0,
            1,
        ),
        CardId::The52ndLatitude => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Stone, 1)]),
            0,
            0,
        ),
        CardId::RavensbergerSpinningMill => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::HomeZoo => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1)]),
            0,
            1,
        ),
        CardId::SparrenCastle => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1), (Stone, 2)]),
            0,
            2,
        ),
        CardId::LoveGarden => (CardKind::MinorImprovement, goods(&[(Food, 2)]), 0, 0),
        CardId::LionsMound => (CardKind::MinorImprovement, goods(&[(Clay, 5)]), 0, 1),
        CardId::CornMaze => (CardKind::MinorImprovement, goods(&[(Food, 2)]), 0, 0),
        CardId::GrainMarket => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::HolidayPresent => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::CourtyardGarden => (
            CardKind::MinorImprovement,
            goods(&[(Stone, 1), (Wood, 3)]),
            0,
            0,
        ),
        CardId::FrontGarden => (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 0, 0),
        CardId::Caravan => (CardKind::MinorImprovement, goods(&[(Wood, 3)]), 0, 0),
        CardId::TreeHouse => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 2), (Reed, 1)]),
            3,
            0,
        ),
        CardId::Auctioneer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::PottersWheel => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::PrivateMarket => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1)]),
            0,
            1,
        ),
        CardId::SheepMarket => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 1, 0),
        CardId::SheepskinRug => (CardKind::MinorImprovement, goods(&[(Sheep, 1)]), 0, 0),
        CardId::Sickle => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::JackOfAllTrades => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::VenusFigure => (CardKind::MinorImprovement, goods(&[(Clay, 2)]), 0, 0),
        CardId::Hero => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Nicholas => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Bagpiper => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WeekendWorker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Governor => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Snitch => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::CompulsoryEducation => (CardKind::MinorImprovement, Inventory::new(), 1, 0),
        CardId::Waltzer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FamilySingers => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Neutrality => (CardKind::MinorImprovement, Inventory::new(), 2, 0),
        CardId::CoffeeHouse => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1), (Stone, 2)]),
            0,
            2,
        ),
        CardId::Spielefest => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 2), (Food, 3)]),
            3,
            2,
        ),
        CardId::Sower => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::DanceInstructor => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::LovableVagabond => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::MailCoachDriver => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Herald => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BeguineCourtyard => (
            CardKind::MinorImprovement,
            goods(&[(Clay, 2), (Stone, 2)]),
            0,
            1,
        ),
        CardId::FarmCart => (CardKind::MinorImprovement, goods(&[(Good::Wood, 3)]), 0, 1),
        CardId::Scarecrow => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::GiantPumpkin => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::MotherOfTwins => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::PumpkinOil => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::VillageBeauty => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Keg => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::Gentleman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Robber => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::AnimalFeed => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::WildlifeReserve => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 2, 1),
        CardId::Seeress => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::TeacherOfNations => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Golem => (CardKind::MinorImprovement, goods(&[(Clay, 2)]), 0, 1),
        CardId::Bureaucrat => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::OpinionLeader => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Taster => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Lasso => (CardKind::MinorImprovement, goods(&[(Reed, 1)]), 0, 0),
        CardId::ReedHut => (
            CardKind::MinorImprovement,
            goods(&[(Reed, 4), (Wood, 1)]),
            0,
            1,
        ),
        CardId::Guest => (CardKind::MinorImprovement, goods(&[(Food, 2)]), 0, 0),
        CardId::HolidayHouse => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 3), (Reed, 2)]),
            0,
            8,
        ),
        CardId::Fieldsman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::CornStorehouse => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::PlanterBox => (CardKind::MinorImprovement, Inventory::new(), 2, 0),
        CardId::PigCatcher => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::AnimalYard => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 1, 1),
        CardId::DrinkingTrough => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 1),
        CardId::ShepherdsPipe => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::AnimalKeeper => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Stablemaster => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Shepherd | CardId::MasterStableman => {
            (CardKind::Occupation, Inventory::new(), 0, 0)
        }
        CardId::Engineer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BreadCarrier => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Mailman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Politician => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BargainingBaker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Chemist
        | CardId::CovetousFarmer
        | CardId::CropRotator
        | CardId::GemHunter
        | CardId::Rationalist
        | CardId::ProlificWriter
        | CardId::Thresher
        | CardId::CanalBoatman
        | CardId::Collector
        | CardId::Suffragette
        | CardId::FlyingHousewife
        | CardId::IceSkateSharpener
        | CardId::GlassesMaker
        | CardId::HomoLudens
        | CardId::Discoverer
        | CardId::Matchmaker
        | CardId::ChoirBoy
        | CardId::PotatoEater
        | CardId::DancerAndSpy
        | CardId::CrownPrince => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ClearCutting => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 1, 0),
        CardId::DebrisDealer | CardId::Diplomat => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::HillFarmer
        | CardId::BeeKeeper
        | CardId::Cowboy
        | CardId::FenceDealer
        | CardId::Lawyer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Backyard => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::JunkRoom => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1)]),
            0,
            0,
        ),
        CardId::Doula => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::DutchWindmill => (
            CardKind::MinorImprovement,
            goods(&[(Stone, 2), (Wood, 2)]),
            0,
            1,
        ),
        CardId::Studio => (
            CardKind::MinorImprovement,
            goods(&[(Clay, 1), (Reed, 1)]),
            0,
            1,
        ),
        CardId::BeggingLetter => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::ClutchDrive => (CardKind::MinorImprovement, goods(&[(Clay, 1)]), 1, 0),
        CardId::CarrotMuseum => (
            CardKind::MinorImprovement,
            goods(&[(Clay, 2), (Wood, 2)]),
            0,
            1,
        ),
        CardId::ServingMaid => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Alms => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::ButterChurn => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0),
        CardId::GrainFarmer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::PancakePan => (CardKind::MinorImprovement, goods(&[(Clay, 1)]), 0, 0),
        CardId::SmallFarmer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::LandscapePainter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::RoughBaker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Cockaigne => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::WildBoarHunt => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::ShepherdWithFlock => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ChansonSinger => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SpeculoosBakery => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 2), (Clay, 2)]),
            0,
            1,
        ),
        CardId::Returnee => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Accountant
        | CardId::Scribbler
        | CardId::FranciscanMonk
        | CardId::Elder
        | CardId::VegetableSeller
        | CardId::Cosmographer
        | CardId::FarmLawyer
        | CardId::SchoolDropout
        | CardId::Chaplain
        | CardId::VirtuousHero => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FlemishPatriot => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::TrappistBeer => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::GoldWeigher => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Anatomist => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::PillarBiter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::CafeSinger => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::RubenesqueWoman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::NorthSeaFisherman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Brakelhuhner => (CardKind::MinorImprovement, goods(&[(Food, 2)]), 0, 0),
        CardId::MeatSupplier => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Freemason | CardId::StableArchitect | CardId::FryCook | CardId::Rainmaker => {
            (CardKind::Occupation, Inventory::new(), 0, 0)
        }
        CardId::PicnicOnGrass => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::FarmersBall => (CardKind::MinorImprovement, Inventory::new(), 3, 1),
        CardId::PipeSmoker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SkiInstructor => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Digger => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Schoolhouse => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1)]),
            0,
            1,
        ),
        CardId::GoldenHands => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::OnlyChild => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BeerFestival => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::Therapist => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::EmergencyHousing => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Reed, 1)]),
            0,
            0,
        ),
        CardId::Environmentalist => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Magnate => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::AnimalHolder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BeerTable => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0),
        CardId::BeerParlor => (CardKind::MinorImprovement, goods(&[(Clay, 2)]), 0, 0),
        CardId::IslandsOfPeace => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::CastIronOven => (CardKind::MinorImprovement, goods(&[(Clay, 3)]), 0, 2),
        CardId::IdealLandscape => (CardKind::MinorImprovement, Inventory::new(), 0, -1),
        CardId::CatTongue => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::NoSonOfMan => (CardKind::MinorImprovement, Inventory::new(), 1, 0),
        CardId::NoPotato => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::GreyMatter => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::LaGraceFountain => (CardKind::MinorImprovement, goods(&[(Stone, 2)]), 0, 2),
        CardId::MarketFountain => (CardKind::MinorImprovement, goods(&[(Stone, 3)]), 0, 3),
        CardId::MaterneJam => (CardKind::MinorImprovement, Inventory::new(), 1, 0),
        CardId::PilgrimageSite => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::MarlyMachine => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Food, 1)]),
            0,
            0,
        ),
        CardId::FrankiPile => (CardKind::MinorImprovement, Inventory::new(), 2, 0),
        CardId::BowlerHat => (CardKind::MinorImprovement, goods(&[(Reed, 1)]), 0, 0),
        CardId::SteamEngine => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 1),
        CardId::ComicShop => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1)]),
            0,
            3,
        ),
        CardId::BeerMuseum => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 2), (Clay, 2)]),
            0,
            2,
        ),
        CardId::Vegetarian => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::MasterBakersApprentice => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Opportunist => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::LateSleeper => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::LateBloomer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::PondWatchman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Pilgrim => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Mathematician => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Hobbyist => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Ringmaster => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::StoneTrader => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Stonepiler => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Inventor => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Helper => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Understudy => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Hermit => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::HumbleFarmboy | CardId::TileMaker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SeedMaster => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::VillageFarmer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Apprentice => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Brewer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::OysterEater => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Schoolmaster => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Autodidact => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::MinkBreeder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::LeftWinger => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Maidservant => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SalvationArmyOfficer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Companion => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::KitchenMaid => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Plumber => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FarmersDaughter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WitchOfHaarlem => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FreedomFighter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Knight => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BasketmakersSon => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Gauger => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WellInspector => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ArdennesForest => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::GuestWorker => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::Architect => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ClayStarter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::PeltRoof => (CardKind::MinorImprovement, Inventory::new(), 2, 0),
        CardId::OldestOccupation => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Headmaster => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FishSeller => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::AlternativeDesigner => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::EarlyRiser => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::GrainLover => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FoodCritic => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Astronomer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Freeloader => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Glutton => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Artisan => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::GlassBlower => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::AnimalFarmer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Grump => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::CarrotFarmer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FishermansApprentice => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Businesswoman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BakersDaughter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::CarrotCakeBaker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::UnusualArchitecture => (CardKind::MinorImprovement, goods(&[(Clay, 2)]), 0, 1),
        CardId::Hayrick => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::Haystack => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::StarMeal => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::VillageDruid => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::TruffleDigger => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::OverseersSon => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Barracks => (
            CardKind::MinorImprovement,
            goods(&[(Stone, 1), (Wood, 1)]),
            0,
            1,
        ),
        CardId::WoodCutter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Winterer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Porter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Engraver => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ArtDirector => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Powerbroker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BrewingKiln => (
            CardKind::MinorImprovement,
            goods(&[(Grain, 1), (Stone, 1)]),
            0,
            1,
        ),
        CardId::SausageGrinder => (CardKind::MinorImprovement, goods(&[(Stone, 2)]), 0, 1),
        CardId::StoneCarversHall => (CardKind::MinorImprovement, goods(&[(Stone, 2)]), 0, 2),
        CardId::WaterStudio => (CardKind::MinorImprovement, goods(&[(Reed, 1)]), 0, 1),
        CardId::PotteryMaker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Fireplace2 => (CardKind::MajorImprovement, goods(&[(Clay, 2)]), 0, 1),
        CardId::Fireplace3 => (CardKind::MajorImprovement, goods(&[(Clay, 3)]), 0, 1),
        CardId::CookingHearth4 => (CardKind::MajorImprovement, goods(&[(Clay, 4)]), 0, 1),
        CardId::CookingHearth5 => (CardKind::MajorImprovement, goods(&[(Clay, 5)]), 0, 1),
        CardId::ClayOven => (
            CardKind::MajorImprovement,
            goods(&[(Clay, 3), (Stone, 1)]),
            0,
            2,
        ),
        CardId::StoneOven => (
            CardKind::MajorImprovement,
            goods(&[(Stone, 3), (Clay, 1)]),
            0,
            3,
        ),
        CardId::Joinery => (
            CardKind::MajorImprovement,
            goods(&[(Wood, 2), (Stone, 2)]),
            0,
            2,
        ),
        CardId::Pottery => (
            CardKind::MajorImprovement,
            goods(&[(Clay, 2), (Stone, 2)]),
            0,
            2,
        ),
        CardId::BasketmakersWorkshop => (
            CardKind::MajorImprovement,
            goods(&[(Reed, 2), (Stone, 2)]),
            0,
            2,
        ),
        CardId::Well => (
            CardKind::MajorImprovement,
            goods(&[(Stone, 3), (Wood, 1)]),
            0,
            4,
        ),
        CardId::FishingRod => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::HalfTimberedHouse => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1), (Reed, 1), (Stone, 2)]),
            0,
            0,
        ),
        CardId::Manger => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0),
        CardId::Clogs => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::Raft => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 1),
        CardId::GypsyCrock => (CardKind::MinorImprovement, goods(&[(Clay, 2)]), 0, 1),
        CardId::Spices => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::BuildingMaterial => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::MarketStall => (CardKind::MinorImprovement, goods(&[(Grain, 1)]), 0, 0),
        CardId::BakersOven => (CardKind::MinorImprovement, Inventory::new(), 0, 3),
        CardId::SimpleFireplace => (CardKind::MinorImprovement, goods(&[(Clay, 1)]), 0, 1),
        CardId::WoodFiredOven => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 3), (Stone, 1)]),
            0,
            2,
        ),
        CardId::BakersKitchen => (CardKind::MinorImprovement, goods(&[(Stone, 2)]), 0, 4),
        CardId::VillageWell => (CardKind::MinorImprovement, Inventory::new(), 0, 5),
        CardId::SteelPlow => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 3), (Stone, 1)]),
            3,
            0,
        ),
        CardId::RidingPlough => (CardKind::MinorImprovement, goods(&[(Wood, 4)]), 3, 0),
        CardId::IronPlow => (
            CardKind::MinorImprovement,
            goods(&[(Stone, 1), (Wood, 1)]),
            0,
            0,
        ),
        CardId::TurnwrestPlow => (CardKind::MinorImprovement, goods(&[(Wood, 3)]), 2, 0),
        CardId::MoldboardPlough => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 1, 0),
        CardId::Clapper => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::MarketWoman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Smallholder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Yoke => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::OxTeam => (CardKind::MinorImprovement, goods(&[(Wood, 3)]), 0, 1),
        CardId::Forester => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::LiquidManure => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::SwingPlough => (CardKind::MinorImprovement, goods(&[(Wood, 3)]), 3, 0),
        CardId::CrookedPlough => (CardKind::MinorImprovement, goods(&[(Wood, 3)]), 1, 0),
        CardId::Harrow => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0),
        CardId::Punner => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::Manure => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Gardener => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::HarvestHelper => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::StyrianOak => (CardKind::MinorImprovement, Inventory::new(), 1, 0),
        CardId::Vineyard => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Stone, 1)]),
            0,
            1,
        ),
        CardId::Copse => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 1, 1),
        CardId::Acreage => (CardKind::MinorImprovement, Inventory::new(), 1, 0),
        CardId::TurnipField => (CardKind::MinorImprovement, Inventory::new(), 3, 1),
        CardId::DutchClaypipe => (CardKind::MinorImprovement, goods(&[(Clay, 1)]), 0, 0),
        CardId::Spittoon => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::MinimumWage => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::CutWillows => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::RowBoat => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 1, 1),
        CardId::WoodenShoes => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::EndiveField => (CardKind::MinorImprovement, goods(&[(Food, 2)]), 2, 0),
        CardId::Brabant => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::StoneBank => (CardKind::MinorImprovement, Inventory::new(), 1, 0),
        CardId::WaterHouse => (
            CardKind::MinorImprovement,
            goods(&[(Stone, 1), (Clay, 1)]),
            0,
            0,
        ),
        CardId::Spinney => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 3, 1),
        CardId::SleepingCorner => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 1),
        CardId::VegetableGarden => (CardKind::MinorImprovement, Inventory::new(), 3, 0),
        CardId::Beanfield => (CardKind::MinorImprovement, Inventory::new(), 2, 1),
        CardId::LettucePatch => (CardKind::MinorImprovement, Inventory::new(), 3, 1),
        CardId::PotatoDibber => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::MadonnaStatue => (CardKind::MinorImprovement, Inventory::new(), 0, 2),
        CardId::StrawberryPatch => (CardKind::MinorImprovement, Inventory::new(), 0, 2),
        CardId::Bakehouse => (CardKind::MinorImprovement, goods(&[(Stone, 3)]), 0, 5),
        CardId::WeeklyMarket => (CardKind::MinorImprovement, goods(&[(Grain, 3)]), 0, 0),
        CardId::Lumber => (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 0, 0),
        CardId::Bookshelf => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 1),
        CardId::MinorCookingHearth => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::CornSheaf => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Spindle => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::Harbormaster => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Trickster => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::LampOil => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::MilkJug => (CardKind::MinorImprovement, goods(&[(Clay, 1)]), 0, 0),
        CardId::Ditch => (CardKind::MinorImprovement, goods(&[(Food, 2)]), 0, 0),
        CardId::BeachChair => (CardKind::MinorImprovement, goods(&[(Reed, 1)]), 0, 1),
        CardId::NlCornSheaf => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::DistantPrincess => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ClothMerchant => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::General => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WomanWeighingPearls => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Harlequin => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WashWoman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WoodGleaner => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Ministry => (
            CardKind::MinorImprovement,
            goods(&[(Clay, 4), (Wood, 3), (Reed, 2)]),
            0,
            1,
        ),
        CardId::HerbGarden => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::BreadPaddle => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::CattleBreeder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Bible => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 1, 1),
        CardId::HungerWall => (CardKind::MinorImprovement, goods(&[(Clay, 3)]), 0, 0),
        CardId::Chapel => (CardKind::MinorImprovement, goods(&[(Clay, 2)]), 0, 1),
        CardId::PigBreeder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ShepherdsCrook => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::AnimalBreeder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::TenantFarmer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FiveYearPlan => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::WineCellar => (CardKind::MinorImprovement, goods(&[(Stone, 2)]), 0, 1),
        CardId::Apprenticeship => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::ChangingPlans => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::CashCrop => (CardKind::MinorImprovement, Inventory::new(), 1, 0),
        CardId::Ram => (CardKind::MinorImprovement, goods(&[(Sheep, 1)]), 0, 1),
        CardId::WagonFort => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::HopsField => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Maypole => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::DozingBull => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::BigBacker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ActionArtist => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SchnitzelMallet => (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 2, 0),
        CardId::Lederhosen => (CardKind::MinorImprovement, Inventory::new(), 3, 0),
        CardId::Barbecue => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Taxidermist => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Veterinarian => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Tanner => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BasinMaker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Pelts => (CardKind::MinorImprovement, Inventory::new(), 3, 0),
        CardId::SpitRoast => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::BrushMaker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::HideFarmer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Mendicant | CardId::Borrower | CardId::LadyInWaiting => {
            (CardKind::Occupation, Inventory::new(), 0, 0)
        }
        CardId::MasterBaker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Baker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BreadSeller => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::CharcoalBurner => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WritingDesk => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 1),
        CardId::WaterMill => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 2), (Reed, 1), (Stone, 2)]),
            0,
            2,
        ),
        CardId::TravelingSalesman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Businessman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Merchant => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Patron => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::LandingNet => (CardKind::MinorImprovement, goods(&[(Reed, 1)]), 0, 0),
        CardId::Canoe => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 2, 1),
        CardId::CarpPond => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::ReedPond => (CardKind::MinorImprovement, Inventory::new(), 3, 1),
        CardId::WoodCart => (CardKind::MinorImprovement, goods(&[(Wood, 3)]), 3, 0),
        CardId::GrainCart => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 2, 0),
        CardId::FeedPellets => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::HandMill => (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 0, 0),
        CardId::Woodcutter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ClayDeliveryman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ClayMixer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ReedCollector => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WoodCollector => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::AnimalPen => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 4, 1),
        CardId::CornScoop => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::ReedNursery => (CardKind::MinorImprovement, goods(&[(Reed, 1)]), 0, 0),
        CardId::FruitTree => (CardKind::MinorImprovement, Inventory::new(), 3, 1),
        CardId::HelpfulNeighbors => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::PrivateForest => (CardKind::MinorImprovement, goods(&[(Food, 2)]), 0, 0),
        CardId::SackCart => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 2, 0),
        CardId::Quarry => (CardKind::MinorImprovement, Inventory::new(), 4, 2),
        CardId::StoneTongs => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::Dovecote => (CardKind::MinorImprovement, goods(&[(Stone, 2)]), 0, 2),
        CardId::CattleMarket => (CardKind::MinorImprovement, goods(&[(Sheep, 1)]), 0, 0),
        CardId::GoosePond => (CardKind::MinorImprovement, Inventory::new(), 3, 1),
        CardId::ChickenCoop => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::Absinthe | CardId::ArtistsGarden => {
            (CardKind::MinorImprovement, Inventory::new(), 3, 1)
        }
        CardId::Baguette | CardId::Bathroom => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::BarberShop => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 3), (Reed, 1)]),
            0,
            0,
        ),
        CardId::Badger => (CardKind::MinorImprovement, goods(&[(Clay, 1)]), 0, 0),
        CardId::Brickyard => (CardKind::MinorImprovement, Inventory::new(), 2, 0),
        CardId::Camembert => (CardKind::MinorImprovement, Inventory::new(), 2, 1),
        CardId::FiveRings | CardId::FlatHill => {
            (CardKind::MinorImprovement, Inventory::new(), 0, 0)
        }
        CardId::FullBottomedWig => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::Goblet => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::GoldenRose => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::WateringCan => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::Sofa => (CardKind::MinorImprovement, goods(&[(Reed, 1)]), 0, 0),
        CardId::TreesForTheCitizens => (CardKind::MinorImprovement, goods(&[(Wood, 3)]), 1, 1),
        CardId::StoneHouseReconstruction => {
            (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 0, 1)
        }
        CardId::Grotto => (CardKind::MinorImprovement, Inventory::new(), 2, 0),
        CardId::KitchenTable => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::SundaySchool => (CardKind::MinorImprovement, goods(&[(Food, 2)]), 0, 0),
        CardId::ParkCemetery => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::WinterDeadwood => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::TuileriesGarden => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Stone, 3)]),
            4,
            1,
        ),
        CardId::WoodSaw => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::Timetable => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::ThePortLeHavre => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::RockPyramid => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::PeasantsBoutique => (CardKind::MinorImprovement, Inventory::new(), 0, 3),
        CardId::StrawThatchedHut => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::ThreshingMachinePlow => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::March => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Heatwave => (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 0, 0),
        CardId::GroundPickaxePlow => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::KidsCorner => (CardKind::MinorImprovement, goods(&[(Reed, 1)]), 0, 1),
        CardId::Lighthouse => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Stone, 2)]),
            0,
            2,
        ),
        CardId::Homework => (
            CardKind::MinorImprovement,
            goods(&[(Reed, 2), (Food, 2)]),
            0,
            1,
        ),
        CardId::HayRake => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::Hammock => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 2), (Sheep, 1)]),
            0,
            1,
        ),
        CardId::GrainMillOven => (
            CardKind::MinorImprovement,
            goods(&[(Clay, 1), (Stone, 1)]),
            0,
            0,
        ),
        CardId::CoffeeBreak => (CardKind::MinorImprovement, goods(&[(Clay, 1)]), 0, 1),
        CardId::EncirclingWall => (CardKind::MinorImprovement, goods(&[(Stone, 4)]), 0, 2),
        CardId::Chocolade | CardId::EveningPrayer => {
            (CardKind::MinorImprovement, Inventory::new(), 0, 0)
        }
        CardId::Chameleon => (CardKind::MinorImprovement, goods(&[(Sheep, 1)]), 0, 0),
        CardId::FishPond => (CardKind::MinorImprovement, goods(&[(Clay, 1)]), 0, 0),
        CardId::AbandonedWillow | CardId::PigWallow => {
            (CardKind::MinorImprovement, Inventory::new(), 0, 0)
        }
        CardId::RotherhamPlow => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 1, 0),
        CardId::FriendlyPastures => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 1),
        CardId::Fruitcake => (CardKind::MinorImprovement, goods(&[(Grain, 1)]), 2, 1),
        CardId::ClockworkMan => (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 0, 1),
        CardId::Brazier => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1)]),
            0,
            1,
        ),
        CardId::CookingCorner => (CardKind::MinorImprovement, Inventory::new(), 0, 3),
        CardId::Flagon => (CardKind::MinorImprovement, goods(&[(Clay, 1)]), 0, 0),
        CardId::SeedSeller => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::DuckPond => (CardKind::MinorImprovement, Inventory::new(), 2, 1),
        CardId::Beehive => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::Granary => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::PettingZoo => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 1),
        CardId::FishHook => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 2, 1),
        CardId::FestivalHall => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1)]),
            0,
            1,
        ),
        CardId::GlassblowersShop | CardId::Sawmill => {
            (CardKind::MinorImprovement, Inventory::new(), 0, 3)
        }
        CardId::SwanLake => (CardKind::MinorImprovement, Inventory::new(), 4, 2),
        CardId::BoarBreeding => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::StoneCart => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 2, 0),
        CardId::StoneExchange => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::LandAgent => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::MasterBrewer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Undergardener => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Conjurer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Magician => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::StreetMusician => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SeasonalWorker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Greengrocer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::CattleWhisperer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::MasterShepherd => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Swineherd => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Stableman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Stockman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FieldWorker
        | CardId::Navvy
        | CardId::CheeseSeller
        | CardId::GrainReaper
        | CardId::LoveMessenger => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::CornProfiteer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Sycophant => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Layabout => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SocialClimber => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FarmSteward => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::AdoptiveParents => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Lover => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WetNurse => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Midwife => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::MarketCrier => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Cowherd => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SheepWhisperer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Outrider => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FencePlacer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FenceDeliveryman | CardId::StableDeliveryman => {
            (CardKind::Occupation, Inventory::new(), 0, 0)
        }
        CardId::FenceBuilder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FenceOverseer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Slaughterman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SeedTrader => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::CubeCutter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Portrait => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Ranch => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::ChildProdigy => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::GameDesigner => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WoodCarver => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::PigWhisperer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SchnapsDistiller => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SchnapsDistillery => (
            CardKind::MinorImprovement,
            goods(&[(Stone, 2), (Vegetable, 1)]),
            0,
            2,
        ),
        CardId::Brewery => (
            CardKind::MinorImprovement,
            goods(&[(Stone, 2), (Grain, 2)]),
            0,
            2,
        ),
        CardId::Manufacturer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Educator => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ResourceSeller => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Pieceworker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Acrobat => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Countryman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Academic => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Cook => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::HomeGarden | CardId::Kindling => {
            (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0)
        }
        CardId::BakingTray => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::Ceramics => (CardKind::MinorImprovement, goods(&[(Clay, 1)]), 0, 0),
        CardId::Axe => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Stone, 1)]),
            0,
            0,
        ),
        CardId::StoneBreaker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::PerpetualStudent => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Broom => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::BuildersTrowel => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::BrushwoodRoof => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::BrushwoodCollector => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FrameBuilder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ClayRoof => (CardKind::MinorImprovement, Inventory::new(), 1, 1),
        CardId::ClaySupports => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0),
        CardId::Carpenter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WellBuilder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ClayPlasterer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Conservator => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Fisherman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Ratcatcher => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::CloisterDweller
        | CardId::Godfather
        | CardId::FoodConnoisseur
        | CardId::HedgeMaster => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Ruins => (CardKind::MinorImprovement, goods(&[(Stone, 4)]), 0, 3),
        CardId::Contractor | CardId::VillageFool | CardId::SundayWorker | CardId::Hoarder => {
            (CardKind::Occupation, Inventory::new(), 0, 0)
        }
        CardId::Attic | CardId::EdibleRoots => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Cookies => (CardKind::MinorImprovement, Inventory::new(), 1, 0),
        CardId::Keys | CardId::OpenGate => (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 0, 1),
        CardId::FieldWarden => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::HeadOfTheFamily => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ClayDigger => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::AnimalBuyer | CardId::AnimalTrainer => {
            (CardKind::Occupation, Inventory::new(), 0, 0)
        }
        CardId::Juggler => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::MasterForester => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Renovator => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Stonecutter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Thatcher => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Ladder => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0),
        CardId::StrawThatchedRoof => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::Bricklayer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Bust => (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 0, 2),
        CardId::Outhouse => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1)]),
            0,
            2,
        ),
        CardId::ChiefDaughter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Chief => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Reeve => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::VillageElder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Constable => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::HouseSteward => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Windmill => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 3), (Stone, 1)]),
            0,
            2,
        ),
        CardId::FishTrap => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::ReedExchange => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Slaughterhouse => (
            CardKind::MinorImprovement,
            goods(&[(Clay, 2), (Stone, 2)]),
            0,
            2,
        ),
        CardId::ClayPit => (CardKind::MinorImprovement, Inventory::new(), 3, 1),
        CardId::BerryPicker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Turner => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::MeatSeller => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::DockWorker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Basketmaker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ClayFirer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ClaySeller => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ClassicStoneCarrier => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Quarryman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Potter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Butcher => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::StoneCarver => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Cabinetmaker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WoodDeliveryman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Tinsmith => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::StorehouseClerk => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::StorehouseKeeper => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Weaver => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Guildmaster => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ClayWorker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Millstone => (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 0, 0),
        CardId::Rake => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::StumpJumpPlow => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0),
        CardId::WoodenPath => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::ClayPath => (CardKind::MinorImprovement, goods(&[(Clay, 3)]), 0, 1),
        CardId::PavedRoad => (CardKind::MinorImprovement, goods(&[(Stone, 5)]), 0, 2),
        CardId::WoodenStrongbox => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::AppleGarden | CardId::Horse => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Mansion => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 3), (Clay, 3), (Reed, 2), (Stone, 3)]),
            0,
            0,
        ),
        CardId::MiniPasture => (CardKind::MinorImprovement, goods(&[(Food, 2)]), 0, 0),
        CardId::Sawhorse => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0),
        CardId::HedgeKeeper => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::MasterBuilder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Mason => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::HobbyFarmer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Farmer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Pastor => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Grocer | CardId::StorehouseMinder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::YeomanFarmer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::EstateManager => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Tutor => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WoodenHutBuilder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::LordOfTheManor => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Braggart | CardId::Minimalist | CardId::Pawnbroker => {
            (CardKind::Occupation, Inventory::new(), 0, 0)
        }
        CardId::OrganicFarmer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::MilkingStool => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 2, 0),
        CardId::Loom => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 2, 1),
        CardId::MilkingHand => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Greenhouse => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 1, 1),
        CardId::Maid => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::JourneymanThatcher | CardId::Docker | CardId::ObedientBrother => {
            (CardKind::Occupation, Inventory::new(), 0, 0)
        }
        CardId::FrescoPainter | CardId::FoundingFather | CardId::NeedleworkTeacher => {
            (CardKind::Occupation, Inventory::new(), 0, 0)
        }
        CardId::MilitaryLeader
        | CardId::Songwriter
        | CardId::MasterDetective
        | CardId::PatternMaker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Caregiver | CardId::TravelAgent | CardId::SeedScatterer => {
            (CardKind::Occupation, Inventory::new(), 0, 0)
        }
        CardId::SodaProducer | CardId::GoodsFraudster => {
            (CardKind::Occupation, Inventory::new(), 0, 0)
        }
        CardId::StreetChansonnier
        | CardId::Surrealist
        | CardId::Tinkerer
        | CardId::GermanByChoice
        | CardId::MotherOfTwo => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SixthSenseAcademy => (CardKind::MinorImprovement, goods(&[(Food, 2)]), 1, 0),
        CardId::Archway => (CardKind::MinorImprovement, goods(&[(Clay, 2)]), 0, 4),
        CardId::RiverPort => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 1),
        CardId::FoieGras | CardId::HoveringStone => {
            (CardKind::MinorImprovement, Inventory::new(), 0, 0)
        }
        CardId::Saxophone => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::SmokingMantlepiece => (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 0, -3),
        CardId::Honeymoon => (CardKind::MinorImprovement, goods(&[(Food, 2)]), 0, 5),
        CardId::SiloGirl | CardId::Manservant => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ClayHutBuilder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WaterCarrier => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ShepherdBoy => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::AnimalHandler => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WoodDistributor => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Foreman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Plane => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::WoodenCrane => (CardKind::MinorImprovement, goods(&[(Wood, 3)]), 0, 1),
        CardId::AnimalDealer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::SheepFarmer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::HutBuilder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Heiress => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Chef => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Bonfire => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::BackyardWell => (
            CardKind::MinorImprovement,
            goods(&[(Stone, 2), (Wood, 1)]),
            0,
            2,
        ),
        CardId::SunriseAdmirer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ResourceLender => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WoodWorker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::GoldenHelmet => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 2),
        CardId::WoodenGable => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0),
        CardId::GoldenEarring => (CardKind::MinorImprovement, goods(&[(Grain, 1)]), 0, 0),
        CardId::EducationalBuilding => (
            CardKind::MinorImprovement,
            goods(&[(Clay, 2), (Reed, 1)]),
            0,
            0,
        ),
        CardId::BobbinTable => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::LanternWonder => (CardKind::MinorImprovement, Inventory::new(), 0, 8),
        CardId::EbonyShoe => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::Cart => (CardKind::MinorImprovement, goods(&[(Wood, 3)]), 0, 0),
        CardId::OxCart => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0),
        CardId::TulipField | CardId::CarriageTrip | CardId::PoppyField | CardId::HashWithFries => {
            (CardKind::MinorImprovement, Inventory::new(), 0, 0)
        }
        CardId::SingleSidedPlow => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 2, 0),
        CardId::ImpossibleCrate => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 2),
        CardId::BeanBasket => (
            CardKind::MinorImprovement,
            goods(&[(Reed, 1), (Vegetable, 1)]),
            0,
            0,
        ),
        CardId::EastIndiaCompany => (
            CardKind::MinorImprovement,
            goods(&[(Clay, 2), (Stone, 1), (Reed, 1)]),
            0,
            0,
        ),
        CardId::Poorhouse => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1)]),
            0,
            1,
        ),
        CardId::Stockpile => (CardKind::MinorImprovement, goods(&[(Wood, 5)]), 0, 1),
        CardId::EarlyGrain => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::ConArtist | CardId::SheepHerder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Employer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Canal => (CardKind::MinorImprovement, Inventory::new(), 2, 0),
        CardId::Bottles => (CardKind::MinorImprovement, Inventory::new(), 0, 4),
        CardId::LumberMill => (CardKind::MinorImprovement, goods(&[(Stone, 2)]), 0, 2),
        CardId::NightWatch => (CardKind::MinorImprovement, Inventory::new(), 0, 2),
        CardId::HouseBoat => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 1),
        CardId::MonasticVows => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Cypress => (CardKind::MinorImprovement, Inventory::new(), 0, 5),
        CardId::JoyHouse => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Stone, 1), (Grain, 1)]),
            0,
            1,
        ),
        CardId::TavernKeeper => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BoundaryStones => (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 0, 0),
        CardId::Birdcage | CardId::BirdTrap => {
            (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0)
        }
        CardId::LivestockKeeper => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Remodeler => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::PloughDriver => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FieldWatchman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Groom => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Scholar => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Ploughman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Singer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::StoneCarrier => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FarmersMarket => (CardKind::MinorImprovement, goods(&[(Food, 2)]), 0, 0),
        CardId::MagicBeans => (CardKind::MinorImprovement, goods(&[(Cattle, 1)]), 0, 0),
        CardId::ReedSale => (CardKind::MinorImprovement, goods(&[(Reed, 1)]), 0, 0),
        CardId::DiamondMine => (CardKind::MinorImprovement, Inventory::new(), 3, 1),
        CardId::FlowerPot => (CardKind::MinorImprovement, goods(&[(Clay, 1)]), 0, 1),
        CardId::LargeGreenhouse => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 2, 0),
        CardId::HerringPot => (CardKind::MinorImprovement, goods(&[(Clay, 1)]), 0, 0),
        CardId::Underbrush => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::AmusementPark => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::Orchard => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::PlumPatch => (CardKind::MinorImprovement, Inventory::new(), 0, 2),
        CardId::UndisturbedPond => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::PulleyWell => (
            CardKind::MinorImprovement,
            goods(&[(Stone, 2), (Wood, 1)]),
            0,
            2,
        ),
        CardId::DutchMountain => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Barge => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 3, 1),
        CardId::Game => (CardKind::MinorImprovement, goods(&[(Boar, 1)]), 0, 0),
        CardId::SunFarmer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Bard => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ReedBeds => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 1, 1),
        CardId::StoneKitchen => (CardKind::MinorImprovement, goods(&[(Stone, 3)]), 0, 2),
        CardId::VegetableScoop => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0),
        CardId::WoodenBridge => (CardKind::MinorImprovement, goods(&[(Wood, 3)]), 0, 1),
        CardId::ApplePicker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BuriedTreasure => (CardKind::MinorImprovement, Inventory::new(), 2, 0),
        CardId::MountainCave => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 1),
        CardId::Steamer => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::Bookcase => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 1, 0),
        CardId::Excavator => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::CloisterRuins => (CardKind::MinorImprovement, goods(&[(Food, 5)]), 0, 1),
        CardId::Diary => (CardKind::MinorImprovement, Inventory::new(), 2, 0),
        CardId::TripToTheLake => (CardKind::MinorImprovement, goods(&[(Reed, 1)]), 2, 0),
        CardId::VegetableHarvest => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::GrainSpeculator => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FamilyCounselor => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Amazon => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Stage => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::Brook => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::HobbyMathematician => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FounderOfTheOrder => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Priest => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Recluse => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Necklace => (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 1, 0),
        CardId::AnimalWelfarist => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ParquetSetter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::OldMaster => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Grafter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::FieldMessenger
        | CardId::GovernorGeneral
        | CardId::GrandPensionary
        | CardId::Investor => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::CheeseCarrier => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::MilkingShed => (
            CardKind::MinorImprovement,
            goods(&[(Stone, 3), (Clay, 2)]),
            0,
            2,
        ),
        CardId::Rancher => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BigBangTheorist => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::PloughmansAssistant => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::HighClassCourtesan => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Pulley => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 1),
        CardId::MigrantWorkers => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 1, 0),
        CardId::SeedSpreader => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1)]),
            0,
            0,
        ),
        CardId::Shovel => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1)]),
            0,
            0,
        ),
        CardId::RacingStableManager => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Trailblazer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ThreshingBoard => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 2, 1),
        CardId::Flail => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 1, 0),
        CardId::PloughMaker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::HoeMaker => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::GardeningTools => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 0),
        CardId::FenceHelper => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BuildingTycoon => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::CheeseMarket => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::DwellingMound => (CardKind::MinorImprovement, Inventory::new(), 0, 4),
        CardId::ParkBench => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 2),
        CardId::GrasshopperBundles => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Parlor => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 2, 0),
        CardId::YearOfDisaster => (CardKind::MinorImprovement, Inventory::new(), 2, 0),
        CardId::LoveLetter => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::GardenWood => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::PlentifulFields => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Field => (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0),
        CardId::Basket => (CardKind::MinorImprovement, goods(&[(Reed, 1)]), 0, 0),
        CardId::MushroomCollector => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Storyteller => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Dancer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Stable => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::Tavern => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 2), (Stone, 2)]),
            0,
            2,
        ),
        CardId::ChurchWarden => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ClayDeposit => (CardKind::MinorImprovement, Inventory::new(), 3, 0),
        CardId::ClayHutExtension => (
            CardKind::MinorImprovement,
            goods(&[(Clay, 4), (Reed, 1)]),
            0,
            0,
        ),
        CardId::WoodenHutExtension => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 5), (Reed, 1)]),
            0,
            0,
        ),
        CardId::StoneHouseExtension => (
            CardKind::MinorImprovement,
            goods(&[(Stone, 3), (Reed, 1)]),
            0,
            0,
        ),
        CardId::Puppeteer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Cooper => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Wintercrafter => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Botanist => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Serf => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::BeehiveOven => (CardKind::MinorImprovement, goods(&[(Stone, 2)]), 0, 1),
        CardId::Corral => (CardKind::MinorImprovement, goods(&[(Wood, 3)]), 1, 0),
        CardId::PrivateSchool => (CardKind::MinorImprovement, goods(&[(Wood, 3)]), 0, 1),
        CardId::IrrigationCanal => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Stone, 1)]),
            0,
            1,
        ),
        CardId::SharedWall => (CardKind::MinorImprovement, goods(&[(Stone, 1)]), 2, 0),
        CardId::Scythe => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Stone, 1)]),
            1,
            1,
        ),
        CardId::WinterGarden => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Remodeling => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Reed, 1)]),
            0,
            0,
        ),
        CardId::BountifulHarvest => (CardKind::MinorImprovement, Inventory::new(), 2, 0),
        CardId::BakingField => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::HarvestFeast => (CardKind::MinorImprovement, Inventory::new(), 3, 1),
        CardId::FishFarm => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Chronicle => (CardKind::MinorImprovement, Inventory::new(), 1, 0),
        CardId::Hammer | CardId::Paddocks | CardId::PineForest | CardId::BarteringHut => {
            (CardKind::MinorImprovement, Inventory::new(), 0, 0)
        }
        CardId::StoneCrane => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 2), (Stone, 2)]),
            2,
            1,
        ),
        CardId::Gimlet => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Clay, 1)]),
            0,
            1,
        ),
        CardId::Almanac => (
            CardKind::MinorImprovement,
            goods(&[(Wood, 1), (Stone, 1)]),
            0,
            0,
        ),
        CardId::CowBell => (CardKind::MinorImprovement, goods(&[(Clay, 1)]), 0, 0),
        CardId::BelgianShepherd => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::Sheepdog => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::MeatPie | CardId::PumpkinPie => (
            CardKind::MinorImprovement,
            goods(&[(Grain, 2)]),
            u32::from(id == CardId::MeatPie),
            1,
        ),
        CardId::Dunghill => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 2, 0),
        CardId::HorseBarn | CardId::SeasonalPlants => {
            (CardKind::MinorImprovement, Inventory::new(), 1, 0)
        }
        CardId::ExtraEffort | CardId::ItinerantLaborers => {
            (CardKind::MinorImprovement, goods(&[(Food, 1)]), 0, 0)
        }
        CardId::ErrantOven => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::Lutenist => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::PotatoHarvester => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Hayloft => (CardKind::MinorImprovement, goods(&[(Wood, 1)]), 0, 0),
        CardId::DrainedPond => (CardKind::MinorImprovement, goods(&[(Reed, 1)]), 2, 1),
        CardId::PrizeWinningSheep => (CardKind::MinorImprovement, Inventory::new(), 0, 0),
        CardId::GrainHarvester => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ParForceHunting => (CardKind::MinorImprovement, goods(&[(Wood, 2)]), 0, 1),
        CardId::HouseGoat => (CardKind::MinorImprovement, Inventory::new(), 0, 1),
        CardId::ForestPasture => (CardKind::MinorImprovement, Inventory::new(), 3, 1),
        CardId::AnimalTamer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::WoodBuyer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::ReedBuyer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::StoneBuyer => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::NetFisherman => (CardKind::Occupation, Inventory::new(), 0, 0),
        CardId::Chamberlain => (CardKind::Occupation, Inventory::new(), 0, 0),
        _ => return Err(CardError::UnsupportedCard(id)),
    };
    let cost = match id {
        CardId::FiveRings => CardCost::ResourceAlternatives {
            options: vec![goods(&[(Wood, 1)]), goods(&[(Stone, 1)])],
        },
        CardId::MeetingPost | CardId::HelpfulNeighbors | CardId::HolidayPresent => {
            CardCost::ResourceAlternatives {
                options: vec![goods(&[(Wood, 1)]), goods(&[(Clay, 1)])],
            }
        }
        CardId::Chronicle => CardCost::ResourceAlternatives {
            options: vec![goods(&[(Wood, 2)]), goods(&[(Clay, 2)])],
        },
        CardId::ShelterInTheField => CardCost::ResourceAlternatives {
            options: vec![
                goods(&[(Wood, 3), (Reed, 1)]),
                goods(&[(Clay, 3), (Reed, 1)]),
            ],
        },
        CardId::HolidayHouse => CardCost::ResourceAlternatives {
            options: vec![
                goods(&[(Wood, 3), (Reed, 2)]),
                goods(&[(Clay, 3), (Reed, 2)]),
            ],
        },
        CardId::StoneCarversHall => CardCost::ResourceAlternatives {
            options: [Wood, Clay, Reed]
                .map(|good| goods(&[(Stone, 2), (good, 3)]))
                .to_vec(),
        },
        CardId::CornStorehouse => CardCost::ResourceAlternatives {
            options: vec![
                goods(&[(Wood, 2), (Reed, 2)]),
                goods(&[(Clay, 2), (Reed, 2)]),
            ],
        },
        CardId::ChickenCoop => CardCost::ResourceAlternatives {
            options: vec![
                goods(&[(Wood, 2), (Reed, 1)]),
                goods(&[(Clay, 2), (Reed, 1)]),
            ],
        },
        CardId::Granary => CardCost::ResourceAlternatives {
            options: vec![goods(&[(Wood, 3)]), goods(&[(Clay, 3)])],
        },
        CardId::PicnicOnGrass => CardCost::ResourceAlternatives {
            options: vec![goods(&[(Grain, 2)]), goods(&[(Vegetable, 1)])],
        },
        CardId::ReedExchange | CardId::StoneExchange => CardCost::ResourceAlternatives {
            options: vec![goods(&[(Wood, 2)]), goods(&[(Clay, 2)])],
        },
        CardId::CookingHearth4 | CardId::CookingHearth5 => CardCost::ResourcesOrReturn {
            goods: cost,
            one_of: ImprovementGroup::Fireplace,
        },
        _ if kind == CardKind::Occupation => CardCost::OccupationActionFee,
        _ => CardCost::Resources { goods: cost },
    };
    let mut d = CardDefinition {
        id,
        source_id: id.source_id(),
        kind,
        cost,
        self_before_payment_receipt: if id == CardId::DanceInstructor {
            goods(&[(Food, 4)])
        } else if matches!(id, CardId::Pilgrim | CardId::ProlificWriter) {
            goods(&[(Food, 2)])
        } else {
            Inventory::new()
        },
        additional_play_cost: if id == CardId::GiantPumpkin {
            goods(&[(Vegetable, 1)])
        } else if id == CardId::Lover {
            goods(&[(Food, 4)])
        } else if matches!(id, CardId::Chief | CardId::FreedomFighter) {
            goods(&[(Food, 2)])
        } else {
            Inventory::new()
        },
        prerequisite: match id {
            CardId::GrasshopperBundles => Prerequisite::Pastures { minimum: 2 },
            CardId::ParkBench => Prerequisite::MinimumUnusedFarmCells { minimum: 8 },
            CardId::FishPond | CardId::PoppyField => {
                Prerequisite::MinimumUnusedFarmCells { minimum: 1 }
            }
            CardId::AbandonedWillow => Prerequisite::EmptyPhysicalFields { minimum: 1 },
            CardId::Bathroom => Prerequisite::PhysicalFields { minimum: 1 },
            CardId::Timetable | CardId::Chocolade => {
                Prerequisite::OwnedMajorImprovements { minimum: 1 }
            }
            CardId::EveningPrayer => Prerequisite::NoOccupations,
            CardId::FlatHill => Prerequisite::PlantedFields { minimum: 4 },
            CardId::FullBottomedWig => Prerequisite::InventoryGood {
                good: Sheep,
                minimum: 3,
            },
            CardId::PigWallow => Prerequisite::ReturnableFieldAndSinglePasture,
            CardId::BackDoor => Prerequisite::RevealedFamilyGrowthAndAvailablePerson,
            CardId::Remodeling => Prerequisite::WoodenHouseAndRemovableStable,
            CardId::ChangingPlans => Prerequisite::BuiltStables { minimum: 1 },
            CardId::BakingField => Prerequisite::OccupationsAndBakingImprovement { occupations: 2 },
            CardId::FishFarm => Prerequisite::OccupationsAndPlantedFields {
                occupations: 1,
                fields: 1,
            },
            CardId::BeerFestival | CardId::Ditch => Prerequisite::FamilyMembers { minimum: 3 },
            CardId::GuestWorker => Prerequisite::VacantFamilyRoom,
            CardId::Scarecrow => Prerequisite::EmptyCropFields { minimum: 2 },
            CardId::BrushwoodRoof => Prerequisite::Occupations { minimum: 2 },
            CardId::DrinkingTrough => Prerequisite::None,
            CardId::ShepherdsPipe => Prerequisite::InventoryGood {
                good: Sheep,
                minimum: 1,
            },
            CardId::MadonnaStatue => Prerequisite::ReturnOwnedImprovements { count: 2 },
            CardId::Alms | CardId::Archway | CardId::LanternWonder => Prerequisite::NoOccupations,
            CardId::Outhouse | CardId::Bust => Prerequisite::OtherPlayerOccupationsBelow {
                maximum_exclusive: 2,
            },
            CardId::Yoke => Prerequisite::InventoryGood {
                good: Good::Cattle,
                minimum: 1,
            },
            CardId::OxTeam => Prerequisite::InventoryGood {
                good: Good::Cattle,
                minimum: 2,
            },
            CardId::LiquidManure => Prerequisite::TotalAnimals { minimum: 4 },
            CardId::Hayrick => Prerequisite::Fields { minimum: 1 },
            CardId::IslandsOfPeace => Prerequisite::PhysicalFields { minimum: 2 },
            CardId::IdealLandscape => Prerequisite::MinimumUnusedFarmCells { minimum: 8 },
            CardId::NoPotato => Prerequisite::PlayedCardsIncludingBegging { minimum: 5 },
            CardId::MarlyMachine => Prerequisite::OpponentOwnsWell,
            CardId::PilgrimageSite => Prerequisite::PrintedImprovementPoints { minimum: 3 },
            CardId::EdibleRoots => Prerequisite::Fields { minimum: 3 },
            CardId::Haystack => Prerequisite::TotalAnimals { minimum: 6 },
            CardId::Saxophone => Prerequisite::SaxophoneFirstPerson,
            CardId::SmokingMantlepiece => Prerequisite::HouseMaterialAtLeast {
                material: HouseMaterial::Clay,
            },
            CardId::CourtyardGarden => Prerequisite::HouseMaterial {
                material: HouseMaterial::Wood,
            },
            CardId::StarMeal => Prerequisite::HouseMaterial {
                material: HouseMaterial::Stone,
            },
            CardId::Geode => Prerequisite::InventoryGood {
                good: Stone,
                minimum: 1,
            },
            CardId::BeggingLetter => Prerequisite::NoInventoryGood { good: Food },
            CardId::ArdennesForest => Prerequisite::InventoryGood {
                good: Clay,
                minimum: 6,
            },
            CardId::Paddocks => Prerequisite::OccupationsAndPastures {
                occupations: 1,
                pastures: 1,
            },
            CardId::AmusementPark => Prerequisite::Pastures { minimum: 1 },
            CardId::AnimalFeed => Prerequisite::CultivatedFields { minimum: 4 },
            CardId::ShelterInTheField | CardId::Orchard => {
                Prerequisite::PlantedFields { minimum: 1 }
            }
            CardId::PlumPatch => Prerequisite::PlantedCropFields {
                grain: 1,
                vegetable: 1,
            },
            CardId::UndisturbedPond => Prerequisite::NoOccupations,
            CardId::Golem => Prerequisite::OwnedImprovement {
                one_of: ImprovementGroup::OvenOrCookingHearth,
            },
            CardId::Ceramics | CardId::ThePortLeHavre => Prerequisite::OwnedImprovement {
                one_of: ImprovementGroup::Oven,
            },
            CardId::BakersOven | CardId::BakersKitchen | CardId::Bakehouse => {
                Prerequisite::ReturnOwnedImprovement {
                    one_of: ImprovementGroup::Oven,
                }
            }
            CardId::MinorCookingHearth => Prerequisite::ReturnOwnedImprovement {
                one_of: ImprovementGroup::Fireplace,
            },
            CardId::OldMaster
            | CardId::Grafter
            | CardId::CheeseCarrier
            | CardId::MilkingShed
            | CardId::Rancher
            | CardId::BigBangTheorist => Prerequisite::None,
            CardId::JeannekePis => Prerequisite::OwnedImprovement {
                one_of: ImprovementGroup::AnyWell,
            },
            CardId::VillageWell => Prerequisite::ReturnOwnedImprovement {
                one_of: ImprovementGroup::Well,
            },
            CardId::GlassblowersShop => Prerequisite::ReturnOwnedImprovement {
                one_of: ImprovementGroup::Pottery,
            },
            CardId::PeasantsBoutique => Prerequisite::ReturnOwnedImprovement {
                one_of: ImprovementGroup::BasketmakersWorkshop,
            },
            CardId::Sawmill => Prerequisite::ReturnOwnedImprovement {
                one_of: ImprovementGroup::Joinery,
            },
            CardId::CookingCorner => Prerequisite::ReturnOwnedImprovement {
                one_of: ImprovementGroup::CookingHearth,
            },
            CardId::StrawThatchedRoof => Prerequisite::PlantedCropFields {
                grain: 3,
                vegetable: 0,
            },
            CardId::StrawberryPatch => Prerequisite::VegetableFields { minimum: 2 },
            CardId::FestivalHall | CardId::SleepingCorner => {
                Prerequisite::GrainFields { minimum: 2 }
            }
            CardId::HerbGarden => Prerequisite::VegetableFields { minimum: 1 },
            CardId::WritingDesk | CardId::WildBoarHunt => Prerequisite::Occupations { minimum: 2 },
            CardId::Bookshelf => Prerequisite::Occupations { minimum: 3 },
            CardId::LoveLetter => Prerequisite::OccupationsAndImprovements {
                occupations: 0,
                improvements: 2,
            },
            CardId::CarpPond => Prerequisite::OccupationsAndImprovements {
                occupations: 1,
                improvements: 2,
            },
            CardId::Beehive => Prerequisite::OccupationsAndImprovements {
                occupations: 3,
                improvements: 2,
            },
            CardId::Brook => Prerequisite::OwnerFamilyOnFishing,
            CardId::Spittoon => Prerequisite::NonHarvestRound,
            CardId::DwellingMound => Prerequisite::RoundAtMost { maximum: 2 },
            CardId::Maypole | CardId::MinimumWage | CardId::Towhead => {
                Prerequisite::RoundAtMost { maximum: 4 }
            }
            CardId::ChoirBoy => Prerequisite::ResourceStockAndRound {
                maximum_resources: 3,
                maximum_round: 11,
            },
            CardId::ComicShop => Prerequisite::RoundRange { first: 8, last: 9 },
            CardId::Honeymoon | CardId::HolidayHouse => Prerequisite::RoundAtMost { maximum: 13 },
            CardId::MilitaryLeader => Prerequisite::RoundAtMost { maximum: 12 },
            CardId::Ratcatcher => Prerequisite::RoundAtMost { maximum: 9 },
            CardId::GoldMedal | CardId::CarrotMuseum => Prerequisite::RoundAtMost { maximum: 7 },
            CardId::BelgianShepherd | CardId::PrizeWinningSheep => Prerequisite::InventoryGood {
                good: Sheep,
                minimum: 1,
            },
            CardId::LoveGarden => Prerequisite::NormalGrowthSpaceInPlay,
            CardId::LionsMound => Prerequisite::RemainingHarvestsAtMostPlayers,
            CardId::CornMaze => Prerequisite::GrainFields { minimum: 2 },
            CardId::GrainMarket => Prerequisite::GrainFields { minimum: 3 },
            _ if prerequisite == 0 => Prerequisite::None,
            _ => Prerequisite::Occupations {
                minimum: prerequisite,
            },
        },
        printed_points,
        returned_reservations: if id == CardId::MadonnaStatue {
            ReturnedReservationPolicy::CancelCurrentActivation
        } else {
            ReturnedReservationPolicy::Keep
        },
        play_disposition: if matches!(
            id,
            CardId::BackDoor
                | CardId::WildBreeding
                | CardId::Guest
                | CardId::Keg
                | CardId::BuildingMaterial
                | CardId::MarketStall
                | CardId::HelpfulNeighbors
                | CardId::CattleMarket
                | CardId::ReedExchange
                | CardId::WeeklyMarket
                | CardId::Lumber
                | CardId::CornSheaf
                | CardId::BoarBreeding
                | CardId::StoneExchange
                | CardId::FarmersMarket
                | CardId::MagicBeans
                | CardId::ReedSale
                | CardId::Underbrush
                | CardId::DutchMountain
                | CardId::Game
                | CardId::Alms
                | CardId::GardenWood
                | CardId::PlentifulFields
                | CardId::ErrantOven
                | CardId::Hammer
                | CardId::Paddocks
                | CardId::Almanac
                | CardId::Remodeling
                | CardId::Apprenticeship
                | CardId::ChangingPlans
                | CardId::BarteringHut
                | CardId::ExtraEffort
                | CardId::ItinerantLaborers
                | CardId::PrizeWinningSheep
                | CardId::AbandonedWillow
                | CardId::PigWallow
                | CardId::MiniPasture
                | CardId::Field
                | CardId::Stable
                | CardId::StoneHouseExtension
                | CardId::WoodenHutExtension
                | CardId::ClayHutExtension
                | CardId::HolidayPresent
                | CardId::EarlyGrain
                | CardId::Geode
                | CardId::TulipField
                | CardId::CarriageTrip
                | CardId::StuckCart
                | CardId::LoversTryst
                | CardId::Spielwiese
                | CardId::PoppyField
                | CardId::NoSonOfMan
                | CardId::GreyMatter
                | CardId::JourneymanThatcher
                | CardId::HashWithFries
        ) {
            PlayDisposition::PassLeft
        } else {
            PlayDisposition::Keep
        },
        bonus_points: None,
        conversions: vec![],
        abilities: vec![],
        modifiers: vec![],
        unresolved_clauses: vec![],
    };
    match id {
        CardId::HiredHelpers => d.modifiers.push(Modifier::TemporaryGuest {
            rule: crate::temporary_guests::TemporaryGuestRule::AdvancePlacement,
        }),
        CardId::AnimalFarm => {
            d.prerequisite = Prerequisite::AnimalSpecies { minimum: 2 };
            d.modifiers.push(Modifier::TemporaryGuest {
                rule: crate::temporary_guests::TemporaryGuestRule::AnimalExchange,
            });
        }
        CardId::PearlSeeker => {
            d.abilities.push(ability(
                Target::ActionUse,
                Selector::OwnerActionSpace { space: "fishing" },
                vec![gain(Stone, 1)],
            ));
            let mut purchase = ability(
                Target::ActionUse,
                Selector::OwnerActionSpace { space: "fishing" },
                vec![],
            );
            purchase.trigger.boundary = Boundary::End;
            purchase.execution = Execution::Optional;
            purchase.effect = AbilityEffect::BuyActionResource {
                good: Stone,
                food_per_good: std::num::NonZeroU32::new(2).unwrap(),
            };
            d.abilities.push(purchase);
        }
        CardId::Mooch => {
            let mut a = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            a.trigger.boundary = Boundary::After;
            a.execution = Execution::Mandatory;
            a.limit = Limit::OncePerSource;
            a.effect = AbilityEffect::ChooseMoochPeer;
            d.abilities.push(a);
        }
        CardId::ProlificWriter => {
            let mut reward = ability(Target::ReturnHome, Selector::Owner, vec![]);
            reward.trigger.boundary = Boundary::End;
            reward.effect = AbilityEffect::RewardRoundCardPlayer;
            d.abilities.push(reward);
        }
        CardId::Miner => {
            let mut a = ability(Target::ReturnHome, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::End;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::ClaimMinerStone;
            d.abilities.push(a);
        }
        CardId::Fruitcake
        | CardId::ClockworkMan
        | CardId::BackDoor
        | CardId::WildBreeding
        | CardId::Raspberries
        | CardId::GoldMedal
        | CardId::EbonyShoe
        | CardId::Cart
        | CardId::ResourceCollector
        | CardId::Auctioneer
        | CardId::LadyInWaiting
        | CardId::Heiress => {}
        CardId::JobSeeker => {
            let mut a = ability(Target::Round, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerRound;
            a.effect = AbilityEffect::SeekOccupation;
            d.abilities.push(a);
        }
        CardId::TaxCollector => {
            for additional in [false, true] {
                let mut a = ability(Target::CardPlay, Selector::OtherPlayer, vec![]);
                a.execution = if additional {
                    Execution::Optional
                } else {
                    Execution::Mandatory
                };
                a.effect = AbilityEffect::CollectPaidMajorResource { additional };
                d.abilities.push(a);
            }
        }
        CardId::Birthstone => {
            for (target, selector, retroactive) in [
                (Target::FamilyGrowth, Selector::Owner, false),
                (Target::CardPlay, Selector::OwnerSourcePlay, true),
            ] {
                let mut a = ability(target, selector, vec![]);
                a.execution = Execution::Optional;
                a.effect = AbilityEffect::PayForBornFamilyPoints {
                    good: Stone,
                    retroactive,
                };
                d.abilities.push(a);
            }
        }
        CardId::FarmCart => {
            let mut mix = ability(Target::CropSow, Selector::Owner, vec![]);
            mix.trigger.boundary = Boundary::Before;
            mix.execution = Execution::Optional;
            mix.effect = AbilityEffect::MixSownField;
            d.abilities.push(mix);
        }
        CardId::VillageSchool => {
            let mut discount = ability(Target::GoodsPay, Selector::Owner, vec![]);
            discount.trigger.boundary = Boundary::Before;
            discount.execution = Execution::Optional;
            discount.limit = Limit::OncePerWorkTurn;
            discount.effect = AbilityEffect::VillageSchoolDiscount;
            d.abilities.push(discount);
        }
        CardId::WheelbarrowPusher => {
            let mut a = receive_choice_ability(
                Target::ActionUse,
                Selector::Owner,
                [Wood, Clay, Reed, Stone]
                    .into_iter()
                    .map(|good| GainOption {
                        condition: GainOptionCondition::Always,
                        gains: vec![gain(good, 1), gain(Food, 1)],
                    })
                    .collect(),
            );
            a.condition = Condition::FamilyTookOneAccumulatedBuildingResource;
            d.abilities.push(a);
        }
        CardId::WineCloset => {
            d.abilities.push(ability(
                Target::CardPlay,
                Selector::OwnerSourcePlay,
                vec![gain(Vegetable, 1)],
            ));
            let mut a = ability(Target::Game, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::During;
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerRound;
            a.effect = AbilityEffect::ScheduleWine;
            d.abilities.push(a);
        }
        CardId::ImpossibleCrate => d.prerequisite = Prerequisite::UnbuiltFences { minimum: 12 },
        CardId::BeanBasket => {
            use crate::stored_goods::CardStockDestination;
            let mut store = ability(
                Target::ActionUse,
                Selector::OwnerActionSpace {
                    space: "grain_seeds",
                },
                vec![],
            );
            store.execution = Execution::Optional;
            store.effect = AbilityEffect::DepositSupplyToCardStock {
                good: Vegetable,
                amount: std::num::NonZeroU32::MIN,
            };
            let mut withdraw = ability(Target::FieldPlow, Selector::Owner, vec![]);
            withdraw.execution = Execution::Optional;
            withdraw.condition = Condition::ActualFieldsPlowedAtLeast { amount: 1 };
            withdraw.effect = AbilityEffect::RemoveFromCardStock {
                good: Vegetable,
                destination: CardStockDestination::Owner,
                maximum: None,
            };
            d.abilities.extend([store, withdraw]);
        }
        CardId::Accountant => {
            for selector in [
                Selector::OwnerSourcePlay,
                Selector::OwnerOccupationPlay,
                Selector::OtherPlayerOccupationPlay,
            ] {
                let mut deposit = ability(Target::CardPlay, selector, vec![]);
                deposit.effect = AbilityEffect::DepositSupplyToCardStock {
                    good: Food,
                    amount: std::num::NonZeroU32::MIN,
                };
                d.abilities.push(deposit);
            }
            let mut trade = ability(Target::Game, Selector::Owner, vec![]);
            trade.trigger.boundary = Boundary::During;
            trade.execution = Execution::Optional;
            trade.effect = AbilityEffect::AccountantTrade;
            d.abilities.push(trade);
        }
        CardId::Brakelhuhner => {
            let mut deposit = ability(Target::Harvest, Selector::Owner, vec![]);
            deposit.trigger.boundary = Boundary::Start;
            deposit.condition = Condition::CardStockCount {
                minimum: 2,
                maximum: None,
            };
            deposit.effect = AbilityEffect::DepositSupplyToCardStock {
                good: Food,
                amount: std::num::NonZeroU32::MIN,
            };
            d.abilities.push(deposit);
        }
        CardId::KitchenTable => {
            let mut release = ability(Target::Game, Selector::Owner, vec![]);
            release.trigger.boundary = Boundary::During;
            release.execution = Execution::Optional;
            release.effect = AbilityEffect::RemoveFromCardStock {
                good: Food,
                destination: crate::stored_goods::CardStockDestination::Owner,
                maximum: Some(std::num::NonZeroU32::MIN),
            };
            let mut bake = ability(
                Target::GoodsReceive,
                Selector::OwnerReceiptFromSource,
                vec![],
            );
            bake.effect = AbilityEffect::BakeOpportunity;
            d.abilities.extend([release, bake]);
        }
        CardId::Grotto => {
            for (good, quantity) in [(Clay, 3), (Stone, 2)] {
                let mut sale = ability(Target::Round, Selector::Owner, vec![]);
                sale.trigger.boundary = Boundary::End;
                sale.execution = Execution::Optional;
                sale.limit = Limit::OncePerRound;
                sale.effect = AbilityEffect::BuyCardStock {
                    good,
                    quantity,
                    food_cost: 2,
                };
                d.abilities.push(sale);
            }
        }
        CardId::Brickyard => {
            let mut deposit = ability(Target::Round, Selector::Owner, vec![]);
            deposit.trigger.boundary = Boundary::Start;
            deposit.condition = Condition::OwnerLacksGood { good: Clay };
            deposit.effect = AbilityEffect::DepositSupplyToCardStock {
                good: Clay,
                amount: std::num::NonZeroU32::MIN,
            };
            let mut withdraw = ability(Target::Game, Selector::Owner, vec![]);
            withdraw.trigger.boundary = Boundary::During;
            withdraw.execution = Execution::Optional;
            withdraw.condition = Condition::CardStockCount {
                minimum: 4,
                maximum: None,
            };
            withdraw.effect = AbilityEffect::RemoveFromCardStock {
                good: Clay,
                destination: crate::stored_goods::CardStockDestination::Owner,
                maximum: None,
            };
            d.abilities.extend([deposit, withdraw]);
        }
        CardId::GrainSilo => {
            use crate::stored_goods::CardStockDestination;

            let mut deposit = ability(Target::Round, Selector::Owner, vec![]);
            deposit.trigger.boundary = Boundary::Start;
            deposit.condition = Condition::CardStockCount {
                minimum: 0,
                maximum: Some(crate::PLAYER_COUNT as u32 - 1),
            };
            deposit.effect = AbilityEffect::DepositSupplyToCardStock {
                good: Grain,
                amount: std::num::NonZeroU32::MIN,
            };
            d.abilities.push(deposit);

            for (selector, destination) in [
                (
                    Selector::OwnerActionSpace {
                        space: "grain_seeds",
                    },
                    CardStockDestination::Owner,
                ),
                (
                    Selector::OtherPlayerActionSpace {
                        space: "grain_seeds",
                    },
                    CardStockDestination::GeneralSupply,
                ),
            ] {
                let mut empty = ability(Target::ActionUse, selector, vec![]);
                empty.effect = AbilityEffect::RemoveFromCardStock {
                    good: Grain,
                    destination,
                    maximum: None,
                };
                d.abilities.push(empty);
            }
        }
        CardId::DiamondTradingPost => {
            let mut trade = ability(Target::Harvest, Selector::Owner, vec![]);
            trade.trigger.boundary = Boundary::Start;
            trade.execution = Execution::Optional;
            trade.effect = AbilityEffect::TradeDiamondStone;
            d.abilities.push(trade);
        }
        CardId::JeneverDistillery => {
            let mut income = ability(
                Target::HarvestField,
                Selector::Owner,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::BySourceStock,
                }],
            );
            income.trigger.boundary = Boundary::During;
            income.condition = Condition::CardStockCount {
                minimum: 1,
                maximum: None,
            };
            d.abilities.push(income);
        }
        CardId::OakCask => {
            for (target, selector) in [
                (Target::CardPlay, Selector::OwnerSourcePlay),
                (Target::HarvestField, Selector::Owner),
            ] {
                let mut a = ability(target, selector, vec![]);
                if target == Target::HarvestField {
                    a.trigger.boundary = Boundary::Start;
                    a.condition = Condition::CardStockCount {
                        minimum: 1,
                        maximum: None,
                    };
                }
                a.effect = AbilityEffect::DepositSupplyToCardStock {
                    good: Food,
                    amount: std::num::NonZeroU32::MIN,
                };
                d.abilities.push(a);
            }
        }
        CardId::GrainMarket => {
            let mut a = ability(
                Target::HarvestField,
                Selector::OwnerPositiveGrainHarvest,
                vec![],
            );
            a.trigger.boundary = Boundary::End;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::Convert {
                input: goods(&[(Grain, 1)]),
                output: goods(&[(Vegetable, 1)]),
                bonus_points: 0,
            };
            d.abilities.push(a);
        }
        CardId::HolidayPresent => {}
        CardId::CourtyardGarden => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::UnusedStoneHouseNeighbors { points_per_cell: 2 },
        }),
        CardId::LanternWonder => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::RemainingHandPenalty,
        }),
        CardId::FrontGarden => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::UnusedHomeNeighbors,
        }),
        CardId::YearOfDisaster => {
            let mut dues = ability(Target::WorkPhase, Selector::Owner, vec![]);
            dues.trigger.boundary = Boundary::Start;
            dues.effect = AbilityEffect::CollectDisasterDues;
            dues.limit = Limit::OncePerRound;
            d.abilities.push(dues);
        }
        CardId::GrasshopperBundles => {
            let mut extra = ability(Target::HarvestBreeding, Selector::Owner, vec![]);
            extra.trigger.boundary = Boundary::End;
            extra.execution = Execution::Optional;
            extra.effect = AbilityEffect::ExtraOffspringFromPlantedGrain;
            d.abilities.push(extra);
        }
        CardId::Parlor | CardId::ParkBench | CardId::PoppyField => {}
        CardId::HashWithFries => d.additional_play_cost = crate::hash_with_fries::ingredients(),
        CardId::CheeseMarket => {
            let mut award = ability(Target::Round, Selector::Owner, vec![]);
            award.trigger.boundary = Boundary::End;
            award.effect = AbilityEffect::RewardDairyAnimalLeader;
            d.abilities.push(award);
        }
        CardId::DwellingMound => d.modifiers.push(Modifier::PayOneFoodPerPlowedField),
        CardId::LoveLetter => {
            let mut reward = ability(
                Target::FamilyGrowth,
                Selector::Owner,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByRoundsAfterPlay {
                        first_three: [2, 3, 5],
                    },
                }],
            );
            reward.condition = Condition::FamilyGrowthAction;
            d.abilities.push(reward);
        }
        CardId::Hammock | CardId::Caravan | CardId::Lighthouse => {
            d.prerequisite = match id {
                CardId::Hammock => Prerequisite::HouseRooms {
                    minimum: 4,
                    maximum: None,
                    material: None,
                },
                CardId::Lighthouse => Prerequisite::HouseRooms {
                    minimum: 2,
                    maximum: Some(2),
                    material: Some(HouseMaterial::Stone),
                },
                _ => d.prerequisite,
            };
            d.modifiers.push(Modifier::FamilyRoomCapacity {
                materials: &[
                    HouseMaterial::Wood,
                    HouseMaterial::Clay,
                    HouseMaterial::Stone,
                ],
                additional: 1,
            });
        }
        CardId::TreeHouse => d.modifiers.push(Modifier::FamilyRoomCapacity {
            materials: &[HouseMaterial::Clay, HouseMaterial::Stone],
            additional: 1,
        }),
        CardId::GoldenRose => d.prerequisite = Prerequisite::PlantedFields { minimum: 1 },
        CardId::Goblet => d.modifiers.push(Modifier::MinorImprovementPermission {
            cards: &[CardId::Well],
            house_materials: None,
        }),
        CardId::PottersWheel => {
            d.modifiers.push(Modifier::MinorImprovementPermission {
                cards: &[CardId::Pottery],
                house_materials: None,
            });
            d.abilities.push(ability(
                Target::GoodsConvert,
                Selector::OwnerGoodToFoodConversionByCards {
                    good: Clay,
                    cards: vec![CardId::Potter, CardId::Pottery],
                },
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByConversionInput {
                        good: Clay,
                        per_input: 1,
                    },
                }],
            ));
        }
        CardId::PrivateMarket | CardId::SheepMarket => {
            let exchanges = if id == CardId::PrivateMarket {
                vec![
                    (Food, 2, Wood),
                    (Food, 2, Clay),
                    (Food, 2, Reed),
                    (Food, 2, Stone),
                ]
            } else {
                vec![
                    (Grain, 1, Sheep),
                    (Vegetable, 1, Sheep),
                    (Sheep, 1, Grain),
                    (Sheep, 1, Vegetable),
                ]
            };
            for (input, amount, output) in exchanges {
                let mut a = ability(
                    if id == CardId::PrivateMarket {
                        Target::Game
                    } else {
                        Target::Harvest
                    },
                    Selector::Owner,
                    vec![],
                );
                a.trigger.boundary = if id == CardId::PrivateMarket {
                    Boundary::During
                } else {
                    Boundary::Start
                };
                a.execution = Execution::Optional;
                a.limit = Limit::OncePerRound;
                a.effect = AbilityEffect::Convert {
                    bonus_points: 0,
                    input: goods(&[(input, amount)]),
                    output: goods(&[(output, 1)]),
                };
                d.abilities.push(a);
            }
        }
        CardId::SheepskinRug => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::OwnedCardBonus {
                any_of: &[
                    CardId::Fireplace2,
                    CardId::Fireplace3,
                    CardId::SimpleFireplace,
                ],
                points: 2,
            },
        }),
        CardId::Sickle => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::PlowedCropThresholds {
                fields: 5,
                grain: 8,
                vegetables: 4,
                points: 3,
            },
        }),
        CardId::Ruins => {
            let mut withdrawal = ability(Target::HarvestField, Selector::Owner, vec![]);
            withdrawal.trigger.boundary = Boundary::During;
            withdrawal.execution = Execution::Optional;
            withdrawal.effect = AbilityEffect::BuyCardStock {
                good: Stone,
                quantity: 4,
                food_cost: 0,
            };
            d.abilities.push(withdrawal);
        }
        CardId::SeedTrader => {
            for (good, food_cost) in [(Grain, 2), (Vegetable, 3)] {
                let mut a = ability(Target::Game, Selector::Owner, vec![]);
                a.trigger.boundary = Boundary::During;
                a.execution = Execution::Optional;
                a.effect = AbilityEffect::BuyCardStock {
                    good,
                    quantity: 2,
                    food_cost,
                };
                d.abilities.push(a);
            }
        }
        CardId::ChildProdigy => {
            let mut a = ability(Target::FamilyGrowth, Selector::Owner, vec![]);
            a.execution = Execution::Optional;
            a.condition = Condition::SuccessfulFamilyGrowth;
            a.effect = AbilityEffect::PayForPoints {
                good: Wood,
                cost_per_point: std::num::NonZeroU32::MIN,
                maximum: 2,
            };
            d.abilities.push(a);
        }
        CardId::OpenGate => {
            let mut payment = ability(Target::HarvestFeeding, Selector::Owner, vec![]);
            payment.trigger.boundary = Boundary::Start;
            payment.execution = Execution::Optional;
            payment.effect = AbilityEffect::PayForPointsWithGoods {
                costs: vec![goods(&[(Sheep, 1)])],
                points: 1,
                other_receipt: Inventory::new(),
            };
            d.abilities.push(payment);
        }
        CardId::CubeCutter => {
            let mut a = ability(Target::HarvestField, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::During;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::Convert {
                bonus_points: 1,
                input: goods(&[(Wood, 1), (Food, 1)]),
                output: Inventory::new(),
            };
            d.abilities.push(a);
        }
        CardId::CarrotFarmer => {
            let mut a = ability(
                Target::ActionUse,
                Selector::OwnerActionSpace {
                    space: "plow_field",
                },
                vec![],
            );
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::BuyCardStock {
                good: Vegetable,
                quantity: 3,
                food_cost: 1,
            };
            d.abilities.push(a);
        }
        CardId::BakersDaughter => {
            for card in [CardId::Baker, CardId::MasterBaker] {
                let mut reaction = granted_action_ability(
                    Target::CardPlay,
                    Boundary::After,
                    Selector::OtherPlayerCardPlay { card },
                    Condition::Always,
                    GrantedAction::PlayHandCard {
                        card: id,
                        occupation_food_cost: 0,
                    },
                );
                reaction.duration = Duration::WhileInHand;
                d.abilities.push(reaction);
            }
            d.modifiers.push(Modifier::OccupiedActionSpaces {
                spaces: &["grain_seeds", "sow_and_bake"],
                minimum_round: 1,
            });
        }
        CardId::CarrotCakeBaker => {
            d.conversions.push(recipe(Vegetable, 2, Target::Game, None));
            let mut baking = ability(
                Target::GoodsConvert,
                Selector::OwnerGoodToFoodConversion { good: Vegetable },
                vec![],
            );
            baking.execution = Execution::Optional;
            baking.effect = AbilityEffect::BakeOpportunity;
            d.abilities.push(baking);
        }
        CardId::FishermansApprentice => d.abilities.push(granted_action_ability(
            Target::ActionUse,
            Boundary::After,
            Selector::OtherPlayerActionSpace { space: "fishing" },
            Condition::Always,
            GrantedAction::AfterPayingTriggerActor {
                payment: goods(&[(Food, 1)]),
                action: Box::new(GrantedAction::PlayCard {
                    occupation_food_cost: 0,
                    allow_occupation: true,
                    allow_minor: false,
                }),
            },
        )),
        CardId::LovableVagabond => d
            .modifiers
            .push(Modifier::ReduceBeggingWhenFoodExhausted { amount: 1 }),
        CardId::MailCoachDriver => d.modifiers.push(Modifier::DelayOtherActionGoods),
        CardId::DanceInstructor => d.play_disposition = PlayDisposition::ReturnOwnHand,
        CardId::Portrait => d.play_disposition = PlayDisposition::PassLeft,
        CardId::Spittoon => d.play_disposition = PlayDisposition::PassToChosenNeighbor,
        CardId::FarmLawyer => {
            d.play_disposition = PlayDisposition::PassToChosenPlayerWithOccupationMarker
        }
        CardId::Ranch => d.prerequisite = Prerequisite::UnusedFarmCells { maximum: 0 },
        CardId::GameDesigner => {
            let mut conversion = inventory_recipe(
                goods(&[(Wood, 1), (Clay, 1), (Reed, 1), (Stone, 1)]),
                goods(&[(Food, 2)]),
                Target::Game,
                None,
                ConversionCondition::Always,
            );
            conversion.bonus_points_per_unit = 1;
            d.conversions.push(conversion);
        }
        CardId::ClearCutting => {
            let mut a = ability(
                Target::FieldPlow,
                Selector::Owner,
                vec![Gain {
                    good: Wood,
                    quantity: Quantity::ByFieldsPlowed,
                }],
            );
            a.condition = Condition::ActualFieldsPlowedAtLeast { amount: 1 };
            d.abilities.push(a);
        }
        CardId::DebrisDealer => {
            let mut own = ability(Target::HouseRenovate, Selector::Owner, vec![gain(Clay, 2)]);
            own.condition = Condition::HouseMaterialChanged {
                from: HouseMaterial::Clay,
                to: HouseMaterial::Stone,
            };
            d.abilities.push(own);
            for (from, to, good) in [
                (HouseMaterial::Wood, HouseMaterial::Clay, Wood),
                (HouseMaterial::Clay, HouseMaterial::Stone, Clay),
            ] {
                let mut other = ability(
                    Target::HouseRenovate,
                    Selector::OtherPlayer,
                    vec![gain(good, 2)],
                );
                other.condition = Condition::HouseMaterialChangedAndOwnerNotWood { from, to };
                d.abilities.push(other);
            }
        }
        CardId::BuildersTrowel | CardId::StoneBreaker | CardId::StoneHouseReconstruction => {
            let from = if matches!(id, CardId::StoneBreaker | CardId::StoneHouseReconstruction) {
                HouseMaterial::Clay
            } else {
                HouseMaterial::Wood
            };
            let mut a = ability(Target::Game, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::During;
            a.condition = Condition::OwnerHouseMaterialBetweenActions { material: from };
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::GrantAction {
                action: GrantedAction::RenovateAtOrdinaryCost { from },
            };
            d.abilities.push(a);
        }
        CardId::Chronicle => {
            let mut a = ability(
                Target::CardPlay,
                Selector::AnyPlayerCardPlay {
                    cards: CardId::MAJORS.to_vec(),
                },
                vec![],
            );
            a.effect = AbilityEffect::ClaimMajorFoodMarker;
            d.abilities.push(a);
        }
        CardId::FishFarm => {
            let mut a = ability(
                Target::ActionUse,
                Selector::OtherPlayerActionSpace { space: "fishing" },
                vec![],
            );
            a.trigger.boundary = Boundary::After;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::WithdrawPlantedCrops;
            d.abilities.push(a);
        }
        CardId::PineForest => {
            let mut a = ability(Target::Round, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.condition = Condition::OwnerGoodExactly {
                good: Wood,
                amount: 0,
            };
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerRound;
            a.effect = AbilityEffect::DepositPineForest;
            d.abilities.push(a);
        }
        CardId::StoneCrane => {
            for (target, effect) in [
                (Target::HouseExtend, AbilityEffect::CopyExtension),
                (Target::HouseRenovate, AbilityEffect::CopyRenovation),
            ] {
                let mut copy = ability(target, Selector::OtherPlayer, vec![]);
                copy.execution = Execution::Optional;
                copy.effect = effect;
                d.abilities.push(copy);
            }
        }
        CardId::Gimlet => {
            for (material, good) in [
                (HouseMaterial::Wood, Wood),
                (HouseMaterial::Clay, Clay),
                (HouseMaterial::Stone, Stone),
            ] {
                d.modifiers.push(Modifier::CostReduction {
                    rule: CostReduction {
                        scope: CostReductionScope::Room {
                            material: Some(material),
                        },
                        good,
                        amount: 1,
                    },
                });
            }
            d.modifiers.push(Modifier::StableWoodDiscount {
                amount: 1,
                maximum_per_round: 2,
            });
        }
        CardId::Sawhorse => {
            d.modifiers.push(Modifier::FreeNextStable);
            d.modifiers.push(Modifier::FreeEveryThirdFence);
        }
        CardId::HedgeKeeper => {
            d.modifiers
                .push(Modifier::FreeAdditionalFences { amount: 3 });
        }
        CardId::MasterBuilder | CardId::Mason => {
            let mut a = ability(Target::Game, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::During;
            a.condition = Condition::OwnerFarmCountAtLeast {
                fact: if id == CardId::Mason {
                    FarmCountFact::StoneRooms
                } else {
                    FarmCountFact::Rooms
                },
                minimum: if id == CardId::Mason { 4 } else { 5 },
            };
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerSource;
            a.effect = AbilityEffect::GrantAction {
                action: GrantedAction::BuildRoom {
                    cost: Inventory::new(),
                    forbidden_material: None,
                },
            };
            d.abilities.push(a);
        }
        CardId::Farmer => {
            let mut a = ability(
                Target::FenceBuild,
                Selector::Owner,
                vec![
                    Gain {
                        good: Boar,
                        quantity: Quantity::BySourceUses { first: 1, later: 0 },
                    },
                    Gain {
                        good: Cattle,
                        quantity: Quantity::BySourceUses { first: 0, later: 1 },
                    },
                ],
            );
            a.condition = Condition::ActualFencesBuiltAtLeast { amount: 1 };
            a.limit = Limit::OncePerWorkTurn;
            d.abilities.push(a);
        }
        CardId::Pastor => {
            let mut a = ability(
                Target::Game,
                Selector::Owner,
                vec![gain(Wood, 3), gain(Clay, 2), gain(Reed, 1), gain(Stone, 1)],
            );
            a.trigger.boundary = Boundary::During;
            a.condition = Condition::OwnerOnlyTwoRoomHome;
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerSource;
            d.abilities.push(a);
        }
        CardId::FoodConnoisseur => {
            let top_first = &[
                (Reed, 1),
                (Wood, 1),
                (Grain, 1),
                (Stone, 1),
                (Vegetable, 1),
                (Clay, 1),
            ];
            let mut reward = ability(
                Target::GoodsReceive,
                Selector::OwnerActionFoodReceipt {
                    spaces: &[
                        "day_laborer",
                        "fishing",
                        "traveling_players",
                        "p5_build_room_or_traveling_players",
                    ],
                },
                vec![],
            );
            reward.limit = Limit::TimesPerSource {
                maximum: top_first.len() as u32,
            };
            reward.effect = AbilityEffect::TakeOrderedCardGoods {
                top_first,
                after_depleted: None,
            };
            d.abilities.push(reward);
        }
        CardId::Grocer | CardId::GiftTable => {
            let top_first: &[Good] = if id == CardId::GiftTable {
                &[Grain, Wood, Sheep, Wood, Vegetable]
            } else {
                &[Reed, Grain, Stone, Vegetable, Wood, Clay, Reed, Vegetable]
            };
            let mut a = ability(Target::Game, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::During;
            a.execution = Execution::Optional;
            a.limit = Limit::TimesPerSource {
                maximum: top_first.len() as u32,
            };
            a.effect = AbilityEffect::BuyGoodsSequence { top_first };
            d.abilities.push(a);
        }
        CardId::HillFarmer => {
            for target in [Target::FenceBuild, Target::FieldPlow] {
                let mut two = ability(target, Selector::Owner, vec![gain(Food, 2)]);
                two.condition = Condition::OwnerRoomsExactlyAndCompletedFarmOperation {
                    rooms: 2,
                    fences_built_at_least: u32::from(target == Target::FenceBuild),
                    fields_plowed_at_least: u32::from(target == Target::FieldPlow),
                };
                d.abilities.push(two);
                let mut three = ability(target, Selector::Owner, vec![gain(Food, 1)]);
                three.condition = Condition::OwnerRoomsExactlyAndCompletedFarmOperation {
                    rooms: 3,
                    fences_built_at_least: u32::from(target == Target::FenceBuild),
                    fields_plowed_at_least: u32::from(target == Target::FieldPlow),
                };
                d.abilities.push(three);
            }
        }
        CardId::JunkRoom => d.abilities.push(ability(
            Target::CardPlay,
            Selector::OwnerImprovementPlayIncludingSelf,
            vec![gain(Food, 1)],
        )),
        CardId::Doula => {
            let mut a = ability(
                Target::FamilyGrowth,
                Selector::OtherPlayer,
                vec![gain(Grain, 1)],
            );
            a.condition = Condition::OwnerFamilyExactly { count: 2 };
            d.abilities.push(a);
        }
        CardId::BreadCarrier => {
            for (selector, permit_earlier_play) in [
                (Selector::OwnerSourcePlay, true),
                (Selector::AnyPlayer, false),
            ] {
                d.abilities.push(schedule_ability(
                    Target::CardPlay,
                    selector,
                    Condition::OvenBuilt {
                        permit_earlier_play,
                    },
                    goods(&[(Food, 1)]),
                    ScheduleRounds::AllFuture,
                    ScheduleRepeat::OncePerSource,
                ));
            }
        }
        CardId::Mailman => {
            let mut a = ability(Target::ActionUse, Selector::AnyPlayer, vec![]);
            a.trigger.boundary = Boundary::Before;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::BuyMail;
            d.abilities.push(a);
        }
        CardId::Politician => {
            for (input, output) in [(Reed, Stone), (Stone, Reed)] {
                let mut exchange = inventory_recipe(
                    goods(&[(input, 1)]),
                    goods(&[(output, 1)]),
                    Target::Game,
                    None,
                    ConversionCondition::Always,
                );
                exchange.limit = Limit::InputPerCardOpportunity { maximum: 2 };
                d.conversions.push(exchange);
            }
        }
        CardId::BargainingBaker => {
            d.modifiers.push(Modifier::ChooseResourceReduction {
                eligibility: ResourceReductionEligibility::Cards { cards: &OVENS },
                amount: 1,
                house_materials: None,
            });
            let mut grain = ability(
                Target::CardPlay,
                Selector::OwnerBreadIconImprovementPlayed,
                vec![gain(Grain, 1)],
            );
            grain.trigger.boundary = Boundary::Before;
            d.abilities.push(grain);
        }
        CardId::CropRotator => {
            let mut a = ability(Target::GoodsReceive, Selector::Owner, vec![]);
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::RotateCrops;
            d.abilities.push(a.clone());
            a.trigger.target = Target::CropHarvest;
            d.abilities.push(a);
        }
        CardId::Pawnbroker => {
            let mut a = ability(Target::Game, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::During;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::PawnImprovement;
            d.abilities.push(a);
        }
        CardId::CovetousFarmer => {
            let mut a = ability(Target::Game, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::During;
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerRound;
            a.effect = AbilityEffect::CovetousFarmer;
            d.abilities.push(a);
        }
        CardId::Chemist => {
            let mut a = ability(Target::GoodsTake, Selector::Owner, vec![]);
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::PlaceGoodsOnActionSpace {
                goods: goods(&[(Clay, 1)]),
                payment: goods(&[(Clay, 1)]),
                reward: goods(&[(Food, 2)]),
            };
            d.abilities.push(a);
        }
        CardId::MasterStableman => {
            let mut a = ability(Target::GoodsTake, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Before;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::StablemanBeforeAnimalTake;
            d.abilities.push(a);
        }
        CardId::GemHunter => {
            let mut a = ability(
                Target::GoodsTake,
                Selector::OwnerTakeFromActionSpace { good: Clay },
                vec![],
            );
            a.trigger.boundary = Boundary::Before;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::GemHunter;
            d.abilities.push(a);
        }
        CardId::Engineer => {
            let mut a = ability(
                Target::CardPlay,
                Selector::OwnerImprovementPlay,
                vec![gain(Food, 1)],
            );
            a.trigger.boundary = Boundary::Before;
            a.condition = Condition::PlannedCardPrintedCostExcludes { good: Stone };
            d.abilities.push(a);
            let mut stone = ability(
                Target::CardPlay,
                Selector::OwnerImprovementPlay,
                vec![gain(Food, 1)],
            );
            stone.trigger.boundary = Boundary::Before;
            stone.condition = Condition::PlannedCardPrintedCostIncludes { good: Stone };
            stone.effect = AbilityEffect::Receive {
                gains: vec![gain(Food, 2)],
            };
            d.abilities.push(stone);
        }
        CardId::DutchWindmill => {
            let mut a = ability(Target::BreadBake, Selector::Owner, vec![gain(Food, 2)]);
            a.trigger.boundary = Boundary::After;
            a.condition = Condition::RoundIn {
                rounds: vec![5, 8, 10, 12, 14],
            };
            d.abilities.push(a);
        }
        CardId::Studio => {
            for (good, food) in [(Wood, 2), (Clay, 2), (Stone, 3)] {
                let mut conversion = recipe(good, food, Target::HarvestFeeding, None);
                conversion.limit = Limit::InputPerCardOpportunity { maximum: 1 };
                d.conversions.push(conversion);
            }
        }
        CardId::ClutchDrive => d.abilities.push(ability(
            Target::ActionUse,
            Selector::Owner,
            vec![gain(Wood, 1)],
        )),
        CardId::CarrotMuseum => {
            let mut a = ability(
                Target::Round,
                Selector::Owner,
                vec![
                    Gain {
                        good: Stone,
                        quantity: Quantity::ByFarmCountTimes {
                            fact: FarmCountFact::VegetableFields,
                            per_count: 1,
                        },
                    },
                    Gain {
                        good: Wood,
                        quantity: Quantity::ByOwnedGoodCountTimes {
                            good: Vegetable,
                            per_count: 1,
                        },
                    },
                ],
            );
            a.trigger.boundary = Boundary::End;
            a.condition = Condition::RoundIn {
                rounds: vec![8, 10, 12],
            };
            d.abilities.push(a);
        }
        CardId::ServingMaid => {
            let mut a = ability(
                Target::HarvestFeeding,
                Selector::Owner,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByHarvestOrdinal,
                }],
            );
            a.trigger.boundary = Boundary::During;
            a.condition = Condition::OwnerFamilyExactly { count: 2 };
            d.abilities.push(a);
        }
        CardId::Alms => {}
        CardId::ButterChurn => {
            let mut a = ability(
                Target::HarvestField,
                Selector::Owner,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByAnimalDivisors {
                        sheep_per: 3,
                        cattle_per: 2,
                    },
                }],
            );
            a.trigger.boundary = Boundary::During;
            a.condition = Condition::OwnerHasAnimalDivisor {
                sheep_per: 3,
                cattle_per: 2,
            };
            d.abilities.push(a);
        }
        CardId::GrainFarmer => {
            let mut a = ability(
                Target::HarvestField,
                Selector::Owner,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByFarmCount {
                        fact: FarmCountFact::PlantedGrain,
                        thresholds: [
                            QuantityThreshold {
                                minimum: 1,
                                amount: 1,
                            },
                            QuantityThreshold {
                                minimum: 4,
                                amount: 2,
                            },
                            QuantityThreshold {
                                minimum: 7,
                                amount: 3,
                            },
                            QuantityThreshold {
                                minimum: 10,
                                amount: 4,
                            },
                        ],
                    },
                }],
            );
            a.trigger.boundary = Boundary::Start;
            a.condition = Condition::OwnerFarmCountAtLeast {
                fact: FarmCountFact::PlantedGrain,
                minimum: 1,
            };
            d.abilities.push(a);
        }
        CardId::PancakePan => d.conversions.push(inventory_recipe(
            goods(&[(Grain, 1)]),
            goods(&[(Food, 2)]),
            Target::Game,
            None,
            ConversionCondition::OwnerOwnsPanIcon,
        )),
        CardId::SmallFarmer => {
            let mut a = ability(
                Target::RoundStartPhase,
                Selector::Owner,
                vec![gain(Wood, 1)],
            );
            a.trigger.boundary = Boundary::Before;
            a.condition = Condition::OwnerRoomsExactly {
                rooms: 2,
                material: None,
            };
            d.abilities.push(a);
        }
        CardId::LoveGarden => {
            let mut birth = granted_action_ability(
                Target::WorkPhase,
                Boundary::End,
                Selector::Owner,
                Condition::LoveGardenGrowth,
                GrantedAction::FamilyGrowth {
                    source: id,
                    room_rule: FamilyGrowthRoomRule::VacantRoomsOnly,
                    count: 1,
                },
            );
            birth.execution = Execution::Mandatory;
            d.abilities.push(birth);
        }
        CardId::LionsMound => {
            let mut point = ability(Target::WorkPhase, Selector::Owner, vec![]);
            point.trigger.boundary = Boundary::End;
            point.condition = Condition::OwnerOnLowestOccupiedRoundSpace;
            point.effect = AbilityEffect::AwardPoints { points: 1 };
            d.abilities.push(point);
        }
        CardId::CornMaze => {
            let mut reward = ability(
                Target::Round,
                Selector::Owner,
                vec![gain(Wood, 1), gain(Reed, 1)],
            );
            reward.trigger.boundary = Boundary::Start;
            reward.condition = Condition::OwnerHasGrainFieldSquare;
            d.abilities.push(reward);
        }
        CardId::LandscapePainter => {
            let mut a = ability(Target::Round, Selector::Owner, vec![gain(Food, 1)]);
            a.trigger.boundary = Boundary::Start;
            a.condition = Condition::OwnerCenterThreeUnusedOnOddRound;
            d.abilities.push(a);
        }
        CardId::StableArchitect => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::UnfencedStablePoints,
        }),
        CardId::Freemason => {
            for (material, good) in [(HouseMaterial::Clay, Clay), (HouseMaterial::Stone, Stone)] {
                let mut a = ability(Target::WorkPhase, Selector::Owner, vec![gain(good, 2)]);
                a.trigger.boundary = Boundary::Start;
                a.condition = Condition::OwnerRoomsExactly {
                    rooms: 2,
                    material: Some(material),
                };
                d.abilities.push(a);
            }
        }
        CardId::PicnicOnGrass => {
            let mut a = ability(Target::HarvestFeeding, Selector::Owner, vec![gain(Food, 1)]);
            a.trigger.boundary = Boundary::During;
            d.abilities.push(a);
        }
        CardId::PipeSmoker => {
            let mut a = ability(Target::Harvest, Selector::Owner, vec![gain(Wood, 2)]);
            a.trigger.boundary = Boundary::Start;
            a.condition = Condition::OwnerFarmCountAtLeast {
                fact: FarmCountFact::GrainFields,
                minimum: 1,
            };
            d.abilities.push(a);
        }
        CardId::MeatSupplier => {
            let mut trade = ability(Target::Harvest, Selector::Owner, vec![]);
            trade.trigger.boundary = Boundary::Start;
            trade.execution = Execution::Optional;
            trade.limit = Limit::OncePerFullHarvest;
            trade.effect = AbilityEffect::PayForPointsWithGoods {
                costs: vec![goods(&[(Boar, 1)]), goods(&[(Cattle, 1)])],
                points: 1,
                other_receipt: Inventory::new(),
            };
            d.abilities.push(trade);
        }
        CardId::TavernKeeper => {
            let mut receipt = ability(
                Target::Harvest,
                Selector::Owner,
                vec![gain(Food, 1), gain(Grain, 1)],
            );
            receipt.trigger.boundary = Boundary::Start;
            receipt.condition = Condition::OwnerHasEmptyHomeRoom;
            d.abilities.push(receipt);
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::EmptyHomeRooms,
            });
        }
        CardId::Bonfire => {
            use crate::z_animal_fences::FarmCardAction;
            d.prerequisite = Prerequisite::MinimumUnusedFarmCells { minimum: 1 };
            let mut place = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            place.effect = AbilityEffect::FarmCardAction {
                action: FarmCardAction::PlaceBonfire,
            };
            d.abilities.push(place);
            let mut burn = ability(Target::Game, Selector::Owner, vec![]);
            burn.trigger.boundary = Boundary::During;
            burn.execution = Execution::Optional;
            burn.limit = Limit::OncePerSource;
            burn.effect = AbilityEffect::FarmCardAction {
                action: FarmCardAction::BurnBonfire,
            };
            d.abilities.push(burn);
            for (animal, rate) in [(Sheep, 2), (Boar, 3), (Cattle, 4)] {
                d.conversions.push(recipe(animal, rate, Target::Game, None));
            }
        }
        CardId::BackyardWell => {
            let mut place = ability(Target::Game, Selector::Owner, vec![]);
            place.trigger.boundary = Boundary::During;
            place.execution = Execution::Optional;
            place.limit = Limit::OncePerSource;
            place.effect = AbilityEffect::FarmCardAction {
                action: crate::z_animal_fences::FarmCardAction::PlaceBackyardWell,
            };
            d.abilities.push(place);
        }
        CardId::ResourceLender => {
            let mut lend = ability(Target::GoodsTake, Selector::Owner, vec![]);
            lend.trigger.boundary = Boundary::During;
            lend.execution = Execution::Optional;
            lend.effect = AbilityEffect::ResourceLender;
            d.abilities.push(lend);
        }
        CardId::GoldenHelmet => {
            d.prerequisite = Prerequisite::RoundAtMost { maximum: 3 };
            let mut mark = ability(Target::WorkerPlace, Selector::Owner, vec![]);
            mark.execution = Execution::Optional;
            mark.limit = Limit::OncePerRound;
            mark.effect = AbilityEffect::GoldenHelmetMarker;
            d.abilities.push(mark);
        }
        CardId::WoodWorker => {
            let mut trade = ability(Target::ActionUse, Selector::Owner, vec![]);
            trade.trigger.boundary = Boundary::After;
            trade.execution = Execution::Optional;
            trade.effect = AbilityEffect::WoodWorkerTrade;
            d.abilities.push(trade);
        }
        CardId::BoundaryStones => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::FieldsWithOneNeighbor,
        }),
        CardId::Birdcage => {
            d.modifiers.push(Modifier::HouseAnimalPen {
                rule: HouseAnimalPenRule::NoAnimals,
            });
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::StoredConversionGoods {
                    rule: ConversionStoreRule::BirdcageFood,
                },
            });
            for (target, boundary) in [
                (Target::HarvestFeeding, Boundary::Before),
                (Target::Harvest, Boundary::End),
            ] {
                let mut store = ability(target, Selector::Owner, vec![]);
                store.trigger.boundary = boundary;
                store.execution = Execution::Optional;
                store.limit = Limit::OncePerFullHarvest;
                store.effect = AbilityEffect::StoreConversionGoods {
                    rule: ConversionStoreRule::BirdcageFood,
                };
                d.abilities.push(store);
            }
        }
        CardId::Digger => {
            let mut a = ability(
                Target::HarvestField,
                Selector::Owner,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByFarmCount {
                        fact: FarmCountFact::Pastures,
                        thresholds: [
                            QuantityThreshold {
                                minimum: 2,
                                amount: 1,
                            },
                            QuantityThreshold {
                                minimum: 3,
                                amount: 2,
                            },
                            QuantityThreshold {
                                minimum: 4,
                                amount: 3,
                            },
                            QuantityThreshold {
                                minimum: 5,
                                amount: 4,
                            },
                        ],
                    },
                }],
            );
            a.trigger.boundary = Boundary::During;
            a.condition = Condition::OwnerFarmCountAtLeast {
                fact: FarmCountFact::Pastures,
                minimum: 2,
            };
            d.abilities.push(a);
        }
        CardId::Apprentice => {
            let mut a = ability(
                Target::Harvest,
                Selector::Owner,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByOwnedMajorPrintedPoints { minimum: 2 },
                }],
            );
            a.trigger.boundary = Boundary::Start;
            d.abilities.push(a);
        }
        CardId::Brewer => {
            for (food, bonus_points) in [(3, 0), (0, 1)] {
                let mut exchange = ability(Target::Round, Selector::Owner, vec![]);
                exchange.trigger.boundary = Boundary::End;
                exchange.condition = Condition::RoundIn {
                    rounds: (1..=14)
                        .filter(|&round| !crate::rounds::is_harvest_round(round))
                        .collect(),
                };
                exchange.execution = Execution::Optional;
                exchange.limit = Limit::OncePerRound;
                exchange.effect = AbilityEffect::Convert {
                    bonus_points,
                    input: goods(&[(Grain, 1)]),
                    output: if food > 0 {
                        goods(&[(Food, food)])
                    } else {
                        Inventory::new()
                    },
                };
                d.abilities.push(exchange);
            }
        }
        CardId::OysterEater => {
            let mut point = ability(
                Target::ActionUse,
                Selector::AnyPlayerActionSpace { space: "fishing" },
                vec![],
            );
            point.effect = AbilityEffect::AwardPoints { points: 1 };
            d.abilities.push(point);
        }
        CardId::Schoolmaster => d.modifiers.push(Modifier::FamilyGrowthFoodToll),
        CardId::Autodidact => d.abilities.push(granted_action_ability(
            Target::Round,
            Boundary::Start,
            Selector::Owner,
            Condition::Always,
            GrantedAction::PlayCard {
                occupation_food_cost: 2,
                allow_occupation: true,
                allow_minor: false,
            },
        )),
        CardId::MinkBreeder => d.modifiers.push(Modifier::SameBoardSecondPlacementToll {
            minimum_round: MINK_BREEDER_FIRST_ROUND,
        }),
        CardId::LeftWinger => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpaceAny {
                spaces: vec![
                    "build_rooms_or_stables",
                    "starting_player",
                    "grain_seeds",
                    "plow_field",
                    "occupation",
                    "day_laborer",
                ],
            },
            vec![gain(Wood, 1)],
        )),
        CardId::SalvationArmyOfficer => {
            let mut aid = ability(Target::Round, Selector::Owner, vec![]);
            aid.trigger.boundary = Boundary::Start;
            aid.execution = Execution::Optional;
            aid.effect = AbilityEffect::AidFoodlessPlayer {
                rewards: [Grain, Wood, Clay, Reed, Sheep],
            };
            d.abilities.push(aid);
        }
        CardId::Maidservant => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpaceOrRoundCard {
                spaces: FISHING_NEIGHBORHOOD.to_vec(),
                round: 4,
            },
            vec![Gain {
                good: Food,
                quantity: Quantity::ByOccupiedFishingNeighborhood,
            }],
        )),
        CardId::Plumber => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpaceOrRoundCard {
                spaces: FISHING_NEIGHBORHOOD.to_vec(),
                round: 4,
            },
            vec![gain(Reed, 1)],
        )),
        CardId::WellInspector => {
            let mut a = ability(
                Target::RoundStartPhase,
                Selector::Owner,
                vec![gain(Food, 1)],
            );
            a.trigger.boundary = Boundary::Before;
            a.condition = Condition::RoundAtLeastAndSharedCardNotPlayed {
                minimum: 4,
                card: CardId::Well,
            };
            d.abilities.push(a);
        }
        CardId::Architect | CardId::UnusualArchitecture => {
            d.abilities.push(ability(
                Target::HouseExtend,
                Selector::Owner,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByFarmChange {
                        change: FarmChangeKind::Rooms,
                        per_change: 2,
                    },
                }],
            ));
            if id == CardId::Architect {
                d.abilities.push(ability(
                    Target::StableBuild,
                    Selector::Owner,
                    vec![Gain {
                        good: Food,
                        quantity: Quantity::ByFarmChange {
                            change: FarmChangeKind::Stables,
                            per_change: 1,
                        },
                    }],
                ));
            }
        }
        CardId::Spindle => d.abilities.push(harvest_animal_ability(
            Animal::Sheep,
            [
                QuantityThreshold {
                    minimum: 3,
                    amount: 1,
                },
                QuantityThreshold {
                    minimum: 5,
                    amount: 2,
                },
                QuantityThreshold {
                    minimum: 5,
                    amount: 2,
                },
            ],
        )),
        CardId::Canal => {
            let mut receive = ability(
                Target::ActionUse,
                Selector::OwnerActionSpace { space: "fishing" },
                vec![],
            );
            receive.trigger.boundary = Boundary::After;
            receive.execution = Execution::Optional;
            receive.effect = AbilityEffect::ChooseMissingBuildingResources;
            d.abilities.push(receive);
        }
        CardId::Harbormaster => {
            d.abilities.push(ability(
                Target::ActionUse,
                Selector::OwnerActionSpace { space: "fishing" },
                vec![gain(Reed, 1)],
            ));
            d.abilities.push(ability(
                Target::ActionUse,
                Selector::OtherPlayerActionSpace { space: "fishing" },
                vec![gain(Reed, 1), gain(Food, 1)],
            ));
        }
        CardId::AnimalBuyer => {
            let mut buy = ability(Target::HarvestField, Selector::Owner, vec![]);
            buy.trigger.boundary = Boundary::End;
            buy.execution = Execution::Optional;
            buy.effect = AbilityEffect::BuyHarvestAnimals;
            d.abilities.push(buy);
        }
        CardId::AnimalTrainer => {
            let mut a = ability(
                Target::ActionUse,
                Selector::OwnerActionSpaceAny {
                    spaces: vec!["traveling_players", "p5_build_room_or_traveling_players"],
                },
                vec![],
            );
            a.trigger.boundary = Boundary::End;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::BuyActionAnimals;
            d.abilities.push(a);
        }
        CardId::ConArtist => {
            for selector in [
                Selector::OtherPlayerActionSpace {
                    space: "traveling_players",
                },
                Selector::OtherPlayerActionBranch {
                    space: "p5_build_room_or_traveling_players",
                    branch: ActionBranch::TravelingPlayers,
                },
            ] {
                let mut collect = ability(Target::ActionUse, selector, vec![]);
                collect.trigger.boundary = Boundary::After;
                collect.effect = AbilityEffect::CollectTravelingFood;
                d.abilities.push(collect);
            }
        }
        CardId::Juggler => {
            let mut a = ability(
                Target::GoodsTake,
                Selector::OwnerActionSpaceAny {
                    spaces: vec!["traveling_players", "p5_build_room_or_traveling_players"],
                },
                vec![],
            );
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::DoubleActionFood;
            d.abilities.push(a);
        }
        CardId::Fisherman => {
            let mut a = ability(
                Target::GoodsTake,
                Selector::OwnerActionSpace { space: "fishing" },
                vec![],
            );
            a.trigger.boundary = Boundary::Before;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::DoubleActionFood;
            d.abilities.push(a);
        }
        CardId::MinimumWage => d.modifiers.push(Modifier::FoodWhenEmptyOncePerRound),
        CardId::RowBoat => {
            let mut rowing = ability(
                Target::ActionUse,
                Selector::OtherPlayerActionSpace { space: "fishing" },
                vec![],
            );
            rowing.trigger.boundary = Boundary::After;
            rowing.execution = Execution::Optional;
            rowing.effect = AbilityEffect::RowToFishing;
            d.abilities.push(rowing);
        }
        CardId::CutWillows => {
            for (target, selector, condition, amount) in [
                (
                    Target::CardPlay,
                    Selector::OwnerSourcePlay,
                    Condition::Always,
                    2,
                ),
                (
                    Target::GoodsTake,
                    Selector::OwnerTakeFromActionSpace { good: Wood },
                    Condition::FromAccumulationSpace,
                    1,
                ),
            ] {
                let mut a = ability(target, selector, vec![]);
                a.condition = condition;
                a.effect = AbilityEffect::DepositSupplyToCardStock {
                    good: Wood,
                    amount: std::num::NonZeroU32::new(amount).unwrap(),
                };
                d.abilities.push(a);
            }
            let mut payment = ability(Target::GoodsPay, Selector::Owner, vec![]);
            payment.trigger.boundary = Boundary::Before;
            payment.execution = Execution::Optional;
            payment.condition = Condition::CanPayWillowWood;
            payment.effect = AbilityEffect::RemoveFromCardStock {
                good: Wood,
                destination: crate::stored_goods::CardStockDestination::GeneralSupply,
                maximum: Some(std::num::NonZeroU32::MIN),
            };
            d.abilities.push(payment);
        }
        CardId::StoneBank => {
            let mut take = ability(
                Target::GoodsTake,
                Selector::OwnerTakeFromActionSpace { good: Stone },
                vec![],
            );
            take.trigger.boundary = Boundary::Before;
            take.execution = Execution::Optional;
            take.effect = AbilityEffect::BankOneStone;
            d.abilities.push(take);
        }
        CardId::DutchClaypipe => {
            let mut reward = ability(Target::ReturnHome, Selector::Owner, vec![gain(Food, 2)]);
            reward.trigger.boundary = Boundary::Start;
            reward.condition = Condition::WorkBuildingResourcesGained { minimum: 7 };
            d.abilities.push(reward);
        }
        CardId::Spinney | CardId::WaterHouse => {
            let (space, good, amount) = match id {
                CardId::WaterHouse => ("fishing", Food, 2),
                _ => ("forest", Wood, 1),
            };
            let mut a = ability(
                Target::ActionUse,
                Selector::OtherPlayerActionSpace { space },
                vec![],
            );
            a.trigger.boundary = Boundary::Before;
            a.effect = AbilityEffect::DivertActionSpaceGoods { good, amount };
            d.abilities.push(a);
        }
        CardId::Basket | CardId::MushroomCollector | CardId::Storyteller | CardId::PigCatcher => {
            let (selector, left, reward) = match id {
                CardId::PigCatcher => (
                    Selector::OwnerTakeFromActionSpace { good: Wood },
                    goods(&[(Wood, 2)]),
                    goods(&[(Boar, 1)]),
                ),
                CardId::Basket => (
                    Selector::OwnerTakeFromActionSpace { good: Wood },
                    goods(&[(Wood, 2)]),
                    goods(&[(Food, 3)]),
                ),
                CardId::MushroomCollector => (
                    Selector::OwnerTakeFromActionSpace { good: Wood },
                    goods(&[(Wood, 1)]),
                    goods(&[(Food, 2)]),
                ),
                CardId::Storyteller => (
                    Selector::OwnerActionSpaceAny {
                        spaces: vec!["traveling_players", "p5_build_room_or_traveling_players"],
                    },
                    goods(&[(Food, 1)]),
                    goods(&[(Vegetable, 1)]),
                ),
                _ => unreachable!(),
            };
            let mut a = ability(Target::GoodsTake, selector, vec![]);
            a.trigger.boundary = Boundary::Before;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::LeaveGoodsOnActionSpace { left, reward };
            d.abilities.push(a);
        }
        CardId::Dancer => d.abilities.push(ability(
            Target::GoodsTake,
            Selector::OwnerActionSpaceAny {
                spaces: vec!["traveling_players", "p5_build_room_or_traveling_players"],
            },
            vec![Gain {
                good: Food,
                quantity: Quantity::TakeMinimumShortfall {
                    good: Food,
                    minimum: 4,
                },
            }],
        )),
        CardId::Trickster => {
            let mut a = ability(
                Target::GoodsTake,
                Selector::OwnerTakeFromAction { good: Food },
                vec![gain(Food, 1)],
            );
            a.condition = Condition::ActualTakenAtLeast {
                good: Food,
                amount: 1,
            };
            d.abilities.push(a);
        }
        CardId::LampOil => {
            d.prerequisite = Prerequisite::TotalAnimals { minimum: 2 };
            let mut a = ability(
                Target::CardPlay,
                Selector::OwnerOccupationPlay,
                vec![gain(Food, 1)],
            );
            a.trigger.boundary = Boundary::Before;
            d.abilities.push(a);
        }
        CardId::MilkJug => {
            let mut a = ability(
                Target::ActionUse,
                Selector::AnyPlayerActionSpace { space: "cattle" },
                vec![],
            );
            a.effect = AbilityEffect::ReceiveOwnerAndOthers {
                owner_gains: vec![gain(Food, 3)],
                other_gains: vec![gain(Food, 1)],
            };
            d.abilities.push(a);
        }
        CardId::NlCornSheaf => d.abilities.push(ability(
            Target::CardPlay,
            Selector::OwnerMinorImprovementPlay,
            vec![gain(Grain, 1)],
        )),
        CardId::General => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::UnusedRectangle,
        }),
        CardId::DistantPrincess => d.modifiers.push(Modifier::LastFifthFamilyBonus {
            points: DISTANT_PRINCESS_POINTS,
        }),
        CardId::ClothMerchant => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OtherPlayerActionSpace { space: "sheep" },
            vec![gain(Sheep, 1)],
        )),
        CardId::WashWoman => {
            let mut a = receive_choice_ability(
                Target::GoodsTake,
                Selector::OwnerActionSpace { space: "fishing" },
                [Wood, Clay, Reed, Stone]
                    .map(|good| GainOption {
                        condition: GainOptionCondition::Always,
                        gains: vec![gain(Grain, 1), gain(good, 1)],
                    })
                    .to_vec(),
            );
            a.condition = Condition::TakenFromActionSpaceExactly {
                good: Food,
                amount: 3,
            };
            d.abilities.push(a);
        }
        CardId::WoodGleaner => {
            let mut a = ability(
                Target::GoodsTake,
                Selector::OtherPlayer,
                vec![gain(Wood, 1)],
            );
            a.condition = Condition::TakenFromActionSpaceRange {
                good: Wood,
                minimum: 1,
                maximum: 3,
            };
            d.abilities.push(a);
        }
        CardId::Ministry => {
            for (input, output) in [(Clay, Stone), (Grain, Vegetable), (Boar, Cattle)] {
                d.conversions.push(inventory_recipe(
                    goods(&[(input, 1)]),
                    goods(&[(output, 1)]),
                    Target::Game,
                    None,
                    ConversionCondition::Always,
                ));
            }
        }
        CardId::VillageDruid => d.abilities.push(ability(
            Target::CardPlay,
            Selector::OwnerOccupationPlay,
            vec![gain(Sheep, 1)],
        )),
        CardId::PotteryMaker => {
            d.conversions.push(recipe(Clay, 1, Target::Game, None));
        }
        CardId::BrewingKiln => {
            d.conversions
                .push(recipe(Grain, 2, Target::HarvestFeeding, Some(1)));
            d.bonus_points = Some(BonusPoints {
                good: Grain,
                thresholds: vec![7],
            });
        }
        CardId::StoneCarversHall => {
            d.conversions
                .push(recipe(Stone, 3, Target::Harvest, Some(1)));
            d.bonus_points = Some(BonusPoints {
                good: Stone,
                thresholds: vec![2, 4, 5],
            });
        }
        CardId::WaterStudio => {
            let mut a = ability(
                Target::ActionUse,
                Selector::OwnerActionSpace { space: "fishing" },
                vec![],
            );
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::Convert {
                bonus_points: 0,
                input: goods(&[(Wood, 1)]),
                output: goods(&[(Food, 3)]),
            };
            d.abilities.push(a);
        }
        CardId::SausageGrinder => {
            let animals = [Sheep, Boar, Cattle];
            let mut a = ability(
                Target::GoodsConvert,
                Selector::OwnerAnimalToFoodConversion,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByConversionInputAny {
                        goods: animals,
                        per_input: 1,
                    },
                }],
            );
            a.condition = Condition::ActualConvertedAtLeastAny {
                goods: animals.to_vec(),
                amount: 1,
            };
            d.abilities.push(a);
        }
        CardId::HalfTimberedHouse => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::StoneRoomBonus {
                points_per_room: 1,
                suppressed_by: Some(CardId::Mansion),
            },
        }),
        CardId::IdealLandscape => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::IdealLandscape,
        }),
        CardId::Manger => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::PastureAreaThresholds {
                thresholds: [6, 7, 8, 9],
            },
        }),
        CardId::Clogs => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::HouseMaterialBonus { clay: 1, stone: 2 },
        }),
        CardId::PettingZoo => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::SheepAndBoarPairsWithAllAnimals,
        }),
        CardId::CloisterDweller => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::UniformFarmColumns,
        }),
        CardId::Rake => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::FieldMinimum {
                ordinary_minimum: 5,
                conflicting_cards: [
                    CardId::RidingPlough,
                    CardId::TurnwrestPlow,
                    CardId::MoldboardPlough,
                    CardId::Harrow,
                    CardId::Punner,
                    CardId::SwingPlough,
                    CardId::CrookedPlough,
                    CardId::Yoke,
                    CardId::StumpJumpPlow,
                    CardId::SteelPlow,
                    CardId::GroundPickaxePlow,
                    CardId::ThreshingMachinePlow,
                ],
                conflicting_minimum: 6,
                points: 2,
            },
        }),
        CardId::WoodenPath | CardId::ClayPath | CardId::PavedRoad => {
            let rank = match id {
                CardId::WoodenPath => 1,
                CardId::ClayPath => 2,
                CardId::PavedRoad => 3,
                _ => unreachable!("matched road"),
            };
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::HighestRankedRoad { rank, points: 2 },
            });
        }
        CardId::TreesForTheCitizens => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::PrintedResourceImprovementPairs { resource: Wood },
        }),
        CardId::Sofa => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::RoomCountMaximums {
                thresholds: [(2, 4), (3, 2)],
            },
        }),
        CardId::WoodenStrongbox => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::RoomCountThresholds {
                thresholds: [(5, 2), (6, 4)],
            },
        }),
        CardId::Hayloft => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::StableCountThresholds {
                thresholds: [(3, 1), (4, 2)],
            },
        }),
        CardId::Brabant => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::NegativeAnimalCategoryBonus {
                minimum: 2,
                points: 5,
            },
        }),
        CardId::AppleGarden => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::MissingCropBonus { points: 2 },
        }),
        CardId::Horse => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::MissingAnimalTypeBonus { points: 2 },
        }),
        CardId::Mansion => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::StoneRoomBonus {
                points_per_room: 2,
                suppressed_by: None,
            },
        }),
        CardId::YeomanFarmer => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::IgnoreNegativeCategoriesExceptUnusedAndBegging,
        }),
        CardId::EstateManager => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::MostOfEveryAnimal {
                points_by_player_count: [2, 3, 4],
            },
        }),
        CardId::Tutor => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::OccupationsPlayedAfterThis { points_per_card: 1 },
        }),
        CardId::WoodenHutBuilder => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::WoodRoomBonus { points_per_room: 1 },
        }),
        CardId::LordOfTheManor => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::MaximumStandardCategories {
                points_per_category: 1,
            },
        }),
        CardId::Minimalist => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::ImprovementCountPoints {
                points_by_count: [9, 6, 4, 2],
            },
        }),
        CardId::Braggart => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::ImprovementCountThresholds {
                thresholds: [(5, 1), (6, 3), (7, 5), (8, 7), (9, 9)],
            },
        }),
        CardId::OrganicFarmer => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::OccupiedPasturesWithSpareCapacity {
                minimum_spare_capacity: 3,
                points_per_pasture: 1,
            },
        }),
        CardId::SchnapsDistillery => {
            d.conversions
                .push(recipe(Vegetable, 4, Target::HarvestFeeding, Some(1)));
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::InventoryThresholdRange {
                    good: Vegetable,
                    first: 5,
                    last: 6,
                    points_per_threshold: 1,
                },
            });
        }
        CardId::Brewery => {
            d.conversions
                .push(recipe(Grain, 3, Target::HarvestFeeding, Some(1)));
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::InventoryThresholdRange {
                    good: Grain,
                    first: 9,
                    last: 9,
                    points_per_threshold: 1,
                },
            });
        }
        CardId::ChiefDaughter => {
            let mut ability = granted_action_ability(
                Target::CardPlay,
                Boundary::After,
                Selector::OtherPlayerCardPlay {
                    card: CardId::Chief,
                },
                Condition::Always,
                GrantedAction::PlayHandCard {
                    card: id,
                    occupation_food_cost: 0,
                },
            );
            ability.duration = Duration::WhileInHand;
            d.abilities.push(ability);
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::HouseMaterialBonus { clay: 1, stone: 3 },
            });
        }
        CardId::Chief => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::StoneRoomBonus {
                points_per_room: 1,
                suppressed_by: None,
            },
        }),
        CardId::Reeve => d.modifiers.push(Modifier::EndScoreProvider {
            rule: EndScoreProviderRule::Most {
                category: EndScoreComparison::Occupations,
                points: 3,
            },
        }),
        CardId::VillageElder => d.modifiers.push(Modifier::EndScoreProvider {
            rule: EndScoreProviderRule::Most {
                category: EndScoreComparison::Improvements,
                points: 3,
            },
        }),
        CardId::Constable => d.modifiers.push(Modifier::EndScoreProvider {
            rule: EndScoreProviderRule::NoNegativeCategories { points: 5 },
        }),
        CardId::HouseSteward => d.modifiers.push(Modifier::EndScoreProvider {
            rule: EndScoreProviderRule::Most {
                category: EndScoreComparison::Rooms,
                points: 3,
            },
        }),
        CardId::Ratcatcher => d.modifiers.push(Modifier::OtherPlayerWorkerRestriction {
            rule: crate::worker_availability::WorkerRestrictionRule {
                rounds: &[10, 12],
                worker: 2,
            },
        }),
        CardId::WoodenShoes => {
            let mut reveal = ability(Target::ActionUse, Selector::Owner, vec![]);
            reveal.trigger.boundary = Boundary::After;
            reveal.execution = Execution::Optional;
            reveal.effect = AbilityEffect::RevealNextRoundForOwner;
            d.abilities.push(reveal);
        }
        CardId::Chamberlain => {
            d.modifiers
                .push(Modifier::EarlyRoundActions { first_round: 11 });
            let mut reveal = ability(Target::RoundStartPhase, Selector::Owner, vec![]);
            reveal.trigger.boundary = Boundary::End;
            reveal.effect = AbilityEffect::RevealFutureRoundActions;
            d.abilities.push(reveal);
        }
        CardId::Hobbyist | CardId::Ringmaster | CardId::StoneTrader => {
            let (selectors, target) = match id {
                CardId::Hobbyist => (vec![Selector::OtherPlayerOccupationPlay], Target::CardPlay),
                CardId::Ringmaster => (
                    vec![
                        Selector::OwnerActionSpace {
                            space: "traveling_players",
                        },
                        Selector::OwnerActionBranch {
                            space: "p5_build_room_or_traveling_players",
                            branch: ActionBranch::TravelingPlayers,
                        },
                    ],
                    Target::ActionUse,
                ),
                _ => (
                    vec![Selector::OwnerTakeFromAction { good: Stone }],
                    Target::GoodsTake,
                ),
            };
            for selector in selectors {
                let mut a = ability(target, selector, vec![]);
                a.execution = Execution::Optional;
                let paid = |payment, opportunity, required_printed_resource| {
                    GrantedAction::AfterPayingSupply {
                        payment,
                        action: Box::new(GrantedAction::PlayImprovement {
                            opportunity,
                            required_printed_resource,
                        }),
                    }
                };
                a.effect = match id {
                    CardId::Hobbyist => AbilityEffect::ChooseGrantAction {
                        actions: vec![
                            paid(goods(&[(Food, 1)]), ImprovementOpportunity::Minor, None),
                            paid(
                                goods(&[(Food, 2)]),
                                ImprovementOpportunity::Major { major_food_cost: 0 },
                                None,
                            ),
                        ],
                    },
                    CardId::Ringmaster => AbilityEffect::ChooseGrantAction {
                        actions: vec![
                            GrantedAction::PlayImprovement {
                                opportunity: ImprovementOpportunity::Minor,
                                required_printed_resource: None,
                            },
                            paid(
                                goods(&[(Grain, 1)]),
                                ImprovementOpportunity::Major { major_food_cost: 0 },
                                None,
                            ),
                        ],
                    },
                    _ => AbilityEffect::GrantAction {
                        action: paid(
                            goods(&[(Food, 1)]),
                            ImprovementOpportunity::MajorOrMinor { major_food_cost: 0 },
                            Some(Stone),
                        ),
                    },
                };
                if id == CardId::StoneTrader {
                    a.condition = Condition::ActualTakenAtLeast {
                        good: Stone,
                        amount: 1,
                    };
                }
                d.abilities.push(a);
            }
        }
        CardId::Stonepiler => d.modifiers.push(Modifier::WoodStoneConstructionPayment),
        CardId::Understudy => d.modifiers.push(Modifier::SecondFamilyOnOwnSpace),
        CardId::Diplomat => d.modifiers.push(Modifier::FinalRoundForeignFamilyAccess),
        CardId::Companion => d.modifiers.push(Modifier::CompanionAccess),
        CardId::FreedomFighter => d
            .modifiers
            .push(Modifier::OccupiedOtherSpacesUntilNextHarvest),
        CardId::Helper => d.modifiers.push(Modifier::OccupiedActionSpaces {
            spaces: &[
                "build_rooms_or_stables",
                "p5_build_room_or_traveling_players",
                "major_or_minor",
                "renovate_then_improvement",
                "renovate_then_fences",
            ],
            minimum_round: 1,
        }),
        CardId::Lawyer => d.modifiers.push(Modifier::OccupiedRoundSpace { round: 13 }),
        CardId::LoveMessenger => d
            .modifiers
            .push(Modifier::FirstPersonFamilyGrowthReservation),
        CardId::Keys => d.modifiers.push(Modifier::OccupiedActionSpaces {
            spaces: &["build_rooms_or_stables"],
            minimum_round: 1,
        }),
        CardId::HeadOfTheFamily => d.modifiers.push(Modifier::OccupiedActionSpaces {
            spaces: &[
                "build_rooms_or_stables",
                "p5_build_room_or_traveling_players",
                "family_growth_then_minor",
                "family_growth_without_room",
                "p5_occupation_or_family_growth",
            ],
            minimum_round: 1,
        }),
        CardId::SleepingCorner => {
            d.modifiers.push(Modifier::OccupiedActionSpaces {
                spaces: &["family_growth_then_minor", "family_growth_without_room"],
                minimum_round: 1,
            });
            d.modifiers.push(Modifier::OccupiedActionSpaces {
                spaces: &["p5_occupation_or_family_growth"],
                minimum_round: 5,
            });
        }
        CardId::OpinionLeader => {
            let mut a = ability(Target::RoundStartPhase, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::End;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::ClaimActionSpace;
            d.abilities.push(a);
        }
        CardId::Taster => {
            let mut a = ability(Target::Round, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::TakeFirstWorkTurn { fee: 1 };
            d.abilities.push(a);
        }
        CardId::Acrobat | CardId::Countryman | CardId::PondWatchman => {
            d.modifiers.push(Modifier::EndWorkMovement {
                rule: crate::work_movements::movement_rule(id).expect("movement card"),
            })
        }
        CardId::Lasso => d.modifiers.push(Modifier::PersonPlacementPair {
            required_spaces: &["sheep", "wild_boar", "cattle"],
        }),
        CardId::MilitaryLeader => {
            d.modifiers.extend([
                Modifier::OwnerPeopleRestriction { rounds: &[13, 14] },
                Modifier::SkipFullHarvestRounds { rounds: &[13, 14] },
                Modifier::EndScore {
                    rule: EndScoreRule::Fixed { points: 13 },
                },
            ]);
        }
        CardId::HolidayHouse => d
            .modifiers
            .push(Modifier::OwnerPeopleRestriction { rounds: &[14] }),
        CardId::FieldWarden => d.modifiers.push(Modifier::OccupiedActionSpaces {
            spaces: &["vegetable", "plow_field", "plow_and_sow"],
            minimum_round: 1,
        }),
        CardId::Bible => d.modifiers.push(Modifier::BibleFeedingDiscount),
        CardId::HungerWall => d.modifiers.push(Modifier::StoredResourceEndBonus {
            good: Clay,
            resources_per_point: 2,
        }),
        CardId::Chapel => {
            d.modifiers.push(Modifier::AdditionalActionSpace {
                rule: crate::action_spaces::AdditionalActionSpaceRule {
                    id: crate::action_spaces::CHAPEL_SPACE,
                    name: crate::action_spaces::CHAPEL_SPACE,
                    reward: crate::action_spaces::AdditionalActionSpaceReward::ReturnBegging,
                    other_player_food_fee: 0,
                },
            });
            d.modifiers.push(Modifier::StoredResourceEndBonus {
                good: Stone,
                resources_per_point: 1,
            });
        }
        CardId::ClayDigger => d.modifiers.push(Modifier::AdditionalActionSpace {
            rule: crate::action_spaces::AdditionalActionSpaceRule {
                id: crate::action_spaces::CLAY_DIGGER_SPACE,
                name: crate::action_spaces::CLAY_DIGGER_SPACE,
                reward: crate::action_spaces::AdditionalActionSpaceReward::Accumulate {
                    good: Clay,
                    amount: 1,
                    initial_amount: 3,
                },
                other_player_food_fee: 3,
            },
        }),
        CardId::Waltzer => d.modifiers.push(Modifier::SameBoardPersonPair),
        CardId::Suffragette => d
            .modifiers
            .push(Modifier::FirstTurnDifferentBoardPair { food_cost: 2 }),
        CardId::FamilySingers => d.modifiers.push(Modifier::CardWorkerPlacement {
            points: 1,
            food_cost: None,
        }),
        CardId::Neutrality => {}
        CardId::CoffeeHouse => d.modifiers.push(Modifier::AdditionalActionSpace {
            rule: crate::action_spaces::AdditionalActionSpaceRule {
                id: crate::action_spaces::COFFEE_HOUSE_SPACE,
                name: crate::action_spaces::COFFEE_HOUSE_SPACE,
                reward: crate::action_spaces::AdditionalActionSpaceReward::ReceiveForUserAndOwner {
                    good: Food,
                    amount: 1,
                },
                other_player_food_fee: 0,
            },
        }),
        CardId::Spielefest => d.modifiers.push(Modifier::AdditionalActionSpace {
            rule: crate::action_spaces::AdditionalActionSpaceRule {
                id: crate::action_spaces::SPIELEFEST_SPACE,
                name: crate::action_spaces::SPIELEFEST_SPACE,
                reward: crate::action_spaces::AdditionalActionSpaceReward::BonusPoints {
                    points: 2,
                },
                other_player_food_fee: 1,
            },
        }),
        CardId::NightWatch => {
            d.prerequisite = Prerequisite::AtMostOccupations { maximum: 1 };
            d.modifiers.push(Modifier::AdditionalActionSpace {
                rule: crate::action_spaces::AdditionalActionSpaceRule {
                    id: crate::action_spaces::NIGHT_WATCH_SPACE,
                    name: crate::action_spaces::NIGHT_WATCH_SPACE,
                    reward:
                        crate::action_spaces::AdditionalActionSpaceReward::AccumulateWithSupplyFee {
                            good: Grain,
                            amount: 1,
                            food_fee: 2,
                        },
                    other_player_food_fee: 0,
                },
            });
        }
        CardId::BobbinTable => d.modifiers.push(Modifier::AdditionalActionSpace {
            rule: crate::action_spaces::AdditionalActionSpaceRule {
                id: crate::action_spaces::BOBBIN_TABLE_SPACE,
                name: "Bobbin Table",
                reward:
                    crate::action_spaces::AdditionalActionSpaceReward::OccupiedAccessUntilHarvest,
                other_player_food_fee: 0,
            },
        }),
        CardId::EducationalBuilding => d.modifiers.push(Modifier::AdditionalActionSpace {
            rule: crate::action_spaces::AdditionalActionSpaceRule {
                id: crate::action_spaces::EDUCATIONAL_BUILDING_SPACE,
                name: "Educational Building",
                reward:
                    crate::action_spaces::AdditionalActionSpaceReward::ScheduleAlternatingMaterials,
                other_player_food_fee: 0,
            },
        }),
        CardId::Tavern => d.modifiers.push(Modifier::AdditionalActionSpace {
            rule: crate::action_spaces::AdditionalActionSpaceRule {
                id: crate::action_spaces::TAVERN_SPACE,
                name: crate::action_spaces::TAVERN_SPACE,
                reward: crate::action_spaces::AdditionalActionSpaceReward::Receive {
                    good: Food,
                    amount: 3,
                    owner_bonus_points: Some(2),
                },
                other_player_food_fee: 0,
            },
        }),
        CardId::ChurchWarden => d.modifiers.push(Modifier::EndScoreProvider {
            rule: EndScoreProviderRule::WorkedPeople {
                minimum: 5,
                points: 3,
            },
        }),
        CardId::ClayDeposit => d.modifiers.push(Modifier::AdditionalActionSpace {
            rule: crate::action_spaces::AdditionalActionSpaceRule {
                id: crate::action_spaces::CLAY_DEPOSIT_SPACE,
                name: crate::action_spaces::CLAY_DEPOSIT_SPACE,
                reward: crate::action_spaces::AdditionalActionSpaceReward::Receive {
                    good: Clay,
                    amount: 5,
                    owner_bonus_points: Some(2),
                },
                other_player_food_fee: 1,
            },
        }),
        CardId::Sycophant => {
            d.modifiers.push(Modifier::ActionSpaceFoodFee {
                space: "grain_seeds",
                amount: 1,
            });
            d.abilities.push(ability(
                Target::ActionUse,
                Selector::AnyPlayerActionSpace {
                    space: "grain_seeds",
                },
                vec![gain(Food, 1)],
            ));
        }
        CardId::CornProfiteer => {
            let mut a = ability(Target::Game, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::During;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::OfferGrainSale;
            d.abilities.push(a);
        }
        CardId::GermanByChoice => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::RectangularFieldsAndPastures,
        }),
        CardId::Tinkerer => d.modifiers.push(Modifier::AdditionalActionSpace {
            rule: crate::action_spaces::AdditionalActionSpaceRule {
                id: crate::action_spaces::TINKERER_SPACE,
                name: crate::action_spaces::TINKERER_SPACE,
                reward: crate::action_spaces::AdditionalActionSpaceReward::ReceiveBundle {
                    goods: &[(Stone, 1), (Reed, 1), (Clay, 1), (Wood, 1)],
                },
                other_player_food_fee: 0,
            },
        }),
        CardId::MasterForester => d.modifiers.push(Modifier::AdditionalActionSpace {
            rule: crate::action_spaces::AdditionalActionSpaceRule {
                id: crate::action_spaces::MASTER_FORESTER_SPACE,
                name: crate::action_spaces::MASTER_FORESTER_SPACE,
                reward: crate::action_spaces::AdditionalActionSpaceReward::Accumulate {
                    good: Wood,
                    amount: 2,
                    initial_amount: 0,
                },
                other_player_food_fee: 2,
            },
        }),
        CardId::RidingPlough
        | CardId::TurnwrestPlow
        | CardId::MoldboardPlough
        | CardId::Harrow
        | CardId::SwingPlough
        | CardId::SteelPlow
        | CardId::CrookedPlough
        | CardId::ThreshingMachinePlow => d.modifiers.push(Modifier::PlowUpgrade {
            rule: crate::ploughs::PlowUpgradeRule {
                maximum_fields: match id {
                    CardId::SteelPlow => 4,
                    CardId::RidingPlough
                    | CardId::TurnwrestPlow
                    | CardId::SwingPlough
                    | CardId::CrookedPlough
                    | CardId::ThreshingMachinePlow => 3,
                    _ => 2,
                },
                maximum_uses: Some(
                    if matches!(
                        id,
                        CardId::RidingPlough | CardId::MoldboardPlough | CardId::SwingPlough
                    ) {
                        2
                    } else {
                        1
                    },
                ),
                allowed_spaces: if matches!(
                    id,
                    CardId::MoldboardPlough
                        | CardId::SwingPlough
                        | CardId::CrookedPlough
                        | CardId::ThreshingMachinePlow
                ) {
                    crate::ploughs::PlowSpaces::PlowField
                } else {
                    crate::ploughs::PlowSpaces::Both
                },
                other_player_food_fee: (id == CardId::Harrow).then_some(2),
            },
        }),
        CardId::TrappistBeer => {
            let mut skip = ability(Target::Harvest, Selector::Owner, vec![]);
            skip.trigger.boundary = Boundary::Start;
            skip.execution = Execution::Optional;
            skip.effect = AbilityEffect::PayThenReceive {
                cost: goods(&[(Grain, 1)]),
                gains: vec![],
            };
            d.abilities.push(skip);
        }
        CardId::SpeculoosBakery => {
            let mut trade = ability(Target::BreadBake, Selector::Owner, vec![]);
            trade.execution = Execution::Optional;
            trade.condition = Condition::ActualConvertedAtLeast {
                good: Grain,
                amount: 1,
            };
            trade.effect = AbilityEffect::PayThenReceive {
                cost: goods(&[(Grain, 1)]),
                gains: vec![],
            };
            d.abilities.push(trade);
        }
        CardId::Cockaigne => {
            d.prerequisite = Prerequisite::AtMostOccupations { maximum: 1 };
            let mut reward = ability(Target::WorkPhase, Selector::Owner, vec![]);
            reward.trigger.boundary = Boundary::Start;
            reward.execution = Execution::Optional;
            reward.limit = Limit::OncePerSource;
            reward.condition = Condition::OwnerHoldsGoods {
                goods: cockaigne_requirements(),
            };
            reward.effect = AbilityEffect::AwardPoints { points: 7 };
            d.abilities.push(reward);
        }
        CardId::WildBoarHunt => {}
        CardId::BirdTrap => {
            d.prerequisite = Prerequisite::GrainFields { minimum: 1 };
            let mut food = ability(Target::HarvestField, Selector::Owner, vec![gain(Food, 1)]);
            food.trigger.boundary = Boundary::Start;
            let mut extra = ability(Target::HarvestField, Selector::Owner, vec![]);
            extra.trigger.boundary = Boundary::End;
            extra.execution = Execution::Optional;
            extra.effect = AbilityEffect::HarvestOwnField;
            d.abilities.extend([food, extra]);
        }
        CardId::GrainReaper => {
            let mut harvest = ability(
                Target::ActionUse,
                Selector::OwnerActionSpaceAny {
                    spaces: vec!["plow_field", "plow_and_sow"],
                },
                vec![],
            );
            harvest.trigger.boundary = Boundary::Before;
            harvest.execution = Execution::Optional;
            harvest.effect = AbilityEffect::ExtraFieldHarvest;
            d.abilities.push(harvest);
        }
        CardId::Manure => {
            d.prerequisite = Prerequisite::TotalAnimals { minimum: 2 };
            let mut a = ability(Target::Round, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::End;
            a.execution = Execution::Optional;
            a.condition = Condition::RoundIn {
                rounds: vec![1, 2, 3, 5, 6, 8, 10, 12],
            };
            a.effect = AbilityEffect::ExtraFieldHarvest;
            d.abilities.push(a);
        }
        CardId::StyrianOak => {
            let mut countdown = ability(Target::RoundStartPhase, Selector::Owner, vec![]);
            countdown.trigger.boundary = Boundary::Before;
            countdown.effect = AbilityEffect::ReturnPriceMarker;
            let mut purchase = ability(Target::Game, Selector::Owner, vec![]);
            purchase.trigger.boundary = Boundary::During;
            purchase.execution = Execution::Optional;
            purchase.limit = Limit::OncePerSource;
            purchase.effect = AbilityEffect::BuyPriceMarkerStock;
            d.abilities.extend([countdown, purchase]);
        }
        CardId::Gardener => d.modifiers.push(Modifier::PreserveHarvestedVegetables),
        CardId::HarvestHelper => {
            let mut a = ability(Target::HarvestFeeding, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::HarvestOtherGrainField;
            d.abilities.push(a);
        }
        CardId::TuileriesGarden => {
            let mut seed = ability(
                Target::ActionUse,
                Selector::OwnerActionSpace {
                    space: "plow_field",
                },
                vec![],
            );
            seed.execution = Execution::Optional;
            seed.effect = AbilityEffect::ChooseReceive {
                options: [Grain, Vegetable]
                    .into_iter()
                    .map(|good| gain_option(good, GainOptionCondition::Always))
                    .collect(),
            };
            let mut sow = ability(
                Target::GoodsReceive,
                Selector::OwnerReceiptFromSource,
                vec![],
            );
            sow.effect = AbilityEffect::SowReceivedCrop;
            d.abilities.extend([seed, sow]);
        }
        CardId::Sower => {
            let mut a = ability(
                Target::GoodsReceive,
                Selector::OwnerVegetableReceiptOutsideFullHarvest,
                vec![],
            );
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::SowReceivedVegetables;
            d.abilities.push(a);
        }
        CardId::MarketWoman => d.abilities.push(ability(
            Target::GoodsReceive,
            Selector::OwnerVegetableReceiptFromActionOrMinor,
            vec![gain(Grain, 2)],
        )),
        CardId::PilgrimageSite => d.modifiers.push(Modifier::AdditionalActionSpace {
            rule: crate::action_spaces::AdditionalActionSpaceRule {
                id: crate::action_spaces::PILGRIMAGE_SITE_SPACE,
                name: "Pilgrimage Site",
                reward: crate::action_spaces::AdditionalActionSpaceReward::PayForGoodsAndPoints {
                    payment: (Grain, 1),
                    reward: &[(Vegetable, 1), (Stone, 1)],
                    points: 1,
                },
                other_player_food_fee: 0,
            },
        }),
        CardId::MaterneJam => {
            let mut discard = ability(Target::Harvest, Selector::Owner, vec![]);
            discard.trigger.boundary = Boundary::Start;
            discard.execution = Execution::Optional;
            discard.limit = Limit::OncePerFullHarvest;
            discard.effect = AbilityEffect::DiscardMinorForBuildingMaterial;
            d.abilities.push(discard);
        }
        CardId::MarlyMachine => {
            let mut food = ability(
                Target::GoodsReceive,
                Selector::AnyPlayer,
                vec![gain(Food, 1)],
            );
            food.condition = Condition::FoodReceivedFromWellAtRoundStart;
            food.limit = Limit::OncePerRound;
            d.abilities.push(food);
        }
        CardId::MarketFountain => {
            let mut schedule = schedule_ability(
                Target::WorkPhase,
                Selector::Owner,
                Condition::Always,
                goods(&[(Food, 1)]),
                ScheduleRounds::Next { count: 6 },
                ScheduleRepeat::PerTrigger,
            );
            schedule.trigger.boundary = Boundary::Start;
            schedule.limit = Limit::OncePerSource;
            d.abilities.push(schedule);
        }
        CardId::NoPotato => d
            .modifiers
            .push(Modifier::VegetableFoodReductionUntilGameEnd),
        CardId::NoSonOfMan => {
            let mut placement = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            placement.execution = Execution::Optional;
            placement.effect = AbilityEffect::ChooseAdditionalPlacement;
            d.abilities.push(placement);
        }
        CardId::CatTongue => d.abilities.push(granted_action_ability(
            Target::FamilyGrowth,
            Boundary::After,
            Selector::Owner,
            Condition::SuccessfulFamilyGrowthAction,
            GrantedAction::PlaceFishingGuest,
        )),
        CardId::Clapper => {
            let mut use_bonus =
                ability(Target::ActionUse, Selector::OwnerFamilyGrowthSpace, vec![]);
            use_bonus.effect = AbilityEffect::AddPlantedCropBonus {
                crops: vec![
                    crate::farm::Crop::Grain,
                    crate::farm::Crop::Wood,
                    crate::farm::Crop::Food,
                ],
                amount: 1,
            };
            use_bonus.limit = Limit::OncePerWorkTurn;
            let mut play_bonus = use_bonus.clone();
            play_bonus.trigger.target = Target::CardPlay;
            play_bonus.selector = Selector::OwnerSourcePlay;
            play_bonus.condition = Condition::OwnerUsedFamilyGrowthSpaceThisRound;
            d.abilities.extend([use_bonus, play_bonus]);
        }
        CardId::Smallholder => d.modifiers.extend([
            Modifier::SmallPastureCapacity {
                ordinary_capacity: 2,
                extra_capacity: 1,
            },
            Modifier::FewOwnedFieldsSowBonus {
                maximum_fields: 2,
                extra_crops: 1,
            },
        ]),
        CardId::Ditch => d.modifiers.push(Modifier::VegetableFieldGaps),
        CardId::Vineyard => d.modifiers.push(Modifier::CardCropField {
            crop: crate::farm::Crop::Food,
            slots: 3,
        }),
        CardId::Forester => d.modifiers.push(Modifier::CardCropField {
            crop: crate::farm::Crop::Wood,
            slots: 3,
        }),
        CardId::LiquidManure => d.modifiers.push(Modifier::ExtraCropOnSow { amount: 1 }),
        CardId::WoodSaw => {
            let mut build = ability(Target::Game, Selector::Owner, vec![]);
            build.trigger.boundary = Boundary::During;
            build.execution = Execution::Optional;
            build.effect = AbilityEffect::WoodSawBuildRooms;
            d.abilities.push(build);
        }
        CardId::RockPyramid => {
            let mut plow = ability(Target::RoomBuild, Selector::Owner, vec![]);
            plow.execution = Execution::Optional;
            plow.effect = AbilityEffect::RockPyramidPlow;
            d.abilities.push(plow);
        }
        CardId::GroundPickaxePlow => {
            d.modifiers.push(Modifier::PloughIdentity);
            for target in [Target::FieldPlow, Target::ActionUse] {
                let mut plow = ability(target, Selector::Owner, vec![]);
                plow.execution = Execution::Optional;
                plow.limit = Limit::OncePerSource;
                plow.effect = AbilityEffect::GroundPickaxePlow;
                d.abilities.push(plow);
            }
        }
        CardId::IrrigationCanal => {
            let mut irrigate = ability(Target::FieldPlow, Selector::Owner, vec![]);
            irrigate.condition = Condition::ActualFieldsPlowedAtLeast { amount: 1 };
            irrigate.execution = Execution::Optional;
            irrigate.effect = AbilityEffect::Irrigate;
            d.abilities.push(irrigate);
        }
        CardId::SharedWall => d.modifiers.push(Modifier::HouseBoundaryForPastures),
        CardId::Scythe => d.modifiers.push(Modifier::ResowExistingCrops),
        CardId::Bathroom => {
            for crop in [Grain, Vegetable] {
                let mut store = ability(Target::GoodsConvert, Selector::Owner, vec![]);
                store.execution = Execution::Optional;
                store.effect = AbilityEffect::StoreConvertedCrop { crop };
                d.abilities.push(store);
            }
            let mut sow = ability(Target::CropSow, Selector::Owner, vec![]);
            sow.execution = Execution::Optional;
            sow.effect = AbilityEffect::ChooseCropBonus {
                rule: CropBonusRule::Bathroom,
            };
            d.abilities.push(sow);
        }
        CardId::ArtistsGarden => {
            let mut harvest = ability(Target::ReturnHome, Selector::Owner, vec![]);
            harvest.trigger.boundary = Boundary::Start;
            harvest.execution = Execution::Optional;
            harvest.effect = AbilityEffect::HarvestOneField;
            d.abilities.push(harvest);
        }
        CardId::Badger => {
            let mut movement = ability(Target::RoundStartPhase, Selector::Owner, vec![]);
            movement.trigger.boundary = Boundary::End;
            movement.effect = AbilityEffect::MoveBadgerMarker;
            d.abilities.push(movement);
        }
        CardId::WinterGarden => {
            d.modifiers.push(Modifier::RoomCropCultivation);
            let mut harvest = ability(Target::Round, Selector::Owner, vec![]);
            harvest.trigger.boundary = Boundary::End;
            harvest.condition = Condition::RoundIn {
                rounds: vec![6, 8, 10, 12],
            };
            harvest.limit = Limit::OncePerRound;
            harvest.effect = AbilityEffect::HarvestWinterRoom;
            d.abilities.push(harvest);
        }
        CardId::Remodeling => {}
        CardId::Remodeler => {
            let mut a = ability(Target::HouseRenovate, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Before;
            a.condition = Condition::OwnerHouseMaterial {
                material: HouseMaterial::Wood,
            };
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::RemodelBeforeRenovation;
            d.abilities.push(a);
        }
        CardId::BountifulHarvest => {
            for target in [Target::HarvestField, Target::HarvestBreeding] {
                let mut reward = ability(target, Selector::Owner, vec![]);
                reward.trigger.boundary = Boundary::End;
                reward.effect = AbilityEffect::StoreBountifulHarvestFood;
                d.abilities.push(reward);
            }
            let mut reward = ability(Target::CropHarvest, Selector::Owner, vec![]);
            reward.trigger.boundary = Boundary::After;
            reward.effect = AbilityEffect::StoreBountifulHarvestFood;
            d.abilities.push(reward);
        }
        CardId::CashCrop => d.modifiers.push(Modifier::GrainOrVegetableCardField),
        CardId::SeedScatterer => {
            d.modifiers.push(Modifier::CardCropField {
                crop: crate::farm::Crop::Grain,
                slots: 1,
            });
            d.abilities.push(granted_action_ability(
                Target::HarvestField,
                Boundary::End,
                Selector::Owner,
                Condition::OwnerHarvestedGrainExactly { amount: 1 },
                GrantedAction::Sow {
                    maximum_plantings: Some(1),
                    crop: Some(crate::farm::Crop::Grain),
                },
            ));
        }
        CardId::BakingField => d.modifiers.push(Modifier::CardCropField {
            crop: crate::farm::Crop::Grain,
            slots: 1,
        }),
        CardId::Acreage => d.modifiers.push(Modifier::CardCropField {
            crop: crate::farm::Crop::Grain,
            slots: 2,
        }),
        CardId::TurnipField => d.modifiers.push(Modifier::CardCropField {
            crop: crate::farm::Crop::Vegetable,
            slots: 1,
        }),
        CardId::Copse => d.modifiers.push(Modifier::CardCropField {
            crop: crate::farm::Crop::Wood,
            slots: 2,
        }),
        CardId::Beanfield | CardId::VegetableGarden | CardId::EndiveField => {
            d.modifiers.push(Modifier::CardCropField {
                crop: crate::farm::Crop::Vegetable,
                slots: 1,
            })
        }
        CardId::LettucePatch => d.modifiers.push(Modifier::CardCropField {
            crop: crate::farm::Crop::Vegetable,
            slots: 1,
        }),
        CardId::Fieldsman => {
            // The modifier forecasts the final quote; placement resolves after payment.
            d.modifiers.push(Modifier::FewFieldsSowBonus);
            let mut bonus = ability(Target::CropSow, Selector::Owner, vec![]);
            bonus.effect = AbilityEffect::AddSownCropBonus;
            d.abilities.push(bonus);
        }
        CardId::HorseBarn => d.modifiers.push(Modifier::StableAdjacentSowBonus),
        CardId::SeasonalPlants => {
            let mut bonus = ability(Target::CropSow, Selector::Owner, vec![]);
            bonus.condition = Condition::RoundIn {
                rounds: vec![2, 4, 6, 8, 10, 12, 14],
            };
            bonus.effect = AbilityEffect::ChooseCropBonus {
                rule: CropBonusRule::NewlySown,
            };
            d.abilities.push(bonus);
        }
        CardId::Rainmaker => {
            let mut bonus = ability(Target::CardPlay, Selector::OwnerImprovementPlay, vec![]);
            bonus.execution = Execution::Optional;
            bonus.effect = AbilityEffect::ChooseCropBonus {
                rule: CropBonusRule::OnePlantedStack,
            };
            d.abilities.push(bonus);
        }
        CardId::Dunghill => {
            let mut bonus = ability(Target::HarvestField, Selector::Owner, vec![]);
            bonus.trigger.boundary = Boundary::Start;
            bonus.execution = Execution::Optional;
            bonus.effect = AbilityEffect::ChooseCropBonus {
                rule: CropBonusRule::PlantedByAnimalSpecies,
            };
            d.abilities.push(bonus);
        }
        CardId::PlanterBox => d.modifiers.push(Modifier::RoomAdjacentSowBonus),
        CardId::PotatoDibber => d
            .modifiers
            .push(Modifier::ExtraVegetableOnSow { amount: 1 }),
        CardId::Inventor => d.modifiers.push(Modifier::ChooseResourceReduction {
            eligibility: ResourceReductionEligibility::PrintedResourceTotal { minimum: 4 },
            amount: 1,
            house_materials: None,
        }),
        CardId::Manufacturer => {
            let workshops = &[
                CardId::Joinery,
                CardId::Pottery,
                CardId::BasketmakersWorkshop,
            ];
            let house_materials = Some(&[HouseMaterial::Clay, HouseMaterial::Stone][..]);
            d.modifiers.push(Modifier::MinorImprovementPermission {
                cards: workshops,
                house_materials,
            });
            d.modifiers.push(Modifier::ChooseResourceReduction {
                eligibility: ResourceReductionEligibility::Cards { cards: workshops },
                amount: 2,
                house_materials,
            });
        }
        CardId::SixthSenseAcademy => {
            d.modifiers.push(Modifier::ProtectSoleFoodInputs);
            let mut replenish = ability(Target::ReturnHome, Selector::Owner, vec![]);
            replenish.trigger.boundary = Boundary::End;
            replenish.effect = AbilityEffect::ReceiveMissingFarmGood;
            d.abilities.push(replenish);
        }
        CardId::Archway => d.modifiers.push(Modifier::AdditionalActionSpace {
            rule: crate::action_spaces::AdditionalActionSpaceRule {
                id: crate::action_spaces::ARCHWAY_SPACE,
                name: crate::action_spaces::ARCHWAY_SPACE,
                reward: crate::action_spaces::AdditionalActionSpaceReward::Receive {
                    good: Food,
                    amount: 1,
                    owner_bonus_points: None,
                },
                other_player_food_fee: 0,
            },
        }),
        CardId::RiverPort => {
            let mut a = ability(Target::WorkPhase, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerRound;
            a.effect = AbilityEffect::BuyLargestActionSpaceGood;
            d.abilities.push(a);
        }
        CardId::Docker => {
            let mut a = receive_choice_ability(
                Target::WorkPhase,
                Selector::Owner,
                [Stone, Reed, Wood, Clay]
                    .into_iter()
                    .map(|good| gain_option(good, GainOptionCondition::Always))
                    .collect(),
            );
            a.trigger.boundary = Boundary::Start;
            a.limit = Limit::OncePerRound;
            d.abilities.push(a);
        }
        CardId::FoieGras => d.modifiers.push(Modifier::FoieGrasPairedActions),
        CardId::HoveringStone => {
            d.play_disposition = PlayDisposition::PassLeftAfterUse;
            d.abilities.push(ability(
                Target::ActionUse,
                Selector::Owner,
                vec![gain(Stone, 1)],
            ));
        }
        CardId::WinterDeadwood | CardId::SundaySchool => {
            d.play_disposition = PlayDisposition::PassLeft
        }
        CardId::ParkCemetery => {
            let mut discard = ability(Target::Game, Selector::Owner, vec![]);
            discard.trigger.boundary = Boundary::During;
            discard.execution = Execution::Optional;
            discard.effect = AbilityEffect::GrantAction {
                action: GrantedAction::PlowAfterParkCemetery,
            };
            d.abilities.push(discard);
        }
        CardId::Heatwave => {
            d.play_disposition = PlayDisposition::PassLeft;
            d.prerequisite = Prerequisite::HouseMaterialAtLeast {
                material: HouseMaterial::Clay,
            };
        }
        CardId::March => {
            let mut a = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::ChooseGrantAction {
                actions: [(Sheep, Boar), (Sheep, Cattle), (Boar, Cattle)]
                    .into_iter()
                    .map(|(first, second)| GrantedAction::PlowExactly {
                        fields: 2,
                        cost: goods(&[(first, 1), (second, 1)]),
                    })
                    .collect(),
            };
            d.abilities.push(a);
        }
        CardId::WateringCan => {
            d.play_disposition = PlayDisposition::PassLeft;
            let mut water = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            water.effect = AbilityEffect::AddPlantedCropBonus {
                crops: vec![crate::farm::Crop::Grain, crate::farm::Crop::Vegetable],
                amount: 1,
            };
            d.abilities.push(water);
        }
        CardId::Saxophone => {
            d.play_disposition = PlayDisposition::PassLeft;
            let mut placement = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            placement.effect = AbilityEffect::PlaceSaxophoneFamily;
            d.abilities.push(placement);
        }
        CardId::SmokingMantlepiece => {
            d.modifiers.push(Modifier::NoRenovation);
            let mut points = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            points.effect = AbilityEffect::AwardPointsForRemainingRounds;
            d.abilities.push(points);
        }
        CardId::Honeymoon => d.modifiers.push(Modifier::KeepFamilyHome {
            round: 14,
            minimum: 2,
        }),
        CardId::Kindling => {
            let hearths = &[
                CardId::Fireplace2,
                CardId::Fireplace3,
                CardId::CookingHearth4,
                CardId::CookingHearth5,
            ];
            d.modifiers.push(Modifier::MinorImprovementPermission {
                cards: hearths,
                house_materials: None,
            });
            d.modifiers.push(Modifier::CostReduction {
                rule: CostReduction {
                    scope: CostReductionScope::Improvements { cards: hearths },
                    good: Clay,
                    amount: 1,
                },
            });
        }
        CardId::GrainMillOven => d.modifiers.push(Modifier::MinorImprovementPermission {
            cards: &[CardId::ClayOven, CardId::StoneOven],
            house_materials: None,
        }),
        CardId::BakingTray => {
            d.modifiers.push(Modifier::MinorImprovementPermission {
                cards: &[CardId::ClayOven, CardId::StoneOven],
                house_materials: None,
            });
            d.modifiers.push(Modifier::ChooseResourceReduction {
                eligibility: ResourceReductionEligibility::Cards {
                    cards: &[CardId::ClayOven, CardId::StoneOven, CardId::WoodFiredOven],
                },
                amount: 1,
                house_materials: None,
            });
        }
        CardId::HouseGoat => {
            d.modifiers.push(Modifier::HouseAnimalPen {
                rule: HouseAnimalPenRule::NoAnimals,
            });
            let mut a = ability(Target::HarvestFeeding, Selector::Owner, vec![gain(Food, 1)]);
            a.trigger.boundary = Boundary::During;
            d.abilities.push(a);
        }
        CardId::AnimalTamer => d.modifiers.push(Modifier::HouseAnimalPen {
            rule: HouseAnimalPenRule::OnePerRoom,
        }),
        CardId::KidsCorner => d.modifiers.push(Modifier::HouseAnimalPen {
            rule: HouseAnimalPenRule::OneExtra,
        }),
        CardId::ForestPasture => d.modifiers.push(Modifier::CardAnimalPen {
            rule: CardAnimalPenRule::SingleSpecies {
                animal: Animal::Boar,
                capacity: u32::MAX,
            },
        }),
        CardId::WoodBuyer | CardId::ReedBuyer | CardId::StoneBuyer => {
            let mut purchase = ability(Target::GoodsReceive, Selector::OtherPlayer, vec![]);
            purchase.trigger.boundary = Boundary::Before;
            purchase.execution = Execution::Optional;
            let (good, first_in_round, supply_food) = match id {
                CardId::WoodBuyer => (Wood, false, 0),
                CardId::ReedBuyer => (Reed, true, 1),
                _ => (Stone, true, 1),
            };
            purchase.effect = AbilityEffect::BuyActionGood {
                terms: crate::action_purchases::ActionPurchaseTerms {
                    good,
                    first_in_round,
                    supply_food,
                },
            };
            if id == CardId::WoodBuyer {
                purchase.limit = Limit::OncePerWorkTurn;
            }
            d.abilities.push(purchase.clone());
            if id != CardId::WoodBuyer {
                let mut deferred_take = purchase.clone();
                deferred_take.trigger.target = Target::GoodsTake;
                deferred_take.trigger.boundary = Boundary::After;
                d.abilities.push(deferred_take);
            }
        }
        CardId::Anatomist | CardId::Returnee | CardId::GoldWeigher => {}
        CardId::ShepherdWithFlock => {
            use crate::action_spaces::{
                AdditionalActionSpaceReward, AdditionalActionSpaceRule, SHEPHERD_FLOCK_SPACE,
            };

            d.modifiers.push(Modifier::AdditionalActionSpace {
                rule: AdditionalActionSpaceRule {
                    id: SHEPHERD_FLOCK_SPACE,
                    name: "Shepherd with Flock",
                    reward: AdditionalActionSpaceReward::DuplicateAnimalsUpToUnusedFarm {
                        animal: Sheep,
                    },
                    other_player_food_fee: 0,
                },
            });
        }
        CardId::ChansonSinger => {
            let mut reward = ability(
                Target::GoodsReceive,
                Selector::OwnerActionSpaceAny {
                    spaces: vec!["traveling_players", "p5_build_room_or_traveling_players"],
                },
                vec![],
            );
            reward.trigger.boundary = Boundary::Before;
            reward.execution = Execution::Optional;
            reward.effect = AbilityEffect::RetainTravelingFoodForMaterials;
            d.abilities.push(reward);
        }
        CardId::CafeSinger => {
            for space in ["traveling_players", "p5_build_room_or_traveling_players"] {
                let mut trade = ability(
                    Target::ActionUse,
                    Selector::OwnerActionBranch {
                        space,
                        branch: ActionBranch::TravelingPlayers,
                    },
                    vec![],
                );
                trade.execution = Execution::Optional;
                trade.effect = AbilityEffect::ChooseConversion {
                    options: [(Sheep, 1), (Cattle, 2)]
                        .map(|(animal, count)| GoodsExchange {
                            input: goods(&[(animal, 1)]),
                            output: goods(&[(Vegetable, count)]),
                        })
                        .to_vec(),
                };
                d.abilities.push(trade);
            }
        }
        CardId::FlemishPatriot => {
            let mut reward = ability(Target::ActionUse, Selector::Owner, vec![gain(Food, 1)]);
            reward.condition = Condition::RoundIn {
                rounds: vec![2, 4, 6, 8, 10, 12, 14],
            };
            reward.limit = Limit::OncePerRound;
            d.abilities.push(reward);
        }
        CardId::RubenesqueWoman => {
            d.modifiers
                .push(Modifier::AdditionalFeedingFood { amount: 1 });
            let mut reward = ability(Target::ActionUse, Selector::Owner, vec![]);
            reward.effect = AbilityEffect::ExtraAccumulationOnPlacement { ordinal: 2 };
            d.abilities.push(reward);
        }
        CardId::VirtuousHero => {
            let mut give = ability(Target::Game, Selector::Owner, vec![]);
            give.trigger.boundary = Boundary::During;
            give.execution = Execution::Optional;
            give.effect = AbilityEffect::DistributeVirtuousFences;
            let mut reclaim = ability(Target::GoodsTake, Selector::OtherPlayer, vec![]);
            reclaim.execution = Execution::Optional;
            reclaim.effect = AbilityEffect::ReclaimVirtuousFence;
            d.abilities.extend([give, reclaim]);
        }
        CardId::Chaplain => {
            let mut extra = ability(Target::FamilyGrowth, Selector::OtherPlayer, vec![]);
            extra.execution = Execution::Optional;
            extra.effect = AbilityEffect::AdditionalPersonPlacement;
            d.abilities.push(extra);
        }
        CardId::SchoolDropout => {
            for (target, boundary) in [
                (Target::ActionUse, Boundary::End),
                (Target::WorkerPlace, Boundary::After),
            ] {
                let mut extra = ability(target, Selector::Owner, vec![]);
                extra.trigger.boundary = boundary;
                extra.execution = Execution::Optional;
                extra.limit = Limit::OncePerRound;
                extra.effect = AbilityEffect::AdditionalPersonPlacement;
                d.abilities.push(extra);
            }
        }
        CardId::Cosmographer => {
            for good in [Reed, Stone] {
                let mut take = ability(Target::Game, Selector::Owner, vec![]);
                take.trigger.boundary = Boundary::During;
                take.execution = Execution::Optional;
                take.effect = AbilityEffect::RemoveFromCardStock {
                    good,
                    destination: crate::stored_goods::CardStockDestination::Owner,
                    maximum: None,
                };
                d.abilities.push(take);
            }
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::CosmographyHousing,
            });
        }
        CardId::VegetableSeller => d.conversions.push(recipe(Vegetable, 2, Target::Game, None)),
        CardId::Elder => {
            let mut extra = ability(Target::ReturnHome, Selector::Owner, vec![]);
            extra.trigger.boundary = Boundary::End;
            extra.execution = Execution::Optional;
            extra.effect = AbilityEffect::ElderAction;
            d.abilities.push(extra);
        }
        CardId::FranciscanMonk => {
            let mut retire = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            retire.execution = Execution::Optional;
            retire.effect = AbilityEffect::DiscardBegging { maximum: 1 };
            let mut exchange = ability(Target::Game, Selector::Owner, vec![]);
            exchange.trigger.boundary = Boundary::During;
            exchange.execution = Execution::Optional;
            exchange.effect = AbilityEffect::ExchangeMinorForOccupation;
            d.abilities.extend([retire, exchange]);
        }
        CardId::Scribbler => {
            let action_space = Selector::OtherPlayerActionSpace {
                space: "day_laborer",
            };
            let gain_food = ability(Target::ActionUse, action_space.clone(), vec![gain(Food, 1)]);
            let mut share_food = ability(Target::ActionUse, action_space, vec![]);
            share_food.effect = AbilityEffect::ReceiveTriggerActor {
                gains: vec![gain(Food, 1)],
            };
            let mut stock = ability(Target::Round, Selector::Owner, vec![]);
            stock.trigger.boundary = Boundary::End;
            stock.effect = AbilityEffect::StoreSupplyGood {
                good: Food,
                amount: std::num::NonZeroU32::MIN,
            };
            d.abilities.extend([gain_food, share_food, stock]);
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::ScribblerStoredFood,
            });
        }
        CardId::NorthSeaFisherman => {
            let mut claim = ability(
                Target::ActionUse,
                Selector::OwnerCurrentRoundActionSpace,
                vec![],
            );
            claim.execution = Execution::Optional;
            claim.effect = AbilityEffect::ClaimFishingFood;
            let mut reward = ability(
                Target::ActionUse,
                Selector::OtherPlayerActionSpace { space: "fishing" },
                vec![],
            );
            reward.effect = AbilityEffect::ReceiveTriggerActor {
                gains: vec![gain(Food, 1)],
            };
            d.abilities.extend([claim, reward]);
        }
        CardId::FishHook => {
            let mut claim = ability(Target::ActionUse, Selector::Owner, vec![]);
            claim.execution = Execution::Optional;
            claim.effect = AbilityEffect::ClaimFishingFood;
            d.abilities.push(claim);
        }
        CardId::Cypress => {
            d.prerequisite = Prerequisite::ExactFamilyMembersUsingFamily { count: 3 }
        }
        CardId::LandscapeDesign => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::IsolatedFields,
        }),
        CardId::Contortionist => {
            for selector in [
                Selector::OwnerActionSpace {
                    space: "traveling_players",
                },
                Selector::OwnerActionBranch {
                    space: "p5_build_room_or_traveling_players",
                    branch: ActionBranch::TravelingPlayers,
                },
            ] {
                let mut draw = ability(Target::ActionUse, selector, vec![]);
                draw.effect = AbilityEffect::DrawContortionistResources;
                d.abilities.push(draw);
            }
        }
        CardId::Backpacker => {
            let mut stay = ability(Target::ReturnHome, Selector::Owner, vec![]);
            stay.trigger.boundary = Boundary::Start;
            stay.condition = Condition::RoundIn {
                rounds: vec![2, 4, 6, 8, 10, 12, 14],
            };
            stay.execution = Execution::Optional;
            stay.limit = Limit::OncePerRound;
            stay.effect = AbilityEffect::HoldBackpacker;
            d.abilities.push(stay);
        }
        CardId::Footman => {
            for (target, boundary, resume) in [
                (Target::WorkerPlace, Boundary::After, false),
                (Target::ActionUse, Boundary::End, true),
            ] {
                let mut delay = ability(target, Selector::Owner, vec![]);
                delay.trigger.boundary = boundary;
                delay.execution = Execution::Optional;
                delay.limit = if resume {
                    Limit::None
                } else {
                    Limit::OncePerRound
                };
                delay.effect = AbilityEffect::Footman { resume };
                d.abilities.push(delay);
            }
        }
        CardId::GardenersBothy => {
            let mut move_person = ability(
                Target::ActionUse,
                Selector::OwnerActionSpaceAny {
                    spaces: vec!["plow_field", "plow_and_sow"],
                },
                vec![],
            );
            move_person.execution = Execution::Optional;
            move_person.effect = AbilityEffect::MoveToBothy;
            d.abilities.push(move_person);
        }
        CardId::ChiselMaker => {
            let mut wood = ability(Target::Round, Selector::Owner, vec![]);
            wood.trigger.boundary = Boundary::Start;
            wood.effect = AbilityEffect::RewardChiselArrow;
            d.abilities.push(wood);
        }
        CardId::Altruist => {
            let mut reward = ability(Target::HouseRenovate, Selector::Owner, vec![]);
            reward.condition = Condition::HouseMaterialChanged {
                from: HouseMaterial::Stone,
                to: HouseMaterial::Wood,
            };
            reward.effect = AbilityEffect::RewardWoodenRenovation;
            d.abilities.push(reward);
        }
        CardId::AngryDuck => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::StoredFoodThresholds {
                thresholds: &[1, 2, 3, 5, 8],
            },
        }),
        CardId::FertilityShrine => {
            let mut a = ability(Target::BreedingSettlement, Selector::Owner, vec![]);
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::GrowFromHousedOffspring;
            d.abilities.push(a);
        }
        CardId::ShelterInTheField
        | CardId::MasterCarpenter
        | CardId::MeetingPost
        | CardId::Professor
        | CardId::Geode
        | CardId::Spars
        | CardId::Pitchfork => {}
        CardId::Retirement => {
            let mut food = ability(Target::Round, Selector::Owner, vec![gain(Food, 1)]);
            food.trigger.boundary = Boundary::Start;
            food.condition = Condition::NoFaceUpOccupations;
            d.abilities.push(food);
        }
        CardId::PestExterminator => {
            let mut collect = ability(Target::ActionUse, Selector::Owner, vec![]);
            collect.execution = Execution::Optional;
            collect.effect = AbilityEffect::ReturnRoundFence;
            d.abilities.push(collect);
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::ReturnedRoundFences,
            });
        }
        CardId::MarriageCounselor => {
            let mut hire = ability(Target::Round, Selector::Owner, vec![]);
            hire.trigger.boundary = Boundary::Start;
            hire.execution = Execution::Optional;
            hire.limit = Limit::OncePerRound;
            hire.effect = AbilityEffect::PayThenReceive {
                cost: goods(&[(Food, 1)]),
                gains: vec![],
            };
            d.abilities.push(hire);
        }
        CardId::MarketSquare => {
            let mut exchange = ability(Target::GoodsReceive, Selector::AnyPlayer, vec![]);
            exchange.execution = Execution::Optional;
            exchange.effect = AbilityEffect::TradeAtMarketSquare;
            d.abilities.push(exchange);
        }
        CardId::Alchemist => {
            let mut exchange = ability(Target::GoodsReceive, Selector::Owner, vec![]);
            exchange.execution = Execution::Optional;
            exchange.effect = AbilityEffect::ExchangeReceivedGood;
            d.abilities.push(exchange);
        }
        CardId::WoundedVeteran => {
            let mut food = ability(Target::Round, Selector::Owner, vec![gain(Food, 2)]);
            food.trigger.boundary = Boundary::Start;
            d.abilities.push(food);
            let mut retain = ability(Target::GoodsTake, Selector::Owner, vec![]);
            retain.trigger.boundary = Boundary::Before;
            retain.condition = Condition::FromAccumulationSpace;
            retain.effect = AbilityEffect::RetainOneAnimalOrResource;
            d.abilities.push(retain);
        }
        CardId::FishingPier => {
            let mut take = ability(
                Target::ActionUse,
                Selector::OwnerActionSpace { space: "fishing" },
                vec![],
            );
            take.execution = Execution::Optional;
            take.effect = AbilityEffect::TakeBuildingResourceFromOtherSpace;
            d.abilities.push(take);
        }
        CardId::WoodenDraisine => {
            let mut ride = ability(Target::WorkerPlace, Selector::Owner, vec![]);
            ride.trigger.boundary = Boundary::Before;
            ride.execution = Execution::Optional;
            ride.effect = AbilityEffect::DraisineRoute;
            d.abilities.push(ride);
        }
        CardId::JoyHouse => {
            for (target, effect, limit) in [
                (
                    Target::WorkPhase,
                    AbilityEffect::JoyHouseLodging,
                    Limit::OncePerRound,
                ),
                (
                    Target::ActionUse,
                    AbilityEffect::JoyHouseLowerSpace,
                    Limit::OncePerWorkTurn,
                ),
            ] {
                let mut choice = ability(target, Selector::Owner, vec![]);
                choice.trigger.boundary = Boundary::End;
                choice.execution = Execution::Optional;
                choice.effect = effect;
                choice.limit = limit;
                d.abilities.push(choice);
            }
        }
        CardId::MonasticVows => {
            let mut vow = ability(Target::WorkPhase, Selector::Owner, vec![]);
            vow.trigger.boundary = Boundary::End;
            vow.execution = Execution::Optional;
            vow.limit = Limit::OncePerRound;
            vow.effect = AbilityEffect::UndertakeMonasticVow;
            d.abilities.push(vow);
        }
        CardId::HouseBoat => {
            let mut fishing = ability(Target::ReturnHome, Selector::Owner, vec![]);
            fishing.trigger.boundary = Boundary::End;
            fishing.execution = Execution::Optional;
            fishing.limit = Limit::TimesPerSource { maximum: 2 };
            fishing.effect = AbilityEffect::HouseBoatFishing;
            d.abilities.push(fishing);
        }
        CardId::NetFisherman => {
            let mut claim = ability(Target::ReturnHome, Selector::Owner, vec![]);
            claim.trigger.boundary = Boundary::End;
            claim.execution = Execution::Optional;
            claim.effect = AbilityEffect::ClaimFishingFood;
            d.abilities.push(claim);
        }
        CardId::Corral => d.modifiers.extend([
            Modifier::FarmCellAnimalPen {
                rule: FarmCellAnimalPenRule::EmptyHouseAdjacentFields { capacity: 2 },
            },
            Modifier::EndScore {
                rule: EndScoreRule::OccupiedHouseAdjacentFields {
                    points_per_field: 1,
                },
            },
        ]),
        CardId::CowBell => d.modifiers.push(Modifier::FarmCellAnimalPen {
            rule: FarmCellAnimalPenRule::UnusedCells {
                animal: Animal::Cattle,
                capacity: 2,
                maximum: Some(4),
            },
        }),
        CardId::PrivateSchool => {
            d.cost = CardCost::ResourceAlternatives {
                options: vec![goods(&[(Wood, 3)]), goods(&[(Clay, 3)])],
            };
            d.modifiers.push(Modifier::AdditionalActionSpace {
                rule: crate::action_spaces::AdditionalActionSpaceRule {
                    id: crate::action_spaces::PRIVATE_SCHOOL_SPACE,
                    name: crate::action_spaces::PRIVATE_SCHOOL_SPACE,
                    reward: crate::action_spaces::AdditionalActionSpaceReward::PlayOccupation {
                        occupation_food_cost: 0,
                    },
                    other_player_food_fee: 1,
                },
            });
        }
        CardId::SheepHerder => d.abilities.push(granted_action_ability(
            Target::CardPlay,
            Boundary::After,
            Selector::OwnerSourcePlay,
            Condition::Always,
            GrantedAction::BuildStable {
                cost: Inventory::new(),
            },
        )),
        CardId::BelgianShepherd => d.modifiers.push(Modifier::HouseAnimalPen {
            rule: HouseAnimalPenRule::NoAnimals,
        }),
        CardId::Sheepdog => d.modifiers.extend([
            Modifier::FarmCellAnimalPen {
                rule: FarmCellAnimalPenRule::UnusedCells {
                    animal: Animal::Sheep,
                    capacity: 2,
                    maximum: None,
                },
            },
            Modifier::HouseAnimalSpecies {
                animal: Animal::Sheep,
            },
            Modifier::AdditionalFeedingFood { amount: 1 },
            Modifier::IncompatibleCard {
                card: CardId::HouseGoat,
            },
        ]),
        CardId::FriendlyPastures => d.modifiers.push(Modifier::MixTwoSpeciesInStabledPastures),
        CardId::Chameleon => d.modifiers.push(Modifier::MixSheepWithOneBoar),
        CardId::AnimalKeeper => d.modifiers.push(Modifier::MixedPastures),
        CardId::Stablemaster => d
            .modifiers
            .push(Modifier::OneUnfencedStable { capacity: 3 }),
        CardId::AnimalYard => d.modifiers.push(Modifier::CardAnimalPen {
            rule: CardAnimalPenRule::Mixed { capacity: 2 },
        }),
        CardId::WildlifeReserve => d.modifiers.push(Modifier::CardAnimalPen {
            rule: CardAnimalPenRule::SpeciesSeparated {
                capacity_per_species: 1,
            },
        }),
        CardId::DrinkingTrough => d.modifiers.push(Modifier::PastureCapacity { bonus: 2 }),
        CardId::ShepherdsPipe => d.modifiers.push(Modifier::AnimalCapacity {
            animal: Animal::Sheep,
            pasture_bonus: 2,
            unfenced_stable_capacity: 2,
        }),
        CardId::Shepherd => d.modifiers.push(Modifier::BreedingYield {
            animal: Animal::Sheep,
            minimum_parents: 4,
            offspring: 2,
        }),
        CardId::Ceramics => {
            d.modifiers.push(Modifier::MinorImprovementPermission {
                cards: &[CardId::Pottery],
                house_materials: None,
            });
            d.modifiers.push(Modifier::FreeImprovement {
                card: CardId::Pottery,
            });
        }
        CardId::WellBuilder => {
            d.modifiers.push(Modifier::MinorImprovementPermission {
                cards: &[CardId::Well],
                house_materials: None,
            });
            d.modifiers.push(Modifier::CostReduction {
                rule: CostReduction {
                    scope: CostReductionScope::Improvements {
                        cards: &[CardId::Well],
                    },
                    good: Stone,
                    amount: 2,
                },
            });
        }
        CardId::StrawThatchedHut => {
            d.prerequisite = Prerequisite::PhysicalFields { minimum: 2 };
            d.modifiers.push(Modifier::RoomBaseCost {
                rule: RoomBaseCostRule {
                    material: Some(HouseMaterial::Clay),
                    material_amount: 2,
                    wood: 0,
                    reed: 0,
                    additional: &[(Grain, 1), (Food, 1)],
                },
            });
        }
        CardId::ClayPlasterer => {
            d.modifiers.push(Modifier::RoomBaseCost {
                rule: RoomBaseCostRule {
                    material: Some(HouseMaterial::Clay),
                    material_amount: 3,
                    wood: 0,
                    reed: 2,
                    additional: &[],
                },
            });
            d.modifiers.push(Modifier::RenovationBaseCost {
                to: HouseMaterial::Clay,
                material_amount: 1,
            });
        }
        CardId::Academic | CardId::Outhouse | CardId::Bust => {}
        CardId::Cook => d.modifiers.push(Modifier::FeedAllButTwoAtOne),
        CardId::FryCook => d.modifiers.push(Modifier::FryCookFeeding),
        CardId::Axe | CardId::Carpenter | CardId::ClaySupports => {
            let rule = match id {
                CardId::Axe => RoomBaseCostRule {
                    material: Some(HouseMaterial::Wood),
                    material_amount: 2,
                    wood: 0,
                    reed: 2,
                    additional: &[],
                },
                CardId::Carpenter => RoomBaseCostRule {
                    material: None,
                    material_amount: 3,
                    wood: 0,
                    reed: 2,
                    additional: &[],
                },
                CardId::ClaySupports => RoomBaseCostRule {
                    material: Some(HouseMaterial::Clay),
                    material_amount: 2,
                    wood: 1,
                    reed: 1,
                    additional: &[],
                },
                _ => unreachable!(),
            };
            d.modifiers.push(Modifier::RoomBaseCost { rule });
        }
        CardId::BrushwoodRoof => d.modifiers.push(Modifier::ReedSubstitution {
            replacement: Wood,
            maximum: 2,
        }),
        CardId::BrushwoodCollector => d.modifiers.push(Modifier::WholeReedForWood),
        CardId::GlassesMaker => d
            .modifiers
            .push(Modifier::ExchangeRoomConstructionAndRenovation),
        CardId::FrameBuilder => d.modifiers.push(Modifier::FrameMaterialSubstitution {
            room_material: 2,
            renovation_material: 1,
            wood: 1,
        }),
        CardId::ClayRoof => {
            d.modifiers.push(Modifier::ReedSubstitution {
                replacement: Clay,
                maximum: 2,
            });
        }
        CardId::SkiInstructor => {
            let mut a = ability(Target::FamilyGrowth, Selector::OtherPlayer, vec![]);
            a.effect = AbilityEffect::CollectGrowthFood;
            d.abilities.push(a);
        }
        CardId::Conservator => d.modifiers.push(Modifier::DirectStoneRenovation),
        CardId::FarmSteward => d.modifiers.push(Modifier::NextFamilyGrowthWithoutRoom),
        CardId::WetNurse => {
            let mut a = ability(Target::HouseExtend, Selector::Owner, vec![]);
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::GrowFamilyAfterRoomBuild;
            d.abilities.push(a);
        }
        CardId::CompulsoryEducation => {
            let mut a = ability(Target::FamilyGrowth, Selector::Owner, vec![]);
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::GrantAction {
                action: GrantedAction::PlayCard {
                    occupation_food_cost: 1,
                    allow_occupation: true,
                    allow_minor: false,
                },
            };
            d.abilities.push(a);
        }
        CardId::AdoptiveParents => {
            let mut a = ability(Target::FamilyGrowth, Selector::Owner, vec![]);
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::AdoptNewborns;
            d.abilities.push(a);
        }
        CardId::SocialClimber => {
            let a = ability(
                Target::HouseRenovate,
                Selector::Owner,
                vec![Gain {
                    good: Stone,
                    quantity: Quantity::ByRenovationRank,
                }],
            );
            d.abilities.push(a);
        }
        CardId::Renovator => {
            for (to, good) in [(HouseMaterial::Clay, Clay), (HouseMaterial::Stone, Stone)] {
                d.modifiers.push(Modifier::CostReduction {
                    rule: CostReduction {
                        scope: CostReductionScope::Renovation { to: Some(to) },
                        good,
                        amount: 2,
                    },
                });
            }
        }
        CardId::StrawThatchedRoof => d.modifiers.push(Modifier::HouseReedExemption),
        CardId::FullBottomedWig => d.modifiers.push(Modifier::RenovationReedExemption),
        CardId::TulipField => d.prerequisite = Prerequisite::EmptyPhysicalFields { minimum: 1 },
        CardId::CarriageTrip => d.prerequisite = Prerequisite::AvailableExtraPersonPlacement,
        CardId::StuckCart => d.prerequisite = Prerequisite::PlacedFamilyMembers { minimum: 2 },
        CardId::OxCart => {
            d.prerequisite = Prerequisite::RoundAtLeast { minimum: 11 };
            for (target, selector) in [
                (Target::CardPlay, Selector::OwnerSourcePlay),
                (Target::GoodsReceive, Selector::Owner),
                (Target::GoodsConvert, Selector::Owner),
            ] {
                let mut plow = ability(target, selector, vec![]);
                plow.execution = Execution::Optional;
                plow.limit = Limit::OncePerSource;
                plow.effect = AbilityEffect::PlowPerRemainingHarvest;
                d.abilities.push(plow);
            }
        }
        CardId::GoldenEarring => {
            d.prerequisite = Prerequisite::RoundAtMost { maximum: 7 };
            d.modifiers.extend([
                Modifier::CardWorkerPlacement {
                    points: 0,
                    food_cost: None,
                },
                Modifier::EndScore {
                    rule: EndScoreRule::ExactStoredGoods {
                        good: Grain,
                        quantity: 2,
                        points: 7,
                    },
                },
            ]);
        }
        CardId::WoodenGable => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::OneFamilyMemberPerRoom { points: 3 },
        }),
        CardId::Bottles => {
            d.cost = CardCost::PerFamilyMember {
                goods: goods(&[(Clay, 1), (Food, 1)]),
            }
        }
        CardId::LumberMill => d.modifiers.push(Modifier::CostReduction {
            rule: CostReduction {
                scope: CostReductionScope::AnyImprovement,
                good: Wood,
                amount: 1,
            },
        }),
        CardId::Bricklayer => {
            for (scope, amount) in [
                (CostReductionScope::AnyImprovement, 1),
                (CostReductionScope::Renovation { to: None }, 1),
                (CostReductionScope::Room { material: None }, 2),
            ] {
                d.modifiers.push(Modifier::CostReduction {
                    rule: CostReduction {
                        scope,
                        good: Clay,
                        amount,
                    },
                });
            }
        }
        CardId::Stonecutter => {
            for scope in [
                CostReductionScope::AnyImprovement,
                CostReductionScope::Room { material: None },
                CostReductionScope::Renovation { to: None },
            ] {
                d.modifiers.push(Modifier::CostReduction {
                    rule: CostReduction {
                        scope,
                        good: Stone,
                        amount: 1,
                    },
                });
            }
        }
        CardId::Thatcher | CardId::Ladder => {
            for scope in [
                CostReductionScope::Room { material: None },
                CostReductionScope::Renovation { to: None },
                CostReductionScope::Improvements {
                    cards: &[
                        CardId::HalfTimberedHouse,
                        CardId::HolidayHouse,
                        CardId::ChickenCoop,
                        CardId::CornStorehouse,
                        CardId::WaterMill,
                        CardId::Mansion,
                    ],
                },
            ] {
                d.modifiers.push(Modifier::CostReduction {
                    rule: CostReduction {
                        scope,
                        good: Reed,
                        amount: 1,
                    },
                });
            }
        }
        CardId::OnlyChild => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::FamilyMembersExactly {
                count: 3,
                points: 3,
            },
        }),
        CardId::BeerFestival => {
            d.bonus_points = Some(BonusPoints {
                good: Food,
                thresholds: vec![3, 6, 9],
            });
        }
        CardId::GoldenHands => d.modifiers.push(Modifier::ImprovementResourceSubstitution {
            from: &[Wood, Clay, Reed, Stone],
            to: &[Wood, Clay, Reed, Stone],
            kind: None,
            whole_resource_food_cost: None,
        }),
        CardId::Environmentalist => d.modifiers.push(Modifier::ImprovementResourceSubstitution {
            from: &[Clay, Reed, Stone],
            to: &[Wood],
            kind: None,
            whole_resource_food_cost: None,
        }),
        CardId::Contractor => d.modifiers.push(Modifier::ImprovementResourceSubstitution {
            from: &[Wood, Clay, Reed, Stone],
            to: &[Food],
            kind: Some(CardKind::MajorImprovement),
            whole_resource_food_cost: None,
        }),
        CardId::Rationalist => d.modifiers.push(Modifier::ImprovementResourceSubstitution {
            from: &[Stone],
            to: &[Clay],
            kind: None,
            whole_resource_food_cost: Some(1),
        }),
        CardId::Magnate => d.modifiers.push(Modifier::EndScoreProvider {
            rule: EndScoreProviderRule::Most {
                category: EndScoreComparison::BuildingResources,
                points: 3,
            },
        }),
        CardId::AnimalHolder => d.modifiers.push(Modifier::EndScoreProvider {
            rule: EndScoreProviderRule::Most {
                category: EndScoreComparison::Animals,
                points: 3,
            },
        }),
        CardId::VillageFarmer => d.modifiers.push(Modifier::EndScoreProvider {
            rule: EndScoreProviderRule::Most {
                category: EndScoreComparison::PhysicalFields,
                points: 3,
            },
        }),
        CardId::HumbleFarmboy => d.modifiers.push(Modifier::EndScoreProvider {
            rule: EndScoreProviderRule::FewestPlayedCards { points: 3 },
        }),
        CardId::Grump => d.modifiers.push(Modifier::EndScoreProvider {
            rule: EndScoreProviderRule::FewestFamily { points: 2 },
        }),
        CardId::AnimalFarmer => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::FullPastures {
                points_per_pasture: 1,
                all_full_points: 1,
            },
        }),
        CardId::Hermit => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::OccupationCardCount {
                count: 1,
                points: 6,
            },
        }),
        CardId::TileMaker => d.modifiers.push(Modifier::EndScoreProvider {
            rule: EndScoreProviderRule::HouseMaterial {
                material: HouseMaterial::Clay,
                points: 2,
            },
        }),
        CardId::MilkingStool | CardId::MilkingHand => {
            d.abilities.push(harvest_animal_ability(
                Animal::Cattle,
                [
                    QuantityThreshold {
                        minimum: 1,
                        amount: 1,
                    },
                    QuantityThreshold {
                        minimum: 3,
                        amount: 2,
                    },
                    QuantityThreshold {
                        minimum: 5,
                        amount: 3,
                    },
                ],
            ));
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::AnimalGroupBonus {
                    animal: Animal::Cattle,
                    animals_per_point: 2,
                },
            });
        }
        CardId::Loom => {
            d.abilities.push(harvest_animal_ability(
                Animal::Sheep,
                [
                    QuantityThreshold {
                        minimum: 1,
                        amount: 1,
                    },
                    QuantityThreshold {
                        minimum: 4,
                        amount: 2,
                    },
                    QuantityThreshold {
                        minimum: 7,
                        amount: 3,
                    },
                ],
            ));
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::AnimalGroupBonus {
                    animal: Animal::Sheep,
                    animals_per_point: 3,
                },
            });
        }
        CardId::WeekendWorker => {
            let mut room = ability(Target::HouseRenovate, Selector::Owner, vec![]);
            room.execution = Execution::Optional;
            room.effect = AbilityEffect::BuildRoomAfterRenovation;
            d.abilities.push(room);
        }
        CardId::Maid => d.abilities.push(schedule_ability(
            Target::HouseRenovate,
            Selector::Owner,
            Condition::HouseMaterialChanged {
                from: HouseMaterial::Wood,
                to: HouseMaterial::Clay,
            },
            goods(&[(Food, 1)]),
            ScheduleRounds::AllFuture,
            ScheduleRepeat::OncePerSource,
        )),
        CardId::ClayHutBuilder => d.abilities.push(schedule_ability(
            Target::HouseRenovate,
            Selector::Owner,
            Condition::HouseMaterialReached {
                material: HouseMaterial::Clay,
            },
            goods(&[(Clay, 2)]),
            ScheduleRounds::Next { count: 5 },
            ScheduleRepeat::OncePerSource,
        )),
        CardId::FestivalHall => {
            let mut exchange = ability(Target::HarvestField, Selector::Owner, vec![]);
            exchange.trigger.boundary = Boundary::End;
            exchange.execution = Execution::Optional;
            exchange.effect = AbilityEffect::ChooseConversionOutput {
                input: goods(&[(Grain, 1)]),
                outputs: [Wood, Clay, Reed, Stone]
                    .map(|material| goods(&[(material, 1), (Food, 2)]))
                    .to_vec(),
            };
            d.abilities.push(exchange);
        }
        CardId::HomeGarden => {
            for (target, selector, condition) in [
                (
                    Target::CardPlay,
                    Selector::OwnerSourcePlay,
                    Condition::OwnerRenovatedThisRound,
                ),
                (Target::HouseRenovate, Selector::Owner, Condition::Always),
            ] {
                d.abilities.push(schedule_ability(
                    target,
                    selector,
                    condition,
                    goods(&[(Food, 1)]),
                    ScheduleRounds::Next { count: 3 },
                    ScheduleRepeat::PerTrigger,
                ));
            }
        }
        CardId::KitchenMaid => {
            let mut schedule = ability(
                Target::CardPlay,
                Selector::OwnerCardPlay {
                    cards: ImprovementGroup::COOKING_HEARTHS.to_vec(),
                },
                vec![],
            );
            schedule.effect = AbilityEffect::ScheduleEvenRoundGoods {
                goods: [Food, Grain],
            };
            d.abilities.push(schedule);
        }
        CardId::FarmersDaughter => {
            let mut schedule = ability(Target::HouseRenovate, Selector::Owner, vec![]);
            schedule.condition = Condition::HouseMaterialReached {
                material: HouseMaterial::Clay,
            };
            schedule.effect = AbilityEffect::ScheduleEvenRoundGoods { goods: [Grain; 2] };
            d.abilities.push(schedule);
        }
        CardId::SiloGirl => {
            let mut a = ability(Target::HouseRenovate, Selector::Owner, vec![]);
            a.condition = Condition::HouseMaterialReached {
                material: HouseMaterial::Stone,
            };
            a.effect = AbilityEffect::ScheduleAlternatingCrops;
            d.abilities.push(a);
        }
        CardId::Manservant | CardId::ShepherdBoy => d.abilities.push(schedule_ability(
            Target::HouseRenovate,
            Selector::Owner,
            Condition::HouseMaterialReached {
                material: HouseMaterial::Stone,
            },
            goods(&[(
                if id == CardId::Manservant {
                    Food
                } else {
                    Sheep
                },
                if id == CardId::Manservant { 3 } else { 1 },
            )]),
            ScheduleRounds::AllFuture,
            ScheduleRepeat::OncePerSource,
        )),
        CardId::WaterCarrier => d.abilities.push(schedule_ability(
            Target::CardPlay,
            Selector::AnyPlayerCardPlay {
                cards: vec![CardId::Well],
            },
            Condition::Always,
            goods(&[(Food, 1)]),
            ScheduleRounds::AllFuture,
            ScheduleRepeat::PerTrigger,
        )),
        CardId::RotherhamPlow => d.modifiers.push(Modifier::PlowUpgrade {
            rule: crate::ploughs::PlowUpgradeRule {
                allowed_spaces: crate::ploughs::PlowSpaces::PlowField,
                other_player_food_fee: None,
                maximum_fields: 2,
                maximum_uses: None,
            },
        }),
        CardId::IronPlow | CardId::SingleSidedPlow => {
            d.modifiers.push(Modifier::PlowUpgrade {
                rule: crate::ploughs::PlowUpgradeRule {
                    allowed_spaces: crate::ploughs::PlowSpaces::PlowField,
                    other_player_food_fee: None,
                    maximum_fields: 2,
                    maximum_uses: Some(1),
                },
            });
            let mut sow = granted_action_ability(
                Target::FieldPlow,
                Boundary::After,
                Selector::Owner,
                Condition::CompletedSourcePlough,
                GrantedAction::Sow {
                    maximum_plantings: None,
                    crop: None,
                },
            );
            if id == CardId::SingleSidedPlow {
                sow.effect = AbilityEffect::SowVegetablesInPlowedFields;
            }
            d.abilities.push(sow);
        }
        CardId::Punner => d.abilities.push(granted_action_ability(
            Target::FieldPlow,
            Boundary::After,
            Selector::OtherPlayer,
            Condition::CompletedPloughUpgrade,
            GrantedAction::Plow {
                maximum_fields: 1,
                cost: Inventory::new(),
            },
        )),
        CardId::StumpJumpPlow => {
            d.modifiers.push(Modifier::PloughIdentity);
            for material in [HouseMaterial::Clay, HouseMaterial::Stone] {
                d.abilities.push(granted_action_ability(
                    Target::GoodsTake,
                    Boundary::After,
                    Selector::OwnerTakeOrRetainedFromAction { good: Wood },
                    Condition::OwnerHouseMaterial { material },
                    GrantedAction::Plow {
                        maximum_fields: 1,
                        cost: goods(&[(Food, 1)]),
                    },
                ));
            }
        }
        CardId::PloughDriver => d.abilities.push(granted_action_ability(
            Target::Round,
            Boundary::Start,
            Selector::Owner,
            Condition::OwnerHouseMaterial {
                material: HouseMaterial::Stone,
            },
            GrantedAction::Plow {
                maximum_fields: 1,
                cost: goods(&[(Food, 1)]),
            },
        )),
        CardId::SundayWorker => {
            let mut repeat = ability(Target::ActionUse, Selector::Owner, vec![]);
            repeat.condition = Condition::RoundIn {
                rounds: vec![7, 14],
            };
            repeat.execution = Execution::Optional;
            repeat.limit = Limit::OncePerRound;
            repeat.effect = AbilityEffect::RepeatWorkerAction;
            d.abilities.push(repeat);
        }
        CardId::VillageFool => {
            let mut archive = ability(Target::Round, Selector::Owner, vec![]);
            archive.trigger.boundary = Boundary::Start;
            archive.execution = Execution::Optional;
            archive.limit = Limit::OncePerRound;
            archive.effect = AbilityEffect::ArchiveHandCard;
            d.abilities.push(archive);
        }
        CardId::Godfather => {
            let mut reward = ability(
                Target::ActionUse,
                Selector::OwnerAdjacentToOccupiedFamilyGrowth,
                vec![gain(Grain, 1)],
            );
            reward.trigger.boundary = Boundary::Before;
            d.abilities.push(reward);
        }
        CardId::FieldWatchman => d.abilities.push(granted_action_ability(
            Target::ActionUse,
            Boundary::After,
            Selector::OwnerActionSpace {
                space: "grain_seeds",
            },
            Condition::Always,
            GrantedAction::Plow {
                maximum_fields: 1,
                cost: Inventory::new(),
            },
        )),
        CardId::PloughmansAssistant => d.abilities.push(granted_action_ability(
            Target::ActionUse,
            Boundary::After,
            Selector::OwnerActionSpace {
                space: "day_laborer",
            },
            Condition::Always,
            GrantedAction::Plow {
                maximum_fields: 1,
                cost: Inventory::new(),
            },
        )),
        CardId::Pulley => d.abilities.push(granted_action_ability(
            Target::ActionUse,
            Boundary::After,
            Selector::OwnerActionSpace {
                space: "day_laborer",
            },
            Condition::Always,
            GrantedAction::BuildRoomAtOrdinaryCost {
                forbidden_material: None,
            },
        )),
        CardId::HighClassCourtesan => d.abilities.push(granted_action_ability(
            Target::ActionUse,
            Boundary::After,
            Selector::OwnerActionSpace {
                space: "day_laborer",
            },
            Condition::Always,
            GrantedAction::PlayImprovement {
                opportunity: ImprovementOpportunity::MajorOrMinor { major_food_cost: 1 },
                required_printed_resource: None,
            },
        )),
        CardId::MigrantWorkers => d.abilities.push(granted_action_ability(
            Target::ActionUse,
            Boundary::After,
            Selector::OwnerActionSpace {
                space: "day_laborer",
            },
            Condition::Always,
            GrantedAction::Plow {
                maximum_fields: 1,
                cost: goods(&[(Food, 1)]),
            },
        )),
        CardId::CornStorehouse => d.abilities.push(granted_action_ability(
            Target::HarvestField,
            Boundary::End,
            Selector::Owner,
            Condition::Always,
            GrantedAction::SowReducedGrain,
        )),
        CardId::Shovel => d.abilities.push(granted_action_ability(
            Target::ActionUse,
            Boundary::After,
            Selector::OwnerActionSpace {
                space: "day_laborer",
            },
            Condition::Always,
            GrantedAction::Sow {
                maximum_plantings: None,
                crop: None,
            },
        )),
        CardId::SeedSpreader => d.abilities.push(granted_action_ability(
            Target::ActionUse,
            Boundary::After,
            Selector::OwnerActionSpace {
                space: "plow_field",
            },
            Condition::Always,
            GrantedAction::Sow {
                maximum_plantings: Some(1),
                crop: None,
            },
        )),
        CardId::RacingStableManager => d.abilities.push(granted_action_ability(
            Target::StableBuild,
            Boundary::After,
            Selector::Owner,
            Condition::ActualStablesBuiltAtLeast { amount: 1 },
            GrantedAction::Plow {
                maximum_fields: 1,
                cost: goods(&[(Food, 1)]),
            },
        )),
        CardId::Trailblazer => d.abilities.push(granted_action_ability(
            Target::Round,
            Boundary::Start,
            Selector::Owner,
            Condition::OwnerHasNoEmptyField,
            GrantedAction::Plow {
                maximum_fields: 1,
                cost: goods(&[(Food, 1)]),
            },
        )),
        CardId::ThreshingBoard | CardId::Flail => {
            for space in ["plow_field", "plow_and_sow"] {
                let mut a = ability(
                    Target::ActionUse,
                    Selector::OwnerActionSpace { space },
                    vec![],
                );
                a.effect = AbilityEffect::BakeOpportunity;
                a.execution = Execution::Optional;
                d.abilities.push(a);
            }
        }
        CardId::PloughMaker => {
            for space in ["plow_field", "plow_and_sow"] {
                d.abilities.push(granted_action_ability(
                    Target::ActionUse,
                    Boundary::After,
                    Selector::OwnerActionSpace { space },
                    Condition::Always,
                    GrantedAction::Plow {
                        maximum_fields: 1,
                        cost: goods(&[(Food, 1)]),
                    },
                ));
            }
        }
        CardId::HedgeMaster => {
            let mut reward = ability(Target::FenceBuild, Selector::Owner, vec![]);
            reward.condition = Condition::ActualFencesBuiltAtLeast { amount: 1 };
            reward.effect = AbilityEffect::AwardPoints { points: 1 };
            d.abilities.push(reward);
        }
        CardId::HoeMaker => d.abilities.push(granted_action_ability(
            Target::FenceBuild,
            Boundary::After,
            Selector::Owner,
            Condition::ActualFencesBuiltAtLeast { amount: 1 },
            GrantedAction::Plow {
                maximum_fields: 1,
                cost: goods(&[(Food, 1)]),
            },
        )),
        CardId::GardeningTools => d.abilities.push(granted_action_ability(
            Target::CropSow,
            Boundary::After,
            Selector::OtherPlayer,
            Condition::Always,
            GrantedAction::AfterPayingSupply {
                payment: goods(&[(Food, 1)]),
                action: Box::new(GrantedAction::Sow {
                    maximum_plantings: None,
                    crop: None,
                }),
            },
        )),
        CardId::PillarBiter => d.abilities.push(granted_action_ability(
            Target::FenceBuild,
            Boundary::After,
            Selector::OtherPlayer,
            Condition::ActualFencesBuiltAtLeast { amount: 1 },
            GrantedAction::FenceWithDiscount {
                minimum: 3,
                maximum: 4,
                wood_discount: 1,
            },
        )),
        CardId::FenceHelper => d.abilities.push(granted_action_ability(
            Target::FenceBuild,
            Boundary::After,
            Selector::OtherPlayer,
            Condition::ActualFencesBuiltAtLeast { amount: 1 },
            GrantedAction::AfterPayingTriggerActor {
                payment: goods(&[(Food, 1)]),
                action: Box::new(GrantedAction::Fence),
            },
        )),
        CardId::BuildingTycoon => d.abilities.push(granted_action_ability(
            Target::HouseExtend,
            Boundary::After,
            Selector::OtherPlayer,
            Condition::Always,
            GrantedAction::AfterPayingTriggerActor {
                payment: goods(&[(Food, 1)]),
                action: Box::new(GrantedAction::BuildRoomAtOrdinaryCost {
                    forbidden_material: None,
                }),
            },
        )),
        CardId::FoundingFather => {
            for selector in [
                Selector::OtherPlayerActionBranch {
                    space: "p5_build_room_or_traveling_players",
                    branch: ActionBranch::TravelingPlayers,
                },
                Selector::OtherPlayerActionSpace {
                    space: "traveling_players",
                },
            ] {
                let mut a = ability(Target::ActionUse, selector, vec![]);
                a.execution = Execution::Optional;
                a.effect = AbilityEffect::HoldStablePiece;
                d.abilities.push(a);
            }
            d.abilities.push(granted_action_ability(
                Target::CardPlay,
                Boundary::After,
                Selector::OwnerImprovementPlay,
                Condition::Always,
                GrantedAction::BuildFoundingFatherStable,
            ));
        }
        CardId::NeedleworkTeacher => {
            let mut a = ability(
                Target::ActionUse,
                Selector::AnyPlayerActionSpace {
                    space: "starting_player",
                },
                vec![gain(Food, 2)],
            );
            a.condition = Condition::OwnerUnusedPeopleAtHome { minimum: 2 };
            d.abilities.push(a);
        }
        CardId::SodaProducer => {
            for space in ["fishing", "reed_bank"] {
                let mut a = ability(
                    Target::ActionUse,
                    Selector::OwnerActionSpace { space },
                    vec![],
                );
                a.effect = AbilityEffect::StoreSupplyGood {
                    good: Stone,
                    amount: std::num::NonZeroU32::MIN,
                };
                d.abilities.push(a);
            }
        }
        CardId::StreetChansonnier => {
            for selector in [
                Selector::OwnerActionBranch {
                    space: "p5_build_room_or_traveling_players",
                    branch: ActionBranch::TravelingPlayers,
                },
                Selector::OwnerActionSpace {
                    space: "traveling_players",
                },
            ] {
                let mut a = ability(Target::ActionUse, selector, vec![]);
                a.execution = Execution::Optional;
                a.effect = AbilityEffect::PlaceStreetChansonnierPerson;
                d.abilities.push(a);
            }
        }
        CardId::TravelAgent => {
            for good in [Grain, Wood, Clay, Reed, Sheep] {
                let mut a = ability(
                    Target::ActionUse,
                    Selector::AnyPlayerActionSpace {
                        space: "starting_player",
                    },
                    vec![],
                );
                a.trigger.boundary = Boundary::Before;
                a.execution = Execution::Optional;
                a.limit = Limit::OncePerBoundary;
                a.effect = AbilityEffect::BuyCardStock {
                    good,
                    quantity: 1,
                    food_cost: 0,
                };
                d.abilities.push(a);
            }
        }
        CardId::PatternMaker => {
            let mut a = ability(Target::HouseRenovate, Selector::OtherPlayer, vec![]);
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::Convert {
                input: goods(&[(Wood, 2)]),
                output: goods(&[(Grain, 1), (Food, 1)]),
                bonus_points: 1,
            };
            d.abilities.push(a);
        }
        CardId::Songwriter => {
            for selector in [
                Selector::OtherPlayerActionBranch {
                    space: "p5_build_room_or_traveling_players",
                    branch: ActionBranch::TravelingPlayers,
                },
                Selector::OtherPlayerActionSpace {
                    space: "traveling_players",
                },
            ] {
                let mut a = ability(Target::ActionUse, selector, vec![]);
                a.effect = AbilityEffect::TakeOrderedCardGoods {
                    top_first: &[(Food, 1), (Grain, 1), (Food, 2)],
                    after_depleted: Some((Vegetable, 1)),
                };
                d.abilities.push(a);
            }
        }
        CardId::Puppeteer => d.abilities.push(granted_action_ability(
            Target::ActionUse,
            Boundary::After,
            Selector::OtherPlayerActionBranch {
                space: "p5_build_room_or_traveling_players",
                branch: ActionBranch::TravelingPlayers,
            },
            Condition::Always,
            GrantedAction::PlayCard {
                occupation_food_cost: 1,
                allow_occupation: true,
                allow_minor: false,
            },
        )),
        CardId::MotherOfTwins => {
            let mut a = ability(Target::FamilyGrowth, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Before;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::HaveTwins;
            d.abilities.push(a);
        }
        CardId::VillageBeauty => {
            let mut a = ability(Target::Game, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::During;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::GrantAction {
                action: GrantedAction::AfterPayingSupply {
                    payment: goods(&[(Food, 3)]),
                    action: Box::new(GrantedAction::FamilyGrowth {
                        source: id,
                        room_rule: FamilyGrowthRoomRule::Ordinary,
                        count: 1,
                    }),
                },
            };
            d.abilities.push(a);
        }
        CardId::Gentleman => {
            let mut a = ability(Target::ActionUse, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::End;
            a.effect = AbilityEffect::FinalPlacementFood;
            d.abilities.push(a);
        }
        CardId::Cooper => {
            let mut a = ability(Target::GoodsTake, Selector::AnyPlayer, vec![gain(Food, 1)]);
            a.condition = Condition::TakenFromActionSpaceAtLeast {
                good: Food,
                amount: 2,
            };
            d.abilities.push(a);
        }
        CardId::Wintercrafter => d.abilities.push(granted_action_ability(
            Target::HarvestField,
            Boundary::After,
            Selector::Owner,
            Condition::Always,
            GrantedAction::PlayImprovement {
                opportunity: ImprovementOpportunity::MajorOrMinor { major_food_cost: 2 },
                required_printed_resource: None,
            },
        )),
        CardId::Botanist => {
            let mut a = ability(
                Target::GoodsTake,
                Selector::OtherPlayer,
                vec![gain(Food, 1)],
            );
            a.condition = Condition::TakenFromActionSpaceExactly {
                good: Wood,
                amount: 3,
            };
            d.abilities.push(a);
        }
        CardId::Collector => {
            d.modifiers.push(Modifier::CardWorkerPlacement {
                points: 0,
                food_cost: None,
            });
            let mut reward = ability(
                Target::WorkerPlace,
                Selector::OwnerCardWorkerPlacement,
                vec![],
            );
            reward.effect = AbilityEffect::CollectDistinctGoods;
            d.abilities.push(reward);
        }
        CardId::IceSkateSharpener => {
            let mut activity = ability(Target::Harvest, Selector::Owner, vec![]);
            activity.trigger.boundary = Boundary::End;
            activity.execution = Execution::Optional;
            activity.effect = AbilityEffect::UseSpaceAfterHarvest {
                cost: goods(&[(Wood, 1), (Food, 1)]),
            };
            d.abilities.push(activity);
        }
        CardId::FlyingHousewife => {
            let mut movement = ability(
                Target::ActionUse,
                Selector::OwnerActionSpace {
                    space: "family_growth_then_minor",
                },
                vec![],
            );
            movement.execution = Execution::Optional;
            movement.effect = AbilityEffect::MoveAfterFamilyGrowth;
            d.abilities.push(movement);
        }
        CardId::CrownPrince => {
            let mut sequence = ability(Target::WorkPhase, Selector::Owner, vec![]);
            sequence.trigger.boundary = Boundary::Start;
            sequence.execution = Execution::Optional;
            sequence.effect = AbilityEffect::CrownPrinceActions;
            d.abilities.push(sequence);
        }
        CardId::DancerAndSpy => {
            for selector in [
                Selector::OwnerActionSpace {
                    space: "traveling_players",
                },
                Selector::OwnerActionBranch {
                    space: "p5_build_room_or_traveling_players",
                    branch: ActionBranch::TravelingPlayers,
                },
            ] {
                let mut movement = ability(Target::ActionUse, selector, vec![]);
                movement.execution = Execution::Optional;
                movement.effect = AbilityEffect::MoveToTravelingPlayers;
                d.abilities.push(movement);
            }
        }
        CardId::Backyard => d.modifiers.push(Modifier::BackyardResidence),
        CardId::PotatoEater => d.modifiers.push(Modifier::VegetableFeedingDiscount),
        CardId::ChoirBoy => d.modifiers.extend([
            Modifier::ReturnPersonalResources,
            Modifier::EndScore {
                rule: EndScoreRule::FamilyMemberCount,
            },
        ]),
        CardId::Matchmaker => {
            let mut bonus = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            bonus.execution = Execution::Optional;
            bonus.effect = AbilityEffect::AwardPoints { points: 2 };
            d.abilities.push(bonus);
        }
        CardId::HomoLudens => d.modifiers.extend(
            crate::action_spaces::HOMO_LUDENS_ACTIONS
                .map(|rule| Modifier::AdditionalActionSpace { rule }),
        ),
        CardId::CanalBoatman => {
            d.modifiers.push(Modifier::CardWorkerPlacement {
                points: 0,
                food_cost: Some(std::num::NonZeroU32::MIN),
            });
            d.abilities.push(receive_choice_ability(
                Target::WorkerPlace,
                Selector::OwnerCardWorkerPlacement,
                vec![
                    GainOption {
                        condition: GainOptionCondition::Always,
                        gains: vec![gain(Stone, 3)],
                    },
                    GainOption {
                        condition: GainOptionCondition::Always,
                        gains: vec![gain(Grain, 1), gain(Vegetable, 1)],
                    },
                ],
            ));
        }
        CardId::Thresher => {
            let mut purchase = ability(
                Target::ActionUse,
                Selector::OwnerActionSpaceAny {
                    spaces: vec!["sow_and_bake", "plow_field", "plow_and_sow"],
                },
                vec![],
            );
            purchase.trigger.boundary = Boundary::Before;
            purchase.execution = Execution::Optional;
            purchase.effect = AbilityEffect::PayThenReceive {
                cost: goods(&[(Food, 1)]),
                gains: vec![gain(Grain, 1)],
            };
            d.abilities.push(purchase);
        }
        CardId::Serf => {
            let mut a = ability(
                Target::ActionUse,
                Selector::OwnerActionSpace {
                    space: "sow_and_bake",
                },
                vec![],
            );
            a.trigger.boundary = Boundary::Before;
            a.effect = AbilityEffect::ChoosePayOrReceive {
                free_gains: vec![gain(Grain, 1)],
                cost: goods(&[(Grain, 1)]),
                paid_gains: vec![gain(Vegetable, 1)],
            };
            d.abilities.push(a);
        }
        CardId::Lutenist => {
            d.abilities.push(ability(
                Target::ActionUse,
                Selector::OtherPlayerActionBranch {
                    space: "p5_build_room_or_traveling_players",
                    branch: ActionBranch::TravelingPlayers,
                },
                vec![gain(Food, 1)],
            ));
            let mut purchase = ability(
                Target::ActionUse,
                Selector::OtherPlayerActionBranch {
                    space: "p5_build_room_or_traveling_players",
                    branch: ActionBranch::TravelingPlayers,
                },
                vec![],
            );
            purchase.execution = Execution::Optional;
            purchase.effect = AbilityEffect::PayThenReceive {
                cost: goods(&[(Food, 2)]),
                gains: vec![gain(Vegetable, 1)],
            };
            d.abilities.push(purchase);
        }
        CardId::PotatoHarvester => {
            let mut a = ability(
                Target::HarvestField,
                Selector::Owner,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByFarmCountTimes {
                        fact: FarmCountFact::VegetableFields,
                        per_count: 1,
                    },
                }],
            );
            a.trigger.boundary = Boundary::During;
            d.abilities.push(a);
        }
        CardId::GrainHarvester => {
            let mut a = ability(
                Target::HarvestField,
                Selector::Owner,
                vec![Gain {
                    good: Grain,
                    quantity: Quantity::ByFarmCountTimes {
                        fact: FarmCountFact::GrainFields,
                        per_count: 1,
                    },
                }],
            );
            a.trigger.boundary = Boundary::During;
            d.abilities.push(a);
        }
        CardId::Groom => d.abilities.push(granted_action_ability(
            Target::Round,
            Boundary::Start,
            Selector::Owner,
            Condition::OwnerHouseMaterial {
                material: HouseMaterial::Stone,
            },
            GrantedAction::BuildStable {
                cost: goods(&[(Wood, 1)]),
            },
        )),
        CardId::Scholar => d.abilities.push(granted_action_ability(
            Target::Round,
            Boundary::Start,
            Selector::Owner,
            Condition::OwnerHouseMaterial {
                material: HouseMaterial::Stone,
            },
            GrantedAction::PlayCard {
                occupation_food_cost: 1,
                allow_occupation: true,
                allow_minor: true,
            },
        )),
        CardId::Chef => d.modifiers.push(Modifier::CardWorkerPlacement {
            points: 0,
            food_cost: None,
        }),
        CardId::LivestockKeeper => {}
        CardId::HutBuilder => {
            let mut a = ability(Target::Round, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Before;
            a.condition = Condition::BorrowedRoundGrant {
                played_by: 4,
                due_round: 11,
            };
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerSource;
            a.effect = AbilityEffect::GrantAction {
                action: GrantedAction::BuildRoom {
                    cost: Inventory::new(),
                    forbidden_material: Some(HouseMaterial::Stone),
                },
            };
            d.abilities.push(a);
        }
        CardId::Ploughman | CardId::FenceDeliveryman | CardId::StableDeliveryman => {}
        CardId::Bard => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OtherPlayerActionBranch {
                space: "p5_build_room_or_traveling_players",
                branch: ActionBranch::TravelingPlayers,
            },
            vec![gain(Food, 1), gain(Wood, 1)],
        )),
        CardId::SunFarmer => {
            d.abilities.push(ability(
                Target::ActionUse,
                Selector::OwnerActionSpace {
                    space: "grain_seeds",
                },
                vec![gain(Sheep, 1)],
            ));
            d.abilities.push(ability(
                Target::ActionUse,
                Selector::OwnerActionSpace { space: "sheep" },
                vec![gain(Grain, 1)],
            ));
        }
        CardId::HerringPot => d.abilities.push(schedule_ability(
            Target::ActionUse,
            Selector::OwnerActionSpace { space: "fishing" },
            Condition::Always,
            goods(&[(Food, 1)]),
            ScheduleRounds::Next { count: 3 },
            ScheduleRepeat::PerTrigger,
        )),
        CardId::ReedBeds => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpace {
                space: "plow_field",
            },
            vec![gain(Reed, 1)],
        )),
        CardId::VegetableScoop => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpace { space: "vegetable" },
            vec![gain(Vegetable, 1)],
        )),
        CardId::WoodenBridge => {
            d.abilities.push(ability(
                Target::ActionUse,
                Selector::OwnerActionSpace { space: "reed_bank" },
                vec![gain(Food, 1)],
            ));
            d.abilities.push(ability(
                Target::ActionUse,
                Selector::OwnerActionSpace {
                    space: "day_laborer",
                },
                vec![gain(Reed, 1)],
            ));
        }
        CardId::ApplePicker => {
            for space in ["grain_seeds", "vegetable"] {
                d.abilities.push(ability(
                    Target::ActionUse,
                    Selector::OwnerActionSpace { space },
                    vec![gain(Wood, 1), gain(Food, 1)],
                ));
            }
        }
        CardId::BuriedTreasure => {
            for space in ["plow_field", "plow_and_sow"] {
                d.abilities.push(ability(
                    Target::ActionUse,
                    Selector::OwnerActionSpace { space },
                    vec![gain(Stone, 1)],
                ));
            }
        }
        CardId::Bookcase | CardId::Diary => d.abilities.push(ability(
            Target::CardPlay,
            Selector::OwnerOccupationPlay,
            vec![gain(
                if id == CardId::Bookcase {
                    Vegetable
                } else {
                    Wood
                },
                1,
            )],
        )),
        CardId::Excavator => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpace {
                space: "day_laborer",
            },
            vec![gain(Wood, 1), gain(Clay, 1)],
        )),
        CardId::TripToTheLake => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpace { space: "fishing" },
            vec![gain(Food, 1), gain(Wood, 1)],
        )),
        CardId::Singer
        | CardId::StoneCarrier
        | CardId::FarmersMarket
        | CardId::MagicBeans
        | CardId::ReedSale
        | CardId::DiamondMine
        | CardId::FlowerPot
        | CardId::LargeGreenhouse
        | CardId::Underbrush
        | CardId::ArdennesForest
        | CardId::AmusementPark
        | CardId::Orchard
        | CardId::PlumPatch
        | CardId::UndisturbedPond
        | CardId::PulleyWell
        | CardId::DutchMountain
        | CardId::Barge
        | CardId::Game
        | CardId::CloisterRuins
        | CardId::GrainSpeculator => {}
        CardId::Fireplace2
        | CardId::Fireplace3
        | CardId::CookingHearth4
        | CardId::CookingHearth5 => {
            let hearth = matches!(id, CardId::CookingHearth4 | CardId::CookingHearth5);
            for (input, rate) in [
                (Vegetable, if hearth { 3 } else { 2 }),
                (Sheep, 2),
                (Boar, if hearth { 3 } else { 2 }),
                (Cattle, if hearth { 4 } else { 3 }),
            ] {
                d.conversions.push(recipe(input, rate, Target::Game, None));
            }
            d.conversions.push(recipe(
                Grain,
                if hearth { 3 } else { 2 },
                Target::BreadBake,
                None,
            ));
        }
        CardId::BeehiveOven => {
            d.conversions
                .push(recipe(Grain, 4, Target::BreadBake, Some(1)));
            d.abilities.push(ability(
                Target::BreadBake,
                Selector::OwnerBreadBakeWithoutEquipment { card: id },
                vec![gain(Food, 1)],
            ));
        }
        CardId::CastIronOven => {
            d.conversions
                .push(recipe(Grain, 4, Target::BreadBake, Some(1)));
            let mut convert = ability(Target::CardPlay, Selector::OwnerOccupationPlay, vec![]);
            convert.execution = Execution::Optional;
            convert.effect = AbilityEffect::Convert {
                input: goods(&[(Grain, 1)]),
                output: goods(&[(Food, 4)]),
                bonus_points: 0,
            };
            d.abilities.push(convert);
        }
        CardId::MeatPie | CardId::PumpkinPie => {
            let inputs: Vec<_> = if id == CardId::MeatPie {
                vec![Sheep, Boar, Cattle]
            } else {
                vec![Vegetable]
            };
            let mut costs = vec![goods(&[(Grain, 2)])];
            costs.extend(inputs.iter().map(|&good| goods(&[(good, 1)])));
            d.cost = CardCost::ResourceAlternatives { options: costs };
            let mut bonus = ability(Target::BreadBake, Selector::Owner, vec![]);
            bonus.condition = Condition::ActualConvertedAtLeast {
                good: Grain,
                amount: 1,
            };
            bonus.execution = Execution::Optional;
            bonus.effect = AbilityEffect::PayForPointsWithGoods {
                costs: inputs
                    .into_iter()
                    .map(|good| goods(&[(Grain, 1), (good, 1)]))
                    .collect(),
                points: 3,
                other_receipt: Inventory::new(),
            };
            d.abilities.push(bonus);
        }
        CardId::ClayOven | CardId::StoneOven => {
            let clay_mode = recipe(Grain, 5, Target::BreadBake, Some(1));
            let stone_mode = recipe(Grain, 4, Target::BreadBake, Some(2));
            let (normal, mut alternate) = if id == CardId::ClayOven {
                (clay_mode, stone_mode)
            } else {
                (stone_mode, clay_mode)
            };
            alternate.condition = ConversionCondition::OwnerOwnsAny {
                cards: vec![CardId::RoughBaker],
            };
            d.conversions.extend([normal, alternate]);
        }
        CardId::RoughBaker => {}

        CardId::PeasantsBoutique => {
            d.conversions
                .push(recipe(Reed, 4, Target::Harvest, Some(1)));
            d.bonus_points = Some(BonusPoints {
                good: Reed,
                thresholds: vec![1, 3, 4],
            });
        }
        CardId::Joinery | CardId::Pottery | CardId::BasketmakersWorkshop => {
            let (good, rate, thresholds) = match id {
                CardId::Joinery => (Wood, 2, [3, 5, 7]),
                CardId::Pottery => (Clay, 2, [3, 5, 7]),
                _ => (Reed, 3, [2, 4, 7]),
            };
            d.conversions
                .push(recipe(good, rate, Target::Harvest, Some(1)));
            d.bonus_points = Some(BonusPoints {
                good,
                thresholds: thresholds.to_vec(),
            });
        }
        CardId::Sawmill | CardId::GlassblowersShop => {
            let good = if id == CardId::GlassblowersShop {
                Clay
            } else {
                Wood
            };
            d.conversions
                .push(recipe(good, 3, Target::Harvest, Some(1)));
            d.bonus_points = Some(BonusPoints {
                good,
                thresholds: vec![2, 4, 5],
            });
        }
        CardId::Windmill => d.conversions.push(recipe(Grain, 2, Target::Game, None)),
        CardId::SeedMaster => {
            d.conversions.push(inventory_recipe(
                goods(&[(Grain, 1), (Food, 1)]),
                goods(&[(Vegetable, 1)]),
                Target::Game,
                None,
                ConversionCondition::Always,
            ));
            d.conversions.push(inventory_recipe(
                goods(&[(Vegetable, 1)]),
                goods(&[(Grain, 1)]),
                Target::Game,
                None,
                ConversionCondition::Always,
            ));
        }
        CardId::StoneKitchen => {
            for (input, rate) in [(Vegetable, 4), (Sheep, 2), (Boar, 3), (Cattle, 4)] {
                d.conversions.push(recipe(input, rate, Target::Game, None));
            }
            d.conversions
                .push(recipe(Grain, 3, Target::BreadBake, None));
        }
        CardId::Steamer => {
            for (input, rate) in [(Vegetable, 5), (Sheep, 4), (Boar, 5), (Cattle, 6)] {
                d.conversions.push(inventory_recipe(
                    goods(&[(Grain, 1), (input, 1)]),
                    goods(&[(Food, rate)]),
                    Target::Game,
                    None,
                    ConversionCondition::Always,
                ));
            }
        }
        CardId::MountainCave => d.conversions.push(inventory_recipe(
            goods(&[(Wood, 1)]),
            goods(&[(Stone, 1)]),
            Target::Harvest,
            Some(1),
            ConversionCondition::Always,
        )),
        CardId::VegetableHarvest => d.conversions.push(inventory_recipe(
            goods(&[(Vegetable, 1)]),
            goods(&[(Food, 4)]),
            Target::Game,
            None,
            ConversionCondition::OwnerOwnsAny {
                cards: OVENS.to_vec(),
            },
        )),
        CardId::SimpleFireplace => {
            for (input, rate) in [(Vegetable, 2), (Sheep, 1), (Boar, 2), (Cattle, 3)] {
                d.conversions.push(recipe(input, rate, Target::Game, None));
            }
            d.conversions
                .push(recipe(Grain, 2, Target::BreadBake, None));
        }
        CardId::Brazier => {
            for (input, food) in [(Vegetable, 3), (Sheep, 2), (Boar, 3), (Cattle, 4)] {
                let mut conversion = recipe(input, food, Target::HarvestFeeding, None);
                conversion.limit = Limit::InputPerCardOpportunity { maximum: 1 };
                d.conversions.push(conversion);
            }
        }
        CardId::CookingCorner => {
            for (input, rate) in [(Vegetable, 4), (Sheep, 2), (Boar, 3), (Cattle, 4)] {
                d.conversions.push(recipe(input, rate, Target::Game, None));
            }
            d.conversions
                .push(recipe(Grain, 3, Target::BreadBake, None));
        }
        CardId::WoodFiredOven => {
            d.conversions
                .push(recipe(Grain, 3, Target::BreadBake, None));
        }
        CardId::BakersOven | CardId::BakersKitchen | CardId::Bakehouse => {
            d.conversions
                .push(recipe(Grain, 5, Target::BreadBake, Some(2)));
        }
        CardId::MinorCookingHearth => {
            for (input, rate) in [(Vegetable, 3), (Sheep, 2), (Boar, 3), (Cattle, 4)] {
                d.conversions.push(recipe(input, rate, Target::Game, None));
            }
            d.conversions
                .push(recipe(Grain, 3, Target::BreadBake, None));
        }
        CardId::Turner => d.conversions.push(recipe(Wood, 1, Target::Game, None)),
        CardId::MeatSeller => {
            for (animal, food) in [(Sheep, 2), (Boar, 3), (Cattle, 4)] {
                d.conversions.push(inventory_recipe(
                    goods(&[(animal, 1)]),
                    goods(&[(Food, food)]),
                    Target::Game,
                    None,
                    ConversionCondition::OwnerOwnsAny {
                        cards: OVENS.to_vec(),
                    },
                ));
            }
        }
        CardId::DockWorker => {
            for output in [Clay, Reed, Stone] {
                d.conversions.push(inventory_recipe(
                    goods(&[(Wood, 3)]),
                    goods(&[(output, 1)]),
                    Target::Game,
                    None,
                    ConversionCondition::Always,
                ));
            }
            for input in [Clay, Reed, Stone] {
                for output in [Wood, Clay, Reed, Stone]
                    .into_iter()
                    .filter(|output| *output != input)
                {
                    d.conversions.push(inventory_recipe(
                        goods(&[(input, 2)]),
                        goods(&[(output, 1)]),
                        Target::Game,
                        None,
                        ConversionCondition::Always,
                    ));
                }
            }
        }
        CardId::ClayFirer => {
            for (clay, stone) in [(2, 1), (3, 2)] {
                d.conversions.push(inventory_recipe(
                    goods(&[(Clay, clay)]),
                    goods(&[(Stone, stone)]),
                    Target::Game,
                    None,
                    ConversionCondition::Always,
                ));
            }
        }
        CardId::ClaySeller => {
            for (clay, output) in [(2, Sheep), (2, Reed), (3, Boar), (3, Stone), (4, Cattle)] {
                d.conversions.push(inventory_recipe(
                    goods(&[(Clay, clay)]),
                    goods(&[(output, 1)]),
                    Target::Game,
                    None,
                    ConversionCondition::Always,
                ));
            }
        }
        CardId::Tinsmith => {
            d.conversions.push(inventory_recipe(
                goods(&[(Clay, 1)]),
                goods(&[(Food, 1)]),
                Target::Game,
                None,
                ConversionCondition::NoPlayerOwnsAny {
                    cards: WELL_IMPROVEMENTS.to_vec(),
                },
            ));
            d.conversions.push(inventory_recipe(
                goods(&[(Clay, 2)]),
                goods(&[(Food, 3)]),
                Target::Game,
                None,
                ConversionCondition::AnyPlayerOwnsAny {
                    cards: WELL_IMPROVEMENTS.to_vec(),
                },
            ));
        }
        CardId::ClassicStoneCarrier => {
            let mut claim = ability(Target::Game, Selector::Owner, vec![]);
            claim.trigger.boundary = Boundary::During;
            claim.condition = Condition::OwnerActionStoneAdvanceAvailable;
            claim.execution = Execution::Optional;
            claim.limit = Limit::OncePerWorkTurn;
            claim.effect = AbilityEffect::AdvanceActionStone;
            let mut settle = ability(Target::ActionReceiptSettlement, Selector::Owner, vec![]);
            settle.trigger.boundary = Boundary::During;
            settle.condition = Condition::OwnerActionAdvanceFeeDue;
            settle.effect = AbilityEffect::SettleActionAdvance;
            d.abilities.extend([claim, settle]);
            d.unresolved_clauses.push("Additional stone receipt chains must preserve the fee on the original receipt and the resources backing advance payments.");
        }
        CardId::Gauger => {
            d.modifiers.push(Modifier::SharedAnytimeConversion);
            d.conversions.push(recipe(Grain, 2, Target::Game, None));
            d.abilities.push(ability(
                Target::GoodsConvert,
                Selector::OtherPlayerGoodToFoodConversionByCards {
                    good: Grain,
                    cards: vec![id],
                },
                vec![gain(Food, 1)],
            ));
        }
        CardId::Quarryman => d.conversions.push(recipe(Stone, 2, Target::Game, None)),
        CardId::Butcher => {
            for (animal, rate) in [(Sheep, 1), (Boar, 2), (Cattle, 3)] {
                d.conversions.push(recipe(animal, rate, Target::Game, None));
            }
        }
        CardId::WitchOfHaarlem => {
            for (from, to) in [
                (Wood, Clay),
                (Clay, Reed),
                (Reed, Stone),
                (Sheep, Boar),
                (Boar, Cattle),
                (Food, Grain),
            ] {
                let mut exchange = ability(Target::GoodsReceive, Selector::Owner, vec![]);
                exchange.condition = Condition::OriginalAccumulationReceipt { good: from };
                exchange.execution = Execution::Optional;
                exchange.effect = AbilityEffect::Convert {
                    bonus_points: 0,
                    input: goods(&[(from, 1)]),
                    output: goods(&[(to, 1)]),
                };
                d.abilities.push(exchange);
            }
        }
        CardId::Knight => {
            let mut a = ability(Target::HarvestField, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::End;
            a.condition = Condition::RoundIn { rounds: vec![14] };
            a.limit = Limit::OncePerFullHarvest;
            a.effect = AbilityEffect::KnightHarvest;
            d.abilities.push(a);
        }
        CardId::BasketmakersSon => {
            let mut reward = ability(
                Target::GoodsConvert,
                Selector::OwnerGoodToFoodConversionByCards {
                    good: Reed,
                    cards: vec![CardId::BasketmakersWorkshop],
                },
                vec![gain(Grain, 2)],
            );
            reward.condition = Condition::OwnerFarmCountAtLeast {
                fact: FarmCountFact::FamilyMembers,
                minimum: 3,
            };
            d.abilities.push(reward);
        }
        CardId::Basketmaker | CardId::Potter | CardId::StoneCarver | CardId::Cabinetmaker => {
            let (input, rate) = match id {
                CardId::Basketmaker => (Reed, 3),
                CardId::Potter => (Clay, 2),
                CardId::StoneCarver => (Stone, 3),
                CardId::Cabinetmaker => (Wood, 2),
                _ => unreachable!("matched harvest conversion card"),
            };
            d.conversions
                .push(recipe(input, rate, Target::Harvest, Some(1)));
        }
        CardId::GlassBlower => {
            for (clay, food) in [(1, 3), (2, 5)] {
                let mut recipe = inventory_recipe(
                    goods(&[(Clay, clay)]),
                    goods(&[(Food, food)]),
                    Target::Harvest,
                    None,
                    ConversionCondition::OwnerOwnsGroup {
                        group: ImprovementGroup::Oven,
                    },
                );
                recipe.limit = Limit::InputPerCardOpportunity { maximum: 1 };
                d.conversions.push(recipe);
            }
        }
        CardId::PeltRoof => {
            let mut a = ability(
                Target::GoodsConvert,
                Selector::OwnerAnimalToFoodConversion,
                vec![],
            );
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::StoreReedForAnimalFood;
            d.abilities.push(a);
        }
        CardId::OldestOccupation => {
            let mut a = ability(
                Target::ActionUse,
                Selector::AnyPlayerActionSpace {
                    space: "day_laborer",
                },
                vec![],
            );
            a.condition = Condition::RoundIn {
                rounds: (5..=14).collect(),
            };
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::GrantFamilyGrowthToActor;
            d.abilities.push(a);
        }
        CardId::Headmaster => {
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::StoredFoodByPlayerCount {
                    four: std::num::NonZeroU32::new(3).unwrap(),
                    five: std::num::NonZeroU32::new(4).unwrap(),
                },
            });
            let mut a = ability(
                Target::CardPlay,
                Selector::OtherPlayerOccupationPlay,
                vec![],
            );
            a.effect = AbilityEffect::StoreSupplyGood {
                good: Food,
                amount: std::num::NonZeroU32::MIN,
            };
            d.abilities.push(a);
        }
        CardId::FishPond => {
            let mut deposit = ability(
                Target::GoodsReceive,
                Selector::OwnerActionSpace { space: "fishing" },
                vec![],
            );
            deposit.trigger.boundary = Boundary::After;
            deposit.execution = Execution::Optional;
            deposit.effect = AbilityEffect::StoreFishingFood;
            d.abilities.push(deposit);
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::FishPondFood,
            });
        }
        CardId::FishSeller => {
            let mut a = ability(
                Target::ActionUse,
                Selector::OwnerActionSpace { space: "fishing" },
                vec![],
            );
            a.trigger.boundary = Boundary::End;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::BuyFishingItems;
            d.abilities.push(a);
        }
        CardId::AlternativeDesigner => {
            d.modifiers.push(Modifier::WoodConstructionSubstitution);
            d.unresolved_clauses.push("For room construction, the engine allows one Frame Builder exchange per room and limits the alternative resource to two clay or stone.");
        }
        CardId::EarlyRiser => d.modifiers.push(Modifier::BreedingBeforeField),
        CardId::GrainLover => d.modifiers.push(Modifier::EndScoreProvider {
            rule: EndScoreProviderRule::Most {
                category: EndScoreComparison::Grain,
                points: 2,
            },
        }),
        CardId::FoodCritic => {
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::DistinctCardMarkers,
            });
            let mut fishing = ability(
                Target::ActionUse,
                Selector::OwnerActionSpace { space: "fishing" },
                vec![],
            );
            fishing.effect = AbilityEffect::StoreDistinctMarker { good: Food };
            d.abilities.push(fishing);
            for good in [
                Sheep, Boar, Cattle, Grain, Vegetable, Wood, Clay, Reed, Stone,
            ] {
                let mut a = ability(
                    if good == Grain {
                        Target::BreadBake
                    } else {
                        Target::GoodsConvert
                    },
                    if good == Grain {
                        Selector::OwnerPositiveBreadBake
                    } else {
                        Selector::OwnerGoodToFoodConversion { good }
                    },
                    vec![],
                );
                a.execution = Execution::Optional;
                a.effect = AbilityEffect::StoreDistinctMarker { good };
                d.abilities.push(a);
            }
        }
        CardId::Astronomer => {
            let mut a = ability(Target::WorkPhase, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::End;
            a.limit = Limit::OncePerRound;
            a.effect = AbilityEffect::AwardEqualSizeLinePoints;
            d.abilities.push(a);
            d.unresolved_clauses.push("Independent multiple lines have no explicit final development ruling; this implementation awards the largest eligible line once per round (1/3/5), without progressive stacking.");
        }
        CardId::Freeloader => d.modifiers.push(Modifier::FirstPersonOccupiedAccess {
            forbidden_space: "starting_player",
        }),
        CardId::Glutton => {
            for target in [Target::FamilyFeed, Target::HarvestFeeding] {
                let mut a = ability(target, Selector::Owner, vec![]);
                if target == Target::HarvestFeeding {
                    a.trigger.boundary = Boundary::End;
                }
                a.execution = Execution::Optional;
                a.condition = Condition::FamilyFedNormallyInRound { round: 14 };
                a.effect = AbilityEffect::PayForPoints {
                    good: Food,
                    cost_per_point: std::num::NonZeroU32::new(3).expect("positive printed cost"),
                    maximum: 6,
                };
                d.abilities.push(a);
            }
        }
        CardId::Artisan => {
            let mut bonus = ability(
                Target::GoodsConvert,
                Selector::OwnerBuildingResourceToFoodByImprovement,
                vec![gain(Food, 2)],
            );
            bonus.limit = Limit::OncePerFullHarvest;
            d.abilities.push(bonus);
        }
        CardId::FeedPellets => {
            for animal in [Sheep, Boar, Cattle] {
                let mut recipe = inventory_recipe(
                    goods(&[(Vegetable, 1)]),
                    goods(&[(animal, 1)]),
                    Target::HarvestFeeding,
                    None,
                    ConversionCondition::OwnerInventoryGood {
                        good: animal,
                        minimum: 1,
                    },
                );
                recipe.limit = Limit::InputPerCardOpportunity { maximum: 1 };
                d.conversions.push(recipe);
            }
        }
        CardId::Seeress => d.modifiers.push(Modifier::PrivateNextRound),
        CardId::HandMill => d
            .conversions
            .push(recipe(Grain, 2, Target::HarvestFeeding, Some(2))),
        CardId::MasterBrewer => {
            d.conversions
                .push(recipe(Grain, 3, Target::HarvestFeeding, Some(1)))
        }
        CardId::SchnapsDistiller => {
            d.conversions
                .push(recipe(Vegetable, 5, Target::HarvestFeeding, Some(1)))
        }
        CardId::FishingRod => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpace { space: "fishing" },
            vec![Gain {
                good: Food,
                quantity: Quantity::ByRound {
                    from: 8,
                    earlier: 1,
                    later: 2,
                },
            }],
        )),
        CardId::Raft => d.abilities.push(receive_choice_ability(
            Target::ActionUse,
            Selector::OwnerActionSpace { space: "fishing" },
            vec![
                gain_option(Food, GainOptionCondition::Always),
                gain_option(Reed, GainOptionCondition::Always),
            ],
        )),
        CardId::Canoe => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpace { space: "fishing" },
            vec![gain(Food, 1), gain(Reed, 1)],
        )),
        CardId::GrainCart | CardId::CornScoop | CardId::SeedSeller => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpace {
                space: "grain_seeds",
            },
            vec![gain(Grain, if id == CardId::GrainCart { 2 } else { 1 })],
        )),
        CardId::Quarry => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpace {
                space: "day_laborer",
            },
            vec![gain(Stone, 3)],
        )),
        CardId::Swineherd => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpace { space: "wild_boar" },
            vec![gain(Boar, 1)],
        )),
        CardId::Cowherd => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpace { space: "cattle" },
            vec![gain(Cattle, 1)],
        )),
        CardId::LandAgent => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpace { space: "vegetable" },
            vec![gain(Grain, 1)],
        )),
        CardId::Undergardener => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpace {
                space: "day_laborer",
            },
            vec![gain(Vegetable, 1)],
        )),
        CardId::Magician => {
            for selector in [
                Selector::OwnerActionBranch {
                    space: "p5_build_room_or_traveling_players",
                    branch: ActionBranch::TravelingPlayers,
                },
                Selector::OwnerActionSpace {
                    space: "traveling_players",
                },
            ] {
                let mut a = ability(
                    Target::ActionUse,
                    selector,
                    vec![gain(Grain, 1), gain(Food, 1)],
                );
                a.condition = Condition::OwnerLastPersonPlacement;
                d.abilities.push(a);
            }
        }
        CardId::ActionArtist => {
            for animal in [Sheep, Boar, Cattle] {
                for selector in [
                    Selector::OwnerActionSpace {
                        space: "traveling_players",
                    },
                    Selector::OwnerActionBranch {
                        space: "p5_build_room_or_traveling_players",
                        branch: ActionBranch::TravelingPlayers,
                    },
                ] {
                    let mut a = ability(Target::ActionUse, selector, vec![]);
                    a.execution = Execution::Optional;
                    a.limit = Limit::OncePerWorkTurn;
                    a.effect = AbilityEffect::Convert {
                        bonus_points: 0,
                        input: goods(&[(animal, 1)]),
                        output: goods(&[(Food, 4)]),
                    };
                    d.abilities.push(a);
                }
            }
        }
        CardId::BigBacker => {
            let mut a = ability(Target::GoodsReceive, Selector::OtherPlayer, vec![]);
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::BuyReceivedAnimal;
            d.abilities.push(a);
        }
        CardId::Conjurer => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionBranch {
                space: "p5_build_room_or_traveling_players",
                branch: ActionBranch::TravelingPlayers,
            },
            vec![gain(Grain, 1)],
        )),
        CardId::BeachChair => {
            let mut trade = ability(
                Target::ActionUse,
                Selector::AnyPlayerActionSpace { space: "fishing" },
                vec![],
            );
            trade.execution = Execution::Optional;
            trade.effect = AbilityEffect::PayPlayerFoodForPoints {
                payer: FoodPointsPayer::TriggerActor,
                food: 1,
                points: 1,
            };
            d.abilities.push(trade);
        }
        CardId::WomanWeighingPearls => {
            let mut trade = ability(
                Target::ActionUse,
                Selector::OtherPlayerActionSpace { space: "fishing" },
                vec![],
            );
            trade.execution = Execution::Optional;
            trade.effect = AbilityEffect::PayPlayerFoodForPoints {
                payer: FoodPointsPayer::Owner,
                food: 1,
                points: 1,
            };
            d.abilities.push(trade);
        }
        CardId::Harlequin => {
            for (position, good) in [
                (1, Some(Vegetable)),
                (2, Some(Sheep)),
                (3, Some(Stone)),
                (4, None),
            ] {
                let mut reward = ability(
                    Target::ActionUse,
                    Selector::AnyPlayerActionBranch {
                        space: "p5_build_room_or_traveling_players",
                        branch: ActionBranch::TravelingPlayers,
                    },
                    vec![],
                );
                reward.condition = Condition::ActorRoundPosition { position };
                reward.effect = match good {
                    Some(good) => AbilityEffect::Receive {
                        gains: vec![gain(good, 1)],
                    },
                    None => AbilityEffect::AwardPoints { points: 1 },
                };
                d.abilities.push(reward);
            }
        }
        CardId::StreetMusician => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OtherPlayerActionBranch {
                space: "p5_build_room_or_traveling_players",
                branch: ActionBranch::TravelingPlayers,
            },
            vec![gain(Grain, 1)],
        )),
        CardId::SeasonalWorker => d.abilities.push(receive_choice_ability(
            Target::ActionUse,
            Selector::OwnerActionSpace {
                space: "day_laborer",
            },
            vec![
                gain_option(Grain, GainOptionCondition::Always),
                gain_option(Vegetable, GainOptionCondition::RoundAtLeast { minimum: 6 }),
            ],
        )),
        CardId::Greengrocer => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpace {
                space: "grain_seeds",
            },
            vec![gain(Vegetable, 1)],
        )),
        CardId::FishTrap => {
            // Fish Trap names Fishing and action spaces that directly provide
            // reed. The mixed five-player space is included once by identity.
            for space in ["fishing", "reed_bank", "p5_reed_stone_wood"] {
                d.abilities.push(ability(
                    Target::ActionUse,
                    Selector::OwnerActionSpace { space },
                    vec![gain(Food, 1)],
                ));
            }
        }
        CardId::Brook => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpaceAny {
                spaces: vec!["forest", "clay_pit", "reed_bank"],
            },
            vec![gain(Food, 1)],
        )),
        CardId::FamilyCounselor => {
            for (minimum, good) in [(2, Food), (3, Grain), (4, Vegetable)] {
                let mut a = ability(Target::WorkPhase, Selector::Owner, vec![gain(good, 1)]);
                a.trigger.boundary = Boundary::End;
                a.condition = Condition::WorkFamilySameBoardCount {
                    minimum,
                    maximum: (minimum < 4).then_some(minimum),
                };
                d.abilities.push(a);
            }
        }
        CardId::Stage => {
            let mut a = ability(Target::WorkPhase, Selector::Owner, vec![gain(Food, 1)]);
            a.trigger.boundary = Boundary::End;
            a.condition = Condition::WorkFamilyOnAllBoards;
            d.abilities.push(a);
        }
        CardId::FounderOfTheOrder => {
            let mut a = ability(
                Target::WorkPhase,
                Selector::Owner,
                vec![gain(Food, 2), gain(Grain, 1)],
            );
            a.trigger.boundary = Boundary::End;
            a.condition = Condition::WorkUsedFirstAndLastRoundCards;
            d.abilities.push(a);
        }
        CardId::Recluse => {
            let mut a = ability(Target::WorkPhase, Selector::Owner, vec![gain(Food, 1)]);
            a.trigger.boundary = Boundary::End;
            a.condition = Condition::WorkVerticalColumn;
            d.abilities.push(a);
        }
        CardId::Necklace => {
            let mut a = ability(Target::WorkPhase, Selector::Owner, vec![gain(Food, 1)]);
            a.trigger.boundary = Boundary::End;
            a.condition = Condition::WorkOrthogonallyAdjacent;
            d.abilities.push(a);
        }
        CardId::AnimalWelfarist => {
            let mut a = ability(
                Target::WorkPhase,
                Selector::Owner,
                vec![gain(Sheep, 1), gain(Boar, 1), gain(Cattle, 1)],
            );
            a.trigger.boundary = Boundary::End;
            a.condition = Condition::WorkUsedStableAndFenceSpaces;
            d.abilities.push(a);
        }
        CardId::ParquetSetter => {
            let mut wood = ability(Target::WorkPhase, Selector::Owner, vec![gain(Wood, 1)]);
            wood.trigger.boundary = Boundary::End;
            wood.condition = Condition::WorkUnusedFarmSpacesDecreased { minimum: 1 };
            d.abilities.push(wood);
            let mut food = ability(Target::WorkPhase, Selector::Owner, vec![gain(Food, 1)]);
            food.trigger.boundary = Boundary::End;
            food.condition = Condition::WorkUnusedFarmSpacesDecreased { minimum: 2 };
            d.abilities.push(food);
        }
        CardId::OldMaster => {
            let mut stone = ability(Target::WorkPhase, Selector::Owner, vec![gain(Stone, 1)]);
            stone.trigger.boundary = Boundary::Start;
            stone.condition = Condition::WorkPrintedForestAtLeastInRounds {
                amount: 6,
                rounds: vec![3, 4, 5, 6, 7],
            };
            let mut wood = ability(Target::WorkPhase, Selector::Owner, vec![gain(Wood, 1)]);
            wood.trigger.boundary = Boundary::Start;
            wood.condition = Condition::WorkPrintedForestBelowInRounds {
                amount: 6,
                rounds: vec![3, 4, 5, 6, 7],
            };
            d.abilities.push(stone);
            d.abilities.push(wood);
        }
        CardId::Grafter => {
            let mut a = ability(
                Target::HarvestBreeding,
                Selector::Owner,
                vec![
                    Gain {
                        good: Grain,
                        quantity: Quantity::ByOwnedGoodCount {
                            good: Grain,
                            thresholds: [
                                QuantityThreshold {
                                    minimum: 2,
                                    amount: 1,
                                },
                                QuantityThreshold {
                                    minimum: u32::MAX,
                                    amount: 0,
                                },
                            ],
                        },
                    },
                    Gain {
                        good: Vegetable,
                        quantity: Quantity::ByOwnedGoodCount {
                            good: Vegetable,
                            thresholds: [
                                QuantityThreshold {
                                    minimum: 2,
                                    amount: 1,
                                },
                                QuantityThreshold {
                                    minimum: u32::MAX,
                                    amount: 0,
                                },
                            ],
                        },
                    },
                ],
            );
            a.trigger.boundary = Boundary::During;
            a.condition = Condition::OwnerHasAtLeastAny {
                goods: vec![Grain, Vegetable],
                amount: 2,
            };
            a.execution = Execution::Mandatory;
            d.abilities.push(a);
        }
        CardId::GrandPensionary => {
            let mut a = ability(Target::WorkPhase, Selector::AnyPlayer, vec![]);
            a.trigger.boundary = Boundary::Before;
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerRound;
            a.effect = AbilityEffect::MarkGrandPensionarySpaces;
            d.abilities.push(a);
        }
        CardId::GovernorGeneral => d.modifiers.push(Modifier::EndScore {
            rule: EndScoreRule::GovernorGeneral,
        }),
        CardId::CheeseCarrier => {
            let mut a = ability(
                Target::HarvestBreeding,
                Selector::Owner,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByOtherPlayersSheepOwnersCeilingPlusCattleOwners,
                }],
            );
            a.trigger.boundary = Boundary::During;
            a.execution = Execution::Mandatory;
            d.abilities.push(a);
        }
        CardId::MilkingShed => {
            let mut a = ability(
                Target::HarvestField,
                Selector::Owner,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByAllPlayersAnimalDivisors {
                        sheep_per: 5,
                        cattle_per: 3,
                    },
                }],
            );
            a.trigger.boundary = Boundary::Start;
            a.execution = Execution::Mandatory;
            d.abilities.push(a);
        }
        CardId::Rancher => {
            let mut a = ability(
                Target::RoundStartPhase,
                Selector::Owner,
                vec![gain(Wood, 1)],
            );
            a.trigger.boundary = Boundary::Before;
            a.condition = Condition::OwnerUsedFarmSpacesStrictlyGreatest;
            d.abilities.push(a);
        }
        CardId::BigBangTheorist => {
            let mut a = ability(
                Target::Harvest,
                Selector::Owner,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByOtherPlayersUnusedFarmSpacesAtMost {
                        thresholds: [10, 8, 6, 3, 0],
                    },
                }],
            );
            a.trigger.boundary = Boundary::Start;
            d.abilities.push(a);
        }
        CardId::HobbyMathematician => {
            for (good, amounts) in [(Wood, [7, 8, 9]), (Clay, [6, 7, 8])] {
                let mut a = ability(Target::WorkPhase, Selector::Owner, vec![gain(good, 1)]);
                a.trigger.boundary = Boundary::Start;
                a.condition = Condition::WorkAccumulationExactly { good, amounts };
                d.abilities.push(a);
            }
        }
        CardId::Amazon => {
            for (round, animal) in [(7, Sheep), (9, Boar), (11, Cattle)] {
                let mut a = ability(
                    Target::ActionUse,
                    Selector::OwnerActionSpace { space: "fishing" },
                    vec![gain(animal, 1)],
                );
                a.condition = Condition::RoundIn {
                    rounds: vec![round],
                };
                d.abilities.push(a);
            }
            let mut a = receive_choice_ability(
                Target::ActionUse,
                Selector::OwnerActionSpace { space: "fishing" },
                vec![
                    gain_option(Sheep, GainOptionCondition::Always),
                    gain_option(Boar, GainOptionCondition::Always),
                    gain_option(Cattle, GainOptionCondition::Always),
                ],
            );
            a.condition = Condition::RoundIn { rounds: vec![13] };
            d.abilities.push(a);
        }
        CardId::ClayPit => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerActionSpace {
                space: "day_laborer",
            },
            vec![gain(Clay, 3)],
        )),
        CardId::Millstone => {
            let mut a = ability(Target::BreadBake, Selector::Owner, vec![gain(Food, 2)]);
            a.condition = Condition::ActualConvertedAtLeast {
                good: Grain,
                amount: 1,
            };
            d.abilities.push(a);
        }
        CardId::BreadSeller => {
            let mut a = ability(
                Target::BreadBake,
                Selector::AnyPlayer,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByConversionInput {
                        good: Grain,
                        per_input: 1,
                    },
                }],
            );
            a.condition = Condition::ActualConvertedAtLeast {
                good: Grain,
                amount: 1,
            };
            d.abilities.push(a);
        }
        CardId::BreadPaddle => {
            let mut a = ability(Target::CardPlay, Selector::OwnerOccupationPlay, vec![]);
            a.effect = AbilityEffect::BakeOpportunity;
            a.execution = Execution::Optional;
            d.abilities.push(a);
        }
        CardId::Ram => {
            let mut feed = ability(Target::HarvestFeeding, Selector::Owner, vec![]);
            feed.trigger.boundary = Boundary::During;
            feed.execution = Execution::Optional;
            feed.limit = Limit::OncePerRound;
            feed.effect = AbilityEffect::PayThenReceive {
                cost: goods(&[(Food, 1)]),
                gains: vec![],
            };
            d.abilities.push(feed);
            let mut breed = ability(Target::Round, Selector::Owner, vec![]);
            breed.trigger.boundary = Boundary::End;
            breed.condition = Condition::RoundIn {
                rounds: vec![6, 8, 10, 12],
            };
            breed.effect = AbilityEffect::ExtraBreeding {
                animal: Animal::Sheep,
            };
            d.abilities.push(breed);
        }
        CardId::PigBreeder | CardId::CattleBreeder => {
            let mut a = ability(Target::Round, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::End;
            a.condition = Condition::RoundIn { rounds: vec![12] };
            a.effect = AbilityEffect::ExtraBreeding {
                animal: if id == CardId::PigBreeder {
                    Animal::Boar
                } else {
                    Animal::Cattle
                },
            };
            d.abilities.push(a);
        }
        CardId::AnimalBreeder => {
            for (animal, price) in [(Sheep, 1), (Boar, 2), (Cattle, 3)] {
                let mut a = ability(Target::FenceBuild, Selector::Owner, vec![]);
                a.execution = Execution::Optional;
                a.limit = Limit::OncePerWorkTurn;
                a.condition = Condition::NewPastureWithPreviouslyUnusedCell;
                a.effect = AbilityEffect::PayThenReceive {
                    cost: goods(&[(Food, price)]),
                    gains: vec![gain(animal, 2)],
                };
                d.abilities.push(a);
            }
        }
        CardId::ShepherdsCrook => {
            let mut a = ability(
                Target::FenceBuild,
                Selector::Owner,
                vec![Gain {
                    good: Sheep,
                    quantity: Quantity::ByNewLargePastures { each: 2 },
                }],
            );
            a.condition = Condition::ActualFencesBuiltAtLeast { amount: 1 };
            d.abilities.push(a);
        }
        CardId::AnimalFeed => {
            let mut a = ability(
                Target::FinalScoring,
                Selector::Owner,
                [Sheep, Boar, Cattle]
                    .into_iter()
                    .map(|good| Gain {
                        good,
                        quantity: Quantity::ByOwnedGoodCount {
                            good,
                            thresholds: [
                                QuantityThreshold {
                                    minimum: 1,
                                    amount: 1,
                                },
                                QuantityThreshold {
                                    minimum: 2,
                                    amount: 1,
                                },
                            ],
                        },
                    })
                    .collect(),
            );
            a.trigger.boundary = Boundary::Before;
            a.condition = Condition::OwnerHasAtLeastAny {
                goods: vec![Sheep, Boar, Cattle],
                amount: 1,
            };
            d.abilities.push(a);
        }
        CardId::TenantFarmer => {
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::AnimalLoanPenalty {
                    animals: [Animal::Sheep, Animal::Boar, Animal::Cattle],
                    suppressed_by: Some(CardId::YeomanFarmer),
                },
            });
            let mut a = ability(Target::FinalScoring, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerSource;
            a.effect = AbilityEffect::ReturnAnimals {
                animals: vec![Sheep, Boar, Cattle],
            };
            d.abilities.push(a.clone());
            a.trigger = Trigger {
                target: Target::Game,
                boundary: Boundary::During,
            };
            d.abilities.push(a);
        }
        CardId::EmergencyHousing => {
            d.prerequisite = Prerequisite::BuiltStables { minimum: 1 };
            let mut convert = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            convert.effect = AbilityEffect::FarmCardAction {
                action: crate::z_animal_fences::FarmCardAction::ConvertStableToFamilyRoom,
            };
            d.abilities.push(convert);
        }
        CardId::Therapist => {
            let mut extra = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            extra.execution = Execution::Optional;
            extra.effect = AbilityEffect::GrantAction {
                action: GrantedAction::AfterPayingSupply {
                    payment: goods(&[(Food, 2)]),
                    action: Box::new(GrantedAction::PlayCard {
                        allow_minor: false,
                        allow_occupation: true,
                        occupation_food_cost: 0,
                    }),
                },
            };
            d.abilities.push(extra);
            let mut replace = ability(
                Target::CardPlay,
                Selector::OtherPlayerOccupationPlay,
                vec![],
            );
            replace.trigger.boundary = Boundary::Before;
            replace.execution = Execution::Optional;
            replace.effect = AbilityEffect::ReplaceOccupation;
            d.abilities.push(replace);
        }
        CardId::FiveYearPlan => {
            d.prerequisite = Prerequisite::OccupationsAndEmptyPhysicalFields {
                occupations: 2,
                fields: 1,
            };
            let mut claim = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            claim.effect = AbilityEffect::FarmCardAction {
                action: crate::z_animal_fences::FarmCardAction::ClaimField,
            };
            d.abilities.push(claim);
            d.abilities.push(granted_action_ability(
                Target::CardPlay,
                Boundary::After,
                Selector::OwnerSourcePlay,
                Condition::Always,
                GrantedAction::SowFiveYearPlan,
            ));
        }
        CardId::BeeKeeper => {
            let mut food = ability(Target::HarvestFeeding, Selector::Owner, vec![gain(Food, 1)]);
            food.trigger.boundary = Boundary::During;
            food.condition = Condition::OwnerHasBeeStable;
            d.abilities.push(food);
        }
        CardId::WineCellar => {
            d.prerequisite = Prerequisite::UnfencedStables { minimum: 1 };
            let mut convert = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            convert.effect = AbilityEffect::FarmCardAction {
                action: crate::z_animal_fences::FarmCardAction::ConvertStableToWineCellar,
            };
            d.abilities.push(convert);
            let mut income = ability(Target::HarvestField, Selector::Owner, vec![gain(Food, 2)]);
            income.trigger.boundary = Boundary::During;
            d.abilities.push(income);
        }
        CardId::WagonFort | CardId::HopsField => {
            let hops = id == CardId::HopsField;
            if hops {
                d.prerequisite = Prerequisite::EmptyPhysicalFields { minimum: 1 };
            }
            let mut place = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            place.execution = Execution::Optional;
            place.effect = AbilityEffect::FarmCardAction {
                action: if hops {
                    crate::z_animal_fences::FarmCardAction::PlaceHopsField
                } else {
                    crate::z_animal_fences::FarmCardAction::PlaceWagonFort
                },
            };
            d.abilities.push(place);
            if hops {
                d.modifiers.push(Modifier::EndScore {
                    rule: EndScoreRule::HopsFencePieces,
                });
            } else {
                let mut give_back = ability(Target::Game, Selector::Owner, vec![]);
                give_back.trigger.boundary = Boundary::During;
                give_back.execution = Execution::Optional;
                give_back.effect = AbilityEffect::FarmCardAction {
                    action: crate::z_animal_fences::FarmCardAction::ReturnWagonFort,
                };
                d.abilities.push(give_back);
            }
        }
        CardId::WitchesDanceGround => {
            d.prerequisite = Prerequisite::Occupations { minimum: 3 };
            let mut change = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            change.effect = AbilityEffect::FarmCardAction {
                action: crate::z_animal_fences::FarmCardAction::ChangeFarmLand,
            };
            d.abilities.push(change);
        }
        CardId::Maypole => {
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::StandingMaypole { points: 2 },
            });
            let mut place = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            place.effect = AbilityEffect::FarmCardAction {
                action: crate::z_animal_fences::FarmCardAction::PlaceMaypole,
            };
            d.abilities.push(place);
            let mut tip = ability(Target::Game, Selector::Owner, vec![]);
            tip.trigger.boundary = Boundary::During;
            tip.execution = Execution::Optional;
            tip.effect = AbilityEffect::FarmCardAction {
                action: crate::z_animal_fences::FarmCardAction::TipMaypole,
            };
            d.abilities.push(tip);
        }
        CardId::DozingBull => {
            let mut move_fences = ability(Target::Game, Selector::Owner, vec![]);
            move_fences.trigger.boundary = Boundary::During;
            move_fences.execution = Execution::Optional;
            move_fences.effect = AbilityEffect::FarmCardAction {
                action: crate::z_animal_fences::FarmCardAction::RearrangeFences,
            };
            d.abilities.push(move_fences);
        }
        CardId::Barbecue => {
            d.play_disposition = PlayDisposition::PassLeft;
            for (animal, rate) in [(Sheep, 3), (Boar, 4), (Cattle, 5)] {
                let mut conversion = recipe(animal, rate, Target::CardPlay, None);
                conversion.limit = Limit::InputPerCardOpportunity { maximum: 5 };
                d.conversions.push(conversion);
            }
        }
        CardId::Taxidermist => {
            for animal in [Sheep, Boar, Cattle] {
                let mut a = ability(
                    Target::GoodsConvert,
                    Selector::OwnerAnimalToFoodConversion,
                    vec![],
                );
                a.execution = Execution::Optional;
                a.effect = AbilityEffect::StoreConvertedAnimals { animal };
                d.abilities.push(a);
            }
        }
        CardId::Tanner => {
            for (animal, thresholds) in [(Animal::Boar, [2, 4, 6]), (Animal::Cattle, [2, 3, 4])] {
                d.modifiers.push(Modifier::EndScore {
                    rule: EndScoreRule::StoredAnimalThresholds { animal, thresholds },
                });
                let mut a = ability(
                    Target::GoodsConvert,
                    Selector::OwnerAnimalToFoodConversion,
                    vec![],
                );
                a.effect = AbilityEffect::StoreConvertedAnimals {
                    animal: animal.good(),
                };
                d.abilities.push(a);
            }
        }
        CardId::SchnitzelMallet => {
            let mut a = ability(
                Target::GoodsConvert,
                Selector::OwnerConversionByPanIconImprovement,
                vec![],
            );
            a.effect = AbilityEffect::RewardConversionInput {
                good: Cattle,
                food_per_input: 1,
                points_per_input: 1,
            };
            d.abilities.push(a);
        }
        CardId::Lederhosen => {
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::StoredFoodFamilyBonus,
            });
            let mut a = ability(
                Target::GoodsConvert,
                Selector::OwnerAnimalToFoodConversion,
                vec![],
            );
            a.effect = AbilityEffect::StoreSheepConversionFood;
            d.abilities.push(a);
        }
        CardId::BasinMaker | CardId::Pelts => {
            let rule = if id == CardId::BasinMaker {
                ConversionStoreRule::BasinWood
            } else {
                ConversionStoreRule::PeltFood
            };
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::StoredConversionGoods { rule },
            });
            let mut a = ability(
                Target::GoodsConvert,
                Selector::OwnerAnimalToFoodConversion,
                vec![],
            );
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::StoreConversionGoods { rule };
            d.abilities.push(a);
        }
        CardId::SpitRoast => {
            let mut a = ability(
                Target::GoodsConvert,
                Selector::OwnerAnimalToFoodConversion,
                vec![gain(Food, 1)],
            );
            a.condition = Condition::DuringHarvestFeeding;
            a.limit = Limit::OncePerFeedingOpportunity;
            d.abilities.push(a);
        }
        CardId::Veterinarian => {
            let mut a = ability(Target::Round, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.effect = AbilityEffect::DrawAnimals;
            d.abilities.push(a);
        }
        CardId::BrushMaker => {
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::StoredAnimalThresholds {
                    animal: Animal::Boar,
                    thresholds: [2, 3, 4],
                },
            });
            let mut a = ability(
                Target::GoodsConvert,
                Selector::OwnerAnimalToFoodConversion,
                vec![],
            );
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::StoreConvertedAnimals { animal: Boar };
            d.abilities.push(a);
        }
        CardId::ReedNursery => {
            let mut exchange = ability(Target::FinalScoring, Selector::Owner, vec![]);
            exchange.trigger.boundary = Boundary::Start;
            exchange.execution = Execution::Optional;
            exchange.limit = Limit::OncePerSource;
            exchange.effect = AbilityEffect::ExchangeNurseryReed;
            d.abilities.push(exchange);
        }
        CardId::HideFarmer => {
            let mut a = ability(Target::FinalScoring, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerSource;
            a.effect = AbilityEffect::PayUnusedCells;
            d.abilities.push(a);
        }
        CardId::Borrower => {
            let mut a = ability(Target::Game, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::During;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::RepayBegging { food_cost: 3 };
            d.abilities.push(a);
        }
        CardId::Mendicant => {
            d.unresolved_clauses.push("Ordering between this end-of-game effect and the start of final scoring remains undefined.");
            let mut a = ability(Target::FinalScoring, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::DiscardBegging { maximum: 2 };
            d.abilities.push(a);
        }
        CardId::MasterBaker => {
            let mut other = ability(
                Target::BreadBake,
                Selector::OtherPlayerPositiveBreadBake,
                vec![],
            );
            other.condition = Condition::OwnerHasBreadIconImprovement;
            other.effect = AbilityEffect::BakeOpportunity;
            other.execution = Execution::Optional;
            d.abilities.push(other);
            d.abilities.push(ability(
                Target::BreadBake,
                Selector::OwnerBreadBakeExceptSource { card: id },
                vec![gain(Food, 1)],
            ));
        }
        CardId::ThePortLeHavre => {
            let mut trade = ability(Target::BreadBake, Selector::OwnerPositiveBreadBake, vec![]);
            trade.execution = Execution::Optional;
            trade.effect = AbilityEffect::ExchangeEqualQuantity {
                input: Clay,
                output: Stone,
                maximum: 2,
            };
            d.abilities.push(trade);
        }
        CardId::Baguette => {
            let mut a = ability(Target::HarvestFeeding, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.condition = Condition::OwnerHasBreadIconImprovement;
            a.effect = AbilityEffect::PayToBake {
                cost: goods(&[(Wood, 1)]),
            };
            a.execution = Execution::Optional;
            d.abilities.push(a);
        }
        CardId::Baker => {
            let mut a = ability(Target::HarvestFeeding, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.condition = Condition::OwnerHasBreadIconImprovement;
            a.effect = AbilityEffect::BakeOpportunity;
            a.execution = Execution::Optional;
            d.abilities.push(a);
        }
        CardId::CharcoalBurner => d.abilities.push(ability(
            Target::CardPlay,
            Selector::AnyBreadIconImprovementPlayed,
            vec![gain(Food, 1), gain(Wood, 1)],
        )),
        CardId::WritingDesk => {
            let mut a = ability(Target::CardPlay, Selector::OwnerOccupationPlay, vec![]);
            a.condition = Condition::OnActionSpace {
                spaces: vec![
                    "occupation",
                    "p5_occupation_or_family_growth",
                    crate::action_spaces::PRIVATE_SCHOOL_SPACE,
                ],
            };
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::GrantAction {
                action: GrantedAction::PlayCard {
                    occupation_food_cost: 2,
                    allow_occupation: true,
                    allow_minor: false,
                },
            };
            d.abilities.push(a);
        }
        CardId::Layabout => d.modifiers.push(Modifier::SkipNextFullHarvest),
        CardId::WaterMill => d.modifiers.push(Modifier::SharedFieldConversion {
            rule: crate::shared_conversions::SharedFieldConversionRule {
                input: Grain,
                input_amount: 1,
                output: Food,
                output_amount: 3,
                owner_fee: 1,
            },
        }),
        CardId::TravelingSalesman => d
            .modifiers
            .push(Modifier::ReplaceOriginalImprovementOpportunity),
        CardId::Businessman => {
            let mut a = ability(
                Target::CardPlay,
                Selector::OwnerMinorImprovementOpportunityPlay,
                vec![],
            );
            a.condition = Condition::OnActionSpace {
                spaces: vec!["starting_player"],
            };
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerWorkTurn;
            a.effect = AbilityEffect::ContinueOriginalImprovements;
            d.abilities.push(a);
        }
        CardId::Merchant => {
            let mut a = ability(
                Target::CardPlay,
                Selector::OwnerImprovementOpportunityPlay,
                vec![],
            );
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::RepeatImprovement { food_cost: 1 };
            d.abilities.push(a);
        }
        CardId::Educator => {
            let mut a = ability(
                Target::CardPlay,
                Selector::OtherPlayerOccupationPlay,
                vec![],
            );
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::EducateOccupation;
            d.abilities.push(a);
        }
        CardId::Attic | CardId::Cookies => {
            let (target, material) = if id == CardId::Attic {
                (Target::HouseExtend, Wood)
            } else {
                (Target::BreadBake, Food)
            };
            let mut placement = ability(target, Selector::Owner, vec![]);
            placement.execution = Execution::Optional;
            placement.effect = AbilityEffect::PlaceRoomMarker { material };
            d.abilities.push(placement);
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::RoomMarkers,
            });
        }
        CardId::EdibleRoots => d.abilities.push(ability(
            Target::GoodsReceive,
            Selector::OwnerEmptiedCropFields,
            vec![Gain {
                good: Food,
                quantity: Quantity::ByEmptiedCropFields,
            }],
        )),
        CardId::ResourceSeller => {
            let mut a = ability(Target::GoodsReceive, Selector::Owner, vec![]);
            a.effect = AbilityEffect::ReceiveGoodsSequence {
                top_first: &crate::resource_seller::TOP_FIRST,
            };
            d.abilities.push(a);
        }
        CardId::Pieceworker => {
            let mut a = ability(Target::GoodsTake, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::During;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::BuyActionGoods;
            d.abilities.push(a);
        }
        CardId::Bookshelf | CardId::Patron => {
            let mut a = ability(
                Target::CardPlay,
                Selector::OwnerOccupationPlay,
                vec![gain(Food, if id == CardId::Bookshelf { 3 } else { 2 })],
            );
            a.trigger.boundary = Boundary::Before;
            d.abilities.push(a);
        }
        CardId::GypsyCrock => {
            d.abilities.push(ability(
                Target::GoodsConvert,
                Selector::OwnerConversionByPanIconImprovement,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByConversionInputPairs,
                }],
            ));
        }
        CardId::GiantPumpkin => {
            let mut a = ability(Target::Game, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::During;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::WithdrawStoredCrop;
            d.abilities.push(a);
            d.modifiers.push(Modifier::StoredCropEndBonus {
                crop: crate::farm::Crop::Vegetable,
                points: 2,
            });
        }
        CardId::PumpkinOil => {
            d.prerequisite = Prerequisite::VegetableFields { minimum: 1 };
            let mut a = ability(Target::Game, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::During;
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerRound;
            a.effect = AbilityEffect::StoreStockCrop {
                crop: crate::farm::Crop::Vegetable,
                food: 3,
                maximum: 3,
            };
            d.abilities.push(a);
        }
        CardId::Scarecrow => d.modifiers.push(Modifier::PairedGrainSow),
        CardId::Herald => d.modifiers.push(Modifier::PrivateRoundOrder),
        CardId::Robber | CardId::SunriseHerder => d.modifiers.push(Modifier::SkipWorkTurn),
        CardId::Spices => {
            let mut a = ability(
                Target::GoodsConvert,
                Selector::OwnerConversionByPanIconImprovement,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByConversionInput {
                        good: Vegetable,
                        per_input: 1,
                    },
                }],
            );
            a.condition = Condition::ActualConvertedAtLeast {
                good: Vegetable,
                amount: 1,
            };
            d.abilities.push(a);
        }
        CardId::Slaughterhouse | CardId::Slaughterman => {
            d.abilities.push(ability(
                Target::GoodsConvert,
                Selector::OtherPlayerAnimalToFoodConversion,
                vec![gain(Food, 1)],
            ));
            d.modifiers.push(Modifier::FeedLast);
        }
        CardId::Outrider => d.abilities.push(ability(
            Target::ActionUse,
            Selector::OwnerCurrentRoundActionSpace,
            vec![gain(Grain, 1)],
        )),
        CardId::Plane => {
            let mut a = ability(
                Target::GoodsConvert,
                Selector::OwnerGoodToFoodConversionByCards {
                    good: Wood,
                    cards: vec![CardId::Joinery, CardId::Sawmill, CardId::Cabinetmaker],
                },
                vec![],
            );
            a.effect = AbilityEffect::ChoosePayOrReceive {
                free_gains: vec![gain(Food, 1)],
                cost: goods(&[(Wood, 1)]),
                paid_gains: vec![gain(Food, 2)],
            };
            d.abilities.push(a);
        }
        CardId::WoodenCrane => {
            for space in ["stone_1", "stone_2"] {
                let mut a = ability(
                    Target::ActionUse,
                    Selector::OwnerActionSpace { space },
                    vec![],
                );
                a.effect = AbilityEffect::ChoosePayOrReceive {
                    free_gains: vec![gain(Stone, 1)],
                    cost: goods(&[(Food, 1)]),
                    paid_gains: vec![gain(Stone, 2)],
                };
                d.abilities.push(a);
            }
        }
        CardId::AnimalDealer => {
            for (space, animal) in [("sheep", Sheep), ("wild_boar", Boar), ("cattle", Cattle)] {
                let mut a = ability(
                    Target::ActionUse,
                    Selector::OwnerActionSpace { space },
                    vec![],
                );
                a.execution = Execution::Optional;
                a.effect = AbilityEffect::PayThenReceive {
                    cost: goods(&[(Food, 1)]),
                    gains: vec![gain(animal, 1)],
                };
                d.abilities.push(a);
            }
        }
        CardId::SheepFarmer => {
            let mut receipt = ability(
                Target::GoodsTake,
                Selector::OwnerTakeFromAction { good: Sheep },
                vec![gain(Sheep, 1)],
            );
            receipt.condition = Condition::ActualTakenAtLeast {
                good: Sheep,
                amount: 1,
            };
            d.abilities.push(receipt);
            d.conversions.push(inventory_recipe(
                goods(&[(Sheep, 3)]),
                goods(&[(Boar, 1), (Cattle, 1)]),
                Target::Game,
                None,
                ConversionCondition::OutsideBreeding,
            ));
        }
        CardId::MasterBakersApprentice => {
            let mut a = ability(
                Target::BreadBake,
                Selector::OtherPlayerPositiveBreadBake,
                vec![gain(Food, 1)],
            );
            a.condition = Condition::BakingOnOwnerMarkedActionSpace;
            d.abilities.push(a);
        }
        CardId::Opportunist => {
            for condition in [
                Condition::OwnerFinalPlacementAction,
                Condition::OwnerFinalMovementAction,
            ] {
                let mut a = ability(Target::ActionUse, Selector::Owner, vec![]);
                a.trigger.boundary = Boundary::End;
                a.execution = Execution::Optional;
                a.condition = condition;
                a.effect = AbilityEffect::ChooseNewActionResource;
                a.limit = Limit::OncePerRound;
                d.abilities.push(a);
            }
        }
        CardId::LateSleeper => d.modifiers.push(Modifier::ChooseRoundLatePlacement),
        CardId::BeguineCourtyard => d.modifiers.push(Modifier::AdultsForCourtyardHouse),
        CardId::LateBloomer => d.modifiers.push(Modifier::AdultFamilyGrowthBelowAllOthers),
        CardId::EastIndiaCompany => {
            let mut draw = ability(Target::Round, Selector::Owner, vec![]);
            draw.trigger.boundary = Boundary::Before;
            draw.limit = Limit::OncePerRound;
            draw.effect = AbilityEffect::EastIndiaCompanyDraw;
            d.abilities.push(draw);
        }
        CardId::Poorhouse => {
            let mut receive = ability(Target::Round, Selector::Owner, vec![]);
            receive.trigger.boundary = Boundary::Start;
            receive.effect = AbilityEffect::PoorhouseDraw;
            d.abilities.push(receive);
        }
        CardId::Stockpile => {
            d.modifiers.push(Modifier::ReturnPersonalFood);
            let mut receive = ability(Target::Round, Selector::Owner, vec![]);
            receive.trigger.boundary = Boundary::Before;
            receive.effect = AbilityEffect::StockpileRoundGoods;
            d.abilities.push(receive);
        }
        CardId::Pilgrim => {
            d.modifiers.push(Modifier::ReturnPersonalResources);
            let mut a = ability(Target::Round, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerRound;
            a.effect = AbilityEffect::ChooseZeroStockReward;
            d.abilities.push(a);
        }
        CardId::Vegetarian => {
            d.modifiers.push(Modifier::ForbidAnimalToFoodConversion);
            d.abilities.push(ability(
                Target::GoodsConvert,
                Selector::OwnerCropToFoodConversion,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByCropToFoodInput,
                }],
            ));
        }
        CardId::BeerTable => {
            d.prerequisite = Prerequisite::NoOwnedGrain;
            let mut a = ability(Target::HarvestField, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::End;
            a.limit = Limit::OncePerFullHarvest;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::PayForPointsWithGoods {
                costs: vec![goods(&[(Grain, 1)])],
                points: 2,
                other_receipt: goods(&[(Food, 1)]),
            };
            d.abilities.push(a);
        }
        CardId::BowlerHat => d.modifiers.push(Modifier::ActionSpaceFoodFee {
            space: "fishing",
            amount: 1,
        }),
        CardId::SteamEngine => {
            let mut a = ability(Target::ActionUse, Selector::Owner, vec![]);
            a.condition = Condition::OwnerLastPersonPlacement;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::BakeOpportunity;
            d.abilities.push(a);
        }
        CardId::ComicShop => d.modifiers.push(Modifier::AdditionalActionSpace {
            rule: crate::action_spaces::AdditionalActionSpaceRule {
                id: crate::action_spaces::COMIC_SHOP_SPACE,
                name: "Comic Shop",
                reward: crate::action_spaces::AdditionalActionSpaceReward::ComicShop,
                other_player_food_fee: 0,
            },
        }),
        CardId::BeerParlor => {
            let mut a = ability(Target::ReturnHome, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerRound;
            a.effect = AbilityEffect::Convert {
                bonus_points: 0,
                input: goods(&[(Grain, 1)]),
                output: goods(&[(Food, 3)]),
            };
            d.abilities.push(a);
        }
        CardId::BeerMuseum => {
            d.prerequisite = Prerequisite::OwnedGrain { minimum: 2 };
            let mut conversion = inventory_recipe(
                goods(&[(Grain, 1)]),
                Inventory::new(),
                Target::HarvestFeeding,
                Some(1),
                ConversionCondition::Always,
            );
            conversion.deferred_output_per_unit = goods(&[(Food, 6)]);
            d.conversions.push(conversion);
        }
        CardId::Mathematician => {
            let mut a = ability(Target::ReplenishPhase, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::End;
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerRound;
            a.effect = AbilityEffect::TakeMatchedAccumulation { minimum_round: 6 };
            d.abilities.push(a);
        }
        CardId::WoodDistributor => {
            let mut a = ability(Target::WorkPhase, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::DistributeActionSpaceGoods {
                good: Wood,
                from: "forest",
                destinations: vec!["clay_pit", "reed_bank", "fishing"],
            };
            d.abilities.push(a);
        }
        CardId::Foreman => {
            let mut a = ability(Target::WorkPhase, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::Start;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::PlaceGoodsOnActionSpace {
                goods: goods(&[(Food, 1)]),
                payment: Inventory::new(),
                reward: Inventory::new(),
            };
            d.abilities.push(a);
        }
        CardId::CheeseSeller => {
            for animal in [Sheep, Cattle] {
                let mut purchase = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
                purchase.execution = Execution::Optional;
                purchase.effect = AbilityEffect::PayThenReceive {
                    cost: goods(&[(Food, 1)]),
                    gains: vec![gain(animal, 1)],
                };
                d.abilities.push(purchase);
            }
            let mut reward = ability(Target::Round, Selector::Owner, vec![gain(Food, 1)]);
            reward.trigger.boundary = Boundary::End;
            reward.condition = Condition::OwnerCheeseHerdMeetsRound;
            d.abilities.push(reward);
        }
        CardId::Navvy => {
            let mut purchase = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            purchase.execution = Execution::Optional;
            purchase.effect = AbilityEffect::PayThenReceive {
                cost: goods(&[(Food, 1)]),
                gains: vec![gain(Grain, 1)],
            };
            d.abilities.push(purchase);
            let mut plow = granted_action_ability(
                Target::CropSow,
                Boundary::After,
                Selector::Owner,
                Condition::Always,
                GrantedAction::Plow {
                    maximum_fields: 1,
                    cost: Inventory::new(),
                },
            );
            plow.limit = Limit::OncePerRound;
            d.abilities.push(plow);
        }
        CardId::FieldWorker => d.abilities.push(ability(
            Target::CropSow,
            Selector::OtherPlayer,
            vec![gain(Food, 1)],
        )),
        CardId::Stockman => {
            for (count, good) in [(2, Cattle), (3, Boar), (4, Sheep)] {
                let mut a = ability(Target::StableBuild, Selector::Owner, vec![gain(good, 1)]);
                a.condition = Condition::StableCountCrossed { count };
                d.abilities.push(a);
            }
        }
        CardId::Midwife => {
            let mut a = ability(
                Target::FamilyGrowth,
                Selector::OtherPlayer,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByFamilyDifference {
                        from: 2,
                        smaller: 1,
                        at_least: 2,
                    },
                }],
            );
            a.condition = Condition::ActorFamilyExceedsOwner;
            d.abilities.push(a);
        }
        CardId::MarketCrier => {
            let mut a = ability(
                Target::ActionUse,
                Selector::OwnerActionSpace {
                    space: "grain_seeds",
                },
                vec![],
            );
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::ReceiveOwnerAndOthers {
                owner_gains: vec![gain(Grain, 1), gain(Vegetable, 1)],
                other_gains: vec![gain(Grain, 1)],
            };
            d.abilities.push(a);
        }
        CardId::Flagon => {
            let mut a = ability(
                Target::CardPlay,
                Selector::AnyPlayerCardPlay {
                    cards: vec![CardId::Well, CardId::VillageWell],
                },
                vec![],
            );
            a.effect = AbilityEffect::ReceiveOwnerAndOthers {
                owner_gains: vec![gain(Food, 4)],
                other_gains: vec![gain(Food, 1)],
            };
            d.abilities.push(a);
        }
        CardId::Guildmaster => {
            for (cards, good, amount) in [
                (vec![CardId::Joinery, CardId::Cabinetmaker], Wood, 4),
                (vec![CardId::Pottery, CardId::Potter], Clay, 4),
                (
                    vec![CardId::BasketmakersWorkshop, CardId::Basketmaker],
                    Reed,
                    3,
                ),
            ] {
                d.abilities.push(ability(
                    Target::CardPlay,
                    Selector::OwnerCardPlay { cards },
                    vec![gain(good, amount)],
                ));
            }
        }
        CardId::FencePlacer => {
            let a = granted_action_ability(
                Target::ActionUse,
                Boundary::End,
                Selector::OwnerMarkedFenceActionSpace,
                Condition::Always,
                GrantedAction::FenceAfterAction,
            );
            d.abilities.push(a);
        }
        CardId::FenceBuilder => {
            let mut a = ability(
                Target::FenceBuild,
                Selector::OtherPlayer,
                vec![Gain {
                    good: Wood,
                    quantity: Quantity::ByFenceCount {
                        from: 5,
                        fewer: 1,
                        at_least: 2,
                    },
                }],
            );
            a.condition = Condition::ActualFencesBuiltAtLeast { amount: 1 };
            d.abilities.push(a);
        }
        CardId::FenceOverseer => {
            let mut a = ability(Target::StableBuild, Selector::Owner, vec![]);
            a.condition = Condition::ActualStablesBuiltAtLeast { amount: 1 };
            a.execution = Execution::Optional;
            a.limit = Limit::OncePerRound;
            a.effect = AbilityEffect::FenceNewStable;
            d.abilities.push(a);
        }
        CardId::Stableman => {
            let mut a = granted_action_ability(
                Target::FenceBuild,
                Boundary::After,
                Selector::Owner,
                Condition::ActualFencesBuiltAtLeast { amount: 1 },
                GrantedAction::BuildStable {
                    cost: Inventory::new(),
                },
            );
            a.execution = Execution::Mandatory;
            d.abilities.push(a);
        }
        CardId::StorehouseClerk => {
            for (good, minimum) in [(Stone, 5), (Reed, 6), (Clay, 7), (Wood, 8)] {
                let mut a = ability(Target::Round, Selector::Owner, vec![gain(good, 1)]);
                a.trigger.boundary = Boundary::Start;
                a.condition = Condition::OwnerHasAtLeast {
                    good,
                    amount: minimum,
                };
                d.abilities.push(a);
            }
        }
        CardId::Weaver => {
            let mut a = ability(Target::WorkPhase, Selector::Owner, vec![gain(Food, 1)]);
            a.trigger.boundary = Boundary::Start;
            a.condition = Condition::OwnerHasAtLeast {
                good: Sheep,
                amount: 2,
            };
            d.abilities.push(a);
        }
        CardId::StoneTongs => {
            // These are the two printed round-card actions, not every source
            // of stone and not a restriction to playing within those rounds.
            for space in ["stone_1", "stone_2"] {
                d.abilities.push(ability(
                    Target::ActionUse,
                    Selector::OwnerActionSpace { space },
                    vec![gain(Stone, 1)],
                ));
            }
        }
        CardId::BerryPicker => d.abilities.push(ability(
            Target::GoodsTake,
            Selector::OwnerTakeOrRetainedFromAction { good: Wood },
            vec![gain(Food, 1)],
        )),
        CardId::Woodcutter => {
            let output = Wood;
            let mut a = ability(
                Target::GoodsTake,
                Selector::OwnerTakeFromAction { good: Wood },
                vec![gain(output, 1)],
            );
            a.condition = Condition::ActualTakenAtLeast {
                good: Wood,
                amount: 1,
            };
            d.abilities.push(a);
            if id == CardId::Woodcutter {
                d.unresolved_clauses
                    .push("Leaving all wood is rejected when the action requires taking wood.");
            }
        }
        CardId::LandingNet => {
            let mut a = ability(
                Target::GoodsTake,
                Selector::OwnerTakeFromAction { good: Reed },
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByTakeBundle {
                        good: Reed,
                        only: 2,
                        with_other: 1,
                    },
                }],
            );
            a.condition = Condition::ActualTakenAtLeast {
                good: Reed,
                amount: 1,
            };
            d.abilities.push(a);
        }
        CardId::TruffleDigger => {
            let mut a = ability(
                Target::GoodsTake,
                Selector::OwnerTakeOrRetainedFromActionSpace { good: Wood },
                vec![],
            );
            a.effect = AbilityEffect::Receive {
                gains: vec![Gain {
                    good: Food,
                    quantity: Quantity::ByAnimalCount {
                        animal: Animal::Boar,
                        thresholds: [
                            QuantityThreshold {
                                minimum: 1,
                                amount: 1,
                            },
                            QuantityThreshold {
                                minimum: 2,
                                amount: 2,
                            },
                            QuantityThreshold {
                                minimum: 3,
                                amount: 3,
                            },
                        ],
                    },
                }],
            };
            a.condition = Condition::OwnerHasAtLeast {
                good: Boar,
                amount: 1,
            };
            d.abilities.push(a);
        }
        CardId::OverseersSon => {
            d.abilities.push(receive_choice_ability(
                Target::ActionUse,
                Selector::OwnerActionSpace {
                    space: "day_laborer",
                },
                vec![
                    gain_option(Sheep, GainOptionCondition::Always),
                    gain_option(Boar, GainOptionCondition::RoundAtLeast { minimum: 6 }),
                ],
            ));
        }
        CardId::Barracks => {
            let mut a = ability(Target::Round, Selector::Owner, vec![gain(Food, 1)]);
            a.trigger.boundary = Boundary::Start;
            a.condition = Condition::OwnerHouseMaterial {
                material: HouseMaterial::Wood,
            };
            d.abilities.push(a);
        }
        CardId::WoodCutter => {
            let mut a = ability(
                Target::GoodsTake,
                Selector::OwnerTakeFromActionSpaceAny {
                    goods: vec![Clay, Reed, Stone, Grain, Food, Sheep, Boar, Cattle],
                },
                vec![gain(Wood, 1)],
            );
            a.condition = Condition::TakenFromActionSpaceAtLeastAny {
                goods: vec![Clay, Reed, Stone, Grain, Food, Sheep, Boar, Cattle],
                amount: 3,
            };
            d.abilities.push(a);
        }
        CardId::StorehouseMinder => {
            for (target, boundary, selector, operation) in [
                (
                    Target::CardPlay,
                    Boundary::After,
                    Selector::OwnerSourcePlay,
                    StorehouseOperation::Seed,
                ),
                (
                    Target::Harvest,
                    Boundary::Start,
                    Selector::Owner,
                    StorehouseOperation::Replenish,
                ),
                (
                    Target::Game,
                    Boundary::During,
                    Selector::Owner,
                    StorehouseOperation::Withdraw,
                ),
            ] {
                let mut stock = ability(target, selector, vec![]);
                stock.trigger.boundary = boundary;
                stock.execution = Execution::Optional;
                if operation == StorehouseOperation::Withdraw {
                    stock.limit = Limit::OncePerRound;
                }
                stock.effect = AbilityEffect::StorehouseStock { operation };
                d.abilities.push(stock);
            }
        }
        CardId::Hoarder => {
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::StoredBuildingResourceTypes {
                    points_by_count: [0, 1, 2, 3, 5],
                },
            });
            let mut deposit = ability(Target::Harvest, Selector::Owner, vec![]);
            deposit.trigger.boundary = Boundary::End;
            deposit.execution = Execution::Optional;
            deposit.limit = Limit::OncePerFullHarvest;
            deposit.effect = AbilityEffect::StorePersonalBuildingResource;
            d.abilities.push(deposit);
        }
        CardId::Winterer => {
            let mut a = ability(Target::Harvest, Selector::Owner, vec![]);
            a.trigger.boundary = Boundary::End;
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::PayThenReceive {
                cost: goods(&[(Food, 2)]),
                gains: vec![gain(Vegetable, 1)],
            };
            d.abilities.push(a);
        }
        CardId::Porter => {
            for good in [Wood, Clay, Reed, Stone] {
                let mut a = ability(
                    Target::GoodsTake,
                    Selector::OwnerTakeFromActionSpace { good },
                    vec![gain(good, 1), gain(Food, 1)],
                );
                a.condition = Condition::TakenFromActionSpaceAtLeast { good, amount: 4 };
                d.abilities.push(a);
            }
        }
        CardId::Engraver => {
            for good in [Clay, Stone] {
                let mut a = ability(
                    Target::GoodsTake,
                    Selector::OwnerTakeFromActionSpace { good },
                    vec![gain(Food, 1)],
                );
                a.condition = Condition::TakenFromActionSpaceOnly { good, amount: 1 };
                d.abilities.push(a);
            }
        }
        CardId::ArtDirector => {
            let mut a = receive_choice_ability(
                Target::ActionUse,
                Selector::OwnerActionBranch {
                    space: "p5_build_room_or_traveling_players",
                    branch: ActionBranch::TravelingPlayers,
                },
                vec![
                    gain_option(Wood, GainOptionCondition::Always),
                    gain_option(Clay, GainOptionCondition::Always),
                    gain_option(Reed, GainOptionCondition::Always),
                    gain_option(Stone, GainOptionCondition::Always),
                ],
            );
            a.effect = AbilityEffect::ChooseReceive {
                options: vec![
                    GainOption {
                        condition: GainOptionCondition::Always,
                        gains: vec![gain(Food, 1), gain(Wood, 1)],
                    },
                    GainOption {
                        condition: GainOptionCondition::Always,
                        gains: vec![gain(Food, 1), gain(Clay, 1)],
                    },
                    GainOption {
                        condition: GainOptionCondition::Always,
                        gains: vec![gain(Food, 1), gain(Reed, 1)],
                    },
                    GainOption {
                        condition: GainOptionCondition::Always,
                        gains: vec![gain(Food, 1), gain(Stone, 1)],
                    },
                ],
            };
            d.abilities.push(a);
        }
        CardId::Powerbroker => {
            let mut a = ability(
                Target::WorkPhase,
                Selector::Owner,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByOwnedGoodCount {
                        good: Stone,
                        thresholds: [
                            QuantityThreshold {
                                minimum: 3,
                                amount: 1,
                            },
                            QuantityThreshold {
                                minimum: 5,
                                amount: 2,
                            },
                        ],
                    },
                }],
            );
            a.trigger.boundary = Boundary::Start;
            a.condition = Condition::OwnerHasAtLeast {
                good: Stone,
                amount: 3,
            };
            d.abilities.push(a);
        }
        CardId::WoodCart => d.abilities.push(ability(
            Target::GoodsTake,
            Selector::OwnerTakeOrRetainedFromActionSpace { good: Wood },
            vec![gain(Wood, 2)],
        )),
        CardId::StorehouseKeeper => {
            let mut a = receive_choice_ability(
                Target::GoodsTake,
                Selector::OwnerTakeFromAction { good: Reed },
                vec![
                    gain_option(Clay, GainOptionCondition::Always),
                    gain_option(Grain, GainOptionCondition::Always),
                ],
            );
            a.condition = Condition::ActualTakenAtLeastEach {
                goods: vec![Reed, Stone],
                amount: 1,
            };
            d.abilities.push(a);
        }
        CardId::ClayMixer => {
            let mut a = ability(
                Target::GoodsTake,
                Selector::OwnerTakeFromAction { good: Clay },
                vec![gain(Clay, 2)],
            );
            a.condition = Condition::ActualTakenOnly {
                good: Clay,
                amount: 1,
            };
            d.abilities.push(a);
        }
        CardId::ClayWorker => {
            let mut a = ability(
                Target::GoodsTake,
                Selector::OwnerTakeFromActionAny {
                    goods: vec![Wood, Clay],
                },
                vec![gain(Clay, 1)],
            );
            a.condition = Condition::ActualTakenAtLeastAny {
                goods: vec![Wood, Clay],
                amount: 1,
            };
            d.abilities.push(a);
        }
        CardId::VenusFigure => {
            // Each ordinary growth has its own window; a nested Venus birth
            // is excluded by its CardEffect origin, rather than a person cap.
            let grow = granted_action_ability(
                Target::FamilyGrowth,
                Boundary::After,
                Selector::OwnerActionSpace {
                    space: "family_growth_then_minor",
                },
                Condition::FamilyGrowthFromActionSpace,
                GrantedAction::FamilyGrowth {
                    source: id,
                    room_rule: FamilyGrowthRoomRule::VacantRoomsOnly,
                    count: 1,
                },
            );
            d.abilities.push(grow);
        }
        CardId::Hero => {
            let mut grow = granted_action_ability(
                Target::Game,
                Boundary::During,
                Selector::Owner,
                Condition::Always,
                GrantedAction::AfterPayingSupply {
                    payment: goods(&[(Boar, 1)]),
                    action: Box::new(GrantedAction::FamilyGrowth {
                        source: id,
                        room_rule: FamilyGrowthRoomRule::Ordinary,
                        count: 1,
                    }),
                },
            );
            grow.limit = Limit::OncePerSource;
            d.abilities.push(grow);
        }
        CardId::BeggingLetter
        | CardId::FrankiPile
        | CardId::IslandsOfPeace
        | CardId::FieldMessenger
        | CardId::Governor
        | CardId::Nicholas
        | CardId::Investor
        | CardId::Towhead
        | CardId::JeannekePis => {}
        CardId::LoversTryst => d.prerequisite = Prerequisite::Occupations { minimum: 2 },
        CardId::BielefeldCards => d.prerequisite = Prerequisite::NoOccupations,
        CardId::Spielwiese => d.prerequisite = Prerequisite::AtMostOccupations { maximum: 1 },
        CardId::WoodenButtons => {
            d.prerequisite = Prerequisite::MinimumVacantFamilyRooms { minimum: 2 };
            d.play_disposition = PlayDisposition::PassLeft;
        }
        CardId::LinenWeaver => d.modifiers.push(Modifier::CostReduction {
            rule: CostReduction {
                scope: CostReductionScope::AnyImprovement,
                good: Wood,
                amount: 1,
            },
        }),
        CardId::Vampire => {
            d.prerequisite = Prerequisite::RightNeighborUsedAccumulation;
            let mut copy = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            copy.effect = AbilityEffect::ReceiveLastNeighborAccumulation;
            d.abilities.push(copy);
        }
        CardId::InstituteFounder => {
            d.modifiers.push(Modifier::FeedFourthAndFifthFamilyAtOne);
            let mut exchange = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            exchange.execution = Execution::Optional;
            exchange.effect = AbilityEffect::PayThenReceive {
                cost: goods(&[(Food, 1)]),
                gains: vec![gain(Grain, 1)],
            };
            d.abilities.push(exchange);
        }
        CardId::WhiteBrazilian => {
            d.prerequisite = Prerequisite::UnusedTopFarmRowWithAvailableStable
        }
        CardId::AppleMan => {
            let mut work = ability(Target::ReturnHome, Selector::Owner, vec![]);
            work.trigger.boundary = Boundary::End;
            work.execution = Execution::Optional;
            work.limit = Limit::OncePerRound;
            work.effect = AbilityEffect::ChooseGrantAction {
                actions: [
                    GrantedAction::Plow {
                        maximum_fields: 1,
                        cost: Inventory::new(),
                    },
                    GrantedAction::Fence,
                    GrantedAction::BuildStablesAtOrdinaryCost,
                ]
                .into_iter()
                .map(|action| GrantedAction::AfterPayingSupply {
                    payment: goods(&[(Vegetable, 1)]),
                    action: Box::new(action),
                })
                .collect(),
            };
            d.abilities.push(work);
        }
        CardId::Survivalist => d.conversions.extend(
            [Wood, Clay, Reed, Stone]
                .into_iter()
                .map(|material| recipe(material, 2, Target::HarvestFeeding, Some(1))),
        ),
        CardId::ChiefEditor => {
            let mut points = ability(
                Target::ActionUse,
                Selector::OwnerActionSpace { space: "fishing" },
                vec![],
            );
            points.condition = Condition::PersonUsedActionSpace;
            points.limit = Limit::TimesPerSource { maximum: u32::MAX };
            points.effect = AbilityEffect::AwardPointsBySourceUses { first: 2, later: 1 };
            d.abilities.push(points);
        }
        CardId::ProtestSinger => d.modifiers.push(Modifier::FarmCellAnimalPen {
            rule: FarmCellAnimalPenRule::UnusedOneAnimalNoBreeding,
        }),
        CardId::SystemsTheorist => {
            let mut reward = ability(Target::StableBuild, Selector::Owner, vec![gain(Food, 1)]);
            reward.condition = Condition::ActualStablesBuiltAtLeast { amount: 1 };
            d.abilities.push(reward);
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::LargestAdjacentStableGroup,
            });
        }
        CardId::MemberOfCooperative => {
            let mut store = ability(Target::FamilyGrowth, Selector::OtherPlayer, vec![]);
            store.condition = Condition::FamilyGrowthAction;
            store.execution = Execution::Optional;
            store.effect = AbilityEffect::StoreSupplyGood {
                good: Food,
                amount: std::num::NonZeroU32::MIN,
            };
            d.abilities.push(store);

            let mut pay = ability(Target::Game, Selector::Owner, vec![]);
            pay.trigger.boundary = Boundary::During;
            pay.execution = Execution::Optional;
            pay.limit = Limit::OncePerSource;
            pay.effect = AbilityEffect::StorehouseStock {
                operation: StorehouseOperation::PayCooperativeGrowth,
            };
            d.abilities.push(pay);
        }
        CardId::Alm => {
            d.modifiers.push(Modifier::CardAnimalPen {
                rule: CardAnimalPenRule::SingleSpecies {
                    animal: Animal::Cattle,
                    capacity: u32::MAX,
                },
            });
            let mut exchange = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            exchange.execution = Execution::Optional;
            exchange.effect = AbilityEffect::FarmCardAction {
                action: crate::z_animal_fences::FarmCardAction::ReturnAlmStable,
            };
            d.abilities.push(exchange);
        }
        CardId::Skybridge => {
            d.prerequisite = Prerequisite::HouseMaterial {
                material: HouseMaterial::Stone,
            };
            let mut place = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            place.execution = Execution::Optional;
            place.effect = AbilityEffect::FarmCardAction {
                action: crate::z_animal_fences::FarmCardAction::PlaceSkybridge,
            };
            d.abilities.push(place);
            let mut grain = ability(
                Target::HarvestFeeding,
                Selector::Owner,
                vec![Gain {
                    good: Grain,
                    quantity: Quantity::BySkybridges,
                }],
            );
            grain.trigger.boundary = Boundary::Start;
            d.abilities.push(grain);
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::Skybridges,
            });
        }
        CardId::SchlachterChurch => {
            d.prerequisite = Prerequisite::AnimalSpecies { minimum: 2 };
            for animal in [Sheep, Boar, Cattle] {
                let mut store = ability(
                    Target::GoodsConvert,
                    Selector::OtherPlayerAnimalToFoodConversion,
                    vec![],
                );
                store.effect = AbilityEffect::StoreConvertedAnimals { animal };
                d.abilities.push(store);
            }
            let mut redeem = ability(Target::Game, Selector::Owner, vec![]);
            redeem.trigger.boundary = Boundary::During;
            redeem.execution = Execution::Optional;
            redeem.effect = AbilityEffect::RedeemConvertedAnimals;
            d.abilities.push(redeem);
        }
        CardId::The52ndLatitude => {
            d.prerequisite = Prerequisite::MinimumUnusedFarmCells { minimum: 1 };
            let mut place = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            place.effect = AbilityEffect::FarmCardAction {
                action: crate::z_animal_fences::FarmCardAction::PlaceLatitudeStone,
            };
            d.abilities.push(place);
            d.modifiers.push(Modifier::EndScore {
                rule: EndScoreRule::EmptyFieldsAdjacentToSite {
                    site: crate::farm::FarmSiteCard::LatitudeStone,
                },
            });
        }
        CardId::Custard => {
            d.prerequisite = Prerequisite::OwnedImprovement {
                one_of: ImprovementGroup::CookingImprovement,
            };
            d.abilities.push(ability(
                Target::CardPlay,
                Selector::OwnerSourcePlay,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByRemainingFullHarvests,
                }],
            ));
            let mut retain = ability(
                Target::GoodsTake,
                Selector::OwnerTakeFromActionSpace { good: Stone },
                vec![],
            );
            retain.trigger.boundary = Boundary::Before;
            retain.condition = Condition::FromAccumulationSpace;
            retain.effect = AbilityEffect::LeaveGoodsOnActionSpace {
                left: goods(&[(Stone, 1)]),
                reward: Inventory::new(),
            };
            d.abilities.push(retain);
        }
        CardId::RavensbergerSpinningMill => {
            d.prerequisite = Prerequisite::InventoryGood {
                good: Sheep,
                minimum: 1,
            };
            for good in [Wood, Clay, Reed, Stone] {
                let mut reward = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
                reward.execution = Execution::Optional;
                reward.effect = AbilityEffect::PayForPointsWithGoods {
                    costs: vec![goods(&[(good, 1)])],
                    points: 1,
                    other_receipt: Inventory::new(),
                };
                d.abilities.push(reward);
            }
        }
        CardId::Conspiracy => {
            d.prerequisite = Prerequisite::OwnedBielefeldCard;
            let mut food = ability(
                Target::HarvestField,
                Selector::Owner,
                vec![Gain {
                    good: Food,
                    quantity: Quantity::ByOwnedBielefeldCardPairs,
                }],
            );
            food.trigger.boundary = Boundary::Start;
            food.limit = Limit::OncePerFullHarvest;
            d.abilities.push(food);
            d.modifiers.push(Modifier::EndScoreProvider {
                rule: EndScoreProviderRule::PlayedDeckThresholds {
                    deck: Deck::Bi,
                    thresholds: [1, 3, 5],
                },
            });
        }
        CardId::HomeZoo => {
            d.modifiers.push(Modifier::CardAnimalPen {
                rule: CardAnimalPenRule::SpeciesSeparated {
                    capacity_per_species: 1,
                },
            });
            for target in [
                Target::HarvestField,
                Target::HarvestFeeding,
                Target::HarvestBreeding,
            ] {
                for animal in [Sheep, Boar, Cattle] {
                    let mut trade = ability(target, Selector::Owner, vec![]);
                    trade.trigger.boundary = Boundary::Start;
                    trade.condition = Condition::RoundIn { rounds: vec![14] };
                    trade.execution = Execution::Optional;
                    trade.limit = Limit::OncePerFullHarvest;
                    trade.effect = AbilityEffect::PayForPointsWithGoods {
                        costs: vec![goods(&[(animal, 1)])],
                        points: 1,
                        other_receipt: Inventory::new(),
                    };
                    d.abilities.push(trade);
                }
            }
        }
        CardId::BakingPowder => {
            d.prerequisite = Prerequisite::OccupationsAndBakingImprovement { occupations: 0 }
        }
        CardId::SparrenCastle => {
            d.prerequisite = Prerequisite::Occupations { minimum: 2 };
            for operation in [
                StorehouseOperation::AccumulateWood,
                StorehouseOperation::AccumulateStone,
            ] {
                let mut deposit = ability(Target::ActionUse, Selector::AnyPlayer, vec![]);
                deposit.effect = AbilityEffect::StorehouseStock { operation };
                d.abilities.push(deposit);
            }
            for space in ["renovate_then_improvement", "renovate_then_fences"] {
                let mut withdraw = ability(
                    Target::WorkerPlace,
                    Selector::OwnerActionSpace { space },
                    vec![],
                );
                withdraw.effect = AbilityEffect::StorehouseStock {
                    operation: StorehouseOperation::WithdrawForRenovation,
                };
                d.abilities.push(withdraw);
            }
        }
        CardId::JackOfAllTrades => {
            for (target, boundary) in [
                (Target::Game, Boundary::During),
                (Target::ActionUse, Boundary::Before),
                (Target::ActionUse, Boundary::End),
                (Target::Round, Boundary::Before),
                (Target::HarvestField, Boundary::Before),
                (Target::HarvestFeeding, Boundary::Before),
                (Target::HarvestBreeding, Boundary::Before),
                (Target::Harvest, Boundary::Before),
                (Target::Harvest, Boundary::End),
                (Target::WorkPhase, Boundary::Before),
                (Target::WorkerPlace, Boundary::After),
            ] {
                let mut a = ability(target, Selector::AnyPlayer, vec![]);
                a.trigger.boundary = boundary;
                a.execution = Execution::Optional;
                a.effect = AbilityEffect::BorrowOccupation;
                a.limit = Limit::OncePerRound;
                d.abilities.push(a);
            }
        }
        CardId::TeacherOfNations => {
            d.abilities.push(ability(
                Target::CardPlay,
                Selector::OtherPlayerOccupationFeeDiscount,
                vec![gain(Food, 1)],
            ));
        }
        CardId::Snitch => {
            let mut a = ability(Target::CardPlay, Selector::OwnerSourcePlay, vec![]);
            a.execution = Execution::Optional;
            a.effect = AbilityEffect::DeactivateOccupation;
            d.abilities.push(a);
        }
        CardId::Golem
        | CardId::Bureaucrat
        | CardId::Well
        | CardId::LaGraceFountain
        | CardId::GreyMatter
        | CardId::MadonnaStatue
        | CardId::VillageWell
        | CardId::StrawberryPatch
        | CardId::HerbGarden
        | CardId::ReedPond
        | CardId::ClayDeliveryman
        | CardId::ReedCollector
        | CardId::WoodCollector
        | CardId::AnimalPen
        | CardId::FruitTree
        | CardId::PrivateForest
        | CardId::ReedHut
        | CardId::Guest
        | CardId::GuestWorker
        | CardId::Keg
        | CardId::SackCart
        | CardId::Dovecote
        | CardId::GoosePond
        | CardId::ChickenCoop
        | CardId::CarpPond
        | CardId::DuckPond
        | CardId::Beehive
        | CardId::Granary
        | CardId::SwanLake
        | CardId::StoneCart
        | CardId::BuildingMaterial
        | CardId::MarketStall
        | CardId::HelpfulNeighbors
        | CardId::CattleMarket
        | CardId::ReedExchange
        | CardId::WeeklyMarket
        | CardId::Lumber
        | CardId::CornSheaf
        | CardId::BoarBreeding
        | CardId::StoneExchange
        | CardId::CattleWhisperer
        | CardId::MasterShepherd
        | CardId::SheepWhisperer
        | CardId::PigWhisperer
        | CardId::WoodCarver
        | CardId::WoodDeliveryman
        | CardId::Greenhouse
        | CardId::AnimalHandler
        | CardId::Apprenticeship
        | CardId::ChangingPlans
        | CardId::Cowboy
        | CardId::FenceDealer
        | CardId::Hayrick
        | CardId::Haystack
        | CardId::StarMeal
        | CardId::Priest
        | CardId::GardenWood
        | CardId::PlentifulFields
        | CardId::ErrantOven
        | CardId::Hammer
        | CardId::Paddocks
        | CardId::Almanac
        | CardId::BarteringHut
        | CardId::HarvestFeast
        | CardId::ExtraEffort
        | CardId::ItinerantLaborers
        | CardId::DrainedPond
        | CardId::PrizeWinningSheep
        | CardId::Broom
        | CardId::Field
        | CardId::PerpetualStudent
        | CardId::Stable
        | CardId::StoneHouseExtension
        | CardId::WoodenHutExtension
        | CardId::ClayHutExtension
        | CardId::HobbyFarmer
        | CardId::FarmersBall
        | CardId::Yoke
        | CardId::OxTeam
        | CardId::AbandonedWillow
        | CardId::Absinthe
        | CardId::BarberShop
        | CardId::Camembert
        | CardId::Chocolade
        | CardId::Timetable
        | CardId::CoffeeBreak
        | CardId::EncirclingWall
        | CardId::EveningPrayer
        | CardId::Homework
        | CardId::FiveRings
        | CardId::HayRake
        | CardId::FlatHill
        | CardId::PigWallow
        | CardId::MiniPasture
        | CardId::Lover
        | CardId::Bagpiper
        | CardId::Discoverer
        | CardId::ParForceHunting
        | CardId::Schoolhouse
        | CardId::Businesswoman
        | CardId::SunriseAdmirer
        | CardId::Employer
        | CardId::EarlyGrain
        | CardId::MasterDetective
        | CardId::Caregiver
        | CardId::GoodsFraudster
        | CardId::Surrealist
        | CardId::MotherOfTwo => {}
        CardId::ClayStarter
        | CardId::JourneymanThatcher
        | CardId::ObedientBrother
        | CardId::FrescoPainter => {}
        _ => unreachable!("definition match above rejects unsupported identities"),
    }
    Ok(d)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CostChoiceWithSource<S> {
    GoldenRose {
        maximum: std::num::NonZeroU32,
        base: Box<CostChoiceWithSource<S>>,
    },
    OccupationCardFood {
        budget: CardFoodBudgetWithSource<S>,
        base: Box<CostChoiceWithSource<S>>,
    },
    CardMaterials {
        source: S,
        goods: Inventory,
        base: Box<CostChoiceWithSource<S>>,
    },
    Resources,
    Investor {
        source: S,
    },
    Surrealist {
        goods: Inventory,
    },
    OccupationFeeDiscount {
        source: S,
    },
    WoodCarver {
        base: Box<CostChoiceWithSource<S>>,
    },
    ResourceSubstitution {
        source: CardId,
        from: Good,
        to: Good,
        base: Box<CostChoiceWithSource<S>>,
    },
    ResourceAlternative {
        goods: Inventory,
    },
    ResourceReduction {
        goods: Inventory,
        base: Box<CostChoiceWithSource<S>>,
    },
    ReturnImprovement {
        card: CardId,
    },
    ReturnImprovements {
        cards: Vec<CardId>,
    },
}
pub type CostChoice = CostChoiceWithSource<crate::occupation_sources::RuleSource>;

impl<'de, S: Deserialize<'de>> Deserialize<'de> for CostChoiceWithSource<S> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum Input<S> {
            GoldenRose {
                maximum: std::num::NonZeroU32,
                base: Box<CostChoiceWithSource<S>>,
            },
            OccupationCardFood {
                budget: CardFoodBudgetWithSource<S>,
                base: Box<CostChoiceWithSource<S>>,
            },
            CardMaterials {
                source: S,
                goods: Inventory,
                base: Box<CostChoiceWithSource<S>>,
            },
            Resources {},
            Investor {
                source: S,
            },
            Surrealist {
                goods: Inventory,
            },
            OccupationFeeDiscount {
                source: S,
            },
            WoodCarver {
                base: Box<CostChoiceWithSource<S>>,
            },
            ResourceSubstitution {
                source: CardId,
                from: Good,
                to: Good,
                base: Box<CostChoiceWithSource<S>>,
            },
            ResourceAlternative {
                goods: Inventory,
            },
            ResourceReduction {
                goods: Inventory,
                base: Box<CostChoiceWithSource<S>>,
            },
            ReturnImprovement {
                card: CardId,
            },
            ReturnImprovements {
                cards: Vec<CardId>,
            },
        }
        Ok(match Input::<S>::deserialize(deserializer)? {
            Input::GoldenRose { maximum, base } => Self::GoldenRose { maximum, base },
            Input::OccupationCardFood { budget, base } => Self::OccupationCardFood { budget, base },
            Input::CardMaterials {
                source,
                goods,
                base,
            } => Self::CardMaterials {
                source,
                goods,
                base,
            },
            Input::Resources {} => Self::Resources,
            Input::Investor { source } => Self::Investor { source },
            Input::Surrealist { goods } => Self::Surrealist { goods },
            Input::OccupationFeeDiscount { source } => Self::OccupationFeeDiscount { source },
            Input::WoodCarver { base } => Self::WoodCarver { base },
            Input::ResourceSubstitution {
                source,
                from,
                to,
                base,
            } => Self::ResourceSubstitution {
                source,
                from,
                to,
                base,
            },
            Input::ResourceAlternative { goods } => Self::ResourceAlternative { goods },
            Input::ResourceReduction { goods, base } => Self::ResourceReduction { goods, base },
            Input::ReturnImprovement { card } => Self::ReturnImprovement { card },
            Input::ReturnImprovements { cards } => Self::ReturnImprovements { cards },
        })
    }
}
impl<S> CostChoiceWithSource<S> {
    pub(crate) fn try_map_source<T, E>(
        self,
        map: &mut impl FnMut(S) -> Result<T, E>,
    ) -> Result<CostChoiceWithSource<T>, E> {
        Ok(match self {
            Self::GoldenRose { maximum, base } => CostChoiceWithSource::GoldenRose {
                maximum,
                base: Box::new((*base).try_map_source(map)?),
            },
            Self::OccupationCardFood { budget, base } => CostChoiceWithSource::OccupationCardFood {
                budget: CardFoodBudgetWithSource {
                    source: map(budget.source)?,
                    maximum: budget.maximum,
                },
                base: Box::new((*base).try_map_source(map)?),
            },
            Self::CardMaterials {
                source,
                goods,
                base,
            } => CostChoiceWithSource::CardMaterials {
                source: map(source)?,
                goods,
                base: Box::new((*base).try_map_source(map)?),
            },
            Self::Resources => CostChoiceWithSource::Resources,
            Self::Investor { source } => CostChoiceWithSource::Investor {
                source: map(source)?,
            },
            Self::Surrealist { goods } => CostChoiceWithSource::Surrealist { goods },
            Self::OccupationFeeDiscount { source } => CostChoiceWithSource::OccupationFeeDiscount {
                source: map(source)?,
            },
            Self::WoodCarver { base } => CostChoiceWithSource::WoodCarver {
                base: Box::new((*base).try_map_source(map)?),
            },
            Self::ResourceSubstitution {
                source,
                from,
                to,
                base,
            } => CostChoiceWithSource::ResourceSubstitution {
                source,
                from,
                to,
                base: Box::new((*base).try_map_source(map)?),
            },
            Self::ResourceAlternative { goods } => {
                CostChoiceWithSource::ResourceAlternative { goods }
            }
            Self::ResourceReduction { goods, base } => CostChoiceWithSource::ResourceReduction {
                goods,
                base: Box::new((*base).try_map_source(map)?),
            },
            Self::ReturnImprovement { card } => CostChoiceWithSource::ReturnImprovement { card },
            Self::ReturnImprovements { cards } => {
                CostChoiceWithSource::ReturnImprovements { cards }
            }
        })
    }
    pub(crate) fn uses_investor_price(&self) -> bool {
        match self {
            Self::Investor { .. } => true,
            Self::CardMaterials { base, .. }
            | Self::OccupationCardFood { base, .. }
            | Self::WoodCarver { base }
            | Self::ResourceSubstitution { base, .. }
            | Self::ResourceReduction { base, .. }
            | Self::GoldenRose { base, .. } => base.uses_investor_price(),
            _ => false,
        }
    }
    pub(crate) fn uses_surrealist(&self) -> bool {
        match self {
            Self::Surrealist { .. } => true,
            Self::CardMaterials { base, .. }
            | Self::OccupationCardFood { base, .. }
            | Self::WoodCarver { base }
            | Self::ResourceReduction { base, .. }
            | Self::ResourceSubstitution { base, .. }
            | Self::GoldenRose { base, .. } => base.uses_surrealist(),
            _ => false,
        }
    }

    pub(crate) fn uses_wood_carver(&self) -> bool {
        match self {
            Self::WoodCarver { .. } => true,
            Self::ResourceSubstitution { base, .. }
            | Self::ResourceReduction { base, .. }
            | Self::CardMaterials { base, .. }
            | Self::GoldenRose { base, .. } => base.uses_wood_carver(),
            _ => false,
        }
    }
}

impl CostChoiceWithSource<crate::occupation_sources::RuleSource> {
    pub(crate) fn occupation_food_budgets(&self) -> impl Iterator<Item = CardFoodBudget> + '_ {
        let mut current = self;
        std::iter::from_fn(move || match current {
            Self::OccupationCardFood { budget, base } => {
                current = base;
                Some(*budget)
            }
            _ => None,
        })
    }

    pub(crate) fn into_occupation_food_budgets(mut self) -> (Self, Vec<CardFoodBudget>) {
        let mut budgets = Vec::new();
        while let Self::OccupationCardFood { budget, base } = self {
            budgets.push(budget);
            self = *base;
        }
        (self, budgets)
    }

    pub(crate) fn occupation_fee_source(&self) -> Option<crate::occupation_sources::RuleSource> {
        match self {
            Self::OccupationFeeDiscount { source } => Some(*source),
            Self::OccupationCardFood { base, .. }
            | Self::CardMaterials { base, .. }
            | Self::GoldenRose { base, .. } => base.occupation_fee_source(),
            _ => None,
        }
    }
}

fn substitute_inventory_resource(
    mut inventory: Inventory,
    from: Good,
    to: Good,
    whole_resource_food_cost: Option<u32>,
) -> Result<Inventory, CardError> {
    let quantity = inventory
        .get_mut(&from)
        .filter(|amount| **amount > 0)
        .ok_or(CardError::InvalidCostChoice)?;
    let units = whole_resource_food_cost.map_or(1, |_| *quantity);
    *quantity -= units;
    inventory.retain(|_, amount| *amount > 0);
    let replacement = inventory.entry(to).or_default();
    *replacement = replacement
        .checked_add(units)
        .ok_or(CardError::QuantityOverflow)?;
    if let Some(fee) = whole_resource_food_cost {
        let food = inventory.entry(Good::Food).or_default();
        *food = food.checked_add(fee).ok_or(CardError::QuantityOverflow)?;
    }
    Ok(inventory)
}

fn substitute_resource(
    cost: CardCost,
    from: Good,
    to: Good,
    whole_resource_food_cost: Option<u32>,
) -> Result<CardCost, CardError> {
    let exchange = |goods| substitute_inventory_resource(goods, from, to, whole_resource_food_cost);
    Ok(match cost {
        CardCost::Resources { goods } => CardCost::Resources {
            goods: exchange(goods)?,
        },
        CardCost::ResourcesOrReturn { goods, one_of } => CardCost::ResourcesOrReturn {
            goods: exchange(goods)?,
            one_of,
        },
        CardCost::ResourceAlternatives { options } => {
            let options: Vec<_> = options
                .into_iter()
                .filter(|goods| goods.get(&from).is_some_and(|n| *n > 0))
                .map(exchange)
                .collect::<Result<_, _>>()?;
            if options.is_empty() {
                return Err(CardError::InvalidCostChoice);
            }
            CardCost::ResourceAlternatives { options }
        }
        _ => return Err(CardError::InvalidCostChoice),
    })
}

fn improvement_resource_exchange(
    source: CardId,
    kind: CardKind,
    from: Good,
    to: Good,
) -> Result<Option<u32>, CardError> {
    if from == to || !is_building_resource(from) {
        return Err(CardError::InvalidCostChoice);
    }
    card(source)?
        .modifiers
        .into_iter()
        .find_map(|modifier| match modifier {
            Modifier::ImprovementResourceSubstitution {
                from: inputs,
                to: outputs,
                kind: allowed_kind,
                whole_resource_food_cost,
            } if inputs.contains(&from)
                && outputs.contains(&to)
                && allowed_kind.is_none_or(|allowed| allowed == kind) =>
            {
                Some(whole_resource_food_cost)
            }
            _ => None,
        })
        .ok_or(CardError::InvalidCostChoice)
}

/// Eligibility for a minor opportunity; printed kind remains unchanged.
pub fn is_minor_improvement_for(id: CardId, owned_cards: &[CardId], farm: FarmFacts) -> bool {
    metadata(id).kind == CardKind::MinorImprovement
        || owned_cards.iter().any(|&owned| {
            card(owned).is_ok_and(|d| {
                d.modifiers.iter().any(|modifier| match modifier {
                    Modifier::MinorImprovementPermission {
                        cards,
                        house_materials,
                    } => {
                        cards.contains(&id)
                            && house_materials
                                .is_none_or(|allowed| allowed.contains(&farm.house_material))
                    }
                    _ => false,
                })
            })
        })
}
fn selected_resource_reductions(
    id: CardId,
    owned_cards: &[CardId],
    farm: FarmFacts,
    printed_branch: &Inventory,
) -> Result<Vec<(CardId, u32)>, CardError> {
    let printed_total = printed_branch
        .iter()
        .filter(|(good, _)| is_building_resource(**good))
        .try_fold(0_u32, |sum, (_, amount)| sum.checked_add(*amount))
        .ok_or(CardError::QuantityOverflow)?;
    let mut reductions = vec![];
    for &owned in owned_cards {
        for modifier in card(owned)?.modifiers {
            if let Modifier::ChooseResourceReduction {
                eligibility,
                amount,
                house_materials,
            } = modifier
            {
                let eligible = match eligibility {
                    ResourceReductionEligibility::Cards { cards } => cards.contains(&id),
                    ResourceReductionEligibility::PrintedResourceTotal { minimum } => {
                        printed_total >= minimum
                    }
                };
                if eligible
                    && house_materials.is_none_or(|allowed| allowed.contains(&farm.house_material))
                {
                    reductions.push((owned, amount));
                }
            }
        }
    }
    Ok(reductions)
}
fn selected_resource_reduction(
    id: CardId,
    owned_cards: &[CardId],
    farm: FarmFacts,
    printed_branch: &Inventory,
) -> Result<u32, CardError> {
    selected_resource_reductions(id, owned_cards, farm, printed_branch)?
        .into_iter()
        .try_fold(0_u32, |sum, (_, amount)| {
            sum.checked_add(amount).ok_or(CardError::QuantityOverflow)
        })
}
fn branch_resources(cost: &CardCost, choice: &CostChoice) -> Result<Inventory, CardError> {
    match (cost, choice) {
        (
            CardCost::Resources { goods },
            CostChoice::Resources
            | CostChoice::ReturnImprovement { .. }
            | CostChoice::ReturnImprovements { .. },
        )
        | (CardCost::ResourcesOrReturn { goods, .. }, CostChoice::Resources) => Ok(goods.clone()),
        (CardCost::ResourceAlternatives { options }, CostChoice::ResourceAlternative { goods })
            if options.contains(goods) =>
        {
            Ok(goods.clone())
        }
        (CardCost::ResourcesOrReturn { .. }, CostChoice::ReturnImprovement { .. })
        | (CardCost::OccupationActionFee, CostChoice::Resources) => Ok(Inventory::new()),
        _ => Err(CardError::InvalidCostChoice),
    }
}
/// The table binds exactly the live activations that contributed a selected reduction.
pub(crate) fn resource_reduction_sources(
    id: CardId,
    owned_cards: &[CardId],
    farm: FarmFacts,
    choice: &CostChoice,
) -> Result<Vec<CardId>, CardError> {
    let mut definition = card(id)?;
    let mut choice = choice;
    loop {
        match choice {
            CostChoice::WoodCarver { base } | CostChoice::CardMaterials { base, .. } => {
                choice = base
            }
            CostChoice::ResourceSubstitution {
                source,
                from,
                to,
                base,
            } => {
                let fee = improvement_resource_exchange(*source, definition.kind, *from, *to)?;
                definition.cost = substitute_resource(definition.cost, *from, *to, fee)?;
                choice = base;
            }
            CostChoice::ResourceReduction { base, .. } => {
                let branch = branch_resources(&definition.cost, base)?;
                return Ok(
                    selected_resource_reductions(id, owned_cards, farm, &branch)?
                        .into_iter()
                        .map(|(source, _)| source)
                        .collect(),
                );
            }
            _ => return Ok(vec![]),
        }
    }
}
fn is_free_improvement(id: CardId, owned_cards: &[CardId]) -> Result<bool, CardError> {
    if id == CardId::TreesForTheCitizens
        && (owned_cards.contains(&CardId::Joinery) || owned_cards.contains(&CardId::Sawmill))
    {
        return Ok(true);
    }
    for &owned in owned_cards {
        if card(owned)?
            .modifiers
            .contains(&Modifier::FreeImprovement { card: id })
        {
            return Ok(true);
        }
    }
    Ok(false)
}
pub(crate) fn is_building_resource(good: Good) -> bool {
    matches!(good, Good::Wood | Good::Clay | Good::Reed | Good::Stone)
}
/// Allocate building resources up to the available stock and requested total.
fn building_resource_allocations(
    base: &Inventory,
    maximum: u32,
) -> Result<Vec<Inventory>, CardError> {
    let resources: Vec<_> = base
        .iter()
        .filter(|(good, amount)| is_building_resource(**good) && **amount > 0)
        .map(|(&good, &amount)| (good, amount))
        .collect();
    let available = resources
        .iter()
        .try_fold(0_u32, |sum, (_, amount)| sum.checked_add(*amount))
        .ok_or(CardError::QuantityOverflow)?;
    let total = maximum.min(available);
    fn allocate(
        resources: &[(Good, u32)],
        remaining: u32,
        selected: &mut Inventory,
        choices: &mut Vec<Inventory>,
    ) {
        if remaining == 0 {
            choices.push(selected.clone());
            return;
        }
        let Some((&(good, available), rest)) = resources.split_first() else {
            return;
        };
        for amount in (0..=remaining.min(available)).rev() {
            if amount > 0 {
                selected.insert(good, amount);
            }
            allocate(rest, remaining - amount, selected, choices);
            selected.remove(&good);
        }
    }
    let mut choices = Vec::new();
    if total > 0 {
        allocate(&resources, total, &mut Inventory::new(), &mut choices);
    }
    Ok(choices)
}
/// Enumerate choices from printed base costs, before affordability or reductions.
/// Existing return choices retain their ordinary ownership rules.
pub fn play_cost_choices(
    id: CardId,
    owned_cards: &[CardId],
    farm: FarmFacts,
) -> Result<Vec<CostChoice>, CardError> {
    let mut d = card(id)?;
    d.cost = d.cost.for_family_size(farm.family_members)?;
    offer_grain_mill_oven_return(&mut d, owned_cards);
    if d.kind == CardKind::Occupation || is_free_improvement(id, owned_cards)? {
        return cost_choices_for_definition(d, owned_cards, farm);
    }
    substitution_cost_choices(d, owned_cards, farm, &mut std::collections::BTreeSet::new())
}

fn offer_grain_mill_oven_return(definition: &mut CardDefinition, owned: &[CardId]) {
    // The substitute replaces a resource payment without satisfying an
    // independent requirement to return another Oven.
    if definition.id != CardId::GrainMillOven
        && ImprovementGroup::Oven.contains(definition.id)
        && owned.contains(&CardId::GrainMillOven)
        && !matches!(
            definition.prerequisite,
            Prerequisite::ReturnOwnedImprovement { .. }
                | Prerequisite::ReturnOwnedImprovements { .. }
        )
        && let CardCost::Resources { goods } = &definition.cost
        && !goods.is_empty()
    {
        definition.cost = CardCost::ResourcesOrReturn {
            goods: goods.clone(),
            one_of: ImprovementGroup::GrainMillOven,
        };
    }
}

fn substitution_cost_choices(
    d: CardDefinition,
    owned_cards: &[CardId],
    farm: FarmFacts,
    used: &mut std::collections::BTreeSet<CardId>,
) -> Result<Vec<CostChoice>, CardError> {
    let mut choices = cost_choices_for_definition(d.clone(), owned_cards, farm)?;
    for &source in owned_cards {
        if used.contains(&source) {
            continue;
        }
        for modifier in card(source)?.modifiers {
            let Modifier::ImprovementResourceSubstitution {
                from,
                to,
                kind,
                whole_resource_food_cost,
            } = modifier
            else {
                continue;
            };
            if kind.is_some_and(|kind| kind != d.kind) {
                continue;
            }
            for &input in from {
                for &output in to {
                    if input == output {
                        continue;
                    }
                    let Ok(cost) = substitute_resource(
                        d.cost.clone(),
                        input,
                        output,
                        whole_resource_food_cost,
                    ) else {
                        continue;
                    };
                    let mut substituted = d.clone();
                    substituted.cost = cost;
                    used.insert(source);
                    let bases = substitution_cost_choices(substituted, owned_cards, farm, used)?;
                    used.remove(&source);
                    for base in bases {
                        if matches!(d.cost, CardCost::ResourcesOrReturn { .. })
                            && matches!(base, CostChoice::ReturnImprovement { .. })
                        {
                            continue;
                        }
                        let choice = CostChoice::ResourceSubstitution {
                            source,
                            from: input,
                            to: output,
                            base: Box::new(base),
                        };
                        if !choices.contains(&choice) {
                            choices.push(choice);
                        }
                    }
                }
            }
        }
    }
    Ok(choices)
}

fn cost_choices_for_definition(
    d: CardDefinition,
    owned_cards: &[CardId],
    farm: FarmFacts,
) -> Result<Vec<CostChoice>, CardError> {
    let id = d.id;
    let returns = |one_of: ImprovementGroup| {
        owned_cards
            .iter()
            .copied()
            .filter(|&owned| one_of.contains(owned))
            .map(|card| CostChoice::ReturnImprovement { card })
            .collect::<Vec<_>>()
    };
    let ordinary = if let Prerequisite::ReturnOwnedImprovements { count } = d.prerequisite {
        fn combinations(
            remaining: &[CardId],
            count: usize,
            selected: &mut Vec<CardId>,
            choices: &mut Vec<CostChoice>,
        ) {
            if count == 0 {
                choices.push(CostChoice::ReturnImprovements {
                    cards: selected.clone(),
                });
                return;
            }
            for index in 0..remaining.len().saturating_sub(count - 1) {
                selected.push(remaining[index]);
                combinations(&remaining[index + 1..], count - 1, selected, choices);
                selected.pop();
            }
        }
        let mut improvements = owned_cards
            .iter()
            .copied()
            .filter(|&card| metadata(card).kind != CardKind::Occupation)
            .collect::<Vec<_>>();
        improvements.sort_unstable();
        let mut choices = vec![];
        combinations(&improvements, usize::from(count), &mut vec![], &mut choices);
        choices
    } else if let Prerequisite::ReturnOwnedImprovement { one_of } = d.prerequisite {
        returns(one_of)
    } else {
        match &d.cost {
            CardCost::ResourceAlternatives { options } => options
                .iter()
                .cloned()
                .map(|goods| CostChoice::ResourceAlternative { goods })
                .collect(),
            CardCost::ResourcesOrReturn { one_of, .. } => {
                let mut choices = vec![CostChoice::Resources];
                choices.extend(returns(*one_of));
                choices
            }
            _ => vec![CostChoice::Resources],
        }
    };
    if d.kind == CardKind::Occupation || is_free_improvement(id, owned_cards)? {
        return Ok(ordinary);
    }
    let mut choices = vec![];
    for base in ordinary {
        let branch = branch_resources(&d.cost, &base)?;
        let maximum = selected_resource_reduction(id, owned_cards, farm, &branch)?;
        let reductions = building_resource_allocations(&branch, maximum)?;
        if reductions.is_empty() {
            choices.push(base);
        } else {
            choices.extend(
                reductions
                    .into_iter()
                    .map(|goods| CostChoice::ResourceReduction {
                        goods,
                        base: Box::new(base.clone()),
                    }),
            );
        }
    }
    Ok(choices)
}
pub struct PlayContext<'a> {
    pub inventory: &'a Inventory,
    pub owned_cards: &'a [CardId],
    pub occupations: u32,
    /// Other players' occupation counts for minor prerequisites, including Academic's weight.
    pub other_player_occupations: &'a [u32],
    pub farm: FarmFacts,
    /// Required for occupations, even if the action makes the fee zero.
    pub occupation_food_cost: Option<u32>,
    pub round: u8,
}
/// Cost and prerequisite facts without any stock-affordability test.
pub struct PlayPlanContext<'a> {
    pub owned_cards: &'a [CardId],
    /// Physical occupation cards already in play; card-specific weights are
    /// applied only for the rule that asks for them.
    pub occupations: u32,
    /// Other players' occupation counts for minor prerequisites, including Academic's weight.
    pub other_player_occupations: &'a [u32],
    pub farm: FarmFacts,
    pub occupation_food_cost: Option<u32>,
    pub round: u8,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FarmFacts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub five_rings_material: Option<Good>,
    #[serde(default)]
    pub banked_stone: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub heatwave_fireplace: bool,
    #[serde(default)]
    pub begging_cards: u32,
    #[serde(default)]
    pub owned_sheep: u32,
    #[serde(default)]
    pub opponent_owns_well: bool,
    #[serde(default)]
    pub back_door_possible: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub saxophone_possible: bool,
    #[serde(default)]
    pub pig_wallow_possible: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub extra_person_placement_possible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placed_family_members: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owned_bielefeld_cards: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub linen_weaver_original_holder: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vampire_right_accumulation: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub white_brazilian_stable_available: bool,
    pub remodeling_possible: Option<bool>,
    pub built_stables: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_bee_stable: bool,
    pub unfenced_stables: u32,
    pub family_members: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub eligible_family_action: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub remaining_harvests_at_most_players: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub normal_growth_space_in_play: bool,
    pub vacant_family_rooms: u32,
    pub unused_cells: u32,
    #[serde(default)]
    pub unused_house_neighbors: u32,
    /// Physical planted vegetable fields, retained for existing unruled effects.
    pub vegetable_fields: u32,
    /// Card sites with vegetables; added only by source-confirmed prerequisites.
    pub card_vegetable_fields: u32,
    pub fields: u32,
    pub empty_crop_fields: u32,
    pub empty_physical_fields: u32,
    /// Paired stacks count separately for prerequisites; other effects retain physical counts.
    pub additional_crop_fields: u32,
    pub total_animals: u32,
    pub animal_species: u32,
    pub house_material: HouseMaterial,
    pub rooms: u32,
    pub pastures: u32,
    pub planted_fields: u32,
    #[serde(default, skip_serializing_if = "crate::cards::no_crop_fields")]
    pub mixed_crop_fields: u32,
    pub grain_fields: u32,
    /// Positive grain stacks across physical fields and card cultivation sites.
    pub grain_plantings: u32,
    pub planted_grain: u32,
    pub card_planted_grain: u32,
    pub center_three_unused: bool,
    /// Unbuilt pieces not held by another card reservation or action marker.
    pub unbuilt_fences: u32,
}
fn no_crop_fields(count: &u32) -> bool {
    *count == 0
}

impl Default for FarmFacts {
    fn default() -> Self {
        Self {
            banked_stone: 0,
            heatwave_fireplace: false,
            five_rings_material: None,
            begging_cards: 0,
            owned_sheep: 0,
            opponent_owns_well: false,
            back_door_possible: false,
            saxophone_possible: false,
            pig_wallow_possible: false,
            extra_person_placement_possible: false,
            placed_family_members: None,
            owned_bielefeld_cards: None,
            linen_weaver_original_holder: false,
            vampire_right_accumulation: false,
            white_brazilian_stable_available: false,
            remodeling_possible: None,
            built_stables: 0,
            has_bee_stable: false,
            unfenced_stables: 0,
            family_members: 0,
            eligible_family_action: false,
            remaining_harvests_at_most_players: false,
            normal_growth_space_in_play: false,
            vacant_family_rooms: 0,
            unused_cells: 15,
            unused_house_neighbors: 0,
            vegetable_fields: 0,
            card_vegetable_fields: 0,
            fields: 0,
            empty_crop_fields: 0,
            empty_physical_fields: 0,
            additional_crop_fields: 0,
            total_animals: 0,
            animal_species: 0,
            house_material: HouseMaterial::Wood,
            rooms: 0,
            pastures: 0,
            planted_fields: 0,
            mixed_crop_fields: 0,
            grain_fields: 0,
            grain_plantings: 0,
            planted_grain: 0,
            card_planted_grain: 0,
            center_three_unused: false,
            unbuilt_fences: 15,
        }
    }
}
impl FarmFacts {
    fn crop_plantings(self) -> u32 {
        self.grain_plantings
            .saturating_add(self.vegetable_fields)
            .saturating_add(self.card_vegetable_fields)
            .saturating_sub(self.mixed_crop_fields)
    }

    fn count(self, fact: FarmCountFact) -> u32 {
        match fact {
            FarmCountFact::FamilyMembers => self.family_members,
            FarmCountFact::Rooms => self.rooms,
            FarmCountFact::StoneRooms => {
                if self.house_material == HouseMaterial::Stone {
                    self.rooms
                } else {
                    0
                }
            }
            FarmCountFact::VegetableFields => self.vegetable_fields,
            FarmCountFact::Pastures => self.pastures,
            FarmCountFact::GrainFields => self.grain_fields,
            FarmCountFact::PlantedGrain => self.planted_grain,
        }
    }
}
/// A pre-draw authorization; the actual debit is bounded by the revealed cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardFoodBudgetWithSource<S> {
    pub source: S,
    pub maximum: std::num::NonZeroU32,
}
pub type CardFoodBudget = CardFoodBudgetWithSource<crate::occupation_sources::RuleSource>;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredReedPayment {
    pub source: crate::occupation_sources::PhysicalRuleSource,
    pub amount: std::num::NonZeroU32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardFoodPayment {
    pub source: crate::occupation_sources::RuleSource,
    pub amount: std::num::NonZeroU32,
}
impl PlayQuote {
    pub(crate) fn has_payment(&self) -> bool {
        !self.pay.is_empty() || self.card_food.is_some() || !self.card_materials.is_empty()
    }

    pub(crate) fn card_food_payments(&self) -> impl Iterator<Item = CardFoodPayment> + '_ {
        self.card_food
            .into_iter()
            .chain(self.additional_card_food.iter().copied())
    }

    pub(crate) fn total_payment(&self) -> Result<Inventory, CardError> {
        let mut total = self.pay.clone();
        for payment in self.card_food_payments() {
            let food = total.entry(Good::Food).or_default();
            *food = food
                .checked_add(payment.amount.get())
                .ok_or(CardError::QuantityOverflow)?;
        }
        for payment in &self.card_materials {
            for (&good, &amount) in &payment.goods {
                let total = total.entry(good).or_default();
                *total = total
                    .checked_add(amount)
                    .ok_or(CardError::QuantityOverflow)?;
            }
        }
        Ok(total)
    }
}
pub(crate) fn five_rings_material(choice: &CostChoice) -> Option<Good> {
    match choice {
        // A substitution starts with one of the two original resource options.
        CostChoice::ResourceSubstitution {
            from: good @ (Good::Wood | Good::Stone),
            ..
        } => Some(*good),
        CostChoice::ResourceAlternative { goods } => goods
            .keys()
            .copied()
            .find(|good| matches!(good, Good::Wood | Good::Stone)),
        CostChoice::ResourceReduction { base, .. }
        | CostChoice::CardMaterials { base, .. }
        | CostChoice::WoodCarver { base } => five_rings_material(base),
        _ => None,
    }
}

pub(crate) fn split_card_food_budgets(
    mut quote: PlayQuote,
    budgets: Vec<CardFoodBudget>,
    owned_cards: &[CardId],
) -> Result<PlayQuote, CardError> {
    for (position, &budget) in budgets.iter().enumerate() {
        if !owned_cards.contains(&budget.source.card())
            || budgets[..position]
                .iter()
                .any(|other| other.source == budget.source)
        {
            return Err(CardError::InvalidCostChoice);
        }
        quote = split_card_food_budget(quote, budget)?;
    }
    Ok(quote)
}
fn split_card_food_budget(
    quote: PlayQuote,
    budget: CardFoodBudget,
) -> Result<PlayQuote, CardError> {
    if metadata(quote.card).kind != CardKind::Occupation
        || !crate::headmaster::is_occupation_food_source(budget.source.card())
    {
        return Err(CardError::InvalidCostChoice);
    }
    let amount = quote
        .pay
        .get(&Good::Food)
        .copied()
        .unwrap_or(0)
        .min(budget.maximum.get());
    match std::num::NonZeroU32::new(amount) {
        Some(amount) => split_card_food(
            quote,
            CardFoodPayment {
                source: budget.source,
                amount,
            },
        ),
        None => Ok(quote),
    }
}
pub(crate) fn split_card_food(
    mut quote: PlayQuote,
    payment: CardFoodPayment,
) -> Result<PlayQuote, CardError> {
    if metadata(quote.card).kind != CardKind::Occupation
        || !crate::headmaster::is_occupation_food_source(payment.source.card())
        || quote
            .card_food_payments()
            .any(|prior| prior.source == payment.source)
    {
        return Err(CardError::InvalidCostChoice);
    }
    let food = quote
        .pay
        .get_mut(&Good::Food)
        .ok_or(CardError::InvalidCostChoice)?;
    *food = food
        .checked_sub(payment.amount.get())
        .ok_or(CardError::InvalidCostChoice)?;
    quote.pay.retain(|_, amount| *amount > 0);
    if quote.card_food.is_some() {
        quote.additional_card_food.push(payment);
    } else {
        quote.card_food = Some(payment);
    }
    Ok(quote)
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardMaterialPayment {
    pub source: crate::occupation_sources::RuleSource,
    pub goods: Inventory,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayQuote {
    pub card: CardId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub card_materials: Vec<CardMaterialPayment>,
    pub pay: Inventory,
    pub card_food: Option<CardFoodPayment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_card_food: Vec<CardFoodPayment>,
    pub return_cards: Vec<CardId>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardError {
    UnsupportedCard(CardId),
    AlreadyOwned,
    PrerequisiteNotMet,
    OccupationFeeRequired,
    InvalidCostChoice,
    ReturnImprovementNotOwned,
    InsufficientGoods(Good),
    UnknownRecipe,
    ForbiddenConversion,
    UnknownAbility,
    WrongTiming,
    ZeroQuantity,
    LimitExceeded,
    QuantityOverflow,
    InvalidEffectOptions,
    InvalidRound,
    UnresolvedZeroWoodTake,
    InvalidScoreContext,
}
impl fmt::Display for CardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for CardError {}
fn affordable(inventory: &Inventory, cost: &Inventory) -> Result<(), CardError> {
    for (&good, &amount) in cost {
        if inventory.get(&good).copied().unwrap_or(0) < amount {
            return Err(CardError::InsufficientGoods(good));
        }
    }
    Ok(())
}
/// Construct the cost and validate ownership and non-stock prerequisites without
/// asking whether the cost is currently affordable. `quote_play` adds
/// stock-possession prerequisite and affordability checks before payment, so
/// this remains valid after payment.
pub fn plan_play(
    id: CardId,
    ctx: &PlayPlanContext<'_>,
    choice: CostChoice,
) -> Result<PlayQuote, CardError> {
    if matches!(choice, CostChoice::OccupationCardFood { .. }) {
        let (choice, budgets) = choice.into_occupation_food_budgets();
        return split_card_food_budgets(plan_play(id, ctx, choice)?, budgets, ctx.owned_cards);
    }
    if let CostChoice::CardMaterials {
        source,
        goods,
        base,
    } = choice
    {
        let permitted = match source.card() {
            CardId::SodaProducer => {
                is_well_improvement(id) && goods.len() == 1 && goods.contains_key(&Good::Stone)
            }
            CardId::Timetable => {
                is_minor_improvement_for(id, ctx.owned_cards, ctx.farm)
                    && goods
                        .iter()
                        .all(|(&good, &amount)| is_building_resource(good) && amount == 1)
            }
            CardId::GoodsFraudster => goods.keys().copied().all(is_building_resource),
            _ => false,
        };
        if !ctx.owned_cards.contains(&source.card())
            || !permitted
            || goods.is_empty()
            || goods.values().any(|&amount| amount == 0)
        {
            return Err(CardError::InvalidCostChoice);
        }
        let mut quote = plan_play(id, ctx, *base)?;
        if quote
            .card_materials
            .iter()
            .any(|payment| payment.source == source)
        {
            return Err(CardError::InvalidCostChoice);
        }
        crate::farm_actions::pay_inventory(&mut quote.pay, &goods)
            .map_err(|_| CardError::InvalidCostChoice)?;
        quote
            .card_materials
            .push(CardMaterialPayment { source, goods });
        return Ok(quote);
    }
    if ctx.owned_cards.contains(&id) {
        return Err(CardError::AlreadyOwned);
    }
    let mut d = card(id)?;
    if ctx.farm.heatwave_fireplace && ImprovementGroup::Fireplace.contains(id) {
        if choice != CostChoice::Resources {
            return Err(CardError::InvalidCostChoice);
        }
        return Ok(PlayQuote {
            card: id,
            pay: Inventory::new(),
            card_food: None,
            additional_card_food: Vec::new(),
            card_materials: Vec::new(),
            return_cards: Vec::new(),
        });
    }
    d.cost = d.cost.for_family_size(ctx.farm.family_members)?;
    offer_grain_mill_oven_return(&mut d, ctx.owned_cards);
    if d.modifiers.iter().any(|modifier| matches!(modifier, Modifier::IncompatibleCard { card } if ctx.owned_cards.contains(card)))
        || ctx.owned_cards.iter().any(|&owned| card(owned).is_ok_and(|definition| definition.modifiers.contains(&Modifier::IncompatibleCard { card: id }))) {
        return Err(CardError::PrerequisiteNotMet);
    }
    if id == CardId::Maypole && (ctx.farm.unused_cells == 0 || ctx.farm.unbuilt_fences == 0) {
        return Err(CardError::PrerequisiteNotMet);
    }
    if let CostChoice::Surrealist { goods } = choice {
        if !ctx.owned_cards.contains(&CardId::Surrealist)
            || !crate::surrealist::eligible_major(id)
            || !crate::surrealist::valid_price(&goods)
        {
            return Err(CardError::InvalidCostChoice);
        }
        return Ok(PlayQuote {
            card: id,
            pay: goods,
            card_food: None,
            additional_card_food: Vec::new(),
            card_materials: vec![],
            return_cards: vec![],
        });
    }
    let prerequisite_occupations = ctx
        .occupations
        .checked_add(u32::from(
            d.kind == CardKind::MinorImprovement && ctx.owned_cards.contains(&CardId::Academic),
        ))
        .ok_or(CardError::QuantityOverflow)?;
    let required_return = match d.prerequisite {
        Prerequisite::UnusedTopFarmRowWithAvailableStable => {
            if !ctx.farm.white_brazilian_stable_available {
                return Err(CardError::PrerequisiteNotMet);
            }
            None
        }
        Prerequisite::RightNeighborUsedAccumulation => {
            if !ctx.farm.vampire_right_accumulation {
                return Err(CardError::PrerequisiteNotMet);
            }
            None
        }
        Prerequisite::OwnedBielefeldCard => {
            if ctx.farm.owned_bielefeld_cards.unwrap_or(0) == 0 {
                return Err(CardError::PrerequisiteNotMet);
            }
            None
        }
        Prerequisite::ReturnOwnedImprovements { count } => {
            if ctx
                .owned_cards
                .iter()
                .filter(|&&owned| metadata(owned).kind != CardKind::Occupation)
                .count()
                < usize::from(count)
            {
                return Err(CardError::PrerequisiteNotMet);
            }
            None
        }
        Prerequisite::FamilyMembers { minimum } if ctx.farm.family_members < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::FamilyMembers { .. } => None,
        Prerequisite::ReturnableFieldAndSinglePasture => {
            if !ctx.farm.pig_wallow_possible {
                return Err(CardError::PrerequisiteNotMet);
            }
            None
        }
        Prerequisite::ExactFamilyMembersUsingFamily { count }
            if ctx.farm.family_members != count || !ctx.farm.eligible_family_action =>
        {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::ExactFamilyMembersUsingFamily { .. } => None,
        Prerequisite::RevealedFamilyGrowthAndAvailablePerson => {
            if !ctx.farm.back_door_possible {
                return Err(CardError::PrerequisiteNotMet);
            }
            None
        }
        Prerequisite::PlacedFamilyMembers { minimum } => {
            if ctx
                .farm
                .placed_family_members
                .is_none_or(|count| count < minimum)
            {
                return Err(CardError::PrerequisiteNotMet);
            }
            None
        }
        Prerequisite::AvailableExtraPersonPlacement
            if !ctx.farm.extra_person_placement_possible =>
        {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::AvailableExtraPersonPlacement => None,
        Prerequisite::SaxophoneFirstPerson => {
            if !ctx.farm.saxophone_possible {
                return Err(CardError::PrerequisiteNotMet);
            }
            None
        }
        Prerequisite::VacantFamilyRoom if ctx.farm.vacant_family_rooms == 0 => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::MinimumVacantFamilyRooms { minimum }
            if ctx.farm.vacant_family_rooms < minimum =>
        {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::MinimumVacantFamilyRooms { .. } => None,
        Prerequisite::VacantFamilyRoom => None,
        Prerequisite::None => None,
        Prerequisite::NoInventoryGood { .. }
        | Prerequisite::NoOwnedGrain
        | Prerequisite::InventoryGood { .. }
        | Prerequisite::OwnedGrain { .. } => None,
        Prerequisite::NoOccupations if prerequisite_occupations > 0 => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::NoOccupations => None,
        Prerequisite::AtMostOccupations { maximum } if prerequisite_occupations > maximum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::AtMostOccupations { .. } => None,
        Prerequisite::OtherPlayerOccupationsBelow { maximum_exclusive } => {
            if !ctx
                .other_player_occupations
                .iter()
                .any(|&count| count < maximum_exclusive)
            {
                return Err(CardError::PrerequisiteNotMet);
            }
            None
        }
        Prerequisite::Occupations { minimum } if prerequisite_occupations < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::OccupationsAndImprovements {
            occupations,
            improvements,
        } => {
            let owned_improvements = ctx
                .owned_cards
                .iter()
                .filter(|&&card| metadata(card).kind != CardKind::Occupation)
                .count() as u32;
            if prerequisite_occupations < occupations || owned_improvements < improvements {
                return Err(CardError::PrerequisiteNotMet);
            }
            None
        }
        Prerequisite::VegetableFields { minimum }
            if ctx
                .farm
                .vegetable_fields
                .saturating_add(ctx.farm.card_vegetable_fields)
                < minimum =>
        {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::UnfencedStables { minimum } if ctx.farm.unfenced_stables < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::WoodenHouseAndRemovableStable => {
            if ctx.farm.house_material != HouseMaterial::Wood
                || ctx.farm.remodeling_possible != Some(true)
            {
                return Err(CardError::PrerequisiteNotMet);
            }
            None
        }
        Prerequisite::BuiltStables { minimum } if ctx.farm.built_stables < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::OccupationsAndEmptyPhysicalFields {
            occupations,
            fields,
        } if ctx.occupations < occupations || ctx.farm.empty_physical_fields < fields => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::EmptyPhysicalFields { minimum }
            if ctx.farm.empty_physical_fields < minimum =>
        {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::EmptyCropFields { minimum } if ctx.farm.empty_crop_fields < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::GrainFields { minimum } if ctx.farm.grain_plantings < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::PhysicalFields { minimum } if ctx.farm.fields < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::Fields { minimum }
            if ctx
                .farm
                .fields
                .saturating_add(ctx.farm.additional_crop_fields)
                .saturating_add(crate::crop_fields::card_crop_field_capacity(
                    ctx.owned_cards.iter().copied(),
                    Some(crate::farm::Crop::Grain),
                ))
                < minimum =>
        {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::OccupationsAndBakingImprovement { occupations }
            if prerequisite_occupations < occupations
                || !ctx.owned_cards.iter().any(|&card| {
                    metadata(card).kind != CardKind::Occupation && has_bread_icon(card)
                }) =>
        {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::OccupationsAndPlantedFields {
            occupations,
            fields,
        } if prerequisite_occupations < occupations || ctx.farm.crop_plantings() < fields => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::OccupationsAndPastures {
            occupations,
            pastures,
        } if ctx.occupations < occupations || ctx.farm.pastures < pastures => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::Pastures { minimum } if ctx.farm.pastures < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::CultivatedFields { minimum } if ctx.farm.crop_plantings() < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::OwnedMajorImprovements { minimum } => {
            if ctx
                .owned_cards
                .iter()
                .filter(|&&card| metadata(card).kind == CardKind::MajorImprovement)
                .count()
                < minimum as usize
            {
                return Err(CardError::PrerequisiteNotMet);
            }
            None
        }
        Prerequisite::PrintedImprovementPoints { minimum } => {
            let points = ctx
                .owned_cards
                .iter()
                .copied()
                .filter(|&id| metadata(id).kind != CardKind::Occupation)
                .try_fold(0_i64, |sum, id| {
                    Ok::<_, CardError>(sum + i64::from(card(id)?.printed_points))
                })?;
            if points < i64::from(minimum) {
                return Err(CardError::PrerequisiteNotMet);
            }
            None
        }
        Prerequisite::OpponentOwnsWell if !ctx.farm.opponent_owns_well => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::PlayedCardsIncludingBegging { minimum }
            if ctx
                .owned_cards
                .len()
                .saturating_add(ctx.farm.begging_cards as usize)
                < minimum as usize =>
        {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::MinimumUnusedFarmCells { minimum } if ctx.farm.unused_cells < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::UnbuiltFences { minimum } if ctx.farm.unbuilt_fences < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::UnusedFarmCells { maximum } if ctx.farm.unused_cells > maximum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::PlantedFields { minimum } if ctx.farm.crop_plantings() < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::PlantedCropFields { grain, vegetable }
            if ctx.farm.grain_plantings < grain
                || ctx
                    .farm
                    .vegetable_fields
                    .saturating_add(ctx.farm.card_vegetable_fields)
                    < vegetable =>
        {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::AnimalSpecies { minimum } if ctx.farm.animal_species < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::TotalAnimals { minimum } if ctx.farm.total_animals < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::HouseRooms {
            minimum,
            maximum,
            material,
        } if ctx.farm.rooms < minimum
            || maximum.is_some_and(|limit| ctx.farm.rooms > limit)
            || material.is_some_and(|kind| ctx.farm.house_material != kind) =>
        {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::HouseMaterial { material } if ctx.farm.house_material != material => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::NonHarvestRound if crate::rounds::is_harvest_round(ctx.round) => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::ResourceStockAndRound { maximum_round, .. } if ctx.round > maximum_round => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::RoundRange { first, last } if !(first..=last).contains(&ctx.round) => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::HouseMaterialAtLeast { material } if ctx.farm.house_material < material => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::NormalGrowthSpaceInPlay if !ctx.farm.normal_growth_space_in_play => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::RemainingHarvestsAtMostPlayers
            if !ctx.farm.remaining_harvests_at_most_players =>
        {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::RoundAtMost { maximum } if ctx.round > maximum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::RoundAtLeast { minimum } if ctx.round < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::OwnedImprovement { one_of }
        | Prerequisite::ReturnOwnedImprovement { one_of } => {
            if !ctx
                .owned_cards
                .iter()
                .copied()
                .any(|card| one_of.contains(card))
            {
                return Err(CardError::PrerequisiteNotMet);
            }
            if matches!(d.prerequisite, Prerequisite::ReturnOwnedImprovement { .. }) {
                Some(one_of)
            } else {
                None
            }
        }
        Prerequisite::Occupations { .. }
        | Prerequisite::UnfencedStables { .. }
        | Prerequisite::BuiltStables { .. }
        | Prerequisite::VegetableFields { .. }
        | Prerequisite::GrainFields { .. }
        | Prerequisite::OccupationsAndBakingImprovement { .. }
        | Prerequisite::OccupationsAndPlantedFields { .. }
        | Prerequisite::OccupationsAndPastures { .. }
        | Prerequisite::OccupationsAndEmptyPhysicalFields { .. }
        | Prerequisite::EmptyPhysicalFields { .. }
        | Prerequisite::EmptyCropFields { .. }
        | Prerequisite::Fields { .. }
        | Prerequisite::PhysicalFields { .. }
        | Prerequisite::Pastures { .. }
        | Prerequisite::CultivatedFields { .. }
        | Prerequisite::PlantedFields { .. }
        | Prerequisite::PlantedCropFields { .. }
        | Prerequisite::AnimalSpecies { .. }
        | Prerequisite::TotalAnimals { .. }
        | Prerequisite::HouseMaterial { .. }
        | Prerequisite::HouseRooms { .. }
        | Prerequisite::NonHarvestRound
        | Prerequisite::HouseMaterialAtLeast { .. }
        | Prerequisite::NormalGrowthSpaceInPlay
        | Prerequisite::RemainingHarvestsAtMostPlayers
        | Prerequisite::RoundAtMost { .. }
        | Prerequisite::RoundAtLeast { .. }
        | Prerequisite::RoundRange { .. }
        | Prerequisite::UnusedFarmCells { .. }
        | Prerequisite::OpponentOwnsWell
        | Prerequisite::PlayedCardsIncludingBegging { .. }
        | Prerequisite::MinimumUnusedFarmCells { .. }
        | Prerequisite::UnbuiltFences { .. }
        | Prerequisite::ResourceStockAndRound { .. }
        | Prerequisite::OwnerFamilyOnFishing => None,
    };
    if let CostChoice::Investor { source } = choice {
        if d.kind != CardKind::MajorImprovement
            || source.card() != CardId::Investor
            || !ctx.owned_cards.contains(&CardId::Investor)
        {
            return Err(CardError::InvalidCostChoice);
        }
        return Ok(PlayQuote {
            card: id,
            pay: goods(&[(Good::Food, 1)]),
            card_food: None,
            card_materials: vec![],
            additional_card_food: Vec::new(),
            return_cards: vec![],
        });
    }
    let validate_return = |one_of: ImprovementGroup, card: CardId| {
        if !one_of.contains(card) {
            return Err(CardError::InvalidCostChoice);
        }
        if !ctx.owned_cards.contains(&card) {
            return Err(CardError::ReturnImprovementNotOwned);
        }
        Ok(card)
    };
    let (mut choice, fee_discount) = match choice {
        CostChoice::OccupationFeeDiscount { source }
            if source.card() == CardId::TeacherOfNations
                && source.activation_event_id() > 0
                && d.kind == CardKind::Occupation
                && ctx.occupation_food_cost.is_some_and(|fee| fee > 0) =>
        {
            (CostChoice::Resources, 1)
        }
        CostChoice::OccupationFeeDiscount { .. } => return Err(CardError::InvalidCostChoice),
        choice => (choice, 0),
    };
    let mut wood_carver = false;
    let mut substitutions = std::collections::BTreeSet::new();
    loop {
        match choice {
            CostChoice::WoodCarver { base } => {
                if wood_carver
                    || !ctx.owned_cards.contains(&CardId::WoodCarver)
                    || d.kind == CardKind::Occupation
                {
                    return Err(CardError::InvalidCostChoice);
                }
                wood_carver = true;
                choice = *base;
            }
            CostChoice::ResourceSubstitution {
                source,
                from,
                to,
                base,
            } => {
                if !substitutions.insert(source)
                    || !ctx.owned_cards.contains(&source)
                    || d.kind == CardKind::Occupation
                    || is_free_improvement(id, ctx.owned_cards)?
                {
                    return Err(CardError::InvalidCostChoice);
                }
                let fee = improvement_resource_exchange(source, d.kind, from, to)?;
                d.cost = substitute_resource(d.cost, from, to, fee)?;
                choice = *base;
            }
            _ => break,
        }
    }
    let (choice, selected) = match choice {
        CostChoice::ResourceReduction { goods, base } => (*base, Some(goods)),
        choice => (choice, None),
    };
    if !substitutions.is_empty()
        && matches!(d.cost, CardCost::ResourcesOrReturn { .. })
        && matches!(choice, CostChoice::ReturnImprovement { .. })
    {
        return Err(CardError::InvalidCostChoice);
    }
    let branch = branch_resources(&d.cost, &choice)?;
    let reduction = if d.kind == CardKind::Occupation || is_free_improvement(id, ctx.owned_cards)? {
        0
    } else {
        selected_resource_reduction(id, ctx.owned_cards, ctx.farm, &branch)?
    };
    let available = branch
        .iter()
        .filter(|(good, _)| is_building_resource(**good))
        .try_fold(0_u32, |sum, (_, amount)| sum.checked_add(*amount))
        .ok_or(CardError::QuantityOverflow)?;
    if (reduction.min(available) > 0) != selected.is_some() {
        return Err(CardError::InvalidCostChoice);
    }
    let (mut pay, return_cards) = match (d.cost, choice, required_return) {
        (CardCost::Resources { goods }, CostChoice::ReturnImprovements { mut cards }, None) => {
            let Prerequisite::ReturnOwnedImprovements { count } = d.prerequisite else {
                return Err(CardError::InvalidCostChoice);
            };
            cards.sort_unstable();
            if cards.len() != usize::from(count)
                || cards.windows(2).any(|pair| pair[0] == pair[1])
                || cards
                    .iter()
                    .any(|&returned| metadata(returned).kind == CardKind::Occupation)
            {
                return Err(CardError::InvalidCostChoice);
            }
            if cards
                .iter()
                .any(|returned| !ctx.owned_cards.contains(returned))
            {
                return Err(CardError::ReturnImprovementNotOwned);
            }
            (goods, cards)
        }
        (
            CardCost::Resources { goods } | CardCost::ResourcesOrReturn { goods, .. },
            CostChoice::Resources,
            None,
        ) if !matches!(d.prerequisite, Prerequisite::ReturnOwnedImprovements { .. }) => {
            (goods, vec![])
        }
        (
            CardCost::ResourceAlternatives { options },
            CostChoice::ResourceAlternative { goods },
            None,
        ) => {
            if !options.contains(&goods) {
                return Err(CardError::InvalidCostChoice);
            }
            (goods, vec![])
        }
        (CardCost::OccupationActionFee, CostChoice::Resources, None) => {
            let amount = ctx
                .occupation_food_cost
                .ok_or(CardError::OccupationFeeRequired)?
                - fee_discount;
            (
                if amount == 0 {
                    Inventory::new()
                } else {
                    goods(&[(Good::Food, amount)])
                },
                vec![],
            )
        }
        (
            CardCost::ResourcesOrReturn { one_of, .. },
            CostChoice::ReturnImprovement { card },
            None,
        ) => {
            let card = validate_return(one_of, card)?;
            (Inventory::new(), vec![card])
        }
        (CardCost::Resources { goods }, CostChoice::ReturnImprovement { card }, Some(one_of)) => {
            let card = validate_return(one_of, card)?;
            (goods, vec![card])
        }
        _ => return Err(CardError::InvalidCostChoice),
    };
    if let Some(selected) = selected {
        if selected.is_empty()
            || selected.iter().any(|(&good, &amount)| {
                !is_building_resource(good)
                    || amount == 0
                    || amount > pay.get(&good).copied().unwrap_or(0)
            })
        {
            return Err(CardError::InvalidCostChoice);
        }
        let total = selected
            .values()
            .try_fold(0_u32, |sum, amount| sum.checked_add(*amount))
            .ok_or(CardError::InvalidCostChoice)?;
        if total != reduction.min(available) {
            return Err(CardError::InvalidCostChoice);
        }
        for (good, amount) in selected {
            *pay.get_mut(&good).expect("validated resource") -= amount;
        }
    }
    if d.kind != CardKind::Occupation {
        if is_free_improvement(id, ctx.owned_cards)? {
            pay.clear();
        }
        pay = quote_cost(
            pay,
            CostOperation::Improvement { card: id },
            ctx.owned_cards,
        )?;
        if ctx.farm.linen_weaver_original_holder && ctx.owned_cards.contains(&CardId::LinenWeaver) {
            for material in [Good::Clay, Good::Reed, Good::Stone] {
                if let Some(amount) = pay.get_mut(&material) {
                    *amount = amount.saturating_sub(1);
                }
            }
            pay.retain(|_, amount| *amount > 0);
        }
        if ctx.owned_cards.contains(&CardId::FiveRings)
            && let Some(good @ (Good::Wood | Good::Stone)) = ctx.farm.five_rings_material
            && let Some(cost) = pay.get_mut(&good)
        {
            *cost -= 1;
            if *cost == 0 {
                pay.remove(&good);
            }
        }
        if ctx.owned_cards.contains(&CardId::StoneBank)
            && let Some(stone) = pay.get_mut(&Good::Stone)
        {
            *stone = stone.saturating_sub(ctx.farm.banked_stone);
            if *stone == 0 {
                pay.remove(&Good::Stone);
            }
        }
    }
    if wood_carver {
        let wood = pay
            .get_mut(&Good::Wood)
            .filter(|n| **n > 0)
            .ok_or(CardError::InvalidCostChoice)?;
        *wood -= 1;
        pay.retain(|_, amount| *amount > 0);
    }
    if id == CardId::Portrait {
        let food = ctx
            .farm
            .family_members
            .checked_mul(2)
            .ok_or(CardError::QuantityOverflow)?;
        if food > 0 {
            pay.insert(
                Good::Food,
                pay.get(&Good::Food)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(food)
                    .ok_or(CardError::QuantityOverflow)?,
            );
        }
    }
    for (&good, &amount) in &d.additional_play_cost {
        let current = pay.get(&good).copied().unwrap_or(0);
        pay.insert(
            good,
            current
                .checked_add(amount)
                .ok_or(CardError::QuantityOverflow)?,
        );
    }
    Ok(PlayQuote {
        card_food: None,
        card_materials: vec![],
        additional_card_food: Vec::new(),
        card: id,
        pay,
        return_cards,
    })
}

/// Validate stock-possession prerequisites and final affordability after
/// before-effects, without consuming stock.
pub fn quote_play(
    id: CardId,
    ctx: &PlayContext<'_>,
    choice: CostChoice,
) -> Result<PlayQuote, CardError> {
    let quote = plan_play(
        id,
        &PlayPlanContext {
            owned_cards: ctx.owned_cards,
            occupations: ctx.occupations,
            other_player_occupations: ctx.other_player_occupations,
            farm: ctx.farm,
            occupation_food_cost: ctx.occupation_food_cost,
            round: ctx.round,
        },
        choice,
    )?;
    validate_play_stock(id, ctx, &quote)?;
    Ok(quote)
}

pub(crate) fn validate_play_stock(
    id: CardId,
    ctx: &PlayContext<'_>,
    quote: &PlayQuote,
) -> Result<(), CardError> {
    affordable(
        ctx.inventory,
        &required_play_stock(id, ctx.round, ctx.farm, &quote.pay)?,
    )?;
    if let Prerequisite::ResourceStockAndRound {
        maximum_resources, ..
    } = card(id)?.prerequisite
    {
        let resources: u64 = ctx
            .inventory
            .iter()
            .filter(|&(good, _)| {
                is_building_resource(*good) || matches!(good, Good::Grain | Good::Vegetable)
            })
            .map(|(_, &amount)| u64::from(amount))
            .sum();
        if resources > u64::from(maximum_resources) {
            return Err(CardError::PrerequisiteNotMet);
        }
    }
    let prerequisite = card(id)?.prerequisite;
    let amount = |good| ctx.inventory.get(&good).copied().unwrap_or(0);
    let owned_grain = || {
        u64::from(amount(Good::Grain))
            + u64::from(ctx.farm.planted_grain)
            + u64::from(ctx.farm.card_planted_grain)
    };
    match prerequisite {
        Prerequisite::NoInventoryGood { good } if amount(good) > 0 => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::InventoryGood { good, minimum } if amount(good) < minimum => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::OwnedGrain { minimum } if owned_grain() < u64::from(minimum) => {
            return Err(CardError::PrerequisiteNotMet);
        }
        Prerequisite::NoOwnedGrain if owned_grain() > 0 => {
            return Err(CardError::PrerequisiteNotMet);
        }
        _ => {}
    }
    Ok(())
}

pub(crate) fn required_play_stock(
    id: CardId,
    round: u8,
    farm: FarmFacts,
    play_cost: &Inventory,
) -> Result<Inventory, CardError> {
    let mut required = play_cost.clone();
    for effect in on_play_with_facts(
        id,
        round,
        OnPlayFacts {
            well_has_goblet: false,
            farm,
            active_ploughs: 0,
            uniquely_fewest_occupations: false,
            timing: CardPlayTiming::Ordinary,
        },
    )? {
        let additional = match effect {
            Effect::ImmediateAction {
                action: GrantedAction::RenovateAtFixedCost { cost, .. },
                optional: false,
                ..
            } => cost,
            Effect::ChooseStoreGood { source, .. } => {
                let (good, amounts) =
                    crate::stored_goods::on_play_deposit(source).expect("on-play deposit");
                goods(&[(good, *amounts.start())])
            }
            _ => continue,
        };
        for (good, amount) in additional {
            let quantity = required.entry(good).or_default();
            *quantity = quantity
                .checked_add(amount)
                .ok_or(CardError::QuantityOverflow)?;
        }
    }
    Ok(required)
}

#[derive(Debug, Clone, Copy)]
pub struct ConversionContext<'a> {
    pub inventory: &'a Inventory,
    /// Cards currently owned by the converting player.
    pub owner_cards: &'a [CardId],
    pub forbid_animal_to_food: bool,
    pub vegetable_food_reduction: u32,
    /// Cards currently owned by any player, flattened because only membership
    /// matters to conversion conditions.
    pub cards_in_play: &'a [CardId],
    /// The currently open game, harvest or bread-baking period.
    pub target: Target,
    pub boundary: Boundary,
    /// True while resolving the harvest breeding period, including animal
    /// receipt and housing continuations caused by a birth.
    pub breeding: bool,
    /// An accepted birth plan is still awaiting its final housing settlement.
    pub birth_settlement: bool,
    /// Committed batches in the recipe or card scope selected by its limit,
    /// in the SAME opportunity/harvest.
    pub used_input: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConversionQuote {
    pub deferred_output: Inventory,
    pub bonus_points: u32,
    pub card: CardId,
    pub recipe_index: usize,
    pub input: Inventory,
    pub output: Inventory,
    pub limit: Limit,
}
pub fn conversion_is_permitted(
    forbid_animal_to_food: bool,
    input: &Inventory,
    output: &Inventory,
    deferred_output: &Inventory,
) -> bool {
    let consumes_animal = [Good::Sheep, Good::Boar, Good::Cattle]
        .into_iter()
        .any(|good| input.get(&good).copied().unwrap_or(0) > 0);
    let produces_food = output.get(&Good::Food).copied().unwrap_or(0) > 0
        || deferred_output.get(&Good::Food).copied().unwrap_or(0) > 0;
    !(consumes_animal && produces_food && forbid_animal_to_food)
}
fn reduce_vegetable_food(
    reduction_per_vegetable: u32,
    input: &Inventory,
    output: &mut Inventory,
    deferred: &mut Inventory,
) {
    let mut remaining =
        reduction_per_vegetable.saturating_mul(input.get(&Good::Vegetable).copied().unwrap_or(0));
    if remaining == 0 {
        return;
    }
    for stock in [output, deferred] {
        if let Some(food) = stock.get_mut(&Good::Food) {
            let reduction = remaining.min(*food);
            remaining -= reduction;
            *food -= reduction;
            if *food == 0 {
                stock.remove(&Good::Food);
            }
        }
    }
}

/// The quote is ONE convert. Its input/output must not become pay/receive events.
pub fn quote_conversion(
    id: CardId,
    recipe_index: usize,
    units: u32,
    ctx: &ConversionContext<'_>,
) -> Result<ConversionQuote, CardError> {
    quote_conversion_with_available_inventory(id, recipe_index, units, ctx, ctx.inventory)
}

/// Conditions and output space consult actual inventory; usable input can
/// exclude animals protected by a terminal receipt.
pub(crate) fn quote_conversion_with_available_inventory(
    id: CardId,
    recipe_index: usize,
    units: u32,
    ctx: &ConversionContext<'_>,
    available: &Inventory,
) -> Result<ConversionQuote, CardError> {
    let quote =
        quote_conversion_with_reserved_inputs(id, recipe_index, units, ctx, available, false)?;
    for (&good, &amount) in &quote.output {
        let after_input = ctx
            .inventory
            .get(&good)
            .copied()
            .unwrap_or(0)
            .checked_sub(quote.input.get(&good).copied().unwrap_or(0))
            .ok_or(CardError::InsufficientGoods(good))?;
        after_input
            .checked_add(amount)
            .ok_or(CardError::QuantityOverflow)?;
    }
    Ok(quote)
}

/// Drafts reserve real inputs and quotas while allowing later inputs to make
/// room for an earlier output. Quantity overflow is always rejected.
pub(crate) fn quote_conversion_with_reserved_inputs(
    id: CardId,
    recipe_index: usize,
    units: u32,
    ctx: &ConversionContext<'_>,
    available: &Inventory,
    check_headroom: bool,
) -> Result<ConversionQuote, CardError> {
    let d = card(id)?;
    let r = d
        .conversions
        .get(recipe_index)
        .ok_or(CardError::UnknownRecipe)?;
    if units == 0 {
        return Err(CardError::ZeroQuantity);
    }
    if ctx.boundary != Boundary::During
        || !(matches!(
            ctx.target,
            Target::Game | Target::Harvest | Target::HarvestFeeding | Target::BreadBake
        ) || (id == CardId::Barbecue && ctx.target == Target::CardPlay))
        || (r.trigger.target != Target::Game && r.trigger.target != ctx.target)
    {
        return Err(CardError::WrongTiming);
    }
    let condition_met = match &r.condition {
        ConversionCondition::Always => true,
        ConversionCondition::OutsideBreeding => !ctx.breeding,
        ConversionCondition::OwnerOwnsAny { cards } => {
            cards.iter().any(|card| ctx.owner_cards.contains(card))
        }
        ConversionCondition::OwnerOwnsGroup { group } => {
            ctx.owner_cards.iter().any(|card| group.contains(*card))
        }
        ConversionCondition::AnyPlayerOwnsAny { cards } => {
            cards.iter().any(|card| ctx.cards_in_play.contains(card))
        }
        ConversionCondition::NoPlayerOwnsAny { cards } => {
            cards.iter().all(|card| !ctx.cards_in_play.contains(card))
        }
        ConversionCondition::OwnerOwnsPanIcon => ctx.owner_cards.iter().copied().any(has_pan_icon),
        ConversionCondition::OwnerInventoryGood { good, minimum } => {
            ctx.inventory.get(good).copied().unwrap_or(0) >= *minimum
        }
    };
    if !condition_met {
        return Err(CardError::PrerequisiteNotMet);
    }
    if let Some(maximum) = r.limit.input_maximum()
        && ctx
            .used_input
            .checked_add(units)
            .ok_or(CardError::QuantityOverflow)?
            > maximum
    {
        return Err(CardError::LimitExceeded);
    }
    let scale = |inventory: &Inventory| {
        inventory
            .iter()
            .map(|(&good, &amount)| {
                amount
                    .checked_mul(units)
                    .map(|scaled| (good, scaled))
                    .ok_or(CardError::QuantityOverflow)
            })
            .collect::<Result<Inventory, CardError>>()
    };
    let input = scale(&r.input_per_unit)?;
    if ctx.birth_settlement && crate::animal_actions::has_animals(&input) {
        return Err(CardError::WrongTiming);
    }
    affordable(available, &input)?;
    if !conversion_is_permitted(
        ctx.forbid_animal_to_food,
        &input,
        &r.output_per_unit,
        &r.deferred_output_per_unit,
    ) {
        return Err(CardError::ForbiddenConversion);
    }
    let (output, deferred_output) =
        if ctx.vegetable_food_reduction > 0 && r.input_per_unit.contains_key(&Good::Vegetable) {
            let mut output = r.output_per_unit.clone();
            let mut deferred = r.deferred_output_per_unit.clone();
            reduce_vegetable_food(
                ctx.vegetable_food_reduction,
                &r.input_per_unit,
                &mut output,
                &mut deferred,
            );
            (scale(&output)?, scale(&deferred)?)
        } else {
            (
                scale(&r.output_per_unit)?,
                scale(&r.deferred_output_per_unit)?,
            )
        };
    for (&good, &amount) in &output {
        let after_input = available
            .get(&good)
            .copied()
            .unwrap_or(0)
            .checked_sub(input.get(&good).copied().unwrap_or(0))
            .expect("affordability was checked above");
        if check_headroom && after_input.checked_add(amount).is_none() {
            return Err(CardError::QuantityOverflow);
        }
    }
    Ok(ConversionQuote {
        deferred_output,
        bonus_points: r
            .bonus_points_per_unit
            .checked_mul(units)
            .ok_or(CardError::QuantityOverflow)?,
        card: id,
        recipe_index,
        input,
        output,
        limit: r.limit,
    })
}
/// Printed points plus the remaining-resource bonus; no goods are consumed.
pub fn score(id: CardId, inventory: &Inventory) -> Result<i32, CardError> {
    let d = card(id)?;
    Ok(d.printed_points
        + d.bonus_points.map_or(0, |b| {
            let n = inventory.get(&b.good).copied().unwrap_or(0);
            b.thresholds
                .iter()
                .filter(|&&threshold| n >= threshold)
                .count() as i32
        }))
}

/// Complete, immutable facts available to game-end score modifiers. Runtime
/// event IDs are used only to retain the actual order of successfully played
/// cards; they are never exposed as a card-rule identity.
pub struct ScorePlayerContext<'a> {
    pub hand_size: usize,
    pub family_members: u32,
    pub external_crops: Inventory,
    /// Distinct people who acted in the final work phase, frozen before return.
    pub worked_people_in_round14: u32,
    pub farm: &'a Farm,
    pub inventory: &'a Inventory,
    pub housing: &'a [AnimalPlacement],
    /// Cards whose continuous and scoring effects remain active.
    pub owned_cards: &'a [CardId],
    /// Currently represented plays, including occupation markers.
    pub played_cards: &'a [(CardId, u64)],
}
pub struct ScoreContext<'a> {
    pub players: &'a [ScorePlayerContext<'a>],
    pub card_animal_states: &'a [crate::card_animals::CardAnimalState],
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseScore {
    pub farm: FarmScore,
    pub family: i32,
    pub begging: i32,
    pub animals: i32,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoreEvaluation {
    pub farm: FarmScore,
    pub family: i32,
    pub begging: i32,
    pub animals: i32,
    pub cards: i32,
    pub total: i32,
}

fn animal_count(inventory: &Inventory, animal: Animal) -> u32 {
    inventory.get(&animal.good()).copied().unwrap_or(0)
}
fn taxidermist_score_count(ctx: &ScoreContext<'_>, player: usize, animal: Animal) -> u32 {
    let owner = &ctx.players[player];
    let stored = ctx
        .card_animal_states
        .iter()
        .find(|state| {
            matches!(
                state.source,
                crate::occupation_sources::RuleSource::Physical { .. }
            ) && state.source.user() == player
                && state.source.card() == CardId::Taxidermist
                && owner.owned_cards.contains(&state.source.card())
                && owner
                    .played_cards
                    .contains(&(state.source.card(), state.source.activation_event_id()))
        })
        .and_then(|state| match &state.holding {
            crate::card_animals::CardAnimalHolding::StoredConverted { animals } => {
                animals.get(&animal.good()).copied()
            }
            _ => None,
        })
        .unwrap_or(0);
    animal_count(owner.inventory, animal).saturating_add(stored)
}
fn missing_animal_count(ctx: &ScoreContext<'_>, player: usize) -> u32 {
    [Animal::Sheep, Animal::Boar, Animal::Cattle]
        .into_iter()
        .filter(|&animal| taxidermist_score_count(ctx, player, animal) == 0)
        .count() as u32
}
fn highest_road_rank(ctx: &ScoreContext<'_>) -> u8 {
    let rank = |card| match card {
        CardId::WoodenPath => 1,
        CardId::ClayPath => 2,
        CardId::PavedRoad => 3,
        _ => 0,
    };
    ctx.players
        .iter()
        .flat_map(|player| player.owned_cards.iter().copied())
        .map(rank)
        .max()
        .unwrap_or(0)
}
fn threshold_points(value: u32, thresholds: &[(u32, u32)]) -> u32 {
    thresholds
        .iter()
        .filter(|(minimum, _)| value >= *minimum)
        .map(|(_, points)| *points)
        .max()
        .unwrap_or(0)
}
pub(crate) fn counts_as_occupation(card: CardId) -> bool {
    card == CardId::ClockworkMan
        || (!matches!(card, CardId::JobSeeker | CardId::JourneymanThatcher)
            && metadata(card).kind == CardKind::Occupation)
}
fn occupation_score_weight(card: CardId, player: &ScorePlayerContext<'_>) -> u32 {
    if !counts_as_occupation(card)
        && (card != CardId::JobSeeker || player.owned_cards.contains(&card))
    {
        0
    } else if card == CardId::Academic && player.owned_cards.contains(&card) {
        2
    } else {
        1
    }
}
fn occupation_score_count(player: &ScorePlayerContext<'_>) -> u32 {
    player
        .played_cards
        .iter()
        .map(|&(card, _)| occupation_score_weight(card, player))
        .sum()
}
fn improvement_score_count(player: &ScorePlayerContext<'_>) -> u32 {
    player
        .owned_cards
        .iter()
        .filter(|&&card| metadata(card).kind != CardKind::Occupation)
        .count() as u32
}
fn improvements_in_play(owner: &ScorePlayerContext<'_>) -> usize {
    owner
        .owned_cards
        .iter()
        .filter(|&&card| metadata(card).kind != CardKind::Occupation)
        .count()
}

fn forms_rectangle(cells: impl Iterator<Item = crate::farm::CellId>) -> bool {
    let cells: BTreeSet<_> = cells.collect();
    let bounds = |axis: fn(crate::farm::CellId) -> i8| {
        let min = cells.iter().copied().map(axis).min()?;
        let max = cells.iter().copied().map(axis).max()?;
        Some(usize::from(max.abs_diff(min)) + 1)
    };
    bounds(crate::farm::CellId::x)
        .zip(bounds(crate::farm::CellId::y))
        .is_some_and(|(width, height)| width * height == cells.len())
}

fn end_score_points(
    source: CardId,
    rule: &EndScoreRule,
    ctx: &ScoreContext<'_>,
    player: usize,
    ignore_standard_negative_categories: bool,
) -> Result<i32, CardError> {
    let owner = ctx
        .players
        .get(player)
        .ok_or(CardError::InvalidScoreContext)?;
    let state = ctx.card_animal_states.iter().find(|state| {
        matches!(
            state.source,
            crate::occupation_sources::RuleSource::Physical { .. }
        ) && state.source.user() == player
            && state.source.card() == source
            && owner
                .played_cards
                .contains(&(source, state.source.activation_event_id()))
    });
    let points = match rule {
        EndScoreRule::Fixed { points } => *points,
        EndScoreRule::MissingCropBonus { points } => {
            let farm_crops = owner.farm.crops();
            let has_missing_crop = [Good::Grain, Good::Vegetable].into_iter().any(|crop| {
                [owner.inventory, &farm_crops, &owner.external_crops]
                    .into_iter()
                    .all(|stock| stock.get(&crop).copied().unwrap_or(0) == 0)
            });
            u32::from(has_missing_crop) * points
        }
        EndScoreRule::RectangularFieldsAndPastures => {
            let farm = owner.farm;
            let fields = farm
                .active_cells()
                .filter(|&cell| matches!(farm.cell(cell), crate::farm::Cell::Field { .. }));
            let pastures = farm
                .pastures()
                .into_iter()
                .flat_map(|pasture| pasture.cells);
            3 * u32::from(forms_rectangle(fields) && forms_rectangle(pastures))
        }
        EndScoreRule::NegativeAnimalCategoryBonus { minimum, points } => {
            if !ignore_standard_negative_categories && missing_animal_count(ctx, player) >= *minimum
            {
                *points
            } else {
                0
            }
        }
        EndScoreRule::FishPondFood => {
            let food = state
                .and_then(|s| match &s.holding {
                    crate::card_animals::CardAnimalHolding::StoredGoods { goods } => {
                        goods.get(&Good::Food).copied()
                    }
                    _ => None,
                })
                .unwrap_or(0);
            if food == 0 {
                return Ok(-1);
            }
            threshold_points(food, &[(1, 1), (4, 2), (6, 3), (8, 4)])
        }
        EndScoreRule::GovernorGeneral => {
            if owner.farm.material() == HouseMaterial::Stone {
                owner.farm.room_count() as u32 * 3 / 2
            } else {
                0
            }
        }
        EndScoreRule::UnusedRectangle => {
            let unused = owner.farm.unused_cells();
            let has_rectangle = unused.iter().any(|origin| {
                [(2, 3), (3, 2)].into_iter().any(|(width, height)| {
                    (0..height).all(|dy| {
                        (0..width).all(|dx| {
                            crate::farm::CellId::at(origin.x() + dx, origin.y() + dy)
                                .is_some_and(|cell| unused.contains(&cell))
                        })
                    })
                })
            });
            if has_rectangle { 9 } else { 0 }
        }
        EndScoreRule::OwnedCardBonus { any_of, points } => {
            u32::from(any_of.iter().any(|card| owner.owned_cards.contains(card))) * points
        }
        EndScoreRule::PlowedCropThresholds {
            fields,
            grain,
            vegetables,
            points,
        } => {
            let planted = owner.farm.crops();
            let total = |good| -> Result<u32, CardError> {
                owner
                    .inventory
                    .get(&good)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(planted.get(&good).copied().unwrap_or(0))
                    .and_then(|n| {
                        n.checked_add(owner.external_crops.get(&good).copied().unwrap_or(0))
                    })
                    .ok_or(CardError::QuantityOverflow)
            };
            u32::from(
                owner.farm.scoring_field_count() as u32 >= *fields
                    && total(Good::Grain)? >= *grain
                    && total(Good::Vegetable)? >= *vegetables,
            ) * points
        }
        EndScoreRule::EmptyHomeRooms => {
            (owner.farm.room_count() as u32).saturating_sub(owner.family_members)
        }
        EndScoreRule::OneFamilyMemberPerRoom { points } => {
            u32::from(owner.farm.family_room_count() == owner.family_members as usize) * points
        }
        EndScoreRule::RoomMarkers => owner
            .farm
            .room_markers()
            .iter()
            .filter(|marker| {
                marker.source.card == source
                    && marker.source.owner == player
                    && owner
                        .played_cards
                        .contains(&(source, marker.source.activation_event_id))
            })
            .count() as u32,
        EndScoreRule::Skybridges => owner
            .played_cards
            .iter()
            .filter(|&&(card, _)| card == source)
            .map(|&(_, activation_event_id)| {
                owner
                    .farm
                    .skybridge_count(crate::occupation_sources::PhysicalRuleSource {
                        card: source,
                        owner: player,
                        activation_event_id,
                    })
            })
            .sum(),
        EndScoreRule::SheepAndBoarPairsWithAllAnimals => {
            if missing_animal_count(ctx, player) == 0 {
                u32::from(animal_count(owner.inventory, Animal::Sheep) >= 2)
                    + u32::from(animal_count(owner.inventory, Animal::Boar) >= 2)
            } else {
                0
            }
        }
        EndScoreRule::UnusedStoneHouseNeighbors { points_per_cell } => {
            if owner.farm.material() == HouseMaterial::Stone {
                owner.farm.unused_house_neighbors() * points_per_cell
            } else {
                0
            }
        }
        EndScoreRule::RemainingHandPenalty => {
            return Ok(-i32::try_from(owner.hand_size).map_err(|_| CardError::InvalidScoreContext)?);
        }
        EndScoreRule::UnusedHomeNeighbors => {
            use crate::farm::Cell;
            owner
                .farm
                .empty_cells()
                .into_iter()
                .filter(|cell| {
                    owner.farm.active_cells().any(|room| {
                        matches!(owner.farm.cell(room), Cell::Room)
                            && cell.x().abs_diff(room.x()) <= 1
                            && cell.y().abs_diff(room.y()) <= 1
                    })
                })
                .count() as u32
        }
        EndScoreRule::UniformFarmColumns => {
            use crate::farm::Cell;

            let pastures = owner.farm.pastures();
            (0..5)
                .filter(|&x| {
                    let column: Vec<_> = owner
                        .farm
                        .original_cells()
                        .filter(|&cell| cell.x() == x)
                        .collect();
                    column
                        .iter()
                        .all(|&cell| matches!(owner.farm.cell(cell), Cell::Room))
                        || column
                            .iter()
                            .all(|&cell| matches!(owner.farm.cell(cell), Cell::Field { .. }))
                        || pastures
                            .iter()
                            .any(|pasture| column.iter().all(|cell| pasture.cells.contains(cell)))
                })
                .count() as u32
        }
        EndScoreRule::OccupiedHouseAdjacentFields { points_per_field } => {
            empty_house_adjacent_fields(owner.farm)
                .iter()
                .filter(|&&cell| {
                    owner.housing.iter().any(|placement| {
                        placement.pen == AnimalPen::FarmCell { cell } && placement.count > 0
                    })
                })
                .count() as u32
                * points_per_field
        }
        EndScoreRule::CosmographyHousing => {
            let Some(markers) = owner.farm.cosmography() else {
                return Ok(0);
            };
            let pastures = owner.farm.pastures();
            [(markers.reed, Animal::Sheep), (markers.stone, Animal::Boar)]
                .into_iter()
                .filter(|&(marker, animal)| {
                    let Some(cell) = marker else { return false };
                    owner.housing.iter().any(|placement| {
                        placement.animal == animal
                            && placement.count > 0
                            && match placement.pen {
                                AnimalPen::House {} => owner.farm.room_material(cell).is_some(),
                                AnimalPen::UnfencedStable { cell: at }
                                | AnimalPen::FarmCell { cell: at }
                                | AnimalPen::CowboyCell { cell: at }
                                | AnimalPen::NonbreedingFarmCell { cell: at } => at == cell,
                                AnimalPen::Pasture { anchor } => pastures.iter().any(|pasture| {
                                    pasture.anchor() == anchor && pasture.cells.contains(&cell)
                                }),
                                AnimalPen::Card { .. } => false,
                            }
                    })
                })
                .count() as u32
                * 2
        }
        EndScoreRule::ScribblerStoredFood => {
            let food = state
                .and_then(|state| match &state.holding {
                    crate::card_animals::CardAnimalHolding::StoredGoods { goods } => {
                        goods.get(&Good::Food).copied()
                    }
                    _ => None,
                })
                .unwrap_or(0);
            (food.saturating_sub(2) / 2).min(4)
        }
        EndScoreRule::StoredFoodByPlayerCount { four, five } => {
            let food = state
                .and_then(|state| match &state.holding {
                    crate::card_animals::CardAnimalHolding::StoredGoods { goods } => {
                        goods.get(&Good::Food).copied()
                    }
                    _ => None,
                })
                .unwrap_or(0);
            food / match ctx.players.len() {
                4 => four.get(),
                5 => five.get(),
                _ => return Err(CardError::InvalidScoreContext),
            }
        }
        EndScoreRule::StoredBuildingResourceTypes { points_by_count } => {
            let count = state.map_or(0, |state| {
                let crate::card_animals::CardAnimalHolding::StoredGoods { goods } = &state.holding
                else {
                    return 0;
                };
                goods
                    .iter()
                    .filter(|&(&good, &amount)| is_building_resource(good) && amount > 0)
                    .count()
            });
            points_by_count[count]
        }
        EndScoreRule::ExactStoredGoods {
            good,
            quantity,
            points,
        } => {
            let stored = state
                .and_then(|state| match &state.holding {
                    crate::card_animals::CardAnimalHolding::StoredGoods { goods } => {
                        goods.get(good).copied()
                    }
                    _ => None,
                })
                .unwrap_or(0);
            u32::from(stored == *quantity) * points
        }
        EndScoreRule::DistinctCardMarkers => {
            let count = state
                .and_then(|state| match &state.holding {
                    crate::card_animals::CardAnimalHolding::DistinctMarkers { goods } => {
                        Some(goods.len())
                    }
                    _ => None,
                })
                .unwrap_or(0);
            match count {
                4 => 1,
                5 => 2,
                6 => 4,
                7.. => 6,
                _ => 0,
            }
        }
        EndScoreRule::AnimalLoanPenalty {
            animals,
            suppressed_by,
        } => {
            if suppressed_by.is_some_and(|card| owner.owned_cards.contains(&card)) {
                return Ok(0);
            }
            let returned = state.and_then(|s| match &s.holding {
                crate::card_animals::CardAnimalHolding::LoanReturned { animals } => Some(animals),
                _ => None,
            });
            return Ok(-(animals
                .iter()
                .filter(|animal| {
                    returned
                        .and_then(|r| r.get(&animal.good()))
                        .copied()
                        .unwrap_or(0)
                        == 0
                })
                .count() as i32));
        }
        EndScoreRule::StoredConversionGoods { rule } => {
            let count = state
                .and_then(|s| match &s.holding {
                    crate::card_animals::CardAnimalHolding::StoredGoods { goods } => {
                        goods.get(&rule.good())
                    }
                    _ => None,
                })
                .copied()
                .unwrap_or(0);
            match rule {
                ConversionStoreRule::PeltFood | ConversionStoreRule::BirdcageFood => count,
                ConversionStoreRule::BasinWood => {
                    count - [1, 4, 7, 10].into_iter().filter(|n| *n <= count).count() as u32
                }
            }
        }
        EndScoreRule::StoredFoodThresholds { thresholds } => {
            let count = state
                .and_then(|s| match &s.holding {
                    crate::card_animals::CardAnimalHolding::StoredGoods { goods } => {
                        goods.get(&Good::Food).copied()
                    }
                    _ => None,
                })
                .unwrap_or(0);
            thresholds
                .iter()
                .filter(|&&minimum| count >= minimum)
                .count() as u32
        }
        EndScoreRule::StoredFoodFamilyBonus => {
            let count = state
                .and_then(|state| match &state.holding {
                    crate::card_animals::CardAnimalHolding::StoredGoods { goods } => {
                        goods.get(&Good::Food)
                    }
                    _ => None,
                })
                .copied()
                .unwrap_or(0);
            if count >= owner.family_members.saturating_mul(2) {
                3
            } else if count >= owner.family_members {
                2
            } else {
                0
            }
        }
        EndScoreRule::StoredAnimalThresholds { animal, thresholds } => {
            let count = state
                .and_then(|s| match &s.holding {
                    crate::card_animals::CardAnimalHolding::StoredConverted { animals } => {
                        animals.get(&animal.good())
                    }
                    _ => None,
                })
                .copied()
                .unwrap_or(0);
            thresholds
                .iter()
                .filter(|&&threshold| count >= threshold)
                .count() as u32
        }
        EndScoreRule::HopsFencePieces => owner.farm.hops_fence_count(),
        EndScoreRule::StandingMaypole { points } => {
            u32::from(owner.farm.maypole().is_some_and(|(_, standing)| standing)) * points
        }
        EndScoreRule::StoneRoomBonus {
            points_per_room,
            suppressed_by,
        } => {
            if owner.farm.material() != HouseMaterial::Stone
                || suppressed_by.is_some_and(|card| owner.owned_cards.contains(&card))
            {
                0
            } else {
                owner.farm.room_count() as u32 * points_per_room
            }
        }
        EndScoreRule::IdealLandscape => {
            let pastures = owner.farm.pastures();
            let area: usize = pastures.iter().map(|pasture| pasture.cells.len()).sum();
            if pastures.len() == 4
                && area == 6
                && owner.farm.fields().len() == 5
                && owner.farm.room_count() == 4
            {
                4
            } else {
                0
            }
        }
        EndScoreRule::PastureAreaThresholds { thresholds } => {
            let area: u32 = owner
                .farm
                .pastures()
                .iter()
                .map(|pasture| pasture.cells.len() as u32)
                .sum();
            thresholds
                .iter()
                .filter(|&&minimum| area >= minimum)
                .count() as u32
        }
        EndScoreRule::HouseMaterialBonus { clay, stone } => match owner.farm.material() {
            HouseMaterial::Wood => 0,
            HouseMaterial::Clay => *clay,
            HouseMaterial::Stone => *stone,
        },
        EndScoreRule::EmptyFieldsAdjacentToSite { site } => {
            owner.farm.card_site(*site).map_or(0, |cell| {
                let neighbors: Vec<_> = owner.farm.neighbors(cell).collect();
                owner
                    .farm
                    .empty_fields()
                    .into_iter()
                    .filter(|field| neighbors.contains(field))
                    .count() as u32
            })
        }
        EndScoreRule::ReturnedRoundFences => state
            .and_then(|state| match &state.holding {
                crate::card_animals::CardAnimalHolding::RoundCardFences { remaining } => {
                    Some(8u32.saturating_sub(remaining.len() as u32))
                }
                _ => None,
            })
            .unwrap_or(0),
        EndScoreRule::IsolatedFields => {
            let fields = owner.farm.fields();
            let isolated = fields
                .iter()
                .filter(|cell| owner.farm.neighbors(**cell).all(|n| !fields.contains(&n)))
                .count() as u32;
            isolated.saturating_sub(2).min(3)
        }
        EndScoreRule::FieldsWithOneNeighbor => {
            let fields = owner.farm.fields();
            let endpoints = fields
                .iter()
                .filter(|cell| {
                    owner
                        .farm
                        .neighbors(**cell)
                        .filter(|neighbor| fields.contains(neighbor))
                        .count()
                        == 1
                })
                .count();
            match endpoints {
                0 | 1 => 0,
                2 => 1,
                3 => 2,
                4 => 3,
                _ => 5,
            }
        }
        EndScoreRule::FieldMinimum {
            ordinary_minimum,
            conflicting_cards,
            conflicting_minimum,
            points,
        } => {
            let minimum = if conflicting_cards
                .iter()
                .any(|card| owner.owned_cards.contains(card))
            {
                conflicting_minimum
            } else {
                ordinary_minimum
            };
            if owner.farm.scoring_field_count() as u32 >= *minimum {
                *points
            } else {
                0
            }
        }
        EndScoreRule::HighestRankedRoad { rank, points } => {
            if *rank == highest_road_rank(ctx) {
                *points
            } else {
                0
            }
        }
        EndScoreRule::RoomCountThresholds { thresholds } => {
            threshold_points(owner.farm.room_count() as u32, thresholds)
        }
        EndScoreRule::UnfencedStablePoints => owner.farm.unfenced_stable_count(),
        EndScoreRule::RoomCountMaximums { thresholds } => thresholds
            .iter()
            .filter(|(maximum, _)| owner.farm.room_count() as u32 <= *maximum)
            .map(|(_, points)| *points)
            .max()
            .unwrap_or(0),
        EndScoreRule::StableCountThresholds { thresholds } => {
            threshold_points(owner.farm.stables().len() as u32, thresholds)
        }
        EndScoreRule::LargestAdjacentStableGroup => {
            owner.farm.largest_adjacent_stable_group().saturating_sub(1)
        }
        EndScoreRule::MostOfEveryAnimal {
            points_by_player_count,
        } => {
            let owns_most_of_every_species = [Animal::Sheep, Animal::Boar, Animal::Cattle]
                .into_iter()
                .all(|animal| {
                    let owned = taxidermist_score_count(ctx, player, animal);
                    (0..ctx.players.len())
                        .all(|other| taxidermist_score_count(ctx, other, animal) <= owned)
                });
            let player_count_index = ctx.players.len().checked_sub(3);
            if owns_most_of_every_species {
                player_count_index
                    .and_then(|index| points_by_player_count.get(index))
                    .copied()
                    .unwrap_or(0)
            } else {
                0
            }
        }
        EndScoreRule::OccupationsPlayedAfterThis { points_per_card } => {
            let source_event = owner
                .played_cards
                .iter()
                .find_map(|&(card, event_id)| (card == source).then_some(event_id))
                .ok_or(CardError::InvalidScoreContext)?;
            owner
                .played_cards
                .iter()
                .filter(|&&(_, event_id)| event_id > source_event)
                .map(|&(card, _)| occupation_score_weight(card, owner))
                .sum::<u32>()
                * points_per_card
        }
        EndScoreRule::WoodRoomBonus { points_per_room } => {
            if owner.farm.material() == HouseMaterial::Wood {
                owner.farm.room_count() as u32 * points_per_room
            } else {
                0
            }
        }
        EndScoreRule::MaximumStandardCategories {
            points_per_category,
        } => {
            let farm = owner.farm.score(owner.inventory);
            let maximum_categories = [farm.fields, farm.pastures, farm.grain, farm.vegetables]
                .into_iter()
                .filter(|&points| points == 4)
                .count() as u32;
            let maximum_animals = [Animal::Sheep, Animal::Boar, Animal::Cattle]
                .into_iter()
                .filter(|&animal| {
                    crate::animal_actions::score_animal(
                        animal,
                        animal_count(owner.inventory, animal),
                    ) == 4
                })
                .count() as u32;
            let fenced_stables = (farm.fenced_stables >= 4) as u32;
            (maximum_categories + maximum_animals + fenced_stables) * points_per_category
        }
        EndScoreRule::PrintedResourceImprovementPairs { resource } => {
            owner
                .owned_cards
                .iter()
                .copied()
                .filter(|&id| {
                    metadata(id).kind != CardKind::Occupation
                        && card(id).is_ok_and(|definition| {
                            definition.cost.contains_printed_resource(*resource)
                        })
                })
                .count() as u32
                / 2
        }
        EndScoreRule::ImprovementCountThresholds { thresholds } => {
            threshold_points(improvements_in_play(owner) as u32, thresholds)
        }
        EndScoreRule::ImprovementCountPoints { points_by_count } => points_by_count
            .get(improvements_in_play(owner))
            .copied()
            .unwrap_or(0),
        EndScoreRule::OccupiedPasturesWithSpareCapacity {
            minimum_spare_capacity,
            points_per_pasture,
        } => {
            let capacities = animal_capacities(owner.farm, owner.owned_cards)
                .expect("score owns supported cards");
            capacities
                .iter()
                .filter(|capacity| {
                    if !matches!(
                        capacity.pen,
                        AnimalPen::Pasture { .. }
                            | AnimalPen::Card {
                                card: CardId::AnimalYard
                            }
                    ) {
                        return false;
                    }
                    let mut counts = [0; 3];
                    for placement in owner
                        .housing
                        .iter()
                        .filter(|placement| placement.pen == capacity.pen)
                    {
                        let index = match placement.animal {
                            Animal::Sheep => 0,
                            Animal::Boar => 1,
                            Animal::Cattle => 2,
                        };
                        counts[index] = placement.count;
                    }
                    counts.iter().any(|&count| count > 0)
                        && capacity.spare_capacity(counts) >= u64::from(*minimum_spare_capacity)
                })
                .count() as u32
                * points_per_pasture
        }
        EndScoreRule::FullPastures {
            points_per_pasture,
            all_full_points,
        } => {
            let capacities = animal_capacities(owner.farm, owner.owned_cards)?;
            let mut pastures = 0;
            let mut full = 0;
            for capacity in capacities.iter().filter(|capacity| {
                matches!(
                    capacity.pen,
                    AnimalPen::Pasture { .. }
                        | AnimalPen::Card {
                            card: CardId::AnimalYard
                                | CardId::WildlifeReserve
                                | CardId::ForestPasture
                        }
                )
            }) {
                pastures += 1;
                if matches!(
                    capacity.pen,
                    AnimalPen::Card {
                        card: CardId::ForestPasture
                    }
                ) {
                    continue;
                }
                let mut counts = [0_u32; 3];
                for placement in owner
                    .housing
                    .iter()
                    .filter(|placement| placement.pen == capacity.pen)
                {
                    let index = match placement.animal {
                        Animal::Sheep => 0,
                        Animal::Boar => 1,
                        Animal::Cattle => 2,
                    };
                    counts[index] = counts[index]
                        .checked_add(placement.count)
                        .ok_or(CardError::QuantityOverflow)?;
                }
                if counts.iter().any(|&count| count > 0)
                    && capacity.fits(counts)
                    && capacity.spare_capacity(counts) == 0
                {
                    full += 1;
                }
            }
            full * points_per_pasture
                + if pastures > 0 && full == pastures {
                    *all_full_points
                } else {
                    0
                }
        }
        EndScoreRule::InventoryThresholdRange {
            good,
            first,
            last,
            points_per_threshold,
        } => {
            let stored = owner.inventory.get(good).copied().unwrap_or(0);
            let planted = match good {
                Good::Grain | Good::Vegetable => owner
                    .farm
                    .crops()
                    .get(good)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(owner.external_crops.get(good).copied().unwrap_or(0))
                    .ok_or(CardError::QuantityOverflow)?,
                _ => 0,
            };
            let amount = stored
                .checked_add(planted)
                .ok_or(CardError::QuantityOverflow)?;
            (*first..=*last)
                .filter(|threshold| amount >= *threshold)
                .count() as u32
                * points_per_threshold
        }
        EndScoreRule::AnimalGroupBonus {
            animal,
            animals_per_point,
        } => {
            let count = if matches!(
                source,
                CardId::Loom | CardId::MilkingStool | CardId::MilkingHand
            ) {
                taxidermist_score_count(ctx, player, *animal)
            } else {
                animal_count(owner.inventory, *animal)
            };
            count / animals_per_point
        }
        EndScoreRule::FamilyMemberCount => owner.family_members,
        EndScoreRule::FamilyMembersExactly { count, points } => {
            if owner.family_members == *count {
                *points
            } else {
                0
            }
        }
        EndScoreRule::OccupationCardCount { count, points } => {
            let occupations = owner
                .played_cards
                .iter()
                .filter(|&&(card, _)| occupation_score_weight(card, owner) > 0)
                .count() as u32;
            if occupations == *count { *points } else { 0 }
        }
        EndScoreRule::MissingAnimalTypeBonus { .. }
        | EndScoreRule::IgnoreNegativeCategoriesExceptUnusedAndBegging => 0,
    };
    i32::try_from(points).map_err(|_| CardError::QuantityOverflow)
}

fn has_negative_score_category(
    owner: &ScorePlayerContext<'_>,
    base: &BaseScore,
    ignore_standard_negative_categories: bool,
) -> bool {
    let negative_farm_category = [
        base.farm.fields,
        base.farm.pastures,
        base.farm.grain,
        base.farm.vegetables,
        base.farm.unused_cells,
    ]
    .into_iter()
    .any(|points| points < 0);
    let negative_animal_category = !ignore_standard_negative_categories
        && [Animal::Sheep, Animal::Boar, Animal::Cattle]
            .into_iter()
            .any(|animal| {
                crate::animal_actions::score_animal(animal, animal_count(owner.inventory, animal))
                    < 0
            });
    negative_farm_category || negative_animal_category || base.begging < 0
}

pub(crate) fn count_deck_cards(cards: impl Iterator<Item = CardId>, deck: Deck) -> u32 {
    cards
        .filter(|&card| metadata(card).deck == Some(deck))
        .count() as u32
}

fn end_score_provider_points(
    rule: EndScoreProviderRule,
    ctx: &ScoreContext<'_>,
    player: usize,
    base: &BaseScore,
    ignore_standard_negative_categories: bool,
) -> Result<i32, CardError> {
    let owner = ctx
        .players
        .get(player)
        .ok_or(CardError::InvalidScoreContext)?;
    let qualifies = match rule {
        EndScoreProviderRule::PlayedDeckThresholds { .. } => true,
        EndScoreProviderRule::Most { category, .. } => {
            let value = |candidate: &ScorePlayerContext<'_>| match category {
                EndScoreComparison::Grain => [
                    candidate.inventory,
                    &candidate.farm.crops(),
                    &candidate.external_crops,
                ]
                .into_iter()
                .map(|goods| u64::from(goods.get(&Good::Grain).copied().unwrap_or(0)))
                .sum(),
                EndScoreComparison::Occupations => u64::from(occupation_score_count(candidate)),
                EndScoreComparison::Improvements => u64::from(improvement_score_count(candidate)),
                EndScoreComparison::Rooms => candidate.farm.room_count() as u64,
                EndScoreComparison::PhysicalFields => candidate.farm.scoring_field_count() as u64,
                EndScoreComparison::BuildingResources => {
                    [Good::Wood, Good::Clay, Good::Reed, Good::Stone]
                        .into_iter()
                        .map(|good| u64::from(candidate.inventory.get(&good).copied().unwrap_or(0)))
                        .sum()
                }
                EndScoreComparison::Animals => [Animal::Sheep, Animal::Boar, Animal::Cattle]
                    .into_iter()
                    .map(|animal| u64::from(animal_count(candidate.inventory, animal)))
                    .sum(),
            };
            let owner_value = value(owner);
            ctx.players
                .iter()
                .all(|candidate| value(candidate) <= owner_value)
        }
        EndScoreProviderRule::FewestPlayedCards { .. } => ctx
            .players
            .iter()
            .all(|candidate| candidate.played_cards.len() >= owner.played_cards.len()),
        EndScoreProviderRule::FewestFamily { .. } => ctx
            .players
            .iter()
            .all(|candidate| candidate.family_members >= owner.family_members),
        EndScoreProviderRule::NoNegativeCategories { .. } => {
            let mut negative_card = false;
            for &source in owner.owned_cards {
                let definition = card(source)?;
                negative_card |=
                    !ignore_standard_negative_categories && definition.printed_points < 0;
                for modifier in &definition.modifiers {
                    if let Modifier::EndScore { rule } = modifier {
                        negative_card |= end_score_points(
                            source,
                            rule,
                            ctx,
                            player,
                            ignore_standard_negative_categories,
                        )? < 0;
                    }
                }
            }
            !negative_card
                && !has_negative_score_category(owner, base, ignore_standard_negative_categories)
        }
        EndScoreProviderRule::HouseMaterial { material, .. } => owner.farm.material() == material,
        EndScoreProviderRule::WorkedPeople { minimum, .. } => {
            owner.worked_people_in_round14 >= minimum
        }
    };
    let points = match rule {
        EndScoreProviderRule::PlayedDeckThresholds { deck, thresholds } => {
            let count = count_deck_cards(owner.played_cards.iter().map(|&(id, _)| id), deck);
            thresholds
                .into_iter()
                .filter(|&threshold| count >= threshold)
                .count() as u32
        }
        EndScoreProviderRule::Most { points, .. }
        | EndScoreProviderRule::FewestFamily { points }
        | EndScoreProviderRule::FewestPlayedCards { points }
        | EndScoreProviderRule::NoNegativeCategories { points }
        | EndScoreProviderRule::HouseMaterial { points, .. }
        | EndScoreProviderRule::WorkedPeople { points, .. } => points,
    };
    i32::try_from(if qualifies { points } else { 0 }).map_err(|_| CardError::QuantityOverflow)
}

/// Applies all game-end modifiers once and returns the final public score
/// components. Ordinary printed/resource points and contextual modifiers share
/// this evaluator so the Game outcome cannot silently omit either family.
pub fn evaluate_end_score(
    ctx: &ScoreContext<'_>,
    player: usize,
    mut base: BaseScore,
) -> Result<ScoreEvaluation, CardError> {
    let owner = ctx
        .players
        .get(player)
        .ok_or(CardError::InvalidScoreContext)?;
    let has_rule = |predicate: fn(&EndScoreRule) -> bool| -> Result<bool, CardError> {
        owner
            .owned_cards
            .iter()
            .try_fold(false, |found, &owned_card| {
                let definition = card(owned_card)?;
                Ok(found
                || definition.modifiers.iter().any(|modifier| {
                    matches!(modifier, Modifier::EndScore { rule } if predicate(rule))
                }))
            })
    };
    let missing_animals = missing_animal_count(ctx, player);
    let missing_animal_bonus = owner
        .owned_cards
        .iter()
        .try_fold(0_i32, |sum, &owned_card| {
            let definition = card(owned_card)?;
            definition.modifiers.iter().try_fold(sum, |sum, modifier| {
                let Modifier::EndScore {
                    rule: EndScoreRule::MissingAnimalTypeBonus { points },
                } = modifier
                else {
                    return Ok(sum);
                };
                if missing_animals == 0 {
                    return Ok(sum);
                }
                sum.checked_add(i32::try_from(*points).map_err(|_| CardError::QuantityOverflow)?)
                    .ok_or(CardError::QuantityOverflow)
            })
        })?;
    base.animals = base
        .animals
        .checked_add(missing_animal_bonus)
        .ok_or(CardError::QuantityOverflow)?;
    let ignore_standard_negative_categories = has_rule(|rule| {
        matches!(
            rule,
            EndScoreRule::IgnoreNegativeCategoriesExceptUnusedAndBegging
        )
    })?;
    if ignore_standard_negative_categories {
        base.farm.fields = base.farm.fields.max(0);
        base.farm.pastures = base.farm.pastures.max(0);
        base.farm.grain = base.farm.grain.max(0);
        base.farm.vegetables = base.farm.vegetables.max(0);
        base.animals = base
            .animals
            .checked_add(i32::try_from(missing_animals).map_err(|_| CardError::QuantityOverflow)?)
            .ok_or(CardError::QuantityOverflow)?;
    }
    let double_negatives = has_rule(|rule| matches!(rule, EndScoreRule::GovernorGeneral))?;
    let adjusted = |points: i32| -> Result<i32, CardError> {
        if double_negatives {
            points
                .checked_add(points.min(0))
                .ok_or(CardError::QuantityOverflow)
        } else {
            Ok(points)
        }
    };
    if double_negatives {
        for category in [
            &mut base.farm.fields,
            &mut base.farm.pastures,
            &mut base.farm.grain,
            &mut base.farm.vegetables,
            &mut base.farm.unused_cells,
            &mut base.begging,
        ] {
            *category = adjusted(*category)?;
        }
        if !ignore_standard_negative_categories {
            base.animals -= missing_animals as i32;
        }
    }
    let storehouse_goods = ctx.card_animal_states.iter().find_map(|state| {
        let source = state.source;
        if source.card() != CardId::StorehouseMinder
            || source.user() != player
            || !matches!(
                source,
                crate::occupation_sources::RuleSource::Physical { .. }
            )
            || !owner.owned_cards.contains(&source.card())
            || !owner
                .played_cards
                .contains(&(source.card(), source.activation_event_id()))
        {
            return None;
        }
        match &state.holding {
            crate::card_animals::CardAnimalHolding::StoredGoods { goods } => Some(goods),
            _ => None,
        }
    });
    let cards = owner.owned_cards.iter().try_fold(0_i32, |sum, &id| {
        let definition = card(id)?;
        let ordinary = {
            let mut bonus_stock = owner.inventory.clone();
            if let Some(bonus) = &definition.bonus_points
                && let Some(amount) = storehouse_goods.and_then(|goods| goods.get(&bonus.good))
            {
                let count = bonus_stock.entry(bonus.good).or_default();
                *count = count
                    .checked_add(*amount)
                    .ok_or(CardError::QuantityOverflow)?;
            }
            if matches!(id, CardId::Joinery | CardId::Sawmill) {
                let planted = owner.external_crops.get(&Good::Wood).copied().unwrap_or(0);
                let count = bonus_stock.entry(Good::Wood).or_default();
                *count = count
                    .checked_add(planted)
                    .ok_or(CardError::QuantityOverflow)?;
            }
            if (id == CardId::Pottery && owner.owned_cards.contains(&CardId::GlassblowersShop))
                || (id == CardId::BasketmakersWorkshop
                    && owner.owned_cards.contains(&CardId::PeasantsBoutique))
            {
                definition.printed_points
            } else {
                score(id, &bonus_stock)?
            }
        };
        let ordinary = if definition.printed_points < 0 {
            let printed = if ignore_standard_negative_categories {
                0
            } else {
                adjusted(definition.printed_points)?
            };
            ordinary
                .checked_sub(definition.printed_points)
                .and_then(|points| points.checked_add(printed))
                .ok_or(CardError::QuantityOverflow)?
        } else {
            ordinary
        };
        definition.modifiers.iter().try_fold(
            sum.checked_add(ordinary)
                .ok_or(CardError::QuantityOverflow)?,
            |sum, modifier| match modifier {
                Modifier::BreedingBeforeField
                | Modifier::WoodConstructionSubstitution
                | Modifier::NoRenovation
                | Modifier::BibleFeedingDiscount
                | Modifier::BackyardResidence
                | Modifier::VegetableFeedingDiscount
                | Modifier::ProtectSoleFoodInputs
                | Modifier::FoieGrasPairedActions
                | Modifier::StoredResourceEndBonus { .. }
                | Modifier::StoredCropEndBonus { .. }
                | Modifier::FoodWhenEmptyOncePerRound
                | Modifier::EndWorkMovement { .. }
                | Modifier::PersonPlacementPair { .. }
                | Modifier::KeepFamilyHome { .. }
                | Modifier::OwnerPeopleRestriction { .. }
                | Modifier::PreserveHarvestedVegetables
                | Modifier::PairedGrainSow
                | Modifier::PrivateRoundOrder
                | Modifier::SkipWorkTurn
                | Modifier::FamilyGrowthFoodToll
                | Modifier::SameBoardSecondPlacementToll { .. }
                | Modifier::LastFifthFamilyBonus { .. }
                | Modifier::PrivateNextRound
                | Modifier::OtherPlayerWorkerRestriction { .. }
                | Modifier::MixTwoSpeciesInStabledPastures
                | Modifier::MixSheepWithOneBoar
                | Modifier::MixedPastures
                | Modifier::OneUnfencedStable { .. }
                | Modifier::CardAnimalPen { .. }
                | Modifier::HouseAnimalPen { .. }
                | Modifier::HouseAnimalSpecies { .. }
                | Modifier::FarmCellAnimalPen { .. }
                | Modifier::AdditionalFeedingFood { .. }
                | Modifier::IncompatibleCard { .. }
                | Modifier::PastureCapacity { .. }
                | Modifier::AnimalCapacity { .. }
                | Modifier::BreedingYield { .. }
                | Modifier::DirectStoneRenovation
                | Modifier::NextFamilyGrowthWithoutRoom
                | Modifier::FeedLast
                | Modifier::StableWoodDiscount { .. }
                | Modifier::FreeNextStable
                | Modifier::FreeEveryThirdFence
                | Modifier::FreeAdditionalFences { .. }
                | Modifier::FeedAllButTwoAtOne
                | Modifier::FryCookFeeding
                | Modifier::FeedFourthAndFifthFamilyAtOne
                | Modifier::ReduceBeggingWhenFoodExhausted { .. }
                | Modifier::HouseReedExemption
                | Modifier::RenovationReedExemption
                | Modifier::ReplaceOriginalImprovementOpportunity
                | Modifier::SameBoardPersonPair
                | Modifier::FirstTurnDifferentBoardPair { .. }
                | Modifier::DelayOtherActionGoods
                | Modifier::CardWorkerPlacement { .. }
                | Modifier::ImprovementResourceSubstitution { .. }
                | Modifier::CostReduction { .. }
                | Modifier::RoomBaseCost { .. }
                | Modifier::RenovationBaseCost { .. }
                | Modifier::HouseBoundaryForPastures
                | Modifier::ResowExistingCrops
                | Modifier::RoomCropCultivation
                | Modifier::VegetableFieldGaps
                | Modifier::CardCropField { .. }
                | Modifier::GrainOrVegetableCardField
                | Modifier::FewFieldsSowBonus
                | Modifier::RoomAdjacentSowBonus
                | Modifier::StableAdjacentSowBonus
                | Modifier::SmallPastureCapacity { .. }
                | Modifier::FewOwnedFieldsSowBonus { .. }
                | Modifier::ExtraCropOnSow { .. }
                | Modifier::ExtraVegetableOnSow { .. }
                | Modifier::MinorImprovementPermission { .. }
                | Modifier::ChooseResourceReduction { .. }
                | Modifier::FreeImprovement { .. }
                | Modifier::EarlyRoundActions { .. }
                | Modifier::PloughIdentity
                | Modifier::PlowUpgrade { .. }
                | Modifier::ChooseRoundLatePlacement
                | Modifier::AdultsForCourtyardHouse
                | Modifier::AdultFamilyGrowthBelowAllOthers
                | Modifier::WoodStoneConstructionPayment
                | Modifier::SecondFamilyOnOwnSpace
                | Modifier::FirstPersonOccupiedAccess { .. }
                | Modifier::OccupiedActionSpaces { .. }
                | Modifier::FinalRoundForeignFamilyAccess
                | Modifier::OccupiedOtherSpacesUntilNextHarvest
                | Modifier::CompanionAccess
                | Modifier::OccupiedRoundSpace { .. }
                | Modifier::FirstPersonFamilyGrowthReservation
                | Modifier::AdditionalActionSpace { .. }
                | Modifier::ActionSpaceFoodFee { .. } => Ok(sum),
                Modifier::EndScore { rule } => sum
                    .checked_add(adjusted(end_score_points(
                        id,
                        rule,
                        ctx,
                        player,
                        ignore_standard_negative_categories,
                    )?)?)
                    .ok_or(CardError::QuantityOverflow),
                Modifier::SkipNextFullHarvest
                | Modifier::SkipFullHarvestRounds { .. }
                | Modifier::SharedFieldConversion { .. }
                | Modifier::SharedAnytimeConversion
                | Modifier::EndScoreProvider { .. }
                | Modifier::ReedSubstitution { .. }
                | Modifier::WholeReedForWood
                | Modifier::ExchangeRoomConstructionAndRenovation
                | Modifier::FrameMaterialSubstitution { .. }
                | Modifier::TemporaryGuest { .. }
                | Modifier::ReturnPersonalResources
                | Modifier::ReturnPersonalFood
                | Modifier::ForbidAnimalToFoodConversion
                | Modifier::PayOneFoodPerPlowedField
                | Modifier::VegetableFoodReductionUntilGameEnd
                | Modifier::FamilyRoomCapacity { .. } => Ok(sum),
            },
        )
    })?;
    let provider_points = ctx.players.iter().try_fold(0_i32, |sum, provider| {
        provider.owned_cards.iter().try_fold(sum, |sum, &source| {
            let definition = card(source)?;
            definition.modifiers.iter().try_fold(sum, |sum, modifier| {
                let Modifier::EndScoreProvider { rule } = modifier else {
                    return Ok(sum);
                };
                sum.checked_add(end_score_provider_points(
                    *rule,
                    ctx,
                    player,
                    &base,
                    ignore_standard_negative_categories,
                )?)
                .ok_or(CardError::QuantityOverflow)
            })
        })
    })?;
    let cards = cards
        .checked_add(provider_points)
        .ok_or(CardError::QuantityOverflow)?;
    let total = base
        .farm
        .total()
        .checked_add(base.family)
        .and_then(|value| value.checked_add(base.begging))
        .and_then(|value| value.checked_add(base.animals))
        .and_then(|value| value.checked_add(cards))
        .ok_or(CardError::QuantityOverflow)?;
    Ok(ScoreEvaluation {
        farm: base.farm,
        family: base.family,
        begging: base.begging,
        animals: base.animals,
        cards,
        total,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Effect {
    HoldBackpacker,
    Footman {
        resume: bool,
    },
    ReturnRoundFence {
        space: String,
    },
    ScheduleTowheadGrowth,
    RowToFishing,
    MoveToBothy,
    CollectDisasterDues,
    ChooseSpittoonNeighbor,
    StoreFutureFood,
    ChooseFarmLawyerRecipient,
    ChooseUnusedCellByLeftNeighbor {
        source: CardId,
    },
    ReceiveForPlayer {
        source: CardId,
        player: usize,
        goods: Inventory,
    },
    PlantCardCrop {
        source: CardId,
        crop: crate::farm::Crop,
    },
    PoorhouseDraw,
    EastIndiaCompanyDraw,
    DrawContortionistResources,
    PlaceMail {
        source: CardId,
    },
    BuyMail {
        source: CardId,
    },
    ReserveAdult {
        source: CardId,
        round: u8,
        food: u32,
    },
    AdmitReservedAdult {
        food: u32,
    },
    ScheduleWine {
        source: CardId,
    },
    MatureWine {
        source: CardId,
        vegetables: u32,
    },
    VillageSchoolDiscount {
        source: CardId,
        positions: Vec<usize>,
        resources: Vec<Good>,
    },
    RemodelBeforeRenovation {
        source: CardId,
    },
    MixSownField,
    ResourceLender,
    WoodWorkerTrade,
    GoldenHelmetMarker,
    ReceiveAnimalOrAlternate {
        source: CardId,
        primary: Animal,
        alternate: Animal,
    },
    ChooseMoochPeer {
        source: CardId,
    },
    RewardRoundCardPlayer {
        source: CardId,
        players: Vec<usize>,
    },
    MoveAfterFamilyGrowth {
        source: CardId,
    },
    MoveToTravelingPlayers {
        source: CardId,
    },
    CrownPrinceActions {
        source: CardId,
    },
    UseSpaceAfterHarvest {
        source: CardId,
        cost: Inventory,
    },
    ClaimMinerStone {
        source: CardId,
    },
    WithdrawPlantedCrops {
        source: CardId,
    },
    OfferHarvestFeast {
        source: CardId,
    },
    Remodel {
        source: CardId,
    },
    BuyImmediateAnimals {
        source: CardId,
    },
    MarkMajorFood {
        source: CardId,
    },
    ClaimMajorFoodMarker {
        source: CardId,
        major: CardId,
    },
    TradeDiamondStone {
        animal: Animal,
    },
    DepositPineForest {
        source: CardId,
    },
    AccountantTrade {
        options: Vec<GoodsExchange>,
    },
    ElderAction,
    AdditionalPersonPlacement,
    DistributeVirtuousFences,
    ReclaimVirtuousFence,
    DepositSupplyToCardStock {
        source: CardId,
        good: Good,
        amount: std::num::NonZeroU32,
    },
    RemoveFromCardStock {
        source: CardId,
        good: Good,
        destination: crate::stored_goods::CardStockDestination,
        amount: std::num::NonZeroU32,
    },
    PayFencedOpponents {
        source: CardId,
    },
    HarvestOwnerGrainFields {
        source: CardId,
    },
    HarvestOwnerFieldAndBreeding {
        source: CardId,
    },
    HarvestGrainAndVegetableFields {
        source: CardId,
    },
    PawnImprovement {
        source: CardId,
        choices: Vec<(CardId, u32)>,
    },
    Auction {
        source: CardId,
    },
    BorrowOccupation {
        source: CardId,
    },
    TakeMatchedAccumulation {
        source: CardId,
    },
    StoreDistinctMarker {
        source: CardId,
        good: Good,
    },
    HoldStablePiece {
        source: CardId,
    },
    StorePersonalBuildingResource {
        source: CardId,
        resources: Vec<Good>,
    },
    StorehouseStock {
        source: CardId,
        operation: StorehouseOperation,
    },
    AwardPoints {
        source: CardId,
        bonus_points: u32,
    },
    ReceiveAndAwardPoints {
        source: CardId,
        goods: Inventory,
        bonus_points: u32,
    },
    AidFoodlessPlayer {
        source: CardId,
        recipients: Vec<usize>,
        rewards: [Good; 5],
    },
    PayPlayerFoodForPoints {
        source: CardId,
        trade: FoodPointTrade,
    },
    PlaceSaxophoneFamily {
        source: CardId,
    },
    PlaceStreetChansonnierPerson {
        source: CardId,
    },
    PlaceRoomMarker {
        source: CardId,
        material: Good,
        rooms: Vec<crate::farm::CellId>,
    },
    ChooseStoreGood {
        source: CardId,
        maximum: u32,
    },
    OffspringGifts {
        source: CardId,
    },
    ReturnPlayingFamily {
        source: CardId,
    },
    SendPlayingFamily {
        source: CardId,
    },
    RemovePlayingFamily,
    DrawGeodeMinors,
    DrawGovernorOccupations,
    DrawSpielwieseOccupations,
    OfferSpinningMillFood,
    DrawFieldMessengerCell,
    BeggingLetterExchange,
    SetUpMeetingPost,
    PlaceFrankiStones,
    PlaceIslandsFood,
    ReturnPriceMarker {
        source: CardId,
        remaining: u8,
    },
    CollectGrowthFood {
        source: CardId,
    },
    CollectTravelingFood,
    ClaimActionSpace {
        source: CardId,
    },
    PlaceBadgerMarker,
    PlaceFiveRingsMarker,
    DistributeVisitorFood,
    MoveBadgerMarker,
    OfferTableConversion {
        source: CardId,
        input: Inventory,
        output: Inventory,
        bonus_points: u32,
    },
    PayForPointsWithGoods {
        source: CardId,
        costs: Vec<Inventory>,
        points: u32,
        other_receipt: Inventory,
    },
    ExchangeNurseryReed {
        source: CardId,
    },
    BuyReceivedAnimal {
        source: CardId,
        animals: Vec<Good>,
    },
    PayForPoints {
        source: CardId,
        good: Good,
        cost_per_point: std::num::NonZeroU32,
        maximum: u32,
    },
    PayForTwins {
        source: CardId,
    },
    FarmCardAction {
        source: CardId,
        action: crate::z_animal_fences::FarmCardAction,
    },
    StoreSupplyGood {
        source: CardId,
        good: Good,
        amount: std::num::NonZeroU32,
    },
    BuyFishingItems {
        source: CardId,
        budget: u32,
    },
    BuyActionResource {
        source: CardId,
        good: Good,
        food_per_good: std::num::NonZeroU32,
        maximum: u32,
    },
    ReceiveResourceStock {
        source: CardId,
        options: Vec<Inventory>,
    },
    BuyActionGoods {
        source: CardId,
        available: Inventory,
    },
    InspectFirstThreeRounds {
        source: CardId,
    },
    PlaceBakingMarker {
        source: CardId,
    },
    DrawAnimals {
        source: CardId,
    },
    BuyHarvestAnimals {
        source: CardId,
        budget: u32,
    },
    BuyActionAnimals {
        source: CardId,
        budget: u32,
    },
    RevealNextRoundForOwner,
    RevealFutureRoundActions {
        source: CardId,
    },
    RevealDetectiveRound {
        source: CardId,
    },
    DeactivateOccupation {
        source: CardId,
    },
    ReplaceOccupation {
        source: CardId,
    },
    OfferGrainSale {
        source: CardId,
    },
    TakeFirstWorkTurn {
        source: CardId,
        recipient: usize,
        fee: u32,
    },
    BuyActionGood {
        source: CardId,
        terms: crate::action_purchases::ActionPurchaseTerms,
    },
    DivertActionSpaceGoods {
        source: CardId,
        good: Good,
        amount: u32,
    },
    PlaceFenceMarker {
        source: CardId,
    },
    ClaimFishingFood {
        source: CardId,
    },
    HouseBoatFishing,
    UndertakeMonasticVow,
    RetainOneGood {
        options: Vec<Good>,
    },
    TakeBuildingResourceFromOtherSpace,
    TradeAtMarketSquare,
    ExchangeReceivedGood,
    DraisineRoute,
    JoyHouseLodging,
    JoyHouseLowerSpace,
    CreateReedHutResident {
        source: CardId,
    },
    ChooseCropBonus {
        source: CardId,
        rule: CropBonusRule,
    },
    CreateRoomResidentGuest {
        source: CardId,
        round: u8,
    },
    ReserveGuests {
        source: CardId,
        rounds: Vec<u8>,
    },
    ReserveConstructionMaterials {
        source: CardId,
        goods: Inventory,
    },
    ReserveOccupationFood {
        source: CardId,
        amount: u32,
    },
    CreateGuest {
        source: CardId,
        round: u8,
        timing: crate::worker_availability::GuestPlacementTiming,
    },
    Irrigate {
        source: CardId,
    },
    GroundPickaxePlow,
    HarvestOneField,
    HarvestWinterRoom {
        source: CardId,
    },
    ExtraFieldHarvest {
        source: CardId,
    },
    HarvestOtherGrainField {
        source: CardId,
    },
    HarvestOwnField {
        source: CardId,
    },
    ExtraBreeding {
        source: CardId,
        animal: Animal,
    },
    AddSownCropBonus {
        source: CardId,
    },
    AddPlantedCropBonus {
        source: CardId,
        crops: Vec<crate::farm::Crop>,
        amount: u32,
    },
    DoubleActionFood {
        source: CardId,
        food: u32,
    },
    ReturnAnimals {
        source: CardId,
        available: Inventory,
    },
    WithdrawStoredCrop {
        source: CardId,
    },
    StoreStockCrop {
        source: CardId,
        crop: crate::farm::Crop,
        food: u32,
    },
    StoreConvertedAnimals {
        source: CardId,
        animal: Good,
        maximum: u32,
    },
    RedeemConvertedAnimals,
    GrowFamily {
        source: CardId,
        maximum: u32,
    },
    AdoptNewborns {
        source: CardId,
        workers: Vec<usize>,
    },
    StoreBountifulHarvestFood {
        source: CardId,
        harvest: crate::bountiful_harvest::HarvestScope,
    },
    StoreSupplyConversionGoods {
        source: CardId,
        good: Good,
        amount: u32,
    },
    StoreConversionGoods {
        source: CardId,
        good: Good,
        maximum: u32,
    },
    DiscardBegging {
        source: CardId,
        maximum: u32,
    },
    DiscardMinorForBuildingMaterial {
        source: CardId,
    },
    ArchiveHandCard {
        source: CardId,
        hand_size: usize,
    },
    ExchangeMinorForOccupation,
    RepayBegging {
        source: CardId,
        food_cost: u32,
    },
    ReceiveBegging {
        source: CardId,
        amount: u32,
    },
    PayUnusedCells {
        source: CardId,
        maximum: u32,
    },
    AdvanceActionStone {
        source: CardId,
    },
    SettleActionAdvance {
        source: CardId,
        can_pay: bool,
        can_return: bool,
    },
    RetainReceiptGoods {
        source: CardId,
        options: Vec<GoodsExchange>,
    },
    LeaveGoodsOnActionSpace {
        source: CardId,
        left: Inventory,
        reward: Inventory,
    },
    /// The card causes this receipt. Physical goods come from general stock;
    /// the resolver records both facts, separately from action-space base goods.
    Receive {
        source: CardId,
        goods: Inventory,
    },
    ChooseConversion {
        source: CardId,
        options: Vec<GoodsExchange>,
    },
    ChooseConversionOutput {
        source: CardId,
        input: Inventory,
        outputs: Vec<Inventory>,
    },
    ExchangeEqualQuantity {
        input: Good,
        output: Good,
        maximum: u32,
    },
    ChooseReceive {
        source: CardId,
        options: Vec<Inventory>,
    },
    ChoosePayThenReceive {
        source: CardId,
        cost: Inventory,
        options: Vec<Inventory>,
    },
    PlaceChiselArrow,
    ChooseParlorRoom,
    PlaceFishPond,
    PlaceCosmography,
    ReturnEmptyField,
    PlaceParkCemeteryStones,
    DiscountNextFamilyFeeding,
    PlaceBackDoorFamily,
    ChooseCarriagePlacement {
        source: CardId,
    },
    ReceiveUnusedImprovementWood {
        source: CardId,
    },
    PopulateWildAnimals,
    PlaceRaspberries {
        source: CardId,
    },
    ChooseTulipField,
    ServeHashWithFries,
    ChooseImmediate {
        source: CardId,
        options: Vec<crate::ImmediateCardOption>,
    },
    ReceiveOwnerAndOthers {
        source: CardId,
        owner_goods: Inventory,
        other_goods: Inventory,
    },
    ReceiveOwnerAndOthersPerMatchingOwnedCard {
        source: CardId,
        matching_cards: Vec<CardId>,
        owner_goods: Inventory,
        other_goods: Inventory,
    },
    ReceiveByMatchingOwnedCards {
        source: CardId,
        groups: Vec<OwnedCardReward>,
    },
    ScheduleReceive {
        source: CardId,
        round: u8,
        goods: Inventory,
        resolution: ReservationResolution,
    },
    CreateReservations {
        source: CardId,
        receipts: Vec<ScheduledReceipt>,
        repeat: ScheduleRepeat,
    },
    PayThenReceive {
        source: CardId,
        cost: Inventory,
        goods: Inventory,
    },
    ChoosePayOrReceive {
        source: CardId,
        free_goods: Inventory,
        cost: Inventory,
        paid_goods: Inventory,
    },
    Convert {
        bonus_points: u32,
        source: CardId,
        input: Inventory,
        output: Inventory,
    },
    DistributeActionSpaceGoods {
        source: CardId,
        good: Good,
        from: String,
        destinations: Vec<String>,
    },
    MarkGrandPensionarySpaces,
    PlaceGoodsOnActionSpace {
        source: CardId,
        goods: Inventory,
        #[serde(default, skip_serializing_if = "Inventory::is_empty")]
        payment: Inventory,
        #[serde(default, skip_serializing_if = "Inventory::is_empty")]
        reward: Inventory,
    },
    GrantAction {
        source: CardId,
        action: GrantedAction,
    },
    ChooseAdditionalPlacement {
        source: CardId,
    },
    ChooseGrantAction {
        source: CardId,
        actions: Vec<GrantedAction>,
    },
    /// Printed card body instruction. Optionality belongs to this instruction,
    /// independently of a timing ability's activation choice.
    ImmediateAction {
        source: CardId,
        action: GrantedAction,
        optional: bool,
    },
    RedrawOccupationHand {
        source: CardId,
    },
    RedrawMinorHand {
        source: CardId,
    },
    BakeOpportunity {
        source: CardId,
    },
    PayToBake {
        cost: Inventory,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedCardReward {
    pub matching_cards: Vec<CardId>,
    pub goods_per_card: Inventory,
}
/// Scheduled receipts always join round.start; scheduling itself is no trigger.
pub fn reservation_trigger() -> Trigger {
    Trigger {
        target: Target::Round,
        boundary: Boundary::Start,
    }
}
fn check_round(round: u8) -> Result<(), CardError> {
    if (1..=14).contains(&round) {
        Ok(())
    } else {
        Err(CardError::InvalidRound)
    }
}
/// Printed immediate-goods table shared by cards that scale with the rounds
/// remaining after the current one: 9+/6-8/3-5/1-2/0 rounds yield 4/3/2/1/0.
fn goods_for_remaining_rounds(round: u8) -> u32 {
    match 14_u8.saturating_sub(round) {
        9.. => 4,
        6..=8 => 3,
        3..=5 => 2,
        1..=2 => 1,
        0 => 0,
    }
}
/// A play proven to occur before the round-start phase admits fixed receipts due now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CardPlayTiming {
    #[default]
    Ordinary,
    RoundStart {
        round_event_id: u64,
    },
}
impl CardPlayTiming {
    fn includes_absolute_round(self, due: u8, played: u8) -> bool {
        due > played
            || due == played
                && matches!(self, Self::RoundStart { round_event_id } if round_event_id != 0)
    }
}
/// Immutable card-play facts; shared ownership is separate from farm geometry.
#[derive(Debug, Clone, Copy, Default)]
pub struct OnPlayFacts {
    pub farm: FarmFacts,
    pub well_has_goblet: bool,
    pub active_ploughs: u32,
    pub uniquely_fewest_occupations: bool,
    pub timing: CardPlayTiming,
}

pub(crate) fn schoolmaster_food_toll(personal_food: u32) -> u32 {
    match personal_food {
        0..=1 => 0,
        2..=5 => 1,
        _ => 2,
    }
}

pub(crate) fn play_bonus_points(id: CardId, round: u8) -> Result<u32, CardError> {
    check_round(round)?;
    Ok(match id {
        CardId::Portrait => 4,
        CardId::HashWithFries => 3,
        CardId::Ranch => u32::from(14 - round),
        CardId::NoPotato | CardId::BarberShop => (round..=14)
            .filter(|&due| crate::rounds::is_harvest_round(due))
            .count() as u32,
        _ => 0,
    })
}

pub(crate) fn resource_collector_orders() -> Vec<[Good; 4]> {
    let goods = [Good::Wood, Good::Clay, Good::Reed, Good::Stone];
    let mut orders = Vec::with_capacity(24);
    for first in goods {
        for second in goods.into_iter().filter(|good| *good != first) {
            for third in goods
                .into_iter()
                .filter(|good| *good != first && *good != second)
            {
                let fourth = goods
                    .into_iter()
                    .find(|good| *good != first && *good != second && *good != third)
                    .unwrap();
                orders.push([first, second, third, fourth]);
            }
        }
    }
    orders
}

pub(crate) fn stable_delivery_rounds(round: u8) -> impl Iterator<Item = u8> {
    [3, 5, 7, 9]
        .into_iter()
        .filter_map(move |offset| round.checked_add(offset).filter(|&due| due <= 14))
}

pub(crate) fn stable_delivery_action() -> GrantedAction {
    GrantedAction::StableDelivery {
        cost: goods(&[(Good::Wood, 1)]),
    }
}

/// Resolve the card's printed immediate instruction, without a synthetic trigger.
pub fn on_play(id: CardId, round: u8) -> Result<Vec<Effect>, CardError> {
    on_play_with_facts(
        id,
        round,
        OnPlayFacts {
            well_has_goblet: false,
            farm: FarmFacts::default(),
            active_ploughs: 0,
            uniquely_fewest_occupations: false,
            timing: CardPlayTiming::Ordinary,
        },
    )
}

/// Resolve an immediate card body against facts captured at card-play.body.
pub fn on_play_with_facts(
    id: CardId,
    round: u8,
    facts: OnPlayFacts,
) -> Result<Vec<Effect>, CardError> {
    if id == CardId::GreyMatter {
        check_round(round)?;
        return Ok(vec![Effect::ReceiveUnusedImprovementWood { source: id }]);
    }
    if id == CardId::HarvestFeast {
        card(id)?;
        check_round(round)?;
        return Ok(vec![Effect::OfferHarvestFeast { source: id }]);
    }
    if id == CardId::Remodeling {
        card(id)?;
        check_round(round)?;
        return Ok(vec![Effect::Remodel { source: id }]);
    }
    if id == CardId::BarteringHut {
        card(id)?;
        check_round(round)?;
        return Ok(vec![Effect::BuyImmediateAnimals { source: id }]);
    }
    if id == CardId::Chronicle {
        card(id)?;
        check_round(round)?;
        return Ok(vec![Effect::MarkMajorFood { source: id }]);
    }
    if id == CardId::Almanac {
        card(id)?;
        check_round(round)?;
        return Ok(vec![Effect::HarvestOwnerFieldAndBreeding { source: id }]);
    }
    card(id)?;
    check_round(round)?;
    if id == CardId::AngryDuck {
        return Ok(vec![Effect::StoreFutureFood]);
    }
    if id == CardId::VegetableGarden {
        return Ok(vec![Effect::PlantCardCrop {
            source: id,
            crop: crate::farm::Crop::Vegetable,
        }]);
    }
    if id == CardId::Towhead {
        return Ok(vec![Effect::ScheduleTowheadGrowth]);
    }
    if id == CardId::Mailman {
        return Ok(vec![Effect::PlaceMail { source: id }]);
    }
    if id == CardId::Alchemist {
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(Good::Wood, 2)]),
        }]);
    }
    if id == CardId::GlassesMaker {
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(Good::Reed, 1), (Good::Food, 1)]),
        }]);
    }
    if id == CardId::LadyInWaiting && round <= 4 {
        return Ok(vec![Effect::ReserveAdult {
            source: id,
            round: 12,
            food: 2,
        }]);
    }
    if let Some((_, amounts)) = crate::stored_goods::on_play_deposit(id) {
        return Ok(vec![Effect::ChooseStoreGood {
            source: id,
            maximum: *amounts.end(),
        }]);
    }
    if id == CardId::Matchmaker {
        let options = [Good::Wood, Good::Clay, Good::Reed, Good::Stone]
            .into_iter()
            .map(|resource| {
                let mut stock = goods(&[
                    (Good::Wood, 1),
                    (Good::Sheep, 1),
                    (Good::Boar, 1),
                    (Good::Food, 1),
                    (Good::Grain, 1),
                    (Good::Vegetable, 1),
                ]);
                *stock.entry(resource).or_default() += 1;
                stock
            })
            .collect();
        return Ok(vec![Effect::ChooseReceive {
            source: id,
            options,
        }]);
    }
    if id == CardId::Discoverer {
        return Ok(vec![Effect::SendPlayingFamily { source: id }]);
    }
    if id == CardId::Cypress {
        return Ok(vec![Effect::RemovePlayingFamily]);
    }
    if id == CardId::Bagpiper {
        return Ok(vec![
            Effect::Receive {
                source: id,
                goods: goods(&[(Good::Food, 2)]),
            },
            Effect::ReturnPlayingFamily { source: id },
        ]);
    }
    if id == CardId::FieldMessenger {
        return Ok(vec![Effect::DrawFieldMessengerCell]);
    }
    if id == CardId::BeerParlor {
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(Good::Grain, 1)]),
        }]);
    }
    if id == CardId::IslandsOfPeace {
        return Ok(vec![Effect::PlaceIslandsFood]);
    }
    if id == CardId::FrankiPile {
        return Ok(vec![Effect::PlaceFrankiStones]);
    }
    if id == CardId::BeggingLetter {
        return Ok(vec![Effect::BeggingLetterExchange]);
    }
    if id == CardId::Governor {
        return Ok(vec![Effect::DrawGovernorOccupations]);
    }
    if id == CardId::Spielwiese {
        return Ok(vec![Effect::DrawSpielwieseOccupations]);
    }
    if id == CardId::RavensbergerSpinningMill {
        return Ok(vec![Effect::OfferSpinningMillFood]);
    }
    if id == CardId::Hero {
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(Good::Food, 3)]),
        }]);
    }
    if id == CardId::Nicholas {
        return Ok(vec![Effect::OffspringGifts { source: id }]);
    }
    if id == CardId::ChiselMaker {
        return Ok(vec![Effect::PlaceChiselArrow]);
    }
    if id == CardId::Parlor {
        return Ok(vec![Effect::ChooseParlorRoom]);
    }
    if id == CardId::Spittoon {
        return Ok(vec![Effect::ChooseSpittoonNeighbor]);
    }
    if id == CardId::FarmLawyer {
        return Ok(vec![Effect::ChooseFarmLawyerRecipient]);
    }
    if id == CardId::HashWithFries {
        return Ok(vec![Effect::ServeHashWithFries]);
    }
    if id == CardId::FranciscanMonk {
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(Good::Grain, 1)]),
        }]);
    }
    if id == CardId::PoppyField {
        return Ok(vec![
            Effect::Receive {
                source: id,
                goods: goods(&[(Good::Grain, 1), (Good::Vegetable, 1)]),
            },
            Effect::ChooseUnusedCellByLeftNeighbor { source: id },
        ]);
    }
    if id == CardId::ParkBench {
        return Ok(vec![Effect::ChooseUnusedCellByLeftNeighbor { source: id }]);
    }
    if id == CardId::Cosmographer {
        return Ok(vec![Effect::PlaceCosmography]);
    }
    if id == CardId::FishPond {
        return Ok(vec![Effect::PlaceFishPond]);
    }
    if id == CardId::Absinthe {
        return Ok(((round + 1)..=(round + 5).min(14))
            .map(|due| Effect::ScheduleReceive {
                source: id,
                round: due,
                goods: goods(&[(Good::Food, 1)]),
                resolution: ReservationResolution::PlaceNextVisitorFood,
            })
            .collect());
    }
    if id == CardId::ParkCemetery {
        return Ok(vec![Effect::PlaceParkCemeteryStones]);
    }
    if id == CardId::WinterDeadwood {
        return Ok(vec![Effect::ChooseImmediate {
            source: id,
            options: [false, true]
                .map(|keep| crate::ImmediateCardOption::WinterDeadwood { keep })
                .to_vec(),
        }]);
    }
    if id == CardId::Heatwave {
        return Ok(vec![Effect::ImmediateAction {
            source: id,
            action: GrantedAction::HeatwaveCooking,
            optional: false,
        }]);
    }
    if id == CardId::FiveRings {
        return Ok(vec![Effect::PlaceFiveRingsMarker]);
    }
    if matches!(id, CardId::EveningPrayer | CardId::Homework) {
        let (count, occupation_food_cost, optional) = if id == CardId::Homework {
            (2, 0, true)
        } else {
            (facts.farm.fields.min(2), 1, false)
        };
        return Ok((0..count)
            .map(|_| Effect::ImmediateAction {
                source: id,
                action: GrantedAction::PlayCard {
                    occupation_food_cost,
                    allow_occupation: true,
                    allow_minor: false,
                },
                optional,
            })
            .collect());
    }
    if id == CardId::SundaySchool {
        return Ok((round < 14)
            .then(|| Effect::ScheduleReceive {
                source: id,
                round: round + 1,
                goods: Inventory::new(),
                resolution: ReservationResolution::GrantAction {
                    action: GrantedAction::SundaySchoolLessons { remaining: 2 },
                },
            })
            .into_iter()
            .collect());
    }
    if id == CardId::Timetable {
        return Ok(vec![Effect::ReserveConstructionMaterials {
            source: id,
            goods: goods(&[
                (Good::Wood, 1),
                (Good::Clay, 1),
                (Good::Reed, 1),
                (Good::Stone, 1),
            ]),
        }]);
    }
    if id == CardId::Chocolade {
        return Ok(vec![Effect::ReserveOccupationFood {
            source: id,
            amount: 4,
        }]);
    }
    if id == CardId::Camembert {
        return Ok(vec![Effect::DistributeVisitorFood]);
    }
    if id == CardId::Badger {
        return Ok(vec![Effect::PlaceBadgerMarker]);
    }
    if id == CardId::AbandonedWillow {
        return Ok(vec![Effect::ReturnEmptyField]);
    }
    if id == CardId::PigWallow {
        return Ok(vec![
            Effect::ReturnEmptyField,
            Effect::ImmediateAction {
                source: id,
                action: GrantedAction::FenceSingleSpaceOnly,
                optional: false,
            },
        ]);
    }
    if id == CardId::Fruitcake {
        return Ok(vec![Effect::DiscountNextFamilyFeeding]);
    }
    if id == CardId::BackDoor {
        return Ok(vec![Effect::PlaceBackDoorFamily]);
    }
    if id == CardId::LoversTryst {
        return Ok(vec![Effect::ImmediateAction {
            source: id,
            action: GrantedAction::FamilyGrowth {
                source: id,
                room_rule: FamilyGrowthRoomRule::VacantRoomsOnly,
                count: 1,
            },
            optional: false,
        }]);
    }
    if matches!(id, CardId::CarriageTrip | CardId::StuckCart) {
        return Ok(vec![Effect::ChooseCarriagePlacement { source: id }]);
    }
    if id == CardId::WildBreeding {
        return Ok(vec![Effect::PopulateWildAnimals]);
    }
    if id == CardId::Raspberries {
        return Ok(vec![Effect::PlaceRaspberries { source: id }]);
    }
    if id == CardId::MarketSquare {
        let supply = goods(&[
            (Good::Wood, 4),
            (Good::Clay, 4),
            (Good::Reed, 4),
            (Good::Stone, 4),
        ]);
        let options = building_resource_allocations(&supply, 4)?
            .into_iter()
            .map(|goods| crate::ImmediateCardOption::StockMarketSquare { goods })
            .collect();
        return Ok(vec![Effect::ChooseImmediate {
            source: id,
            options,
        }]);
    }
    if id == CardId::GoldMedal {
        return Ok(vec![Effect::ChooseImmediate {
            source: id,
            options: crate::MedalCategory::ALL
                .into_iter()
                .map(|category| crate::ImmediateCardOption::MedalCategory { category })
                .collect(),
        }]);
    }
    if id == CardId::StableDeliveryman {
        let rounds: Vec<_> = stable_delivery_rounds(round).collect();
        if rounds.is_empty() {
            return Ok(vec![]);
        }
        let options = (0_u32..1 << rounds.len())
            .map(
                |selection| crate::ImmediateCardOption::ReserveStableDeliveries {
                    rounds: rounds
                        .iter()
                        .copied()
                        .enumerate()
                        .filter_map(|(index, round)| {
                            (selection & (1 << index) != 0).then_some(round)
                        })
                        .collect(),
                },
            )
            .collect();
        return Ok(vec![Effect::ChooseImmediate {
            source: id,
            options,
        }]);
    }
    if id == CardId::CropRotator {
        return Ok(vec![Effect::HarvestGrainAndVegetableFields { source: id }]);
    }
    if id == CardId::ResourceCollector {
        return Ok(vec![Effect::ChooseImmediate {
            source: id,
            options: resource_collector_orders()
                .into_iter()
                .map(|order| crate::ImmediateCardOption::ScheduleGoods { order })
                .collect(),
        }]);
    }
    if id == CardId::Borrower {
        return Ok(vec![
            Effect::ReceiveBegging {
                source: id,
                amount: crate::begging::BORROWER_INITIAL_BEGGING,
            },
            Effect::Receive {
                source: id,
                goods: goods(&[(Good::Food, 7)]),
            },
        ]);
    }
    if id == CardId::HolidayPresent {
        return Ok(vec![Effect::ChooseImmediate {
            source: id,
            options: std::iter::once(crate::ImmediateCardOption::DiscardBegging { amount: 1 })
                .chain([Good::Sheep, Good::Boar, Good::Cattle].map(|good| {
                    crate::ImmediateCardOption::Receive {
                        goods: goods(&[(good, 1)]),
                    }
                }))
                .collect(),
        }]);
    }
    if id == CardId::OnlyChild {
        let amount = match round {
            1..=5 => 3,
            6..=8 => 2,
            9..=11 => 1,
            _ => 0,
        };
        return Ok((amount > 0)
            .then(|| Effect::Receive {
                source: id,
                goods: goods(&[(Good::Wood, amount)]),
            })
            .into_iter()
            .collect());
    }
    if id == CardId::EarlyRiser {
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(Good::Sheep, 1)]),
        }]);
    }
    if id == CardId::GrainLover {
        return Ok(if round <= 7 {
            vec![Effect::ImmediateAction {
                source: id,
                optional: true,
                action: GrantedAction::PlowThenSowGrain,
            }]
        } else {
            vec![]
        });
    }
    if id == CardId::Astronomer {
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(Good::Food, 2)]),
        }]);
    }
    if id == CardId::Ranch {
        let food = u32::from(14 - round) * 2;
        return Ok(if food == 0 {
            vec![]
        } else {
            vec![Effect::Receive {
                source: id,
                goods: goods(&[(Good::Food, food)]),
            }]
        });
    }
    let farm = facts.farm;
    let maximum_fields = match id {
        CardId::Yoke => facts.active_ploughs,
        CardId::OxTeam => u32::from((14 - round).min(3)),
        _ => 0,
    };
    if matches!(id, CardId::Yoke | CardId::OxTeam) {
        return Ok(if maximum_fields == 0 {
            vec![]
        } else {
            vec![Effect::ImmediateAction {
                source: id,
                action: GrantedAction::Plow {
                    cost: Inventory::new(),
                    maximum_fields,
                },
                optional: true,
            }]
        });
    }
    if id == CardId::Seeress {
        return Ok(vec![
            Effect::Receive {
                source: id,
                goods: goods(&[(Good::Stone, 1)]),
            },
            Effect::InspectFirstThreeRounds { source: id },
        ]);
    }
    if id == CardId::MasterDetective && round <= 11 {
        return Ok(vec![Effect::RevealDetectiveRound { source: id }]);
    }
    if id == CardId::Chamberlain && (11..14).contains(&round) {
        return Ok(vec![Effect::RevealFutureRoundActions { source: id }]);
    }
    if id == CardId::Barbecue {
        return Ok(vec![Effect::ImmediateAction {
            source: id,
            action: GrantedAction::Barbecue {
                maximum_animals: facts.farm.family_members,
            },
            optional: true,
        }]);
    }
    if id == CardId::ReedHut {
        return Ok(vec![Effect::CreateReedHutResident { source: id }]);
    }
    if id == CardId::GuestWorker {
        return Ok(vec![Effect::CreateRoomResidentGuest {
            source: id,
            round: round + 1,
        }]);
    }
    if id == CardId::WoodenButtons {
        return Ok(vec![
            Effect::CreateGuest {
                source: id,
                round,
                timing: crate::worker_availability::GuestPlacementTiming::Ordinary,
            };
            facts.farm.vacant_family_rooms as usize
        ]);
    }
    if id == CardId::WhiteBrazilian {
        return Ok(vec![Effect::ImmediateAction {
            source: id,
            action: GrantedAction::WhiteBrazilianStable,
            optional: false,
        }]);
    }
    if id == CardId::EarlyGrain {
        return Ok(vec![Effect::HarvestOwnerGrainFields { source: id }]);
    }
    if id == CardId::TulipField {
        return Ok(vec![Effect::ChooseTulipField]);
    }
    if id == CardId::Employer {
        return Ok(vec![Effect::ReserveGuests {
            source: id,
            rounds: [4, 7, 10]
                .into_iter()
                .map(|offset| round + offset)
                .filter(|&round| round <= 14)
                .collect(),
        }]);
    }
    if id == CardId::GoodsFraudster {
        return Ok(vec![Effect::ReserveConstructionMaterials {
            source: id,
            goods: goods(&[
                (Good::Wood, 2),
                (Good::Clay, 2),
                (Good::Reed, 1),
                (Good::Stone, 1),
            ]),
        }]);
    }
    if id == CardId::Caregiver {
        return Ok(vec![Effect::ReserveGuests {
            source: id,
            rounds: (round.max(12)..=14).collect(),
        }]);
    }
    if id == CardId::Anatomist {
        return Ok(vec![Effect::ReserveGuests {
            source: id,
            rounds: [7, 10, 13]
                .into_iter()
                .filter(|&due| facts.timing.includes_absolute_round(due, round))
                .collect(),
        }]);
    }
    if matches!(id, CardId::Guest | CardId::Keg) {
        return Ok(vec![Effect::CreateGuest {
            source: id,
            round: if id == CardId::Keg { round } else { round + 1 },
            timing: if id == CardId::Keg {
                crate::worker_availability::GuestPlacementTiming::AfterOrdinaryPeople
            } else {
                crate::worker_availability::GuestPlacementTiming::Ordinary
            },
        }]);
    }
    if id == CardId::FarmersBall {
        return Ok(vec![Effect::OfferTableConversion {
            source: id,
            input: goods(&[(Good::Food, 5)]),
            output: Inventory::new(),
            bonus_points: 3,
        }]);
    }
    if matches!(id, CardId::PigBreeder | CardId::CattleBreeder) {
        let animal = if id == CardId::PigBreeder {
            Good::Boar
        } else {
            Good::Cattle
        };
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(animal, 1)]),
        }]);
    }
    if id == CardId::TenantFarmer {
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 1)]),
        }]);
    }
    if id == CardId::Hammer {
        return Ok(vec![
            Effect::PayFencedOpponents { source: id },
            Effect::ImmediateAction {
                source: id,
                action: GrantedAction::Fence,
                optional: false,
            },
        ]);
    }
    let immediate_action = match id {
        CardId::Paddocks => Some((GrantedAction::SplitPastures { maximum_fences: 4 }, false)),
        CardId::FlatHill if farm.house_material == HouseMaterial::Wood => Some((
            GrantedAction::RenovateAtFixedCost {
                from: HouseMaterial::Wood,
                rooms: farm.rooms,
                cost: Inventory::new(),
            },
            false,
        )),
        CardId::ClayStarter if farm.house_material == HouseMaterial::Wood && farm.rooms == 2 => {
            Some((
                GrantedAction::RenovateAtFixedCost {
                    from: HouseMaterial::Wood,
                    rooms: 2,
                    cost: goods(&[(Good::Food, 1)]),
                },
                false,
            ))
        }
        CardId::Businesswoman => Some((
            GrantedAction::OriginalImprovementSequence {
                opportunities: vec![
                    ImprovementOpportunity::MajorOrMinor { major_food_cost: 0 },
                    ImprovementOpportunity::MajorOrMinor { major_food_cost: 0 },
                ],
                index: 0,
            },
            true,
        )),
        CardId::Investor => Some((GrantedAction::InvestorMajors { purchased: 0 }, true)),
        CardId::JourneymanThatcher => Some((
            GrantedAction::BuildRoomWithReedDiscount { discount: 1 },
            false,
        )),
        CardId::ExtraEffort => Some((
            GrantedAction::PlayMajorImprovement { major_food_cost: 0 },
            false,
        )),
        CardId::ItinerantLaborers => Some((
            GrantedAction::Sow {
                maximum_plantings: None,
                crop: None,
            },
            false,
        )),
        CardId::Lover => Some((
            GrantedAction::FamilyGrowth {
                source: id,
                room_rule: FamilyGrowthRoomRule::WithoutRoom,
                count: 1,
            },
            false,
        )),
        CardId::TurnipField => Some((
            GrantedAction::Sow {
                maximum_plantings: None,
                crop: None,
            },
            true,
        )),
        CardId::HedgeMaster => Some((GrantedAction::Fence, true)),
        CardId::MiniPasture => Some((GrantedAction::FenceSingleSpace, false)),
        CardId::EncirclingWall => Some((GrantedAction::FenceSingleSpaceOnly, true)),
        CardId::Apprenticeship if facts.uniquely_fewest_occupations => Some((
            GrantedAction::PlayCard {
                occupation_food_cost: 0,
                allow_occupation: true,
                allow_minor: false,
            },
            true,
        )),
        CardId::ChangingPlans => Some((GrantedAction::ReclaimStableSites, false)),
        CardId::BeeKeeper => Some((GrantedAction::BuildBeeStable, false)),
        CardId::Field => Some((
            GrantedAction::Plow {
                maximum_fields: 1,
                cost: Inventory::new(),
            },
            true,
        )),
        CardId::Stable => Some((
            GrantedAction::BuildStable {
                cost: Inventory::new(),
            },
            false,
        )),
        CardId::ClayHutExtension if farm.house_material == HouseMaterial::Clay => Some((
            GrantedAction::BuildRoom {
                cost: Inventory::new(),
                forbidden_material: None,
            },
            false,
        )),
        CardId::WoodenHutExtension if farm.house_material == HouseMaterial::Wood => Some((
            GrantedAction::BuildRoom {
                cost: Inventory::new(),
                forbidden_material: None,
            },
            false,
        )),
        CardId::StoneHouseExtension if farm.house_material == HouseMaterial::Stone => Some((
            GrantedAction::BuildRoom {
                cost: Inventory::new(),
                forbidden_material: None,
            },
            false,
        )),
        _ => None,
    };
    if let Some((action, optional)) = immediate_action {
        return Ok(vec![Effect::ImmediateAction {
            source: id,
            action,
            optional,
        }]);
    }
    if id == CardId::MeetingPost {
        return Ok(vec![Effect::SetUpMeetingPost]);
    }
    if id == CardId::Geode {
        return Ok(vec![Effect::DrawGeodeMinors]);
    }
    if matches!(id, CardId::Broom | CardId::Professor) {
        let occupation = id == CardId::Professor;
        return Ok(vec![
            if occupation {
                Effect::RedrawOccupationHand { source: id }
            } else {
                Effect::RedrawMinorHand { source: id }
            },
            Effect::ImmediateAction {
                source: id,
                action: GrantedAction::PlayCard {
                    occupation_food_cost: if occupation { 2 } else { 0 },
                    allow_occupation: occupation,
                    allow_minor: !occupation,
                },
                optional: true,
            },
        ]);
    }
    if id == CardId::HobbyFarmer {
        return Ok(vec![
            Effect::Receive {
                source: id,
                goods: goods(&[(Good::Vegetable, 1)]),
            },
            Effect::ImmediateAction {
                source: id,
                action: GrantedAction::Sow {
                    maximum_plantings: Some(1),
                    crop: Some(crate::farm::Crop::Vegetable),
                },
                optional: true,
            },
        ]);
    }
    if id == CardId::DistantPrincess {
        let wood = goods_for_remaining_rounds(round);
        return Ok((wood >= 3)
            .then(|| Effect::Receive {
                source: id,
                goods: goods(&[(Good::Wood, wood)]),
            })
            .into_iter()
            .collect());
    }
    if id == CardId::PotteryMaker {
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(Good::Clay, 2)]),
        }]);
    }
    if id == CardId::Singer {
        let building_resources = [Good::Wood, Good::Clay, Good::Reed, Good::Stone];
        let options = building_resources
            .iter()
            .enumerate()
            .flat_map(|(index, &first)| {
                building_resources[index..].iter().map(move |&second| {
                    if first == second {
                        goods(&[(first, 2)])
                    } else {
                        goods(&[(first, 1), (second, 1)])
                    }
                })
            })
            .collect();
        return Ok(vec![Effect::ChooseReceive {
            source: id,
            options,
        }]);
    }
    if id == CardId::Priest && farm.house_material == HouseMaterial::Clay && farm.rooms == 2 {
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(Good::Clay, 4), (Good::Reed, 3), (Good::Stone, 2)]),
        }]);
    }
    let immediate_receipt = match id {
        CardId::Herald => Some(goods(&[(Good::Wood, 2)])),
        CardId::Alms if round > 1 => Some(goods(&[(Good::Food, u32::from(round - 1))])),
        CardId::FarmersMarket | CardId::EndiveField => Some(goods(&[(Good::Vegetable, 1)])),
        CardId::MagicBeans => Some(goods(&[(Good::Vegetable, 2)])),
        CardId::ReedSale => Some(goods(&[(Good::Food, 3)])),
        CardId::Underbrush => Some(goods(&[(Good::Wood, 2)])),
        CardId::DutchMountain => Some(goods(&[(Good::Stone, 1)])),
        CardId::Game => Some(goods(&[(Good::Food, 5)])),
        CardId::WoodCutter | CardId::NoSonOfMan => Some(goods(&[(Good::Wood, 1)])),
        CardId::Winterer => Some(goods(&[(Good::Grain, 1)])),
        CardId::PotatoHarvester => Some(goods(&[(Good::Food, 3)])),
        CardId::GrainHarvester => Some(goods(&[(Good::Grain, 1)])),
        CardId::GardenWood if farm.unused_house_neighbors > 0 => {
            Some(goods(&[(Good::Wood, farm.unused_house_neighbors)]))
        }
        CardId::PlentifulFields if farm.planted_fields > 0 => {
            Some(goods(&[(Good::Food, farm.planted_fields)]))
        }
        _ => None,
    };
    if let Some(goods) = immediate_receipt {
        return Ok(vec![Effect::Receive { source: id, goods }]);
    }
    let scheduled_receipts: Option<Vec<(u8, Inventory)>> = match id {
        CardId::Hayrick => Some(
            [7, 9]
                .into_iter()
                .filter(|due| facts.timing.includes_absolute_round(*due, round))
                .map(|due| (due, goods(&[(Good::Grain, 1)])))
                .collect(),
        ),
        CardId::Haystack | CardId::StarMeal => {
            let amount = if id == CardId::Haystack { 3 } else { 1 };
            Some(
                ((round + 1)..=14)
                    .map(|due| (due, goods(&[(Good::Food, amount)])))
                    .collect(),
            )
        }
        CardId::StoneCarrier => Some(
            [8, 10, 12, 14]
                .into_iter()
                .filter(|due| facts.timing.includes_absolute_round(*due, round))
                .map(|due| (due, goods(&[(Good::Stone, 1)])))
                .collect(),
        ),
        CardId::DiamondMine => Some(
            (1..=2)
                .map(|offset| round + offset)
                .filter(|due| *due <= 14)
                .map(|due| (due, goods(&[(Good::Stone, 1)])))
                .collect(),
        ),
        CardId::FlowerPot => Some(
            (round <= 6)
                .then(|| (8, goods(&[(Good::Vegetable, 1)])))
                .into_iter()
                .collect(),
        ),
        CardId::LargeGreenhouse => Some(
            [5, 7, 9]
                .into_iter()
                .map(|offset| round + offset)
                .filter(|due| *due <= 14)
                .map(|due| (due, goods(&[(Good::Vegetable, 1)])))
                .collect(),
        ),
        CardId::PulleyWell => Some(
            ((round + 1)..=14)
                .filter(|due| due % 2 == 0)
                .map(|due| (due, goods(&[(Good::Food, 1)])))
                .collect(),
        ),
        CardId::Barge => Some(
            ((round + 1)..=14)
                .enumerate()
                .map(|(index, due)| {
                    let good = if index % 2 == 0 {
                        Good::Food
                    } else {
                        Good::Sheep
                    };
                    (due, goods(&[(good, 1)]))
                })
                .collect(),
        ),
        _ => None,
    };
    if let Some(receipts) = scheduled_receipts {
        return Ok(receipts
            .into_iter()
            .map(|(round, goods)| Effect::ScheduleReceive {
                source: id,
                round,
                goods,
                resolution: ReservationResolution::Receive,
            })
            .collect());
    }
    if id == CardId::CloisterRuins {
        return Ok(((round + 1)..=14)
            .map(|round| Effect::ScheduleReceive {
                source: id,
                round,
                goods: goods(&[(Good::Food, 1)]),
                resolution: ReservationResolution::Receive,
            })
            .collect());
    }
    if id == CardId::WoodDistributor {
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(Good::Wood, 2)]),
        }]);
    }
    if id == CardId::Politician {
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(Good::Stone, 1)]),
        }]);
    }
    if id == CardId::LivestockKeeper {
        return Ok(vec![Effect::ReceiveAnimalOrAlternate {
            source: id,
            primary: Animal::Boar,
            alternate: Animal::Cattle,
        }]);
    }
    if id == CardId::HutBuilder {
        return Ok((round <= 4)
            .then(|| Effect::ScheduleReceive {
                source: id,
                round: 11,
                goods: Inventory::new(),
                resolution: ReservationResolution::GrantAction {
                    action: GrantedAction::BuildRoom {
                        cost: Inventory::new(),
                        forbidden_material: Some(HouseMaterial::Stone),
                    },
                },
            })
            .into_iter()
            .collect());
    }
    if id == CardId::Heiress {
        return Ok([
            (6, HouseMaterial::Wood, 0),
            (10, HouseMaterial::Clay, 1),
            (13, HouseMaterial::Stone, 2),
        ]
        .into_iter()
        .filter(|(due, _, _)| facts.timing.includes_absolute_round(*due, round))
        .map(|(round, material, discount)| Effect::ScheduleReceive {
            source: id,
            round,
            goods: Inventory::new(),
            resolution: ReservationResolution::GrantAction {
                action: GrantedAction::BuildRoomAtMaterialDiscount { material, discount },
            },
        })
        .collect());
    }
    if id == CardId::MasterBakersApprentice {
        return Ok(vec![
            Effect::PlaceBakingMarker { source: id },
            Effect::BakeOpportunity { source: id },
        ]);
    }
    if id == CardId::FencePlacer {
        return Ok((farm.unbuilt_fences > 0)
            .then_some(Effect::PlaceFenceMarker { source: id })
            .into_iter()
            .collect());
    }
    if id == CardId::ImpossibleCrate {
        return Ok((round <= 11)
            .then_some(Effect::ScheduleReceive {
                source: id,
                round: round + 3,
                goods: Inventory::new(),
                resolution: ReservationResolution::GrantAction {
                    action: GrantedAction::FenceAfterCrate,
                },
            })
            .into_iter()
            .collect());
    }
    if id == CardId::FenceDeliveryman {
        let mut available = farm.unbuilt_fences;
        return Ok([6_u8, 10]
            .into_iter()
            .filter_map(|offset| round.checked_add(offset))
            .filter(|due| *due <= 14)
            .filter_map(|due| {
                let maximum = available.min(4);
                available -= maximum;
                (maximum > 0).then(|| Effect::ScheduleReceive {
                    source: id,
                    round: due,
                    goods: Inventory::new(),
                    resolution: ReservationResolution::GrantAction {
                        action: GrantedAction::AfterPayingSupply {
                            payment: goods(&[(Good::Food, 2)]),
                            action: Box::new(GrantedAction::FenceDelivery { maximum }),
                        },
                    },
                })
            })
            .collect());
    }
    if id == CardId::SunriseAdmirer {
        return Ok(sunrise_admirer_rounds(round)
            .map(|round| Effect::ScheduleReceive {
                source: id,
                round,
                goods: Inventory::new(),
                resolution: ReservationResolution::GrantAction {
                    action: sunrise_admirer_action(),
                },
            })
            .collect());
    }
    if id == CardId::Ploughman {
        return Ok([4_u8, 7, 10]
            .into_iter()
            .filter_map(|offset| round.checked_add(offset))
            .filter(|due| *due <= 14)
            .map(|round| Effect::ScheduleReceive {
                source: id,
                round,
                goods: Inventory::new(),
                resolution: ReservationResolution::GrantAction {
                    action: GrantedAction::Plow {
                        maximum_fields: 1,
                        cost: goods(&[(Good::Food, 1)]),
                    },
                },
            })
            .collect());
    }
    if matches!(
        id,
        CardId::Reeve
            | CardId::VillageElder
            | CardId::Constable
            | CardId::HouseSteward
            | CardId::ChurchWarden
    ) {
        let wood = goods_for_remaining_rounds(round);
        return Ok((wood > 0)
            .then(|| Effect::Receive {
                source: id,
                goods: goods(&[(Good::Wood, wood)]),
            })
            .into_iter()
            .collect());
    }
    if matches!(
        id,
        CardId::EbonyShoe
            | CardId::HumbleFarmboy
            | CardId::AnimalHolder
            | CardId::TileMaker
            | CardId::VillageFarmer
            | CardId::Grump
    ) {
        let amount = goods_for_remaining_rounds(round);
        let good = if matches!(id, CardId::TileMaker | CardId::EbonyShoe) {
            Good::Clay
        } else {
            Good::Wood
        };
        return Ok((amount > 0)
            .then(|| Effect::Receive {
                source: id,
                goods: goods(&[(good, amount)]),
            })
            .into_iter()
            .collect());
    }
    if id == CardId::Magnate {
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(Good::Stone, 2)]),
        }]);
    }
    if id == CardId::Greenhouse {
        return Ok([4_u8, 7]
            .into_iter()
            .filter_map(|offset| round.checked_add(offset))
            .filter(|due| *due <= 14)
            .map(|round| Effect::ScheduleReceive {
                source: id,
                round,
                goods: goods(&[(Good::Vegetable, 1)]),
                resolution: ReservationResolution::PayThenReceive {
                    cost: goods(&[(Good::Food, 1)]),
                },
            })
            .collect());
    }
    if id == CardId::Auctioneer {
        return Ok([
            (7, Good::Reed, 2),
            (9, Good::Wood, 3),
            (11, Good::Clay, 3),
            (13, Good::Stone, 2),
        ]
        .into_iter()
        .filter(|(due, _, _)| *due > round)
        .map(|(round, good, amount)| Effect::ScheduleReceive {
            source: id,
            round,
            goods: goods(&[(good, amount)]),
            resolution: ReservationResolution::Auction,
        })
        .collect());
    }
    if id == CardId::AnimalHandler {
        return Ok([(7, Good::Sheep), (10, Good::Boar), (14, Good::Cattle)]
            .into_iter()
            .filter(|(due, _)| facts.timing.includes_absolute_round(*due, round))
            .map(|(round, good)| Effect::ScheduleReceive {
                source: id,
                round,
                goods: goods(&[(good, 1)]),
                resolution: ReservationResolution::PayThenReceive {
                    cost: goods(&[(Good::Food, 1)]),
                },
            })
            .collect());
    }
    if matches!(
        id,
        CardId::BuildingMaterial
            | CardId::HelpfulNeighbors
            | CardId::PrizeWinningSheep
            | CardId::Lawyer
    ) {
        let options = match id {
            CardId::BuildingMaterial => vec![goods(&[(Good::Wood, 1)]), goods(&[(Good::Clay, 1)])],
            CardId::HelpfulNeighbors => vec![goods(&[(Good::Stone, 1)]), goods(&[(Good::Reed, 1)])],
            CardId::PrizeWinningSheep => [Good::Wood, Good::Clay, Good::Reed, Good::Stone]
                .into_iter()
                .map(|good| goods(&[(good, 1)]))
                .collect(),
            CardId::Lawyer => {
                let resources = [Good::Wood, Good::Clay, Good::Reed, Good::Stone];
                resources
                    .iter()
                    .enumerate()
                    .flat_map(|(index, &first)| {
                        resources[index + 1..]
                            .iter()
                            .map(move |&second| goods(&[(first, 1), (second, 1)]))
                    })
                    .collect()
            }
            _ => unreachable!("matched immediate choice card"),
        };
        return Ok(vec![Effect::ChooseReceive {
            source: id,
            options,
        }]);
    }
    if matches!(
        id,
        CardId::ErrantOven | CardId::BeerFestival | CardId::GrainMillOven
    ) {
        return Ok(vec![Effect::BakeOpportunity { source: id }]);
    }
    if matches!(
        id,
        CardId::ClayOven
            | CardId::StoneOven
            | CardId::WoodFiredOven
            | CardId::BakersOven
            | CardId::BakersKitchen
            | CardId::Bakehouse
            | CardId::BeehiveOven
            | CardId::MeatPie
            | CardId::PumpkinPie
    ) {
        return Ok(vec![Effect::BakeOpportunity { source: id }]);
    }
    if id == CardId::RoughBaker {
        return Ok(vec![
            Effect::Receive {
                source: id,
                goods: goods(&[(Good::Grain, 1)]),
            },
            Effect::BakeOpportunity { source: id },
        ]);
    }
    if matches!(id, CardId::Baker | CardId::BakersDaughter) {
        return Ok(vec![Effect::BakeOpportunity { source: id }]);
    }
    if matches!(
        id,
        CardId::SeedSeller
            | CardId::LandAgent
            | CardId::MarketStall
            | CardId::WeeklyMarket
            | CardId::Lumber
            | CardId::CornSheaf
            | CardId::Ceramics
            | CardId::CattleMarket
            | CardId::ReedExchange
            | CardId::BoarBreeding
            | CardId::Chameleon
            | CardId::StoneExchange
    ) {
        let (good, amount) = match id {
            CardId::SeedSeller | CardId::CornSheaf => (Good::Grain, 1),
            CardId::Ceramics => (Good::Food, 2),
            CardId::LandAgent | CardId::MarketStall => (Good::Vegetable, 1),
            CardId::WeeklyMarket => (Good::Vegetable, 2),
            CardId::Lumber => (Good::Wood, 3),
            CardId::CattleMarket => (Good::Cattle, 1),
            CardId::ReedExchange => (Good::Reed, 2),
            CardId::BoarBreeding | CardId::Chameleon => (Good::Boar, 1),
            CardId::StoneExchange => (Good::Stone, 2),
            _ => unreachable!("matched immediate receipt card"),
        };
        return Ok(vec![Effect::Receive {
            source: id,
            goods: goods(&[(good, amount)]),
        }]);
    }
    if id == CardId::Flagon {
        return Ok(vec![Effect::ReceiveOwnerAndOthersPerMatchingOwnedCard {
            source: id,
            matching_cards: vec![CardId::Well, CardId::VillageWell],
            owner_goods: goods(&[(Good::Food, 4)]),
            other_goods: goods(&[(Good::Food, 1)]),
        }]);
    }
    if id == CardId::Guildmaster {
        return Ok(vec![Effect::ReceiveByMatchingOwnedCards {
            source: id,
            groups: vec![
                OwnedCardReward {
                    matching_cards: vec![CardId::Joinery, CardId::Cabinetmaker, CardId::Sawmill],
                    goods_per_card: goods(&[(Good::Wood, 2)]),
                },
                OwnedCardReward {
                    matching_cards: vec![CardId::Pottery, CardId::Potter],
                    goods_per_card: goods(&[(Good::Clay, 2)]),
                },
                OwnedCardReward {
                    matching_cards: vec![CardId::BasketmakersWorkshop, CardId::Basketmaker],
                    goods_per_card: goods(&[(Good::Reed, 2)]),
                },
            ],
        }]);
    }
    if id == CardId::DrainedPond {
        return Ok(round
            .checked_add(4)
            .filter(|due| *due <= 14)
            .map(|round| Effect::ScheduleReceive {
                source: id,
                round,
                goods: Inventory::new(),
                resolution: ReservationResolution::GrantAction {
                    action: GrantedAction::Plow {
                        maximum_fields: 1,
                        cost: goods(&[(Good::Food, 1)]),
                    },
                },
            })
            .into_iter()
            .collect());
    }
    if id == CardId::ParForceHunting {
        return Ok([4_u8, 7]
            .into_iter()
            .filter_map(|offset| round.checked_add(offset))
            .filter(|due| *due <= 14)
            .map(|round| Effect::ScheduleReceive {
                source: id,
                round,
                goods: goods(&[(Good::Boar, 1)]),
                resolution: ReservationResolution::PayThenReceive {
                    cost: goods(&[(Good::Food, 1)]),
                },
            })
            .collect());
    }
    let relative_offsets: Option<(Good, &[u8])> = match id {
        CardId::GrainSpeculator => Some((Good::Grain, &[1, 3, 5])),
        CardId::CattleWhisperer => Some((Good::Cattle, &[5, 9])),
        CardId::SheepWhisperer => Some((Good::Sheep, &[4, 7, 9, 11])),
        CardId::PigWhisperer => Some((Good::Boar, &[4, 7, 10])),
        _ => None,
    };
    if let Some((good, offsets)) = relative_offsets {
        return Ok(offsets
            .iter()
            .map(|offset| round + offset)
            .filter(|due| *due <= 14)
            .map(|round| Effect::ScheduleReceive {
                source: id,
                round,
                goods: goods(&[(good, 1)]),
                resolution: ReservationResolution::Receive,
            })
            .collect());
    }
    if id == CardId::Granary {
        return Ok([8, 10, 12]
            .into_iter()
            .filter(|due| facts.timing.includes_absolute_round(*due, round))
            .map(|round| Effect::ScheduleReceive {
                source: id,
                round,
                goods: goods(&[(Good::Grain, 1)]),
                resolution: ReservationResolution::Receive,
            })
            .collect());
    }
    let (good, start, end, amount) = match id {
        CardId::Well => (
            Good::Food,
            round + 1,
            (round + 5).min(14),
            if facts.well_has_goblet { 2 } else { 1 },
        ),
        CardId::LaGraceFountain => (
            Good::Food,
            round + 1,
            (u32::from(round) + facts.farm.owned_sheep.min(14)).min(14) as u8,
            1,
        ),
        CardId::VillageWell => (Good::Food, round + 1, (round + 3).min(14), 1),
        CardId::StrawberryPatch => (Good::Food, round + 1, (round + 3).min(14), 1),
        CardId::HerbGarden => (Good::Food, round + 1, (round + 5).min(14), 1),
        CardId::ReedPond => (Good::Reed, round + 1, (round + 3).min(14), 1),
        CardId::ReedCollector => (Good::Reed, round + 1, (round + 4).min(14), 1),
        CardId::WoodCollector => (Good::Wood, round + 1, (round + 5).min(14), 1),
        CardId::ClayDeliveryman => (Good::Clay, (round + 1).max(6), 14, 1),
        CardId::AnimalPen => (Good::Food, round + 1, 14, 2),
        CardId::FruitTree => (Good::Food, (round + 1).max(8), 14, 1),
        CardId::PrivateForest => (Good::Wood, round + 1, 14, 1),
        CardId::SackCart => (Good::Grain, round + 1, 14, 1),
        CardId::Dovecote => (Good::Food, (round + 1).max(10), 14, 1),
        CardId::GoosePond => (Good::Food, round + 1, (round + 4).min(14), 1),
        CardId::ChickenCoop => (Good::Food, round + 1, (round + 8).min(14), 1),
        CardId::CoffeeBreak => (Good::Food, round + 1, (round + 5).min(14), 1),
        CardId::CarpPond => (Good::Food, round + 1, 14, 1),
        CardId::DuckPond => (Good::Food, round + 1, (round + 3).min(14), 1),
        CardId::Beehive => (Good::Food, round + 1, 14, 2),
        CardId::SwanLake => (Good::Food, round + 1, (round + 5).min(14), 1),
        CardId::StoneCart => (Good::Stone, round + 1, 14, 1),
        CardId::MasterShepherd => (Good::Sheep, round + 1, (round + 3).min(14), 1),
        CardId::WoodDeliveryman => (Good::Wood, (round + 1).max(8), 14, 1),
        _ => return Ok(vec![]),
    };
    Ok((start..=end)
        .filter(|due| match id {
            CardId::PrivateForest | CardId::StoneCart => due % 2 == 0,
            CardId::Beehive => due % 2 == 0,
            CardId::CarpPond => due % 2 == 1,
            CardId::SackCart => [5, 8, 11, 14].contains(due),
            _ => true,
        })
        .map(|round| Effect::ScheduleReceive {
            source: id,
            round,
            goods: goods(&[(good, amount)]),
            resolution: ReservationResolution::Receive,
        })
        .collect())
}

pub(crate) fn backyard_well_receipts(round: u8) -> Vec<ScheduledReceipt> {
    ((round + 1)..=(round + 3).min(14))
        .map(|round| ScheduledReceipt {
            round,
            goods: goods(&[(Good::Food, 1)]),
            resolution: ReservationResolution::Receive,
        })
        .collect()
}

fn alternating_crop_receipts(round: u8) -> Vec<ScheduledReceipt> {
    ((round + 1)..=14)
        .map(|due| ScheduledReceipt {
            round: due,
            goods: goods(&[(
                if due % 2 == 0 {
                    Good::Grain
                } else {
                    Good::Vegetable
                },
                1,
            )]),
            resolution: ReservationResolution::Receive,
        })
        .collect()
}

fn even_round_receipts(round: u8, outputs: [Good; 2]) -> Vec<ScheduledReceipt> {
    ((round + 1)..=14)
        .filter(|due| due % 2 == 0)
        .zip(outputs.into_iter().cycle())
        .map(|(round, good)| ScheduledReceipt {
            round,
            goods: goods(&[(good, 1)]),
            resolution: ReservationResolution::Receive,
        })
        .collect()
}

/// Reservations caused immediately by playing a conditional scheduling card.
/// The caller supplies live domain facts; generated reservations retain the
/// resulting facts and are never reconstructed from this function later.
pub(crate) fn sunrise_admirer_cells() -> [crate::farm::CellId; 3] {
    [0, 1, 2].map(|row| crate::farm::CellId::new(4, row).expect("east column"))
}
pub(crate) fn sunrise_admirer_rounds(round: u8) -> impl Iterator<Item = u8> {
    (round + 1)..=(round + 3).min(14)
}
pub(crate) fn sunrise_admirer_action() -> GrantedAction {
    GrantedAction::PlowOneOf {
        cells: sunrise_admirer_cells().to_vec(),
        cost: goods(&[(Good::Food, 2)]),
    }
}

pub fn initial_conditional_schedule(
    id: CardId,
    round: u8,
    farm: FarmFacts,
    qualifying_improvement_built: bool,
) -> Result<Option<Effect>, CardError> {
    card(id)?;
    check_round(round)?;
    let receipts = match id {
        CardId::SiloGirl if farm.house_material == HouseMaterial::Stone => {
            alternating_crop_receipts(round)
        }
        CardId::FarmersDaughter if farm.house_material != HouseMaterial::Wood => {
            even_round_receipts(round, [Good::Grain; 2])
        }
        CardId::KitchenMaid if qualifying_improvement_built => {
            even_round_receipts(round, [Good::Food, Good::Grain])
        }
        CardId::ArdennesForest => ((round + 1)..=14)
            .filter(|due| due % 2 == 0)
            .map(|round| ScheduledReceipt {
                round,
                goods: goods(&[(Good::Wood, 1)]),
                resolution: ReservationResolution::Receive,
            })
            .collect(),
        CardId::AmusementPark if farm.pastures > 0 => {
            let count = farm.pastures.min(4).saturating_add(1) as u8;
            ((round + 1)..=round.saturating_add(count).min(14))
                .map(|round| ScheduledReceipt {
                    round,
                    goods: goods(&[(Good::Food, 1)]),
                    resolution: ReservationResolution::Receive,
                })
                .collect()
        }
        CardId::Orchard if farm.planted_fields > 0 => {
            let count = farm.planted_fields.min(u32::from(u8::MAX)) as u8;
            ((round + 1)..=round.saturating_add(count).min(14))
                .map(|round| ScheduledReceipt {
                    round,
                    goods: goods(&[(Good::Food, 1)]),
                    resolution: ReservationResolution::Receive,
                })
                .collect()
        }
        CardId::PlumPatch if farm.planted_fields > 0 => {
            let count = farm.planted_fields.min(u32::from(u8::MAX)) as u8;
            ((round + 1)..=round.saturating_add(count).min(14))
                .map(|round| ScheduledReceipt {
                    round,
                    goods: goods(&[(Good::Food, 1)]),
                    resolution: ReservationResolution::Receive,
                })
                .collect()
        }
        CardId::UndisturbedPond if round > 1 => {
            let count = round - 1;
            ((round + 1)..=round.saturating_add(count).min(14))
                .map(|round| ScheduledReceipt {
                    round,
                    goods: goods(&[(Good::Food, 1)]),
                    resolution: ReservationResolution::Receive,
                })
                .collect()
        }
        _ => vec![],
    };
    if !receipts.is_empty() {
        return Ok(Some(Effect::CreateReservations {
            source: id,
            receipts,
            repeat: ScheduleRepeat::OncePerSource,
        }));
    }
    let (enabled, goods, end, repeat) = match id {
        CardId::Maid if farm.house_material != HouseMaterial::Wood => (
            true,
            goods(&[(Good::Food, 1)]),
            14,
            ScheduleRepeat::OncePerSource,
        ),
        CardId::Manservant if farm.house_material == HouseMaterial::Stone => (
            true,
            goods(&[(Good::Food, 3)]),
            14,
            ScheduleRepeat::OncePerSource,
        ),
        CardId::ClayHutBuilder if farm.house_material != HouseMaterial::Wood => (
            true,
            goods(&[(Good::Clay, 2)]),
            round.saturating_add(5).min(14),
            ScheduleRepeat::OncePerSource,
        ),
        CardId::WaterCarrier if qualifying_improvement_built => (
            true,
            goods(&[(Good::Food, 1)]),
            14,
            ScheduleRepeat::PerTrigger,
        ),
        CardId::ShepherdBoy if farm.house_material == HouseMaterial::Stone => (
            true,
            goods(&[(Good::Sheep, 1)]),
            14,
            ScheduleRepeat::OncePerSource,
        ),
        _ => (
            false,
            Inventory::new(),
            round,
            ScheduleRepeat::OncePerSource,
        ),
    };
    if !enabled || round == 14 {
        return Ok(None);
    }
    Ok(Some(Effect::CreateReservations {
        source: id,
        receipts: ((round + 1)..=end)
            .map(|round| ScheduledReceipt {
                round,
                goods: goods.clone(),
                resolution: ReservationResolution::Receive,
            })
            .collect(),
        repeat,
    }))
}
pub(crate) fn zero_stock_reward_options(
    inventory: &Inventory,
    card_supply_food: u32,
) -> Vec<Inventory> {
    let building = [Good::Wood, Good::Clay, Good::Reed, Good::Stone];
    let no_materials = building
        .iter()
        .all(|good| inventory.get(good).copied().unwrap_or(0) == 0);
    let no_food = card_supply_food == 0 && inventory.get(&Good::Food).copied().unwrap_or(0) == 0;
    let mut options = Vec::new();
    if no_materials {
        for good in building {
            options.push(goods(&[(good, 1)]));
            if no_food {
                options.push(goods(&[(good, 1), (Good::Food, 1)]));
            }
        }
    }
    if no_food {
        options.push(goods(&[(Good::Food, 1)]));
    }
    options
}

/// Immutable event facts plus current state used by this bounded catalog.
#[derive(Clone)]
pub struct TriggerContext<'a> {
    pub target: Target,
    pub boundary: Boundary,
    pub actor_is_owner: bool,
    /// Current goods held by the ability owner. This stays live while a timing
    /// window is resolved, so earlier effects in the same window can affect a
    /// later condition without changing which abilities were discovered.
    pub owner_inventory: &'a Inventory,
    /// Current physical farm state of the ability owner. Unlike
    /// `farm_change`, these are live condition and quantity facts rather than
    /// the immutable result of the triggering farm operation.
    pub owner_farm: FarmFacts,
    pub action_space: Option<&'a str>,
    /// Action space printed on the round card revealed for `round`.
    pub current_round_action_space: Option<&'a str>,
    /// Live ownership, shared-play history, and shuffled-round facts used by
    /// card rules. The game constructs these for every timing evaluation.
    pub card_facts: TriggerFacts<'a>,
    /// Card planned at `card-play.before`, or completed at later boundaries.
    pub played_card: Option<CardId>,
    /// Card recipe that completed a `goods-convert` operation.
    pub conversion_source_card: Option<CardId>,
    pub cause_is_action: bool,
    pub taken: &'a Inventory,
    /// ActionSpace goods planned at take.before or physically removed at
    /// take.after. The before plan is live while retention effects resolve.
    /// Fixed goods from general stock are excluded.
    pub taken_from_action_space: &'a Inventory,
    /// Goods left on the triggering action space; separate from actual take and card rewards.
    pub retained_from_action_space: Option<&'a Inventory>,
    /// Input actually converted by the completed trigger operation. This is an
    /// immutable event fact and must not be inferred from current stock.
    pub actual_conversion_input: &'a Inventory,
    /// Output actually produced by the completed conversion operation.
    pub actual_conversion_output: &'a Inventory,
    /// Immutable counts from a completed farm operation.
    pub farm_change: FarmChangeFacts,
    /// Family sizes for a completed family-growth and this ability owner.
    pub family_counts: FamilyCountFacts,
    /// Branches that actually completed inside the action-use result.
    pub completed_action_branches: &'a [ActionBranch],
    /// Requested good types preserve a zero take's identity without inferring it
    /// from the post-take stock. Only required when representing zero quantities.
    pub take_requested_goods: &'a [Good],
    pub round: u8,
}
impl TriggerContext<'_> {
    /// Immutable animals consumed by contributions that actually produced Food.
    /// A batch's aggregate Food cannot turn an unrelated animal input into cooking.
    pub fn animal_to_food_input(&self, animal: Good) -> u32 {
        self.food_conversion_input(animal, false)
    }
    fn food_conversion_input(&self, good: Good, include_deferred: bool) -> u32 {
        let reduced_vegetables =
            good == Good::Vegetable && self.card_facts.vegetable_food_reduction > 0;
        if !self.card_facts.conversion_contributions.is_empty() {
            return self
                .card_facts
                .conversion_contributions
                .iter()
                .filter(|contribution| {
                    contribution.output.get(&Good::Food).copied().unwrap_or(0) > 0
                        || include_deferred
                            && contribution
                                .deferred_output
                                .get(&Good::Food)
                                .copied()
                                .unwrap_or(0)
                                > 0
                        || reduced_vegetables
                            && card(contribution.card).is_ok_and(|definition| {
                                definition
                                    .conversions
                                    .get(contribution.recipe_index)
                                    .is_some_and(|recipe| {
                                        recipe.output_per_unit.contains_key(&Good::Food)
                                            || include_deferred
                                                && recipe
                                                    .deferred_output_per_unit
                                                    .contains_key(&Good::Food)
                                    })
                            })
                })
                .map(|contribution| contribution.input.get(&good).copied().unwrap_or(0))
                .sum();
        }
        let food = self
            .actual_conversion_output
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            > 0
            || include_deferred
                && self
                    .card_facts
                    .deferred_conversion_output
                    .is_some_and(|output| output.get(&Good::Food).copied().unwrap_or(0) > 0);
        if food || (reduced_vegetables && self.actual_conversion_output.is_empty()) {
            self.actual_conversion_input
                .get(&good)
                .copied()
                .unwrap_or(0)
        } else {
            0
        }
    }
    pub fn unallocated_converted_animals(&self, source: CardId, animal: Good) -> u32 {
        self.unallocated_converted_animal_ranges(source, animal)
            .iter()
            .map(|(start, end)| end - start)
            .sum()
    }

    pub(crate) fn unallocated_converted_animal_ranges(
        &self,
        source: CardId,
        animal: Good,
    ) -> Vec<(u32, u32)> {
        let free = crate::card_animals::free_converted_ranges(
            self.card_facts.converted_animal_claims.unwrap_or(&[]),
            source,
            animal,
            self.animal_to_food_input(animal),
        );
        if source != CardId::SchlachterChurch {
            return free;
        }
        if self.card_facts.conversion_contributions.is_empty() {
            return if self
                .conversion_source_card
                .is_some_and(|card| ImprovementGroup::CookingImprovement.contains(card))
            {
                free
            } else {
                vec![]
            };
        }
        let mut offset = 0;
        self.card_facts
            .conversion_contributions
            .iter()
            .filter(|contribution| {
                contribution
                    .output
                    .get(&Good::Food)
                    .is_some_and(|&amount| amount > 0)
            })
            .flat_map(|contribution| {
                let start = offset;
                offset += contribution.input.get(&animal).copied().unwrap_or(0);
                let end = offset;
                let cooking = ImprovementGroup::CookingImprovement.contains(contribution.card);
                free.iter().filter_map(move |&(free_start, free_end)| {
                    let low = start.max(free_start);
                    let high = end.min(free_end);
                    (cooking && low < high).then_some((low, high))
                })
            })
            .collect()
    }
}
/// Completed receipt facts preserve physical provenance and causal card identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GoodsReceiptCause {
    Action,
    Breeding,
    Card { card: CardId },
    FieldHarvest,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoodsReceiveFact {
    pub goods: Inventory,
    pub from: crate::GoodsSource,
    pub cause: GoodsReceiptCause,
}
impl GoodsReceiveFact {
    pub(crate) fn action_origin<'a>(&'a self, action_space: Option<&'a str>) -> Option<&'a str> {
        match &self.from {
            crate::GoodsSource::ActionSpace { space } => Some(space),
            crate::GoodsSource::GeneralStock if self.cause == GoodsReceiptCause::Action => {
                action_space
            }
            _ => None,
        }
    }
}
/// Card-related observations supplied by the game boundary adapter. Frozen
/// operation results and live ownership facts remain typed and separate.
#[derive(Clone)]
pub enum WorkerActionRepeat {
    TakeAccumulation(Inventory),
    ResolveAction,
}

#[derive(Clone, Default)]
pub struct TriggerFacts<'a> {
    pub housed_offspring: Option<&'a Inventory>,
    pub divertible_pile: Option<&'a Inventory>,
    pub chisel_arrow_recipient: Option<usize>,
    pub disaster_dues_due: bool,
    pub grain_matched_birth: Option<Animal>,
    pub remaining_full_harvests: u32,
    pub skybridges: u32,
    pub vampire_accumulation: Option<Inventory>,
    pub person_used_action_space: bool,
    pub just_plowed_cells: &'a [crate::farm::CellId],
    pub round_card_players: [bool; crate::PLAYER_COUNT],
    pub card_worker_source: Option<crate::occupation_sources::RuleSource>,
    pub well_food_received_at_round_start: bool,
    pub vegetable_food_reduction: u32,
    pub village_school_offer: Option<(Vec<usize>, Vec<Good>, bool)>,
    pub village_school_funds_ability: bool,
    pub from_accumulation_space: bool,
    pub accumulating_good: Option<Good>,
    pub traveling_receipt_food: u32,
    pub can_pay_willow_wood: bool,
    pub owner_renovated_this_round: bool,
    pub actual_card_payment: Option<&'a Inventory>,
    pub family_took_one_accumulated_building_resource: bool,
    pub owner_unused_people_at_home: usize,
    pub first_paid_resource_claim: Option<Good>,
    pub largest_action_space_goods: Vec<Good>,
    /// Actual Food retained on cards whose stock is part of personal supply.
    pub owner_card_supply_food: u32,
    pub bountiful_harvest: Option<crate::bountiful_harvest::BountifulHarvestFacts>,
    pub source_play: Option<(crate::occupation_sources::RuleSource, u8)>,
    pub occupation_fee_discount_used: bool,
    pub twins_eligible: bool,
    pub final_placement_food: Option<u32>,
    pub owner_fence_marker: Option<&'a str>,
    pub owner: usize,
    pub owner_begging: u32,
    pub owner_hand_size: usize,
    pub worker_action_repeat: Option<WorkerActionRepeat>,
    pub owner_repayable_begging: u32,
    /// Successful body of this exact family-feed operation, after payment.
    pub normal_family_feed_completed: bool,
    pub glutton_points_used: u32,
    pub round_starting_player: Option<usize>,
    pub actor_round_position: Option<u8>,
    pub action_actor: Option<usize>,
    pub owner_family_feeding_food: u32,
    pub original_accumulation_receipt: bool,
    pub occupied_fishing_neighborhood: u32,
    pub owner_has_available_family: bool,
    /// Evidence only for the current regular action-use operation.
    pub completed_placement: Option<crate::WorkerPlacementFact>,
    pub family_growth: Option<&'a crate::FamilyGrowthFact>,
    pub action_receipts: Option<crate::ActionReceiptFacts<'a>>,
    pub goods_receipt: Option<&'a GoodsReceiveFact>,
    pub full_harvest_event_id: Option<u64>,
    pub resource_seller_receipt: Option<&'a Inventory>,
    /// Actual Food from the matching physical Traveling Players take.
    pub animal_purchase_budget: Option<u32>,
    /// Card that granted this bread-baking opportunity, frozen at completion.
    pub baking_source_card: Option<CardId>,
    pub owner_baking_marker: Option<&'a str>,
    pub owner_sleeps_late: bool,
    pub new_direct_action_resources: Vec<Good>,
    pub owner_final_action_available: bool,
    pub owner_completed_movement_action: bool,
    /// Recipe-level provenance from one simultaneous goods conversion.
    pub conversion_contributions: &'a [crate::ConversionContribution],
    pub deferred_conversion_output: Option<&'a Inventory>,
    /// Ordered original permissions; additional leaves supply an empty list.
    pub improvement_opportunities: Vec<ImprovementOpportunity>,
    pub school_replacement: Option<crate::schoolhouse::SchoolReplacement>,
    pub owner_cards: &'a [CardId],
    /// Physical occupations retained for action fees, including face-down cards.
    pub owner_occupation_count: u32,
    pub played_cards: &'a [CardId],
    /// Shuffled action-space identities indexed by their one-based round.
    pub round_action_spaces: &'a [String],
    /// The one successful physical layout result; absent before its random draw.
    pub green_action_layout: Option<&'a [String; 6]>,
    /// Frozen observations made when a work-phase boundary is entered.  This
    /// deliberately does not consult placements after worker return.
    pub work_phase: Option<&'a WorkPhaseFacts>,
    pub players: &'a [PlayerBoundaryFacts],
    /// Rank frozen by the triggering successful renovation in trace order.
    /// None for other boundaries or a repeated arrival by the same actor.
    pub renovation_rank: Option<u32>,
    pub source_uses: u32,
    pub finite_stock_remaining: u32,
    pub price_markers: Option<crate::styrian_oak::PriceMarkerFacts>,
    pub source_used_this_turn: bool,
    pub source_used_this_round: bool,
    pub newly_built_stables: &'a [crate::farm::CellId],
    pub converted_animal_claims: Option<&'a [crate::card_animals::ConvertedAnimalClaim]>,
    pub stored_card_goods: Option<&'a Inventory>,
    pub stored_card_markers: Option<&'a BTreeSet<Good>>,
    pub feeding_opportunity: Option<u64>,
    pub source_used_this_feeding: bool,
    pub source_used_this_full_harvest: bool,
    pub conversion_harvest_event_id: Option<u64>,
    pub source_resolved_this_window: bool,
    pub newly_fenced_unused_pastures: u32,
    pub between_actions: bool,
    pub owner_grain_square: bool,
    pub owner_used_family_growth_space: bool,
    pub action_adjacent_to_occupied_family_growth: bool,
    pub owner_births_before_play: u32,
    pub owner_grain_harvested_in_phase: u32,
    pub owner_emptied_crop_fields: u32,
    pub crop_rotation_sites: Vec<(crate::SowSite, crate::farm::Crop)>,
    pub pawnable_improvements: Vec<(CardId, u32)>,
    pub room_marker_choices: &'a [crate::farm::CellId],
}
#[derive(Clone, Default)]
pub struct PlayerBoundaryFacts {
    pub occupations: Option<u32>,
    pub rooms: u32,
    pub family_members: u32,
    pub inventory: Inventory,
    pub unused_farm_spaces: u32,
}
pub(crate) fn covetous_farmer_resources(
    owner: usize,
    players: &[PlayerBoundaryFacts],
) -> Vec<Inventory> {
    let Some(player) = players.get(owner) else {
        return vec![];
    };
    [Good::Wood, Good::Clay, Good::Reed, Good::Stone]
        .into_iter()
        .filter(|good| {
            player.inventory.get(good).copied().unwrap_or(0) == 0
                && players.iter().enumerate().all(|(seat, opponent)| {
                    seat == owner
                        || opponent
                            .inventory
                            .get(good)
                            .is_some_and(|&quantity| quantity > 0)
                })
        })
        .map(|good| goods(&[(good, 1)]))
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkPhaseFacts {
    pub players: Vec<WorkPhasePlayerFacts>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub growth_and_build_spaces_full: bool,
    pub wood_accumulation: u32,
    pub forest_wood_accumulation: u32,
    pub clay_accumulation: u32,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkPhasePlayerFacts {
    #[serde(default, skip_serializing_if = "is_zero_resource_gain")]
    pub building_resources_gained: u64,
    pub spaces: Vec<String>,
    pub worked_people: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_lowest_occupied_round_space: bool,
    pub start_unused_farm_spaces: u32,
    pub end_unused_farm_spaces: u32,
    pub built_stable_on_action_space: bool,
    pub built_fences_on_action_space: bool,
}
fn is_zero_resource_gain(value: &u64) -> bool {
    *value == 0
}

impl<'a> TriggerFacts<'a> {
    fn dairy_animal_leader(&self) -> Option<usize> {
        let herd = |facts: &PlayerBoundaryFacts| {
            let count = |good: Good| u64::from(facts.inventory.get(&good).copied().unwrap_or(0));
            count(Good::Sheep) + 2 * count(Good::Cattle)
        };
        let highest = self
            .players
            .iter()
            .map(herd)
            .max()
            .filter(|&count| count > 0)?;
        if self
            .players
            .get(self.owner)
            .is_some_and(|owner| herd(owner) == highest)
        {
            return Some(self.owner);
        }
        let mut leaders = self
            .players
            .iter()
            .enumerate()
            .filter(|(_, facts)| herd(facts) == highest);
        let (winner, _) = leaders.next()?;
        leaders.next().is_none().then_some(winner)
    }
    fn round_action_space(&self, round: u8) -> Option<&'a str> {
        round
            .checked_sub(1)
            .and_then(|index| self.round_action_spaces.get(usize::from(index)))
            .map(String::as_str)
    }
}
fn work_player<'a>(ctx: &'a TriggerContext<'_>) -> Option<&'a WorkPhasePlayerFacts> {
    ctx.card_facts.work_phase?.players.get(ctx.card_facts.owner)
}
/// The engine's action-space topology.  Coordinates intentionally cover only
/// printed spaces represented by this ruleset; unlisted spaces cannot create a
/// false adjacency/column result.  The Fishing column is source-confirmed:
/// forest, clay pit, reed bank, Fishing.
pub(crate) fn action_space_position(
    space: &str,
    rounds: &[String],
    green: Option<&[String; 6]>,
) -> Option<(u8, i8, i8)> {
    if let Some(round) = rounds.iter().position(|id| id == space) {
        return Some(match round {
            0 => (1, 0, 0),
            1 => (1, 1, 0),
            2 => (1, 1, 1),
            3 => (1, 1, 2),
            4 => (1, 2, 0),
            5 => (1, 2, 1),
            6 => (1, 2, 2),
            7 => (2, 0, 0),
            8 => (2, 0, 1),
            9 => (2, 1, 0),
            10 => (2, 1, 1),
            11 => (2, 2, 0),
            12 => (2, 2, 1),
            13 => (2, 3, 0),
            _ => return None,
        });
    }
    if crate::board_layout::GREEN_ACTIONS.contains(&space) {
        let index = green?.iter().position(|id| id == space)?;
        return Some((0, (index % 2) as i8, (index / 2) as i8));
    }
    if let Some(row) = crate::board_layout::FIXED_LEFT
        .iter()
        .position(|&id| id == space)
    {
        return Some((0, 2, row as i8));
    }
    Some(match space {
        "forest" => (1, 0, 1),
        "clay_pit" => (1, 0, 2),
        "reed_bank" => (1, 0, 3),
        "fishing" => (1, 0, 4),
        _ => return None,
    })
}
pub(crate) fn action_space_board(space: &str, rounds: &[String]) -> Option<u8> {
    if crate::board_layout::GREEN_ACTIONS.contains(&space) {
        Some(0)
    } else {
        action_space_position(space, rounds, None).map(|p| p.0)
    }
}
pub(crate) fn all_placed_on_one_board<'a>(
    spaces: impl IntoIterator<Item = Option<&'a str>>,
    rounds: &[String],
) -> bool {
    let mut boards = spaces
        .into_iter()
        .map(|space| space.and_then(|space| action_space_board(space, rounds)));
    let Some(Some(first)) = boards.next() else {
        return false;
    };
    boards.all(|board| board == Some(first))
}

fn has_owned_adjacency(spaces: &[String], rounds: &[String], green: Option<&[String; 6]>) -> bool {
    spaces.iter().enumerate().any(|(index, left)| {
        spaces[index + 1..]
            .iter()
            .any(|right| topology_edge(left, right, rounds, green))
    })
}
/// Original board columns have unequal heights. Their orthogonal neighbours
/// are therefore modeled as explicit undirected edges, rather than inferred
/// from coordinates.
pub(crate) fn action_space_directly_above(
    upper: &str,
    lower: &str,
    rounds: &[String],
    green: Option<&[String; 6]>,
) -> bool {
    action_space_position(upper, rounds, green).is_some_and(|(board, x, y)| {
        action_space_position(lower, rounds, green) == Some((board, x, y + 1))
    })
}

pub(crate) fn topology_edge(
    left: &str,
    right: &str,
    rounds: &[String],
    green: Option<&[String; 6]>,
) -> bool {
    if left == right {
        return false;
    }
    if crate::board_layout::GREEN_ACTIONS.contains(&left)
        || crate::board_layout::GREEN_ACTIONS.contains(&right)
    {
        let locate = |space: &str| green.and_then(|order| order.iter().position(|id| id == space));
        let touches_fixed = |index: usize, fixed: &str| {
            index % 2 == 1
                && crate::board_layout::FIXED_LEFT
                    .iter()
                    .position(|&id| id == fixed)
                    .is_some_and(|row| row / 2 == index / 2)
        };
        return match (locate(left), locate(right)) {
            (Some(a), Some(b)) => a / 2 == b / 2 || (a % 2 == b % 2 && a.abs_diff(b) == 2),
            (Some(index), None) => touches_fixed(index, right),
            (None, Some(index)) => touches_fixed(index, left),
            (None, None) => false,
        };
    }
    let node = |space: &str| -> Option<String> {
        rounds
            .iter()
            .position(|round| round == space)
            .map(|index| format!("round{}", index + 1))
            .or_else(|| action_space_position(space, rounds, green).map(|_| space.to_owned()))
    };
    let (Some(left), Some(right)) = (node(left), node(right)) else {
        return false;
    };
    const EDGES: &[(&str, &str)] = &[
        ("build_rooms_or_stables", "starting_player"),
        ("starting_player", "grain_seeds"),
        ("grain_seeds", "plow_field"),
        ("plow_field", "occupation"),
        ("occupation", "day_laborer"),
        ("round1", "forest"),
        ("forest", "clay_pit"),
        ("clay_pit", "reed_bank"),
        ("reed_bank", "fishing"),
        ("round2", "round3"),
        ("round3", "round4"),
        ("round5", "round6"),
        ("round6", "round7"),
        ("round8", "round9"),
        ("round10", "round11"),
        ("round12", "round13"),
        ("build_rooms_or_stables", "round1"),
        ("starting_player", "round1"),
        ("grain_seeds", "forest"),
        ("plow_field", "clay_pit"),
        ("occupation", "reed_bank"),
        ("day_laborer", "fishing"),
        ("round1", "round2"),
        ("forest", "round3"),
        ("clay_pit", "round3"),
        ("reed_bank", "round4"),
        ("fishing", "round4"),
        ("round2", "round5"),
        ("round3", "round6"),
        ("round4", "round7"),
        ("round5", "round8"),
        ("round6", "round8"),
        ("round6", "round9"),
        ("round7", "round9"),
        ("round8", "round10"),
        ("round9", "round11"),
        ("round10", "round12"),
        ("round11", "round13"),
        ("round12", "round14"),
        ("round13", "round14"),
    ];
    EDGES
        .iter()
        .any(|&(a, b)| (left == a && right == b) || (left == b && right == a))
}
fn indexed_ability(id: CardId, index: usize) -> Result<Ability, CardError> {
    card(id)?
        .abilities
        .into_iter()
        .nth(index)
        .ok_or(CardError::UnknownAbility)
}

fn printed_cost_includes(id: CardId, good: Good) -> Result<bool, CardError> {
    Ok(card(id)?.cost.contains_printed_resource(good))
}
pub(crate) fn family_growth_space(space: &str, round: u8) -> bool {
    matches!(
        space,
        "family_growth_then_minor" | "family_growth_without_room"
    ) || space == "p5_occupation_or_family_growth" && round >= 5
}
const WELL_IMPROVEMENTS: &[CardId] = &[
    CardId::Well,
    CardId::PulleyWell,
    CardId::VillageWell,
    CardId::BackyardWell,
    CardId::LaGraceFountain,
    CardId::MarketFountain,
];

pub(crate) fn is_well_improvement(card: CardId) -> bool {
    WELL_IMPROVEMENTS.contains(&card)
}

const OVENS: [CardId; 6] = [
    CardId::ClayOven,
    CardId::StoneOven,
    CardId::WoodFiredOven,
    CardId::BakersOven,
    CardId::BeehiveOven,
    CardId::CastIronOven,
];

fn matches_trigger(id: CardId, a: &Ability, ctx: &TriggerContext<'_>) -> bool {
    // A card activated by this card-play has already missed that operation's
    // after window. Existing cards may react; the card just played may not.
    !(a.trigger.target == Target::CardPlay
        && a.trigger.boundary == Boundary::After
        && ctx.played_card == Some(id)
        && !matches!(
            a.selector,
            Selector::OwnerImprovementPlayIncludingSelf | Selector::OwnerSourcePlay
        ))
        && a.trigger.target == ctx.target
        && a.trigger.boundary == ctx.boundary
        && match a.selector {
            Selector::Owner => ctx.actor_is_owner,
            Selector::OwnerVegetableReceiptOutsideFullHarvest => {
                ctx.actor_is_owner
                    && ctx.card_facts.full_harvest_event_id.is_none()
                    && ctx.card_facts.goods_receipt.is_some_and(|receipt| {
                        receipt.goods.get(&Good::Vegetable).copied().unwrap_or(0) > 0
                    })
            }
            Selector::OwnerVegetableReceiptFromActionOrMinor => {
                ctx.actor_is_owner
                    && ctx.card_facts.goods_receipt.is_some_and(|receipt| {
                        receipt.goods.get(&Good::Vegetable).copied().unwrap_or(0) > 0
                            && match receipt.cause {
                                GoodsReceiptCause::Action => true,
                                GoodsReceiptCause::Card { card } => {
                                    metadata(card).kind == CardKind::MinorImprovement
                                }
                                GoodsReceiptCause::FieldHarvest | GoodsReceiptCause::Breeding => {
                                    false
                                }
                            }
                    })
            }
            Selector::OwnerActionFoodReceipt { spaces } => {
                ctx.actor_is_owner
                    && ctx
                        .action_space
                        .is_some_and(|space| spaces.contains(&space))
                    && ctx.card_facts.goods_receipt.is_some_and(|receipt| {
                        receipt.cause == GoodsReceiptCause::Action
                            && receipt
                                .goods
                                .get(&Good::Food)
                                .is_some_and(|amount| *amount > 0)
                    })
            }
            Selector::OwnerAdjacentToOccupiedFamilyGrowth => {
                ctx.actor_is_owner && ctx.card_facts.action_adjacent_to_occupied_family_growth
            }
            Selector::OwnerMarkedFenceActionSpace => {
                ctx.actor_is_owner
                    && ctx.card_facts.owner_fence_marker.is_some()
                    && ctx.action_space == ctx.card_facts.owner_fence_marker
            }
            Selector::OwnerSourcePlay => ctx.actor_is_owner && ctx.played_card == Some(id),
            Selector::OwnerCardWorkerPlacement => {
                ctx.actor_is_owner
                    && ctx.card_facts.card_worker_source.is_some_and(|source| {
                        source.card() == id && source.user() == ctx.card_facts.owner
                    })
            }
            Selector::OwnerPositiveGrainHarvest => {
                ctx.actor_is_owner && ctx.card_facts.owner_grain_harvested_in_phase > 0
            }
            Selector::OwnerReceiptFromSource => {
                ctx.actor_is_owner
                    && ctx.card_facts.goods_receipt.is_some_and(|receipt| {
                        receipt.cause == GoodsReceiptCause::Card { card: id }
                    })
            }

            Selector::OwnerEmptiedCropFields => {
                ctx.actor_is_owner && ctx.card_facts.owner_emptied_crop_fields > 0
            }
            Selector::OwnerFamilyGrowthSpace => {
                ctx.actor_is_owner
                    && ctx.card_facts.completed_placement.is_some()
                    && ctx
                        .action_space
                        .is_some_and(|space| family_growth_space(space, ctx.round))
            }
            Selector::OwnerActionSpace { space } => {
                ctx.actor_is_owner && ctx.action_space == Some(space)
            }
            Selector::OwnerActionSpaceAny { ref spaces } => {
                ctx.actor_is_owner
                    && ctx
                        .action_space
                        .is_some_and(|space| spaces.contains(&space))
            }
            Selector::OwnerActionSpaceOrRoundCard { ref spaces, round } => {
                ctx.actor_is_owner
                    && ctx.action_space.is_some_and(|space| {
                        spaces.contains(&space)
                            || ctx.card_facts.round_action_space(round) == Some(space)
                    })
            }
            Selector::OtherPlayerActionSpace { space } => {
                !ctx.actor_is_owner && ctx.action_space == Some(space)
            }
            Selector::AnyPlayerActionSpace { space } => ctx.action_space == Some(space),
            Selector::OwnerMinorImprovementPlay => {
                ctx.actor_is_owner
                    && ctx.played_card.is_some_and(|card| {
                        is_minor_improvement_for(card, ctx.card_facts.owner_cards, ctx.owner_farm)
                    })
            }
            Selector::OwnerMinorImprovementOpportunityPlay => {
                ctx.actor_is_owner
                    && (ctx.card_facts.school_replacement.is_some()
                        || ctx.played_card.is_some_and(|card| {
                            is_minor_improvement_for(
                                card,
                                ctx.card_facts.owner_cards,
                                ctx.owner_farm,
                            )
                        }))
            }
            Selector::OwnerImprovementOpportunityPlay => {
                ctx.actor_is_owner
                    && (ctx.card_facts.school_replacement.is_some()
                        || ctx.played_card.is_some_and(|card| {
                            matches!(
                                metadata(card).kind,
                                CardKind::MinorImprovement | CardKind::MajorImprovement
                            )
                        }))
            }
            Selector::OwnerImprovementPlay => {
                ctx.actor_is_owner
                    && ctx.played_card.is_some_and(|card| {
                        matches!(
                            metadata(card).kind,
                            CardKind::MinorImprovement | CardKind::MajorImprovement
                        )
                    })
            }
            Selector::OwnerImprovementPlayIncludingSelf => {
                ctx.actor_is_owner
                    && ctx.played_card.is_some_and(|card| {
                        matches!(
                            metadata(card).kind,
                            CardKind::MinorImprovement | CardKind::MajorImprovement
                        )
                    })
            }
            Selector::OwnerCurrentRoundActionSpace => {
                ctx.actor_is_owner
                    && ctx.action_space.is_some()
                    && ctx.action_space == ctx.current_round_action_space
            }
            Selector::OtherPlayerCardPlay { card } => {
                !ctx.actor_is_owner && ctx.played_card == Some(card)
            }
            Selector::OtherPlayerOccupationFeeDiscount => {
                !ctx.actor_is_owner
                    && ctx.card_facts.occupation_fee_discount_used
                    && ctx
                        .played_card
                        .is_some_and(|card| metadata(card).kind == CardKind::Occupation)
            }
            Selector::OtherPlayerOccupationPlay => {
                !ctx.actor_is_owner
                    && ctx.played_card.is_some_and(|card| {
                        metadata(card).kind == CardKind::Occupation
                            && (!matches!(card, CardId::JobSeeker | CardId::JourneymanThatcher)
                                || ctx.boundary == Boundary::Before)
                    })
            }
            Selector::OwnerOccupationPlay => {
                ctx.actor_is_owner
                    && ctx.played_card.is_some_and(|card| {
                        metadata(card).kind == CardKind::Occupation
                            && (!matches!(card, CardId::JobSeeker | CardId::JourneymanThatcher)
                                || ctx.boundary == Boundary::Before)
                    })
            }
            Selector::OwnerActionBranch { space, branch } => {
                ctx.actor_is_owner
                    && ctx.action_space == Some(space)
                    && ctx.completed_action_branches.contains(&branch)
            }
            Selector::OtherPlayerActionBranch { space, branch } => {
                !ctx.actor_is_owner
                    && ctx.action_space == Some(space)
                    && ctx.completed_action_branches.contains(&branch)
            }
            Selector::AnyPlayerActionBranch { space, branch } => {
                ctx.action_space == Some(space) && ctx.completed_action_branches.contains(&branch)
            }
            Selector::OwnerTakeFromAction { good } => {
                ctx.actor_is_owner
                    && ctx.cause_is_action
                    && (ctx.taken.contains_key(&good) || ctx.take_requested_goods.contains(&good))
            }
            Selector::OwnerTakeFromActionAny { ref goods } => {
                ctx.actor_is_owner
                    && ctx.cause_is_action
                    && goods.iter().any(|good| {
                        ctx.taken.contains_key(good) || ctx.take_requested_goods.contains(good)
                    })
            }
            Selector::OwnerTakeFromActionSpace { good } => {
                ctx.actor_is_owner && ctx.taken_from_action_space.contains_key(&good)
            }
            Selector::OwnerTakeOrRetainedFromAction { good } => {
                ctx.actor_is_owner
                    && ctx.cause_is_action
                    && (ctx.taken.get(&good).is_some_and(|amount| *amount > 0)
                        || ctx.retained_from_action_space.is_some_and(|goods| {
                            goods.get(&good).is_some_and(|amount| *amount > 0)
                        }))
            }
            Selector::OwnerTakeOrRetainedFromActionSpace { good } => {
                ctx.actor_is_owner
                    && ctx.cause_is_action
                    && (ctx
                        .taken_from_action_space
                        .get(&good)
                        .is_some_and(|amount| *amount > 0)
                        || ctx.retained_from_action_space.is_some_and(|goods| {
                            goods.get(&good).is_some_and(|amount| *amount > 0)
                        }))
            }
            Selector::OwnerTakeFromActionSpaceAny { ref goods } => {
                ctx.actor_is_owner
                    && goods
                        .iter()
                        .any(|good| ctx.taken_from_action_space.contains_key(good))
            }
            Selector::OtherPlayer => !ctx.actor_is_owner,
            Selector::OtherPlayerPositiveBreadBake => {
                !ctx.actor_is_owner
                    && ctx
                        .actual_conversion_input
                        .get(&Good::Grain)
                        .copied()
                        .unwrap_or(0)
                        > 0
            }
            Selector::OwnerPositiveBreadBake => {
                ctx.actor_is_owner
                    && ctx
                        .actual_conversion_input
                        .get(&Good::Grain)
                        .copied()
                        .unwrap_or(0)
                        > 0
            }
            Selector::OwnerBreadBakeWithoutEquipment { card } => {
                ctx.actor_is_owner
                    && ctx
                        .actual_conversion_input
                        .get(&Good::Grain)
                        .copied()
                        .unwrap_or(0)
                        > 0
                    && !ctx.card_facts.conversion_contributions.iter().any(|c| {
                        c.card == card && c.input.get(&Good::Grain).copied().unwrap_or(0) > 0
                    })
            }
            Selector::OwnerBreadBakeExceptSource { card } => {
                ctx.actor_is_owner
                    && ctx
                        .actual_conversion_input
                        .get(&Good::Grain)
                        .copied()
                        .unwrap_or(0)
                        > 0
                    && ctx.card_facts.baking_source_card != Some(card)
            }
            Selector::AnyPlayer => true,
            Selector::AnyPlayerCardPlay { ref cards } => ctx
                .played_card
                .is_some_and(|played_card| cards.contains(&played_card)),
            Selector::OwnerCardPlay { ref cards } => {
                ctx.actor_is_owner
                    && ctx
                        .played_card
                        .is_some_and(|played_card| cards.contains(&played_card))
            }
            Selector::AnyBreadIconImprovementPlayed | Selector::OwnerBreadIconImprovementPlayed => {
                (ctx.actor_is_owner || a.selector == Selector::AnyBreadIconImprovementPlayed)
                    && ctx.played_card.is_some_and(|card| {
                        matches!(
                            metadata(card).kind,
                            CardKind::MajorImprovement | CardKind::MinorImprovement
                        ) && has_bread_icon(card)
                    })
            }
            Selector::OwnerConversionByPanIconImprovement => {
                ctx.actor_is_owner
                    && if ctx.card_facts.conversion_contributions.is_empty() {
                        ctx.conversion_source_card.is_some_and(has_pan_icon)
                    } else {
                        ctx.card_facts.conversion_contributions.iter().any(|c| {
                            has_pan_icon(c.card)
                                && c.output.get(&Good::Food).copied().unwrap_or(0) > 0
                        })
                    }
            }
            Selector::OwnerBuildingResourceToFoodByImprovement => {
                ctx.actor_is_owner
                    && if ctx.card_facts.conversion_contributions.is_empty() {
                        ctx.conversion_source_card.is_some_and(|card| {
                            improvement_building_resource_conversion(
                                card,
                                ctx.actual_conversion_input,
                                ctx.actual_conversion_output,
                            )
                        })
                    } else {
                        ctx.card_facts
                            .conversion_contributions
                            .iter()
                            .any(|contribution| {
                                improvement_building_resource_conversion(
                                    contribution.card,
                                    &contribution.input,
                                    &contribution.output,
                                )
                            })
                    }
            }
            Selector::OwnerGoodToFoodConversion { good } => {
                ctx.actor_is_owner
                    && if ctx.card_facts.conversion_contributions.is_empty() {
                        ctx.actual_conversion_input.get(&good).copied().unwrap_or(0) > 0
                            && ctx
                                .actual_conversion_output
                                .get(&Good::Food)
                                .copied()
                                .unwrap_or(0)
                                > 0
                    } else {
                        ctx.card_facts
                            .conversion_contributions
                            .iter()
                            .any(|contribution| {
                                contribution.input.get(&good).copied().unwrap_or(0) > 0
                                    && contribution.output.get(&Good::Food).copied().unwrap_or(0)
                                        > 0
                            })
                    }
            }
            Selector::OwnerGoodToFoodConversionByCards { good, ref cards }
            | Selector::OtherPlayerGoodToFoodConversionByCards { good, ref cards } => {
                ctx.actor_is_owner
                    == matches!(
                        a.selector,
                        Selector::OwnerGoodToFoodConversionByCards { .. }
                    )
                    && (if ctx.card_facts.conversion_contributions.is_empty() {
                        ctx.conversion_source_card
                            .is_some_and(|card| cards.contains(&card))
                    } else {
                        ctx.card_facts.conversion_contributions.iter().any(|c| {
                            cards.contains(&c.card)
                                && c.input.get(&good).copied().unwrap_or(0) > 0
                                && c.output.get(&Good::Food).copied().unwrap_or(0) > 0
                        })
                    })
                    && ctx.actual_conversion_input.get(&good).copied().unwrap_or(0) > 0
                    && ctx
                        .actual_conversion_output
                        .get(&Good::Food)
                        .copied()
                        .unwrap_or(0)
                        > 0
            }
            Selector::OwnerCropToFoodConversion => {
                ctx.actor_is_owner
                    && [Good::Grain, Good::Vegetable]
                        .into_iter()
                        .any(|good| ctx.food_conversion_input(good, true) > 0)
            }
            Selector::OwnerAnimalToFoodConversion => {
                ctx.actor_is_owner
                    && [Good::Sheep, Good::Boar, Good::Cattle]
                        .into_iter()
                        .any(|animal| ctx.animal_to_food_input(animal) > 0)
            }
            Selector::OtherPlayerAnimalToFoodConversion => {
                !ctx.actor_is_owner
                    && [Good::Sheep, Good::Boar, Good::Cattle]
                        .into_iter()
                        .any(|animal| ctx.animal_to_food_input(animal) > 0)
            }
        }
}
fn scoped_conversion(
    selector: &Selector,
    ctx: &TriggerContext<'_>,
) -> Option<(Inventory, Inventory)> {
    if ctx.card_facts.conversion_contributions.is_empty() {
        return None;
    }
    let mut input = Inventory::new();
    let mut output = Inventory::new();
    for contribution in ctx.card_facts.conversion_contributions {
        let selected = match selector {
            Selector::OwnerBuildingResourceToFoodByImprovement => {
                improvement_building_resource_conversion(
                    contribution.card,
                    &contribution.input,
                    &contribution.output,
                )
            }
            Selector::OwnerConversionByPanIconImprovement => {
                has_pan_icon(contribution.card)
                    && contribution.output.get(&Good::Food).copied().unwrap_or(0) > 0
            }
            Selector::OwnerGoodToFoodConversionByCards { cards, .. }
            | Selector::OtherPlayerGoodToFoodConversionByCards { cards, .. } => {
                cards.contains(&contribution.card)
                    && contribution.output.get(&Good::Food).copied().unwrap_or(0) > 0
            }
            Selector::OwnerGoodToFoodConversion { good } => {
                contribution.input.get(good).copied().unwrap_or(0) > 0
                    && contribution.output.get(&Good::Food).copied().unwrap_or(0) > 0
            }
            Selector::OwnerCropToFoodConversion => {
                contribution.output.get(&Good::Food).copied().unwrap_or(0) > 0
                    || contribution
                        .deferred_output
                        .get(&Good::Food)
                        .copied()
                        .unwrap_or(0)
                        > 0
            }
            Selector::OwnerAnimalToFoodConversion | Selector::OtherPlayerAnimalToFoodConversion => {
                contribution.output.get(&Good::Food).copied().unwrap_or(0) > 0
            }
            _ => contribution.output.get(&Good::Food).copied().unwrap_or(0) > 0,
        };
        if selected {
            for (&good, &amount) in &contribution.input {
                *input.entry(good).or_default() += amount;
            }
            for (&good, &amount) in &contribution.output {
                *output.entry(good).or_default() += amount;
            }
        }
    }
    Some((input, output))
}
fn improvement_building_resource_conversion(
    card: CardId,
    input: &Inventory,
    output: &Inventory,
) -> bool {
    matches!(
        metadata(card).kind,
        CardKind::MajorImprovement | CardKind::MinorImprovement
    ) && input
        .iter()
        .any(|(&good, &amount)| is_building_resource(good) && amount > 0)
        && output.get(&Good::Food).copied().unwrap_or(0) > 0
}
/// Freeze eligibility only, without dropping a candidate whose condition is false.
pub fn trigger_eligible(
    id: CardId,
    index: usize,
    ctx: &TriggerContext<'_>,
) -> Result<bool, CardError> {
    check_round(ctx.round)?;
    Ok(matches_trigger(id, &indexed_ability(id, index)?, ctx))
}
/// Re-evaluate one selected ability against the supplied current context.
/// Source usage comes from the current activation. Conversion limits use their
/// separate quote API. This never resolves a sibling ability on the same card.
pub fn trigger_effect(
    id: CardId,
    index: usize,
    ctx: &TriggerContext<'_>,
) -> Result<Option<Effect>, CardError> {
    check_round(ctx.round)?;
    let a = indexed_ability(id, index)?;
    if !matches_trigger(id, &a, ctx) {
        return Ok(None);
    }
    if matches!(a.limit, Limit::OncePerFeedingOpportunity)
        && (ctx.card_facts.feeding_opportunity.is_none() || ctx.card_facts.source_used_this_feeding)
        || matches!(a.limit, Limit::OncePerFullHarvest)
            && (ctx.card_facts.conversion_harvest_event_id.is_none()
                || ctx.card_facts.source_used_this_full_harvest)
        || matches!(a.limit, Limit::OncePerSource) && ctx.card_facts.source_uses > 0
        || matches!(a.limit, Limit::TimesPerSource { maximum } if ctx.card_facts.source_uses >= maximum)
        || matches!(a.limit, Limit::OncePerWorkTurn)
            && (ctx.card_facts.source_used_this_turn || ctx.card_facts.source_resolved_this_window)
        || matches!(a.limit, Limit::OncePerBoundary) && ctx.card_facts.source_resolved_this_window
        || matches!(a.limit, Limit::OncePerRound) && ctx.card_facts.source_used_this_round
    {
        return Ok(None);
    }
    let scoped = scoped_conversion(&a.selector, ctx);
    let mut context = ctx.clone();
    if let Some((input, output)) = &scoped {
        context.actual_conversion_input = input;
        context.actual_conversion_output = output;
    }
    let ctx = &context;
    match &a.condition {
        Condition::BorrowedRoundGrant {
            played_by,
            due_round,
        } if ctx.round != *due_round
            || !ctx.card_facts.source_play.is_some_and(|(source, round)| {
                matches!(
                    source,
                    crate::occupation_sources::RuleSource::Borrowed { .. }
                ) && round <= *played_by
            }) =>
        {
            return Ok(None);
        }
        Condition::OwnerFinalPlacementAction
            if !ctx.card_facts.owner_final_action_available
                || ctx.card_facts.completed_placement.is_none() =>
        {
            return Ok(None);
        }
        Condition::OwnerFinalMovementAction if !ctx.card_facts.owner_completed_movement_action => {
            return Ok(None);
        }
        Condition::PersonUsedActionSpace if !ctx.card_facts.person_used_action_space => {
            return Ok(None);
        }
        Condition::OwnerLastPersonPlacement
            if !ctx
                .card_facts
                .completed_placement
                .is_some_and(|fact| fact.last_person) =>
        {
            return Ok(None);
        }

        Condition::LoveGardenGrowth
            if ctx.owner_farm.rooms <= ctx.owner_farm.family_members
                || !ctx
                    .card_facts
                    .work_phase
                    .is_some_and(|facts| facts.growth_and_build_spaces_full) =>
        {
            return Ok(None);
        }
        Condition::OwnerOnLowestOccupiedRoundSpace
            if !work_player(ctx).is_some_and(|p| p.on_lowest_occupied_round_space) =>
        {
            return Ok(None);
        }
        Condition::OwnerHasGrainFieldSquare if !ctx.card_facts.owner_grain_square => {
            return Ok(None);
        }
        Condition::OwnerUsedFamilyGrowthSpaceThisRound
            if !ctx.card_facts.owner_used_family_growth_space =>
        {
            return Ok(None);
        }
        Condition::OwnerActionStoneAdvanceAvailable
            if !ctx.card_facts.action_receipts.is_some_and(|facts| {
                facts.cause.player == ctx.card_facts.owner
                    && facts.goods.taken.get(&Good::Stone).copied().unwrap_or(0) > 0
                    && facts.advance.is_none()
            }) =>
        {
            return Ok(None);
        }
        Condition::OwnerActionAdvanceFeeDue
            if !ctx.card_facts.action_receipts.is_some_and(|facts| {
                facts.cause.player == ctx.card_facts.owner
                    && facts
                        .advance
                        .is_some_and(|advance| advance.source.card() == id && advance.fee_due())
            }) =>
        {
            return Ok(None);
        }
        Condition::OwnerHasBeeStable if !ctx.owner_farm.has_bee_stable => return Ok(None),
        Condition::OwnerOnlyTwoRoomHome
            if ctx.owner_farm.rooms != 2
                || ctx.card_facts.players.get(ctx.card_facts.owner).is_none()
                || !ctx
                    .card_facts
                    .players
                    .iter()
                    .enumerate()
                    .all(|(player, facts)| {
                        if player == ctx.card_facts.owner {
                            facts.rooms == 2
                        } else {
                            facts.rooms > 2
                        }
                    }) =>
        {
            return Ok(None);
        }
        Condition::OnActionSpace { spaces } => {
            if ctx
                .action_space
                .is_none_or(|space| !spaces.contains(&space))
            {
                return Ok(None);
            }
        }
        Condition::SuccessfulFamilyGrowth
            if !ctx
                .card_facts
                .family_growth
                .is_some_and(|growth| growth.offspring_count() > 0) =>
        {
            return Ok(None);
        }
        Condition::SuccessfulFamilyGrowthAction
            if !ctx.card_facts.family_growth.is_some_and(|growth| {
                !matches!(
                    growth.origin,
                    crate::rounds::FamilyGrowthOrigin::ImmediateAdult { .. }
                ) && growth.offspring_count() > 0
            }) =>
        {
            return Ok(None);
        }
        Condition::FoodReceivedFromWellAtRoundStart
            if !ctx.card_facts.well_food_received_at_round_start =>
        {
            return Ok(None);
        }
        Condition::FamilyFedNormallyInRound { round }
            if ctx.round != *round || !ctx.card_facts.normal_family_feed_completed =>
        {
            return Ok(None);
        }
        Condition::BakingOnOwnerMarkedActionSpace => {
            if ctx.action_space.is_none() || ctx.action_space != ctx.card_facts.owner_baking_marker
            {
                return Ok(None);
            }
        }
        Condition::FamilyGrowthAction => {
            if !ctx.card_facts.family_growth.is_some_and(|fact| {
                matches!(
                    fact.origin,
                    crate::rounds::FamilyGrowthOrigin::ActionSpace
                        | crate::rounds::FamilyGrowthOrigin::CardEffect { .. }
                ) && fact.after_count > fact.before_count
            }) {
                return Ok(None);
            }
        }
        Condition::FamilyGrowthFromActionSpace => {
            if !ctx.card_facts.family_growth.is_some_and(|fact| {
                matches!(fact.origin, crate::rounds::FamilyGrowthOrigin::ActionSpace)
            }) {
                return Ok(None);
            }
        }
        Condition::NoFaceUpOccupations
            if ctx
                .card_facts
                .owner_cards
                .iter()
                .copied()
                .any(counts_as_occupation) =>
        {
            return Ok(None);
        }
        Condition::Always => {}
        Condition::DuringHarvestFeeding if ctx.card_facts.feeding_opportunity.is_none() => {
            return Ok(None);
        }
        Condition::NewPastureWithPreviouslyUnusedCell
            if ctx.card_facts.newly_fenced_unused_pastures == 0
                || ctx.farm_change.fences_built == 0 =>
        {
            return Ok(None);
        }
        Condition::OwnerHasBreadIconImprovement
            if !ctx
                .card_facts
                .owner_cards
                .iter()
                .any(|&card| has_bread_icon(card)) =>
        {
            return Ok(None);
        }
        Condition::OwnerLacksGood { good }
            if ctx.owner_inventory.get(good).copied().unwrap_or(0) > 0 =>
        {
            return Ok(None);
        }
        Condition::OwnerHasAtLeast { good, amount }
            if ctx.owner_inventory.get(good).copied().unwrap_or(0) < *amount =>
        {
            return Ok(None);
        }
        Condition::ActualTakenAtLeast { good, amount }
            if ctx.taken.get(good).copied().unwrap_or(0) < *amount =>
        {
            return if id == CardId::Woodcutter {
                Err(CardError::UnresolvedZeroWoodTake)
            } else {
                Ok(None)
            };
        }
        Condition::ActualTakenAtLeastEach { goods, amount }
            if goods
                .iter()
                .any(|good| ctx.taken.get(good).copied().unwrap_or(0) < *amount) =>
        {
            return Ok(None);
        }
        Condition::ActualTakenOnly { good, amount }
            if ctx.taken.get(good).copied().unwrap_or(0) < *amount
                || ctx
                    .taken
                    .iter()
                    .any(|(taken_good, taken_amount)| taken_good != good && *taken_amount > 0) =>
        {
            return Ok(None);
        }
        Condition::ActualTakenAtLeastAny { goods, amount }
            if !goods
                .iter()
                .any(|good| ctx.taken.get(good).copied().unwrap_or(0) >= *amount) =>
        {
            return Ok(None);
        }
        Condition::TakenFromActionSpaceAtLeast { good, amount }
            if ctx.taken_from_action_space.get(good).copied().unwrap_or(0) < *amount =>
        {
            return Ok(None);
        }
        Condition::TakenFromActionSpaceAtLeastAny { goods, amount }
            if !goods.iter().any(|good| {
                ctx.taken_from_action_space.get(good).copied().unwrap_or(0) >= *amount
            }) =>
        {
            return Ok(None);
        }
        Condition::TakenFromActionSpaceOnly { good, amount }
            if ctx.taken_from_action_space.get(good).copied().unwrap_or(0) < *amount
                || ctx
                    .taken_from_action_space
                    .iter()
                    .any(|(taken_good, taken_amount)| taken_good != good && *taken_amount > 0) =>
        {
            return Ok(None);
        }
        Condition::TakenFromActionSpaceExactly { good, amount }
            if ctx.taken_from_action_space.get(good).copied().unwrap_or(0) != *amount =>
        {
            return Ok(None);
        }
        Condition::TakenFromActionSpaceRange {
            good,
            minimum,
            maximum,
        } if {
            let amount = ctx.taken_from_action_space.get(good).copied().unwrap_or(0);
            amount < *minimum || amount > *maximum
        } =>
        {
            return Ok(None);
        }
        Condition::ActualConvertedAtLeast { good, amount }
            if ctx.actual_conversion_input.get(good).copied().unwrap_or(0) < *amount =>
        {
            return Ok(None);
        }
        Condition::ActualConvertedAtLeastAny { goods, amount }
            if !goods.iter().any(|good| {
                ctx.actual_conversion_input.get(good).copied().unwrap_or(0) >= *amount
            }) =>
        {
            return Ok(None);
        }
        Condition::ActualFencesBuiltAtLeast { amount }
            if ctx.farm_change.fences_built < *amount =>
        {
            return Ok(None);
        }
        Condition::CompletedSourcePlough
            if ctx.farm_change.plough_card != Some(id) || ctx.farm_change.fields_plowed == 0 =>
        {
            return Ok(None);
        }
        Condition::CompletedPloughUpgrade
            if ctx.farm_change.plough_card.is_none() || ctx.farm_change.fields_plowed < 2 =>
        {
            return Ok(None);
        }
        Condition::ActualFieldsPlowedAtLeast { amount }
            if ctx.farm_change.fields_plowed < *amount =>
        {
            return Ok(None);
        }
        Condition::ActualStablesBuiltAtLeast { amount }
            if ctx
                .farm_change
                .stables_after
                .saturating_sub(ctx.farm_change.stables_before)
                < *amount =>
        {
            return Ok(None);
        }
        Condition::StableCountCrossed { count }
            if !(ctx.farm_change.stables_before < *count
                && ctx.farm_change.stables_after >= *count) =>
        {
            return Ok(None);
        }
        Condition::OriginalAccumulationReceipt { good } => {
            if !ctx.card_facts.original_accumulation_receipt
                || ctx.card_facts.source_resolved_this_window
                || ctx
                    .card_facts
                    .goods_receipt
                    .is_none_or(|receipt| receipt.goods.get(good).copied().unwrap_or(0) == 0)
            {
                return Ok(None);
            }
        }
        Condition::ActorRoundPosition { position }
            if ctx.card_facts.actor_round_position != Some(*position) =>
        {
            return Ok(None);
        }
        Condition::ActorFamilyExceedsOwner
            if ctx
                .family_counts
                .actor_after
                .is_none_or(|actor| actor <= ctx.family_counts.owner_current) =>
        {
            return Ok(None);
        }
        Condition::HouseMaterialReached { material }
            if !matches!(
                (ctx.farm_change.house_material_before, ctx.farm_change.house_material_after),
                (Some(before), Some(after))
                    if house_material_rank(before) < house_material_rank(*material)
                        && house_material_rank(after) >= house_material_rank(*material)
            ) =>
        {
            return Ok(None);
        }
        Condition::HouseMaterialChanged { from, to }
            if (
                ctx.farm_change.house_material_before,
                ctx.farm_change.house_material_after,
            ) != (Some(*from), Some(*to)) =>
        {
            return Ok(None);
        }
        Condition::OwnerRenovatedThisRound => {
            if !ctx.card_facts.owner_renovated_this_round {
                return Ok(None);
            }
        }
        Condition::OwnerHouseMaterial { material }
            if ctx.farm_change.house_material_after != Some(*material) =>
        {
            return Ok(None);
        }
        Condition::OwnerHouseMaterialBetweenActions { material }
            if !ctx.card_facts.between_actions || ctx.owner_farm.house_material != *material =>
        {
            return Ok(None);
        }
        Condition::OwnerRoomsExactly { rooms, material }
            if ctx.owner_farm.rooms != *rooms
                || material.is_some_and(|material| ctx.owner_farm.house_material != material) =>
        {
            return Ok(None);
        }
        Condition::OwnerRoomsExactlyAndCompletedFarmOperation {
            rooms,
            fences_built_at_least,
            fields_plowed_at_least,
        } if ctx.owner_farm.rooms != *rooms
            || ctx.farm_change.fences_built < *fences_built_at_least
            || ctx.farm_change.fields_plowed < *fields_plowed_at_least =>
        {
            return Ok(None);
        }
        Condition::HouseMaterialChangedAndOwnerNotWood { from, to }
            if (
                ctx.farm_change.house_material_before,
                ctx.farm_change.house_material_after,
            ) != (Some(*from), Some(*to))
                || ctx.owner_farm.house_material == HouseMaterial::Wood =>
        {
            return Ok(None);
        }
        Condition::OwnerFarmCountAtLeast { fact, minimum }
            if ctx.owner_farm.count(*fact) < *minimum =>
        {
            return Ok(None);
        }
        Condition::OwnerHasEmptyHomeRoom
            if ctx.owner_farm.rooms <= ctx.owner_farm.family_members =>
        {
            return Ok(None);
        }
        Condition::OwnerHasNoEmptyField
            if ctx.owner_farm.fields > ctx.owner_farm.planted_fields =>
        {
            return Ok(None);
        }
        Condition::OwnerCenterThreeUnusedOnOddRound
            if ctx.round.is_multiple_of(2) || !ctx.owner_farm.center_three_unused =>
        {
            return Ok(None);
        }
        Condition::OwnerCheeseHerdMeetsRound => {
            let sheep = ctx.owner_inventory.get(&Good::Sheep).copied().unwrap_or(0);
            let cattle = ctx.owner_inventory.get(&Good::Cattle).copied().unwrap_or(0);
            if sheep.saturating_add(cattle.saturating_mul(2)) < u32::from(ctx.round) {
                return Ok(None);
            }
        }
        Condition::OwnerHasAnimalDivisor {
            sheep_per,
            cattle_per,
        } if ctx
            .owner_inventory
            .get(&Good::Sheep)
            .copied()
            .unwrap_or(0)
            .checked_div(*sheep_per)
            .unwrap_or(0)
            == 0
            && ctx
                .owner_inventory
                .get(&Good::Cattle)
                .copied()
                .unwrap_or(0)
                .checked_div(*cattle_per)
                .unwrap_or(0)
                == 0 =>
        {
            return Ok(None);
        }
        Condition::RoundAtLeastAndSharedCardNotPlayed { minimum, card }
            if ctx.round < *minimum || ctx.card_facts.played_cards.contains(card) =>
        {
            return Ok(None);
        }
        Condition::RoundIn { rounds } if !rounds.contains(&ctx.round) => return Ok(None),
        Condition::OvenBuilt {
            permit_earlier_play,
        } => {
            let oven_built = if *permit_earlier_play {
                ctx.card_facts
                    .played_cards
                    .iter()
                    .any(|card| OVENS.contains(card))
            } else {
                ctx.played_card.is_some_and(|card| OVENS.contains(&card))
            };
            if ctx.round >= 14 || !oven_built {
                return Ok(None);
            }
        }
        Condition::PlannedCardPrintedCostIncludes { good } => {
            let Some(card_id) = ctx.played_card else {
                return Ok(None);
            };
            if !printed_cost_includes(card_id, *good)? {
                return Ok(None);
            }
        }
        Condition::PlannedCardPrintedCostExcludes { good } => {
            let Some(card_id) = ctx.played_card else {
                return Ok(None);
            };
            if printed_cost_includes(card_id, *good)? {
                return Ok(None);
            }
        }
        Condition::OwnerGoodExactly { good, amount }
            if ctx.owner_inventory.get(good).copied().unwrap_or(0) != *amount =>
        {
            return Ok(None);
        }
        Condition::CardStockCount { minimum, maximum }
            if ctx.card_facts.finite_stock_remaining < *minimum
                || maximum
                    .is_some_and(|maximum| ctx.card_facts.finite_stock_remaining > maximum) =>
        {
            return Ok(None);
        }
        Condition::FromAccumulationSpace if !ctx.card_facts.from_accumulation_space => {
            return Ok(None);
        }
        Condition::CanPayWillowWood if !ctx.card_facts.can_pay_willow_wood => return Ok(None),
        Condition::FamilyTookOneAccumulatedBuildingResource
            if !ctx.card_facts.family_took_one_accumulated_building_resource =>
        {
            return Ok(None);
        }
        Condition::OwnerUnusedPeopleAtHome { minimum }
            if ctx.card_facts.owner_unused_people_at_home < *minimum =>
        {
            return Ok(None);
        }
        Condition::OwnerHarvestedGrainExactly { amount }
            if ctx.card_facts.owner_grain_harvested_in_phase != *amount =>
        {
            return Ok(None);
        }
        Condition::OwnerFamilyExactly { count } if ctx.family_counts.owner_current != *count => {
            return Ok(None);
        }
        Condition::WorkFamilySameBoardCount { minimum, maximum }
            if !work_player(ctx).is_some_and(|facts| {
                facts.spaces.len() >= *minimum
                    && maximum.is_none_or(|maximum| facts.spaces.len() <= maximum)
                    && all_placed_on_one_board(
                        facts.spaces.iter().map(|space| Some(space.as_str())),
                        ctx.card_facts.round_action_spaces,
                    )
            }) =>
        {
            return Ok(None);
        }
        Condition::WorkFamilyOnAllBoards
            if !work_player(ctx).is_some_and(|facts| {
                [0, 1, 2].into_iter().all(|board| {
                    facts.spaces.iter().any(|space| {
                        action_space_board(space, ctx.card_facts.round_action_spaces) == Some(board)
                    })
                })
            }) =>
        {
            return Ok(None);
        }
        Condition::WorkBuildingResourcesGained { minimum }
            if !work_player(ctx)
                .is_some_and(|facts| facts.building_resources_gained >= *minimum) =>
        {
            return Ok(None);
        }
        Condition::WorkUsedFirstAndLastRoundCards
            if !work_player(ctx).is_some_and(|facts| {
                let rounds = ctx.card_facts.round_action_spaces;
                rounds
                    .first()
                    .zip(rounds.get(usize::from(ctx.round.saturating_sub(1))))
                    .is_some_and(|(first, last)| {
                        facts.spaces.contains(first) && facts.spaces.contains(last)
                    })
            }) =>
        {
            return Ok(None);
        }
        Condition::WorkVerticalColumn
            if !ctx.card_facts.work_phase.is_some_and(|all| {
                let Some(own) = all.players.get(ctx.card_facts.owner) else {
                    return false;
                };
                own.spaces
                    .iter()
                    .filter_map(|space| {
                        action_space_position(
                            space,
                            ctx.card_facts.round_action_spaces,
                            ctx.card_facts.green_action_layout,
                        )
                    })
                    .any(|(board, x, _)| {
                        all.players.iter().enumerate().all(|(player, facts)| {
                            player == ctx.card_facts.owner
                                || facts
                                    .spaces
                                    .iter()
                                    .filter_map(|space| {
                                        action_space_position(
                                            space,
                                            ctx.card_facts.round_action_spaces,
                                            ctx.card_facts.green_action_layout,
                                        )
                                    })
                                    .all(|(other_board, other_x, _)| {
                                        other_board != board || other_x != x
                                    })
                        })
                    })
            }) =>
        {
            return Ok(None);
        }
        Condition::WorkOrthogonallyAdjacent
            if !work_player(ctx).is_some_and(|facts| {
                has_owned_adjacency(
                    &facts.spaces,
                    ctx.card_facts.round_action_spaces,
                    ctx.card_facts.green_action_layout,
                )
            }) =>
        {
            return Ok(None);
        }
        Condition::WorkUsedStableAndFenceSpaces
            if !work_player(ctx).is_some_and(|facts| {
                facts.built_stable_on_action_space && facts.built_fences_on_action_space
            }) =>
        {
            return Ok(None);
        }
        Condition::WorkUnusedFarmSpacesDecreased { minimum }
            if !work_player(ctx).is_some_and(|facts| {
                facts
                    .start_unused_farm_spaces
                    .saturating_sub(facts.end_unused_farm_spaces)
                    >= *minimum
            }) =>
        {
            return Ok(None);
        }
        Condition::WorkAccumulationExactly { good, amounts }
            if !ctx.card_facts.work_phase.is_some_and(|facts| {
                let expected = amounts[facts.players.len().clamp(3, 5) - 3];
                (match good {
                    Good::Wood => facts.wood_accumulation,
                    Good::Clay => facts.clay_accumulation,
                    _ => 0,
                }) == expected
            }) =>
        {
            return Ok(None);
        }
        Condition::WorkPrintedForestAtLeastInRounds { amount, rounds }
            if !rounds.contains(&ctx.round)
                || !ctx
                    .card_facts
                    .work_phase
                    .is_some_and(|facts| facts.forest_wood_accumulation >= *amount) =>
        {
            return Ok(None);
        }
        Condition::WorkPrintedForestBelowInRounds { amount, rounds }
            if !rounds.contains(&ctx.round)
                || !ctx
                    .card_facts
                    .work_phase
                    .is_some_and(|facts| facts.forest_wood_accumulation < *amount) =>
        {
            return Ok(None);
        }
        Condition::OwnerHoldsGoods { goods } if affordable(ctx.owner_inventory, goods).is_err() => {
            return Ok(None);
        }
        Condition::OwnerHasAtLeastAny { goods, amount }
            if !goods
                .iter()
                .any(|good| ctx.owner_inventory.get(good).copied().unwrap_or(0) >= *amount) =>
        {
            return Ok(None);
        }
        Condition::OwnerUsedFarmSpacesStrictlyGreatest
            if !ctx
                .card_facts
                .players
                .iter()
                .enumerate()
                .all(|(player, facts)| {
                    player == ctx.card_facts.owner
                        || 15_u32.saturating_sub(
                            ctx.card_facts.players[ctx.card_facts.owner].unused_farm_spaces,
                        ) > 15_u32.saturating_sub(facts.unused_farm_spaces)
                }) =>
        {
            return Ok(None);
        }
        Condition::OwnerFinalMovementAction
        | Condition::PersonUsedActionSpace
        | Condition::OwnerFinalPlacementAction
        | Condition::OwnerLastPersonPlacement
        | Condition::OwnerActionStoneAdvanceAvailable
        | Condition::OwnerActionAdvanceFeeDue
        | Condition::OwnerOnlyTwoRoomHome
        | Condition::OwnerHasBeeStable
        | Condition::OwnerHasBreadIconImprovement
        | Condition::OwnerHasAtLeast { .. }
        | Condition::OwnerLacksGood { .. }
        | Condition::ActualTakenAtLeast { .. }
        | Condition::ActualTakenAtLeastEach { .. }
        | Condition::ActualTakenOnly { .. }
        | Condition::ActualTakenAtLeastAny { .. }
        | Condition::TakenFromActionSpaceAtLeast { .. }
        | Condition::TakenFromActionSpaceAtLeastAny { .. }
        | Condition::TakenFromActionSpaceOnly { .. }
        | Condition::TakenFromActionSpaceExactly { .. }
        | Condition::TakenFromActionSpaceRange { .. }
        | Condition::ActualConvertedAtLeast { .. }
        | Condition::ActualConvertedAtLeastAny { .. }
        | Condition::ActualFencesBuiltAtLeast { .. }
        | Condition::CompletedPloughUpgrade
        | Condition::CompletedSourcePlough
        | Condition::ActualFieldsPlowedAtLeast { .. }
        | Condition::ActualStablesBuiltAtLeast { .. }
        | Condition::OwnerHasNoEmptyField
        | Condition::OwnerHasEmptyHomeRoom
        | Condition::StableCountCrossed { .. }
        | Condition::ActorFamilyExceedsOwner
        | Condition::ActorRoundPosition { .. }
        | Condition::HouseMaterialReached { .. }
        | Condition::HouseMaterialChanged { .. }
        | Condition::OwnerHouseMaterial { .. }
        | Condition::OwnerHouseMaterialBetweenActions { .. }
        | Condition::OwnerRoomsExactly { .. }
        | Condition::OwnerRoomsExactlyAndCompletedFarmOperation { .. }
        | Condition::HouseMaterialChangedAndOwnerNotWood { .. }
        | Condition::OwnerFarmCountAtLeast { .. }
        | Condition::OwnerCenterThreeUnusedOnOddRound
        | Condition::OwnerHasAnimalDivisor { .. }
        | Condition::RoundAtLeastAndSharedCardNotPlayed { .. }
        | Condition::RoundIn { .. }
        | Condition::BorrowedRoundGrant { .. }
        | Condition::OwnerGoodExactly { .. }
        | Condition::CardStockCount { .. }
        | Condition::FromAccumulationSpace
        | Condition::CanPayWillowWood
        | Condition::FamilyTookOneAccumulatedBuildingResource
        | Condition::OwnerUnusedPeopleAtHome { .. }
        | Condition::OwnerHarvestedGrainExactly { .. }
        | Condition::OwnerFamilyExactly { .. }
        | Condition::WorkFamilySameBoardCount { .. }
        | Condition::WorkFamilyOnAllBoards
        | Condition::WorkUsedFirstAndLastRoundCards
        | Condition::WorkBuildingResourcesGained { .. }
        | Condition::WorkVerticalColumn
        | Condition::WorkOrthogonallyAdjacent
        | Condition::WorkUsedStableAndFenceSpaces
        | Condition::WorkUnusedFarmSpacesDecreased { .. }
        | Condition::WorkAccumulationExactly { .. }
        | Condition::WorkPrintedForestAtLeastInRounds { .. }
        | Condition::WorkPrintedForestBelowInRounds { .. }
        | Condition::OwnerHoldsGoods { .. }
        | Condition::OwnerHasAtLeastAny { .. }
        | Condition::OwnerUsedFarmSpacesStrictlyGreatest
        | Condition::DuringHarvestFeeding
        | Condition::LoveGardenGrowth
        | Condition::OwnerOnLowestOccupiedRoundSpace
        | Condition::OwnerHasGrainFieldSquare
        | Condition::OwnerUsedFamilyGrowthSpaceThisRound
        | Condition::SuccessfulFamilyGrowth
        | Condition::SuccessfulFamilyGrowthAction
        | Condition::FoodReceivedFromWellAtRoundStart
        | Condition::FamilyFedNormallyInRound { .. }
        | Condition::NoFaceUpOccupations
        | Condition::NewPastureWithPreviouslyUnusedCell => {}
    }
    let resolve_gains = |gains: Vec<Gain>| {
        gains
            .into_iter()
            .map(|gain| (gain.good, gain.quantity.resolve(ctx)))
            .filter(|(_, quantity)| *quantity > 0)
            .collect::<Inventory>()
    };
    let effect = match a.effect {
        AbilityEffect::RewardDairyAnimalLeader => {
            if crate::rounds::is_harvest_round(ctx.round) {
                return Ok(None);
            }
            let Some(player) = ctx.card_facts.dairy_animal_leader() else {
                return Ok(None);
            };
            Effect::ReceiveForPlayer {
                source: id,
                player,
                goods: goods(&[(Good::Grain, 1)]),
            }
        }
        AbilityEffect::DivertActionSpaceGoods { good, amount } => {
            let amount = amount.min(
                ctx.card_facts
                    .divertible_pile
                    .and_then(|pile| pile.get(&good))
                    .copied()
                    .unwrap_or(0),
            );
            if !ctx.cause_is_action || amount == 0 {
                return Ok(None);
            }
            Effect::DivertActionSpaceGoods {
                source: id,
                good,
                amount,
            }
        }
        AbilityEffect::MoveToBothy => Effect::MoveToBothy,
        AbilityEffect::RowToFishing => Effect::RowToFishing,
        AbilityEffect::HoldBackpacker => Effect::HoldBackpacker,
        AbilityEffect::Footman { resume } => Effect::Footman { resume },
        AbilityEffect::Irrigate => Effect::Irrigate { source: id },
        AbilityEffect::GroundPickaxePlow => Effect::GroundPickaxePlow,
        AbilityEffect::WoodSawBuildRooms => {
            let all_others_larger = ctx.card_facts.players.len() > 1
                && ctx
                    .card_facts
                    .players
                    .iter()
                    .enumerate()
                    .all(|(player, facts)| {
                        player == ctx.card_facts.owner
                            || facts.family_members > ctx.family_counts.owner_current
                    });
            if !ctx.card_facts.between_actions || !all_others_larger {
                return Ok(None);
            }
            Effect::GrantAction {
                source: id,
                action: GrantedAction::BuildRoomsAtOrdinaryCost {
                    maximum_rooms: ctx.owner_farm.unused_cells,
                    material: ctx.owner_farm.house_material,
                },
            }
        }
        AbilityEffect::RockPyramidPlow => {
            if ctx.farm_change.house_material_after != Some(HouseMaterial::Stone)
                || ctx.farm_change.rooms_after <= ctx.farm_change.rooms_before
            {
                return Ok(None);
            }
            Effect::GrantAction {
                source: id,
                action: GrantedAction::Plow {
                    maximum_fields: 1 + u32::from(ctx.farm_change.paid_stone_for_room),
                    cost: Inventory::new(),
                },
            }
        }
        AbilityEffect::HarvestOneField => Effect::HarvestOneField,
        AbilityEffect::MoveBadgerMarker => Effect::MoveBadgerMarker,
        AbilityEffect::HarvestWinterRoom => Effect::HarvestWinterRoom { source: id },
        AbilityEffect::ExtraFieldHarvest => Effect::ExtraFieldHarvest { source: id },
        AbilityEffect::HarvestOtherGrainField => Effect::HarvestOtherGrainField { source: id },
        AbilityEffect::HarvestOwnField => Effect::HarvestOwnField { source: id },
        AbilityEffect::CollectDisasterDues => {
            if !ctx.card_facts.disaster_dues_due {
                return Ok(None);
            }
            Effect::CollectDisasterDues
        }
        AbilityEffect::ExtraOffspringFromPlantedGrain => {
            let Some(animal) = ctx.card_facts.grain_matched_birth else {
                return Ok(None);
            };
            Effect::ExtraBreeding { source: id, animal }
        }
        AbilityEffect::ExtraBreeding { animal } => Effect::ExtraBreeding { source: id, animal },
        AbilityEffect::RemodelBeforeRenovation => Effect::RemodelBeforeRenovation { source: id },
        AbilityEffect::DrawAnimals => Effect::DrawAnimals { source: id },
        AbilityEffect::BuyReceivedAnimal => {
            let Some(receipt) = ctx.card_facts.goods_receipt else {
                return Ok(None);
            };
            let animals = [Good::Sheep, Good::Boar, Good::Cattle]
                .into_iter()
                .filter(|good| {
                    receipt.goods.get(good).copied().unwrap_or(0) >= 2
                        && ctx.owner_inventory.get(&Good::Food).copied().unwrap_or(0)
                            >= crate::animal_purchases::receipt_price(*good)
                                .expect("ordinary animal")
                })
                .collect::<Vec<_>>();
            if animals.is_empty() {
                return Ok(None);
            }
            Effect::BuyReceivedAnimal {
                source: id,
                animals,
            }
        }
        AbilityEffect::StoreConvertedCrop { crop } => {
            let has_food = ctx
                .actual_conversion_output
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                > 0
                || ctx
                    .card_facts
                    .deferred_conversion_output
                    .is_some_and(|output| output.get(&Good::Food).copied().unwrap_or(0) > 0);
            let amount = ctx.actual_conversion_input.get(&crop).copied().unwrap_or(0);
            let Some(amount) = std::num::NonZeroU32::new(amount).filter(|_| has_food) else {
                return Ok(None);
            };
            Effect::StoreSupplyGood {
                source: id,
                good: crop,
                amount,
            }
        }
        AbilityEffect::StoreSupplyGood { good, amount } => Effect::StoreSupplyGood {
            source: id,
            good,
            amount,
        },
        AbilityEffect::StoreFishingFood => {
            let Some(GoodsReceiveFact {
                goods: received,
                from: crate::GoodsSource::ActionSpace { space },
                cause: GoodsReceiptCause::Action,
            }) = ctx.card_facts.goods_receipt
            else {
                return Ok(None);
            };
            if space != "fishing" {
                return Ok(None);
            }
            let available = received
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                .min(ctx.owner_inventory.get(&Good::Food).copied().unwrap_or(0));
            let Some(amount) = std::num::NonZeroU32::new(available) else {
                return Ok(None);
            };
            Effect::StoreSupplyGood {
                source: id,
                good: Good::Food,
                amount,
            }
        }
        AbilityEffect::BuyFishingItems => {
            if !ctx.cause_is_action {
                return Ok(None);
            }
            let stored = ctx
                .card_facts
                .action_receipts
                .and_then(|r| r.goods.fish_pond_food)
                .map_or(0, std::num::NonZeroU32::get);
            let budget = ctx
                .taken_from_action_space
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                .saturating_sub(stored)
                .min(ctx.owner_inventory.get(&Good::Food).copied().unwrap_or(0));
            if budget == 0 {
                return Ok(None);
            }
            Effect::BuyFishingItems { source: id, budget }
        }
        AbilityEffect::BuyActionResource {
            good,
            food_per_good,
        } => {
            if !ctx.cause_is_action {
                return Ok(None);
            }
            let maximum = ctx
                .taken_from_action_space
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                .min(ctx.owner_inventory.get(&Good::Food).copied().unwrap_or(0))
                / food_per_good.get();
            if maximum == 0 {
                return Ok(None);
            }
            Effect::BuyActionResource {
                source: id,
                good,
                food_per_good,
                maximum,
            }
        }
        AbilityEffect::StoreReedForAnimalFood => {
            let amount = ctx
                .animal_to_food_input(Good::Boar)
                .checked_add(ctx.animal_to_food_input(Good::Cattle))
                .and_then(|amount| amount.checked_add(ctx.animal_to_food_input(Good::Sheep) / 2))
                .ok_or(CardError::QuantityOverflow)?;
            let Some(amount) = std::num::NonZeroU32::new(amount) else {
                return Ok(None);
            };
            Effect::StoreSupplyGood {
                source: id,
                good: Good::Reed,
                amount,
            }
        }
        AbilityEffect::BuyHarvestAnimals => {
            let budget = ctx.owner_inventory.get(&Good::Food).copied().unwrap_or(0);
            if budget < 2 {
                return Ok(None);
            }
            Effect::BuyHarvestAnimals { source: id, budget }
        }
        AbilityEffect::BuyActionAnimals => {
            let budget = ctx
                .card_facts
                .animal_purchase_budget
                .unwrap_or(0)
                .min(ctx.owner_inventory.get(&Good::Food).copied().unwrap_or(0));
            if !ctx.cause_is_action || budget < 2 {
                return Ok(None);
            }
            Effect::BuyActionAnimals { source: id, budget }
        }
        AbilityEffect::DoubleActionFood => {
            if !ctx.cause_is_action {
                return Ok(None);
            }
            let food = ctx
                .taken_from_action_space
                .get(&Good::Food)
                .copied()
                .unwrap_or(0);
            if food == 0 {
                return Ok(None);
            }
            Effect::DoubleActionFood { source: id, food }
        }
        AbilityEffect::PawnImprovement => {
            if ctx.card_facts.pawnable_improvements.is_empty() {
                return Ok(None);
            }
            Effect::PawnImprovement {
                source: id,
                choices: ctx.card_facts.pawnable_improvements.clone(),
            }
        }
        AbilityEffect::RotateCrops => {
            if ctx.card_facts.crop_rotation_sites.is_empty() {
                return Ok(None);
            }
            Effect::GrantAction {
                source: id,
                action: GrantedAction::RotateCrops {
                    sites: ctx.card_facts.crop_rotation_sites.clone(),
                },
            }
        }
        AbilityEffect::CovetousFarmer => {
            let options = covetous_farmer_resources(ctx.card_facts.owner, ctx.card_facts.players);
            if options.is_empty() {
                return Ok(None);
            }
            Effect::ChooseReceive {
                source: id,
                options,
            }
        }
        AbilityEffect::StablemanBeforeAnimalTake => {
            let animals: u64 = [Good::Sheep, Good::Boar, Good::Cattle]
                .into_iter()
                .map(|good| u64::from(ctx.taken_from_action_space.get(&good).copied().unwrap_or(0)))
                .sum();
            if animals < 2 {
                return Ok(None);
            }
            Effect::GrantAction {
                source: id,
                action: GrantedAction::BuildUpToTwoStables { wood_each: 1 },
            }
        }
        AbilityEffect::MixSownField => Effect::MixSownField,
        AbilityEffect::ResourceLender => Effect::ResourceLender,
        AbilityEffect::GoldenHelmetMarker => Effect::GoldenHelmetMarker,
        AbilityEffect::WoodWorkerTrade => {
            if !ctx.cause_is_action
                || ctx.owner_inventory.get(&Good::Food).copied().unwrap_or(0) == 0
            {
                return Ok(None);
            }
            Effect::WoodWorkerTrade
        }
        AbilityEffect::RetainOneAnimalOrResource => {
            let options: Vec<_> = ctx
                .taken_from_action_space
                .iter()
                .filter_map(|(&good, &count)| {
                    (count > 0
                        && (is_building_resource(good)
                            || matches!(good, Good::Sheep | Good::Boar | Good::Cattle)))
                    .then_some(good)
                })
                .collect();
            match options.as_slice() {
                [] => return Ok(None),
                [good] => Effect::LeaveGoodsOnActionSpace {
                    source: id,
                    left: goods(&[(*good, 1)]),
                    reward: Inventory::new(),
                },
                _ => Effect::RetainOneGood { options },
            }
        }
        AbilityEffect::BankOneStone => {
            let stone = ctx
                .taken_from_action_space
                .get(&Good::Stone)
                .copied()
                .unwrap_or(0);
            if stone == 0 {
                return Ok(None);
            }
            Effect::LeaveGoodsOnActionSpace {
                source: id,
                left: if stone > 1 {
                    goods(&[(Good::Stone, stone - 1)])
                } else {
                    Inventory::new()
                },
                reward: Inventory::new(),
            }
        }
        AbilityEffect::GemHunter => {
            let take = ctx
                .taken_from_action_space
                .get(&Good::Clay)
                .copied()
                .unwrap_or(0);
            let leave_clay = ctx.round <= 9 && take >= 3;
            if !ctx.cause_is_action || take <= u32::from(leave_clay) {
                return Ok(None);
            }
            Effect::LeaveGoodsOnActionSpace {
                source: id,
                left: if leave_clay {
                    goods(&[(Good::Clay, 1)])
                } else {
                    Inventory::new()
                },
                reward: goods(&[(Good::Stone, 1)]),
            }
        }
        AbilityEffect::RetainTravelingFoodForMaterials => {
            let materials = [
                (Good::Wood, 1),
                (Good::Clay, 1),
                (Good::Reed, 1),
                (Good::Stone, 1),
            ];
            let maximum = ctx
                .card_facts
                .traveling_receipt_food
                .min(materials.len() as u32);
            if maximum == 0 {
                return Ok(None);
            }
            Effect::RetainReceiptGoods {
                source: id,
                options: (1..=maximum)
                    .map(|food| GoodsExchange {
                        input: goods(&[(Good::Food, food)]),
                        output: goods(&materials[..food as usize]),
                    })
                    .collect(),
            }
        }
        AbilityEffect::LeaveGoodsOnActionSpace { left, reward } => {
            if left.is_empty()
                || left
                    .values()
                    .chain(reward.values())
                    .any(|amount| *amount == 0)
            {
                return Err(CardError::InvalidEffectOptions);
            }
            if affordable(ctx.taken_from_action_space, &left).is_err() {
                return Ok(None);
            }
            Effect::LeaveGoodsOnActionSpace {
                source: id,
                left,
                reward,
            }
        }
        AbilityEffect::ContinueOriginalImprovements => {
            if ctx.card_facts.improvement_opportunities.len() < 2 {
                return Ok(None);
            }
            Effect::GrantAction {
                source: id,
                action: GrantedAction::AdditionalImprovementSequence {
                    opportunities: ctx.card_facts.improvement_opportunities.clone(),
                    index: 1,
                },
            }
        }
        AbilityEffect::RepeatImprovement { food_cost } => {
            if ctx.card_facts.improvement_opportunities.is_empty() {
                return Ok(None);
            }
            Effect::GrantAction {
                source: id,
                action: GrantedAction::AfterPayingSupply {
                    payment: goods(&[(Good::Food, food_cost)]),
                    action: Box::new(GrantedAction::AdditionalImprovementSequence {
                        opportunities: ctx.card_facts.improvement_opportunities.clone(),
                        index: 0,
                    }),
                },
            }
        }
        AbilityEffect::BuyMail => Effect::BuyMail { source: id },
        AbilityEffect::BuyActionGoods => {
            if !ctx.cause_is_action {
                return Ok(None);
            }
            let empty = Inventory::new();
            let available = crate::pieceworker::available(
                ctx.taken,
                ctx.retained_from_action_space.unwrap_or(&empty),
            );
            if available.is_empty() {
                return Ok(None);
            }
            Effect::BuyActionGoods {
                source: id,
                available,
            }
        }
        AbilityEffect::BuyActionGood { terms } => Effect::BuyActionGood { source: id, terms },
        AbilityEffect::ClaimActionSpace => Effect::ClaimActionSpace { source: id },
        AbilityEffect::CollectTravelingFood => Effect::CollectTravelingFood,
        AbilityEffect::CollectGrowthFood => {
            if ctx.actor_is_owner
                || ctx.card_facts.source_uses != 0
                || ctx
                    .card_facts
                    .family_growth
                    .is_none_or(|fact| fact.offspring_count() == 0)
            {
                return Ok(None);
            }
            Effect::CollectGrowthFood { source: id }
        }
        AbilityEffect::ClaimFishingFood => Effect::ClaimFishingFood { source: id },
        AbilityEffect::HouseBoatFishing => Effect::HouseBoatFishing,
        AbilityEffect::UndertakeMonasticVow => Effect::UndertakeMonasticVow,
        AbilityEffect::ReturnRoundFence => {
            let Some(space) = ctx.action_space else {
                return Ok(None);
            };
            Effect::ReturnRoundFence {
                space: space.to_string(),
            }
        }
        AbilityEffect::TradeAtMarketSquare => {
            if !ctx.card_facts.goods_receipt.is_some_and(|r| {
                r.action_origin(ctx.action_space).is_some()
                    && r.goods
                        .iter()
                        .any(|(&good, &count)| is_building_resource(good) && count > 0)
            }) {
                return Ok(None);
            }
            Effect::TradeAtMarketSquare
        }
        AbilityEffect::ExchangeReceivedGood => {
            if !ctx.card_facts.goods_receipt.is_some_and(|receipt| {
                receipt.action_origin(ctx.action_space).is_some()
                    && !matches!(receipt.cause, GoodsReceiptCause::Card { card } if card == id)
                    && receipt.goods.iter().any(|(&good, &count)| {
                        count > 0
                            && (is_building_resource(good)
                                || matches!(good, Good::Sheep | Good::Boar | Good::Cattle))
                    })
            }) {
                return Ok(None);
            }
            Effect::ExchangeReceivedGood
        }
        AbilityEffect::TakeBuildingResourceFromOtherSpace => {
            Effect::TakeBuildingResourceFromOtherSpace
        }
        AbilityEffect::DraisineRoute => Effect::DraisineRoute,
        AbilityEffect::JoyHouseLodging => Effect::JoyHouseLodging,
        AbilityEffect::JoyHouseLowerSpace => Effect::JoyHouseLowerSpace,
        AbilityEffect::TakeFirstWorkTurn { fee } => {
            let Some(recipient) = ctx.card_facts.round_starting_player else {
                return Ok(None);
            };
            if ctx.card_facts.owner_sleeps_late
                || recipient == ctx.card_facts.owner
                || !ctx.card_facts.owner_has_available_family
                || affordable(ctx.owner_inventory, &goods(&[(Good::Food, fee)])).is_err()
            {
                return Ok(None);
            }
            Effect::TakeFirstWorkTurn {
                source: id,
                recipient,
                fee,
            }
        }
        AbilityEffect::RevealNextRoundForOwner => {
            if !ctx
                .card_facts
                .round_action_spaces
                .iter()
                .take(4)
                .any(|space| Some(space.as_str()) == ctx.action_space)
            {
                return Ok(None);
            }
            Effect::RevealNextRoundForOwner
        }
        AbilityEffect::RevealFutureRoundActions => Effect::RevealFutureRoundActions { source: id },
        AbilityEffect::ClaimMajorFoodMarker => {
            let Some(major) = ctx
                .played_card
                .filter(|card| metadata(*card).kind == CardKind::MajorImprovement)
            else {
                return Ok(None);
            };
            Effect::ClaimMajorFoodMarker { source: id, major }
        }
        AbilityEffect::WithdrawPlantedCrops => Effect::WithdrawPlantedCrops { source: id },
        AbilityEffect::VillageSchoolDiscount => {
            let Some((positions, resources, _)) = ctx.card_facts.village_school_offer.as_ref()
            else {
                return Ok(None);
            };
            Effect::VillageSchoolDiscount {
                source: id,
                positions: positions.clone(),
                resources: resources.clone(),
            }
        }
        AbilityEffect::ScheduleWine => {
            if crate::wine_closet::future_wine_rounds(ctx.round).is_empty()
                || ctx
                    .owner_inventory
                    .get(&Good::Vegetable)
                    .copied()
                    .unwrap_or(0)
                    == 0
            {
                return Ok(None);
            }
            Effect::ScheduleWine { source: id }
        }
        AbilityEffect::TradeDiamondStone => {
            let stored = ctx.card_facts.finite_stock_remaining;
            if stored == 0 || ctx.owner_inventory.get(&Good::Stone).copied().unwrap_or(0) <= stored
            {
                return Ok(None);
            }
            let Some(&animal) = [Animal::Sheep, Animal::Boar, Animal::Cattle]
                .get(ctx.card_facts.source_uses as usize)
            else {
                return Ok(None);
            };
            Effect::TradeDiamondStone { animal }
        }
        AbilityEffect::DepositPineForest => Effect::DepositPineForest { source: id },
        AbilityEffect::ElderAction => Effect::ElderAction,
        AbilityEffect::AdditionalPersonPlacement => Effect::AdditionalPersonPlacement,
        AbilityEffect::DistributeVirtuousFences => Effect::DistributeVirtuousFences,
        AbilityEffect::ReclaimVirtuousFence => Effect::ReclaimVirtuousFence,
        AbilityEffect::AccountantTrade => {
            let options = accountant_offers(ctx.card_facts.finite_stock_remaining);
            if options.is_empty() {
                return Ok(None);
            }
            Effect::AccountantTrade { options }
        }
        AbilityEffect::DepositSupplyToCardStock { good, amount } => {
            Effect::DepositSupplyToCardStock {
                source: id,
                good,
                amount,
            }
        }
        AbilityEffect::RemoveFromCardStock {
            good,
            destination,
            maximum,
        } => {
            let available = ctx.card_facts.finite_stock_remaining;
            let amount = if id == CardId::BeanBasket {
                available.min(ctx.farm_change.fields_plowed)
            } else {
                maximum.map_or(available, |limit| available.min(limit.get()))
            };
            let Some(amount) = std::num::NonZeroU32::new(amount) else {
                return Ok(None);
            };
            Effect::RemoveFromCardStock {
                source: id,
                good,
                destination,
                amount,
            }
        }
        AbilityEffect::ChooseCropBonus { rule } => Effect::ChooseCropBonus { source: id, rule },
        AbilityEffect::AddSownCropBonus => Effect::AddSownCropBonus { source: id },
        AbilityEffect::AddPlantedCropBonus { crops, amount } => Effect::AddPlantedCropBonus {
            source: id,
            crops,
            amount,
        },
        AbilityEffect::BakeOpportunity => Effect::BakeOpportunity { source: id },
        AbilityEffect::PayToBake { cost } => Effect::PayToBake { cost: cost.clone() },
        AbilityEffect::AdvanceActionStone => Effect::AdvanceActionStone { source: id },
        AbilityEffect::SettleActionAdvance => {
            let advance = ctx
                .card_facts
                .action_receipts
                .and_then(|facts| facts.advance)
                .expect("fee condition");
            Effect::SettleActionAdvance {
                source: id,
                can_pay: advance.escrowed_food() > 0
                    || ctx.owner_inventory.get(&Good::Food).copied().unwrap_or(0) > 0,
                can_return: ctx.owner_inventory.get(&Good::Stone).copied().unwrap_or(0) > 0,
            }
        }
        AbilityEffect::Receive { gains } => Effect::Receive {
            source: id,
            goods: resolve_gains(gains),
        },
        AbilityEffect::BuyLargestActionSpaceGood => {
            let cost = goods(&[(Good::Food, 1)]);
            if ctx.card_facts.largest_action_space_goods.is_empty()
                || affordable(ctx.owner_inventory, &cost).is_err()
            {
                return Ok(None);
            }
            Effect::ChoosePayThenReceive {
                source: id,
                cost,
                options: ctx
                    .card_facts
                    .largest_action_space_goods
                    .iter()
                    .map(|&good| goods(&[(good, 1)]))
                    .collect(),
            }
        }
        AbilityEffect::CollectPaidMajorResource { additional } => {
            if ctx.actor_is_owner
                || ctx
                    .played_card
                    .is_none_or(|card| metadata(card).kind != CardKind::MajorImprovement)
            {
                return Ok(None);
            }
            let Some(paid) = ctx.card_facts.actual_card_payment else {
                return Ok(None);
            };
            let first = ctx.card_facts.first_paid_resource_claim;
            if additional != first.is_some() {
                return Ok(None);
            }
            let options: Vec<_> = [Good::Wood, Good::Clay, Good::Reed, Good::Stone]
                .into_iter()
                .filter(|good| {
                    paid.get(good).copied().unwrap_or(0) > u32::from(first == Some(*good))
                })
                .map(|good| goods(&[(good, 1)]))
                .collect();
            if options.is_empty() {
                return Ok(None);
            }
            if additional {
                let cost = goods(&[(Good::Food, 1)]);
                if affordable(ctx.owner_inventory, &cost).is_err() {
                    return Ok(None);
                }
                Effect::ChoosePayThenReceive {
                    source: id,
                    cost,
                    options,
                }
            } else {
                Effect::ChooseReceive {
                    source: id,
                    options,
                }
            }
        }
        AbilityEffect::ChooseReceive { options } => {
            let options = options
                .into_iter()
                .filter(|option| option.condition.applies(ctx.round))
                .map(|option| resolve_gains(option.gains))
                .collect::<Vec<_>>();
            if options.is_empty()
                || options.iter().any(Inventory::is_empty)
                || options
                    .iter()
                    .enumerate()
                    .any(|(index, option)| options[..index].contains(option))
            {
                return Err(CardError::InvalidEffectOptions);
            }
            Effect::ChooseReceive {
                source: id,
                options,
            }
        }
        AbilityEffect::ExtraAccumulationOnPlacement { ordinal } => {
            let Some(good) = ctx.card_facts.accumulating_good.filter(|_| {
                ctx.card_facts
                    .completed_placement
                    .and_then(|fact| fact.work_placement_ordinal)
                    .is_some_and(|actual| actual.get() == ordinal)
            }) else {
                return Ok(None);
            };
            Effect::Receive {
                source: id,
                goods: goods(&[(good, 1)]),
            }
        }
        AbilityEffect::ReceiveTriggerActor { gains } => {
            let Some(player) = ctx.card_facts.action_actor else {
                return Ok(None);
            };
            Effect::ReceiveForPlayer {
                source: id,
                player,
                goods: resolve_gains(gains),
            }
        }
        AbilityEffect::ReceiveOwnerAndOthers {
            owner_gains,
            other_gains,
        } => Effect::ReceiveOwnerAndOthers {
            source: id,
            owner_goods: resolve_gains(owner_gains),
            other_goods: resolve_gains(other_gains),
        },
        AbilityEffect::ReturnPriceMarker => {
            let Some(markers) = ctx
                .card_facts
                .price_markers
                .filter(|markers| markers.return_due)
            else {
                return Ok(None);
            };
            Effect::ReturnPriceMarker {
                source: id,
                remaining: markers.remaining,
            }
        }
        AbilityEffect::BuyPriceMarkerStock => {
            if ctx
                .owner_inventory
                .get(&Good::Wood)
                .copied()
                .unwrap_or(0)
                .checked_add(6)
                .is_none()
            {
                return Ok(None);
            }
            let Some(markers) = ctx.card_facts.price_markers else {
                return Ok(None);
            };
            let cost = if markers.remaining == 0 {
                Inventory::new()
            } else {
                goods(&[(Good::Food, u32::from(markers.remaining))])
            };
            if affordable(ctx.owner_inventory, &cost).is_err() {
                return Ok(None);
            }
            Effect::PayThenReceive {
                source: id,
                cost,
                goods: goods(&[(Good::Wood, 6)]),
            }
        }
        AbilityEffect::PayThenReceive { cost, gains } => {
            if affordable(ctx.owner_inventory, &cost).is_err() {
                return Ok(None);
            }
            Effect::PayThenReceive {
                source: id,
                cost,
                goods: resolve_gains(gains),
            }
        }
        AbilityEffect::PayForPoints {
            good,
            cost_per_point,
            maximum,
        } => {
            let maximum = if id == CardId::Glutton {
                maximum.saturating_sub(ctx.card_facts.glutton_points_used)
            } else {
                maximum
            };
            let maximum = maximum
                .min(ctx.owner_inventory.get(&good).copied().unwrap_or(0) / cost_per_point.get());
            if maximum == 0 {
                return Ok(None);
            }
            Effect::PayForPoints {
                source: id,
                good,
                cost_per_point,
                maximum,
            }
        }
        AbilityEffect::HaveTwins => {
            if !ctx.card_facts.twins_eligible {
                return Ok(None);
            }
            Effect::PayForTwins { source: id }
        }
        AbilityEffect::FinalPlacementFood => {
            let Some(food) = ctx.card_facts.final_placement_food else {
                return Ok(None);
            };
            Effect::Receive {
                source: id,
                goods: goods(&[(Good::Food, food)]),
            }
        }
        AbilityEffect::ReceiveGoodsSequence { top_first } => {
            let Some(receipt) = ctx.card_facts.goods_receipt else {
                return Ok(None);
            };
            if matches!(receipt.cause, GoodsReceiptCause::Card { card } if card == id) {
                return Ok(None);
            }
            let received = ctx
                .card_facts
                .resource_seller_receipt
                .unwrap_or(&receipt.goods);
            let options =
                crate::resource_seller::choices(top_first, ctx.card_facts.source_uses, received);
            if options.is_empty() {
                return Ok(None);
            }
            Effect::ReceiveResourceStock {
                source: id,
                options,
            }
        }
        AbilityEffect::BuyCardStock {
            good, food_cost, ..
        } => {
            let cost = goods(&[(Good::Food, food_cost)]);
            if ctx.card_facts.finite_stock_remaining == 0
                || affordable(ctx.owner_inventory, &cost).is_err()
            {
                return Ok(None);
            }
            let withdrawal = goods(&[(good, 1)]);
            if cost.is_empty() {
                Effect::Receive {
                    source: id,
                    goods: withdrawal,
                }
            } else {
                Effect::PayThenReceive {
                    source: id,
                    cost,
                    goods: withdrawal,
                }
            }
        }
        AbilityEffect::TakeOrderedCardGoods {
            top_first,
            after_depleted,
        } => {
            let Some(bundle) = top_first
                .get(ctx.card_facts.source_uses as usize)
                .copied()
                .or(after_depleted)
            else {
                return Ok(None);
            };
            Effect::Receive {
                source: id,
                goods: goods(&[bundle]),
            }
        }
        AbilityEffect::BuyGoodsSequence { top_first } => {
            let Some(&good) = top_first.get(ctx.card_facts.source_uses as usize) else {
                return Ok(None);
            };
            let cost = goods(&[(Good::Food, 1)]);
            if affordable(ctx.owner_inventory, &cost).is_err() {
                return Ok(None);
            }
            Effect::PayThenReceive {
                source: id,
                cost,
                goods: goods(&[(good, 1)]),
            }
        }
        AbilityEffect::AidFoodlessPlayer { rewards } => {
            if ctx.owner_inventory.get(&Good::Food).copied().unwrap_or(0) == 0 {
                return Ok(None);
            }
            let recipients = ctx
                .card_facts
                .players
                .iter()
                .enumerate()
                .filter_map(|(player, facts)| {
                    (player != ctx.card_facts.owner
                        && facts.inventory.get(&Good::Food).copied().unwrap_or(0) == 0)
                        .then_some(player)
                })
                .collect::<Vec<_>>();
            if recipients.is_empty() {
                return Ok(None);
            }
            Effect::AidFoodlessPlayer {
                source: id,
                recipients,
                rewards,
            }
        }
        AbilityEffect::RewardChiselArrow => {
            let Some(player) = ctx.card_facts.chisel_arrow_recipient else {
                return Ok(None);
            };
            Effect::ReceiveForPlayer {
                source: id,
                player,
                goods: goods(&[(Good::Wood, 1)]),
            }
        }
        AbilityEffect::RewardWoodenRenovation => Effect::ReceiveAndAwardPoints {
            source: id,
            goods: goods(&[(Good::Clay, 3)]),
            bonus_points: ctx.farm_change.rooms_after * 3,
        },
        AbilityEffect::KnightHarvest => {
            if ctx.card_facts.full_harvest_event_id.is_none() {
                return Ok(None);
            }
            let cattle = ctx.owner_inventory.get(&Good::Cattle).copied().unwrap_or(0);
            let total = ctx
                .owner_farm
                .count(FarmCountFact::StoneRooms)
                .saturating_mul(cattle);
            if total == 0 {
                return Ok(None);
            }
            let bonus_points = total
                .saturating_sub(ctx.card_facts.owner_family_feeding_food)
                .min(5);
            Effect::ReceiveAndAwardPoints {
                source: id,
                goods: goods(&[(Good::Food, total - bonus_points)]),
                bonus_points,
            }
        }
        AbilityEffect::AwardPoints { points } => Effect::AwardPoints {
            source: id,
            bonus_points: points,
        },
        AbilityEffect::AwardPointsBySourceUses { first, later } => Effect::AwardPoints {
            source: id,
            bonus_points: Quantity::BySourceUses { first, later }.resolve(ctx),
        },
        AbilityEffect::PayPlayerFoodForPoints {
            payer,
            food,
            points,
        } => {
            let Some(actor) = ctx.card_facts.action_actor else {
                return Ok(None);
            };
            let (payer, recipient) = match payer {
                FoodPointsPayer::Owner => (ctx.card_facts.owner, actor),
                FoodPointsPayer::TriggerActor => (actor, ctx.card_facts.owner),
            };
            let inventory = if payer == ctx.card_facts.owner {
                ctx.owner_inventory
            } else {
                let Some(player) = ctx.card_facts.players.get(payer) else {
                    return Ok(None);
                };
                &player.inventory
            };
            if inventory.get(&Good::Food).copied().unwrap_or(0) < food {
                return Ok(None);
            }
            Effect::PayPlayerFoodForPoints {
                source: id,
                trade: FoodPointTrade {
                    payer,
                    recipient,
                    food,
                    bonus_points: points,
                },
            }
        }
        AbilityEffect::ReceiveMissingFarmGood => {
            let mut missing = SIXTH_SENSE_GOODS
                .into_iter()
                .filter(|good| ctx.owner_inventory.get(good).copied().unwrap_or(0) == 0);
            let Some(good) = missing.next() else {
                return Ok(None);
            };
            if missing.next().is_some() {
                return Ok(None);
            }
            Effect::Receive {
                source: id,
                goods: goods(&[(good, 1)]),
            }
        }
        AbilityEffect::PlaceSaxophoneFamily => Effect::PlaceSaxophoneFamily { source: id },
        AbilityEffect::PlaceStreetChansonnierPerson => {
            Effect::PlaceStreetChansonnierPerson { source: id }
        }
        AbilityEffect::AwardPointsForRemainingRounds => {
            let bonus_points = u32::from(14u8.saturating_sub(ctx.round));
            if bonus_points == 0 {
                return Ok(None);
            }
            Effect::AwardPoints {
                source: id,
                bonus_points,
            }
        }
        AbilityEffect::PlaceRoomMarker { material } => {
            if ctx.card_facts.room_marker_choices.is_empty() {
                return Ok(None);
            }
            Effect::PlaceRoomMarker {
                source: id,
                material,
                rooms: ctx.card_facts.room_marker_choices.to_vec(),
            }
        }
        AbilityEffect::AwardEqualSizeLinePoints => {
            let Some(facts) = work_player(ctx) else {
                return Ok(None);
            };
            let bonus_points = crate::board_layout::equal_size_line_points(
                &facts.spaces,
                ctx.card_facts.round_action_spaces,
                ctx.card_facts.green_action_layout,
            );
            if bonus_points == 0 {
                return Ok(None);
            }
            Effect::AwardPoints {
                source: id,
                bonus_points,
            }
        }
        AbilityEffect::ExchangeNurseryReed => Effect::ExchangeNurseryReed { source: id },
        AbilityEffect::PayForPointsWithGoods {
            costs,
            points,
            other_receipt,
        } => {
            let costs = costs
                .into_iter()
                .filter(|cost| {
                    affordable(ctx.owner_inventory, cost).is_ok()
                        || ctx.card_facts.village_school_funds_ability
                })
                .collect::<Vec<_>>();
            if costs.is_empty() {
                return Ok(None);
            }
            Effect::PayForPointsWithGoods {
                source: id,
                costs,
                points,
                other_receipt,
            }
        }
        AbilityEffect::PayForBornFamilyPoints { good, retroactive } => {
            let births = if retroactive {
                ctx.card_facts.owner_births_before_play
            } else {
                ctx.card_facts
                    .family_growth
                    .map_or(0, |growth| growth.offspring_count())
            };
            let maximum = births.min(ctx.owner_inventory.get(&good).copied().unwrap_or(0));
            let cost_per_point = std::num::NonZeroU32::MIN;
            if maximum == 0 {
                return Ok(None);
            }
            Effect::PayForPoints {
                source: id,
                good,
                cost_per_point,
                maximum,
            }
        }
        AbilityEffect::ChoosePayOrReceive {
            free_gains,
            cost,
            paid_gains,
        } => {
            let free_goods = resolve_gains(free_gains);
            if affordable(ctx.owner_inventory, &cost).is_err()
                && !ctx.card_facts.village_school_funds_ability
            {
                Effect::Receive {
                    source: id,
                    goods: free_goods,
                }
            } else {
                Effect::ChoosePayOrReceive {
                    source: id,
                    free_goods,
                    cost,
                    paid_goods: resolve_gains(paid_gains),
                }
            }
        }
        AbilityEffect::ReturnAnimals { animals } => {
            let available: Inventory = animals
                .into_iter()
                .filter(|good| ctx.owner_inventory.get(good).copied().unwrap_or(0) > 0)
                .map(|good| (good, 1))
                .collect();
            if available.is_empty() {
                return Ok(None);
            }
            Effect::ReturnAnimals {
                source: id,
                available,
            }
        }
        AbilityEffect::RewardConversionInput {
            good,
            food_per_input,
            points_per_input,
        } => {
            let count = ctx.actual_conversion_input.get(&good).copied().unwrap_or(0);
            if count == 0 {
                return Ok(None);
            }
            Effect::Convert {
                source: id,
                input: Inventory::new(),
                output: goods(&[(
                    Good::Food,
                    count
                        .checked_mul(food_per_input)
                        .ok_or(CardError::QuantityOverflow)?,
                )]),
                bonus_points: count
                    .checked_mul(points_per_input)
                    .filter(|n| *n <= i32::MAX as u32)
                    .ok_or(CardError::QuantityOverflow)?,
            }
        }
        AbilityEffect::StoreBountifulHarvestFood => {
            let Some(facts) = ctx
                .card_facts
                .bountiful_harvest
                .filter(|facts| facts.qualifies())
            else {
                return Ok(None);
            };
            Effect::StoreBountifulHarvestFood {
                source: id,
                harvest: facts.scope,
            }
        }
        AbilityEffect::StoreSheepConversionFood => {
            let amount = ctx.animal_to_food_input(Good::Sheep);
            if amount == 0 {
                return Ok(None);
            }
            Effect::StoreSupplyConversionGoods {
                source: id,
                good: Good::Food,
                amount,
            }
        }
        AbilityEffect::StoreConversionGoods { rule } => {
            let good = rule.good();
            let credit = match rule {
                ConversionStoreRule::BirdcageFood => 1,
                ConversionStoreRule::BasinWood => ctx
                    .unallocated_converted_animals(id, Good::Boar)
                    .saturating_mul(2),
                ConversionStoreRule::PeltFood => [Good::Sheep, Good::Boar, Good::Cattle]
                    .into_iter()
                    .map(|animal| ctx.animal_to_food_input(animal))
                    .fold(0u32, u32::saturating_add)
                    .min(
                        ctx.owner_farm.rooms.saturating_sub(
                            ctx.card_facts
                                .stored_card_goods
                                .and_then(|goods| goods.get(&good))
                                .copied()
                                .unwrap_or(0),
                        ),
                    ),
            };
            let stored = ctx
                .card_facts
                .stored_card_goods
                .and_then(|goods| goods.get(&good))
                .copied()
                .unwrap_or(0);
            let maximum = credit
                .min(ctx.owner_inventory.get(&good).copied().unwrap_or(0))
                .min(u32::MAX - stored);
            if maximum == 0 {
                return Ok(None);
            }
            Effect::StoreConversionGoods {
                source: id,
                good,
                maximum,
            }
        }
        AbilityEffect::FarmCardAction { action } => {
            if matches!(
                action,
                crate::z_animal_fences::FarmCardAction::TipMaypole
                    | crate::z_animal_fences::FarmCardAction::ReturnWagonFort
                    | crate::z_animal_fences::FarmCardAction::RearrangeFences
            ) && !ctx.card_facts.between_actions
            {
                return Ok(None);
            }
            Effect::FarmCardAction { source: id, action }
        }
        AbilityEffect::WithdrawStoredCrop => Effect::WithdrawStoredCrop { source: id },
        AbilityEffect::StoreStockCrop {
            crop,
            food,
            maximum,
        } => {
            if ctx.card_facts.source_uses >= maximum
                || ctx.owner_inventory.get(&crop.good()).copied().unwrap_or(0) == 0
                || ctx
                    .owner_inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(food)
                    .is_none()
            {
                return Ok(None);
            }
            Effect::StoreStockCrop {
                source: id,
                crop,
                food,
            }
        }
        AbilityEffect::StorehouseStock { operation } => Effect::StorehouseStock {
            source: id,
            operation,
        },
        AbilityEffect::StorePersonalBuildingResource => {
            let resources: Vec<_> = ctx
                .owner_inventory
                .iter()
                .filter_map(|(&good, &amount)| {
                    (is_building_resource(good) && amount > 0).then_some(good)
                })
                .collect();
            if resources.is_empty() {
                return Ok(None);
            }
            Effect::StorePersonalBuildingResource {
                source: id,
                resources,
            }
        }
        AbilityEffect::HoldStablePiece => Effect::HoldStablePiece { source: id },
        AbilityEffect::StoreDistinctMarker { good } => {
            if ctx
                .card_facts
                .stored_card_markers
                .is_some_and(|goods| goods.contains(&good))
                || good != Good::Food
                    && (ctx.actual_conversion_input.get(&good).copied().unwrap_or(0) == 0
                        || ctx
                            .actual_conversion_output
                            .get(&Good::Food)
                            .copied()
                            .unwrap_or(0)
                            == 0)
                || matches!(good, Good::Sheep | Good::Boar | Good::Cattle)
                    && ctx.unallocated_converted_animals(id, good) == 0
            {
                return Ok(None);
            }
            Effect::StoreDistinctMarker { source: id, good }
        }
        AbilityEffect::StoreConvertedAnimals { animal } => {
            if id == CardId::SchlachterChurch
                && ctx
                    .card_facts
                    .stored_card_goods
                    .is_some_and(Inventory::is_empty)
            {
                return Ok(None);
            }
            let stored = ctx
                .card_facts
                .stored_card_goods
                .and_then(|goods| goods.get(&animal))
                .copied()
                .unwrap_or(0);
            let capacity = if id == CardId::Taxidermist {
                1
            } else {
                u32::MAX
            };
            let maximum = ctx
                .unallocated_converted_animals(id, animal)
                .min(capacity.saturating_sub(stored));
            if maximum == 0 {
                return Ok(None);
            }
            Effect::StoreConvertedAnimals {
                source: id,
                animal,
                maximum,
            }
        }
        AbilityEffect::RedeemConvertedAnimals => Effect::RedeemConvertedAnimals,
        AbilityEffect::PayUnusedCells => {
            let maximum = ctx
                .card_facts
                .players
                .get(ctx.card_facts.owner)
                .map_or(0, |facts| facts.unused_farm_spaces)
                .min(ctx.owner_inventory.get(&Good::Food).copied().unwrap_or(0));
            if maximum == 0 {
                return Ok(None);
            }
            Effect::PayUnusedCells {
                source: id,
                maximum,
            }
        }
        AbilityEffect::GrowFamilyAfterRoomBuild => {
            let maximum = ctx
                .farm_change
                .rooms_after
                .saturating_sub(ctx.farm_change.rooms_before);
            if maximum == 0 {
                return Ok(None);
            }
            Effect::GrowFamily {
                source: id,
                maximum,
            }
        }
        AbilityEffect::AdoptNewborns => {
            let Some(fact) = ctx.card_facts.family_growth else {
                return Ok(None);
            };
            if fact.newborn_workers.is_empty()
                || ctx.owner_inventory.get(&Good::Food).copied().unwrap_or(0) == 0
            {
                return Ok(None);
            }
            Effect::AdoptNewborns {
                source: id,
                workers: fact.newborn_workers.clone(),
            }
        }
        AbilityEffect::RepeatWorkerAction => {
            let cost = goods(&[(Good::Food, 1)]);
            if affordable(ctx.owner_inventory, &cost).is_err() {
                return Ok(None);
            }
            match ctx.card_facts.worker_action_repeat {
                Some(WorkerActionRepeat::TakeAccumulation(ref taken)) => Effect::PayThenReceive {
                    source: id,
                    cost,
                    goods: taken.clone(),
                },
                Some(WorkerActionRepeat::ResolveAction) => Effect::GrantAction {
                    source: id,
                    action: GrantedAction::AfterPayingSupply {
                        payment: cost,
                        action: Box::new(GrantedAction::RepeatWorkerAction),
                    },
                },
                None => return Ok(None),
            }
        }
        AbilityEffect::DiscardMinorForBuildingMaterial => {
            if ctx.card_facts.full_harvest_event_id.is_none() {
                return Ok(None);
            }
            Effect::DiscardMinorForBuildingMaterial { source: id }
        }
        AbilityEffect::ExchangeMinorForOccupation => Effect::ExchangeMinorForOccupation,
        AbilityEffect::ReceiveLastNeighborAccumulation => {
            let Some(goods) = &ctx.card_facts.vampire_accumulation else {
                return Ok(None);
            };
            Effect::Receive {
                source: id,
                goods: goods.clone(),
            }
        }
        AbilityEffect::ArchiveHandCard => {
            let hand_size = ctx.card_facts.owner_hand_size;
            if hand_size == 0 || ctx.card_facts.owner_cards.contains(&CardId::LanternWonder) {
                return Ok(None);
            }
            Effect::ArchiveHandCard {
                source: id,
                hand_size,
            }
        }
        AbilityEffect::DiscardBegging { maximum } => {
            let maximum = maximum.min(ctx.card_facts.owner_begging);
            if maximum == 0 {
                return Ok(None);
            }
            Effect::DiscardBegging {
                source: id,
                maximum,
            }
        }
        AbilityEffect::RepayBegging { food_cost } => {
            if ctx.card_facts.owner_repayable_begging == 0
                || affordable(ctx.owner_inventory, &goods(&[(Good::Food, food_cost)])).is_err()
            {
                return Ok(None);
            }
            Effect::RepayBegging {
                source: id,
                food_cost,
            }
        }
        AbilityEffect::BorrowOccupation => Effect::BorrowOccupation { source: id },
        AbilityEffect::DeactivateOccupation => Effect::DeactivateOccupation { source: id },
        AbilityEffect::ReplaceOccupation => {
            if ctx.owner_inventory.get(&Good::Food).copied().unwrap_or(0) == 0 {
                return Ok(None);
            }
            Effect::ReplaceOccupation { source: id }
        }
        AbilityEffect::OfferGrainSale => {
            if ctx.owner_inventory.get(&Good::Grain).copied().unwrap_or(0) == 0 {
                return Ok(None);
            }
            Effect::OfferGrainSale { source: id }
        }
        AbilityEffect::Convert {
            bonus_points,
            input,
            mut output,
        } => {
            if affordable(ctx.owner_inventory, &input).is_err()
                || !conversion_is_permitted(
                    ctx.card_facts.owner_cards.contains(&CardId::Vegetarian),
                    &input,
                    &output,
                    &Inventory::new(),
                )
            {
                return Ok(None);
            }
            reduce_vegetable_food(
                ctx.card_facts.vegetable_food_reduction,
                &input,
                &mut output,
                &mut Inventory::new(),
            );
            Effect::Convert {
                bonus_points,
                source: id,
                input,
                output,
            }
        }
        AbilityEffect::MarkGrandPensionarySpaces => Effect::MarkGrandPensionarySpaces,
        AbilityEffect::DistributeActionSpaceGoods {
            good,
            from,
            destinations,
        } => Effect::DistributeActionSpaceGoods {
            source: id,
            good,
            from: from.into(),
            destinations: destinations.into_iter().map(str::to_owned).collect(),
        },
        AbilityEffect::PlaceGoodsOnActionSpace {
            goods,
            payment,
            reward,
        } => {
            if affordable(ctx.owner_inventory, &payment).is_err() {
                return Ok(None);
            }
            Effect::PlaceGoodsOnActionSpace {
                source: id,
                goods,
                payment,
                reward,
            }
        }
        AbilityEffect::ScheduleReceive {
            goods,
            rounds,
            repeat,
        } => {
            let end = match rounds {
                ScheduleRounds::AllFuture => 14,
                ScheduleRounds::Next { count } => ctx.round.saturating_add(count).min(14),
            };
            Effect::CreateReservations {
                source: id,
                receipts: ((ctx.round + 1)..=end)
                    .map(|round| ScheduledReceipt {
                        round,
                        goods: goods.clone(),
                        resolution: ReservationResolution::Receive,
                    })
                    .collect(),
                repeat,
            }
        }
        AbilityEffect::EducateOccupation => Effect::GrantAction {
            source: id,
            action: GrantedAction::PlayCard {
                occupation_food_cost: if ctx.card_facts.owner_occupation_count >= 3 {
                    2
                } else {
                    3
                },
                allow_occupation: true,
                allow_minor: false,
            },
        },
        AbilityEffect::FenceNewStable => {
            if ctx.card_facts.newly_built_stables.is_empty() {
                return Ok(None);
            }
            Effect::GrantAction {
                source: id,
                action: GrantedAction::AfterPayingSupply {
                    payment: goods(&[(Good::Food, 1)]),
                    action: Box::new(GrantedAction::FenceNewStable {
                        eligible_cells: ctx.card_facts.newly_built_stables.to_vec(),
                    }),
                },
            }
        }
        AbilityEffect::SowReceivedCrop => {
            let Some(receipt) = ctx.card_facts.goods_receipt else {
                return Ok(None);
            };
            let Some(crop) = [crate::farm::Crop::Grain, crate::farm::Crop::Vegetable]
                .into_iter()
                .find(|crop| receipt.goods.get(&crop.good()) == Some(&1))
            else {
                return Ok(None);
            };
            Effect::GrantAction {
                source: id,
                action: GrantedAction::Sow {
                    maximum_plantings: Some(1),
                    crop: Some(crop),
                },
            }
        }
        AbilityEffect::SowReceivedVegetables => {
            if ctx.card_facts.goods_receipt.is_some_and(|receipt| {
                receipt.cause
                    == GoodsReceiptCause::Card {
                        card: CardId::TuileriesGarden,
                    }
            }) {
                return Ok(None);
            }
            let quantity = ctx
                .card_facts
                .goods_receipt
                .expect("Sower selector has an actual vegetable receipt")
                .goods[&Good::Vegetable];
            Effect::GrantAction {
                source: id,
                action: GrantedAction::Sow {
                    maximum_plantings: Some(quantity),
                    crop: Some(crate::farm::Crop::Vegetable),
                },
            }
        }
        AbilityEffect::CopyExtension => {
            let maximum_rooms = ctx
                .farm_change
                .rooms_after
                .saturating_sub(ctx.farm_change.rooms_before);
            if maximum_rooms == 0 {
                return Ok(None);
            }
            Effect::GrantAction {
                source: id,
                action: GrantedAction::CopyExtension {
                    maximum_rooms,
                    material: ctx.owner_farm.house_material,
                },
            }
        }
        AbilityEffect::CopyRenovation => Effect::GrantAction {
            source: id,
            action: GrantedAction::CopyRenovation {
                from: ctx.owner_farm.house_material,
            },
        },
        AbilityEffect::BuildRoomAfterRenovation => {
            let (Some(from), Some(to)) = (
                ctx.farm_change.house_material_before,
                ctx.farm_change.house_material_after,
            ) else {
                return Ok(None);
            };
            if weekend_room_base(from, to).is_err() {
                return Ok(None);
            }
            Effect::GrantAction {
                source: id,
                action: GrantedAction::BuildRoomAfterRenovation { from, to },
            }
        }
        AbilityEffect::ChooseMoochPeer => Effect::ChooseMoochPeer { source: id },
        AbilityEffect::MoveAfterFamilyGrowth => Effect::MoveAfterFamilyGrowth { source: id },
        AbilityEffect::MoveToTravelingPlayers => Effect::MoveToTravelingPlayers { source: id },
        AbilityEffect::CrownPrinceActions => Effect::CrownPrinceActions { source: id },
        AbilityEffect::UseSpaceAfterHarvest { cost } => {
            Effect::UseSpaceAfterHarvest { source: id, cost }
        }
        AbilityEffect::CollectDistinctGoods => {
            let visits = ctx.card_facts.source_uses;
            if !(1..=4).contains(&visits) {
                return Ok(None);
            }
            let available = [
                Good::Wood,
                Good::Clay,
                Good::Reed,
                Good::Stone,
                Good::Grain,
                Good::Vegetable,
                Good::Sheep,
                Good::Boar,
                Good::Cattle,
            ];
            let options = (0_u16..1 << available.len())
                .filter(|selection| selection.count_ones() == 5 + visits)
                .map(|selection| {
                    available
                        .iter()
                        .enumerate()
                        .filter_map(|(index, &good)| {
                            (selection & (1 << index) != 0).then_some((good, 1))
                        })
                        .collect()
                })
                .collect();
            Effect::ChooseReceive {
                source: id,
                options,
            }
        }
        AbilityEffect::RewardRoundCardPlayer => {
            let players: Vec<_> = ctx
                .card_facts
                .round_card_players
                .iter()
                .enumerate()
                .filter_map(|(player, &played)| played.then_some(player))
                .collect();
            if players.is_empty() {
                return Ok(None);
            }
            Effect::RewardRoundCardPlayer {
                source: id,
                players,
            }
        }
        AbilityEffect::ClaimMinerStone => Effect::ClaimMinerStone { source: id },
        AbilityEffect::SeekOccupation => {
            let counts = ctx.card_facts.players;
            let owner = ctx.card_facts.owner;
            let Some(own) = counts.get(owner).and_then(|facts| facts.occupations) else {
                return Ok(None);
            };
            if counts
                .iter()
                .enumerate()
                .filter(|(player, facts)| {
                    *player != owner && facts.occupations.is_some_and(|count| count > own)
                })
                .count()
                < 2
            {
                return Ok(None);
            }
            Effect::GrantAction {
                source: id,
                action: GrantedAction::PlayCard {
                    occupation_food_cost: 1,
                    allow_occupation: true,
                    allow_minor: false,
                },
            }
        }
        AbilityEffect::GrantFamilyGrowthToActor => {
            let action = GrantedAction::FamilyGrowth {
                source: id,
                room_rule: FamilyGrowthRoomRule::VacantRoomsOnly,
                count: 1,
            };
            Effect::GrantAction {
                source: id,
                action: if ctx.actor_is_owner {
                    action
                } else {
                    GrantedAction::AfterPayingSourceOwner {
                        payment: goods(&[(Good::Food, 2)]),
                        action: Box::new(action),
                    }
                },
            }
        }
        AbilityEffect::GrantAction { action } => Effect::GrantAction { source: id, action },
        AbilityEffect::ChooseConversion { options } => {
            let vegetarian = ctx.card_facts.owner_cards.contains(&CardId::Vegetarian);
            let options = options
                .into_iter()
                .filter(|trade| {
                    affordable(ctx.owner_inventory, &trade.input).is_ok()
                        && conversion_is_permitted(
                            vegetarian,
                            &trade.input,
                            &trade.output,
                            &Inventory::new(),
                        )
                })
                .collect::<Vec<_>>();
            if options.is_empty() {
                return Ok(None);
            }
            Effect::ChooseConversion {
                source: id,
                options,
            }
        }
        AbilityEffect::ExchangeEqualQuantity {
            input,
            output,
            maximum,
        } => {
            let maximum = maximum.min(ctx.owner_inventory.get(&input).copied().unwrap_or_default());
            if maximum == 0 {
                return Ok(None);
            }
            Effect::ExchangeEqualQuantity {
                input,
                output,
                maximum,
            }
        }
        AbilityEffect::ChooseConversionOutput { input, outputs } => {
            if affordable(ctx.owner_inventory, &input).is_err() {
                return Ok(None);
            }
            let vegetarian = ctx.card_facts.owner_cards.contains(&CardId::Vegetarian);
            let outputs: Vec<_> = outputs
                .into_iter()
                .filter(|output| {
                    conversion_is_permitted(vegetarian, &input, output, &Inventory::new())
                })
                .map(|mut output| {
                    reduce_vegetable_food(
                        ctx.card_facts.vegetable_food_reduction,
                        &input,
                        &mut output,
                        &mut Inventory::new(),
                    );
                    output
                })
                .collect();
            if outputs.is_empty() {
                return Ok(None);
            }
            Effect::ChooseConversionOutput {
                source: id,
                input,
                outputs,
            }
        }
        AbilityEffect::ScheduleEvenRoundGoods { goods } => {
            let receipts = even_round_receipts(ctx.round, goods);
            if receipts.is_empty() {
                return Ok(None);
            }
            Effect::CreateReservations {
                source: id,
                receipts,
                repeat: ScheduleRepeat::OncePerSource,
            }
        }
        AbilityEffect::ScheduleAlternatingCrops => {
            let receipts = alternating_crop_receipts(ctx.round);
            if receipts.is_empty() {
                return Ok(None);
            }
            Effect::CreateReservations {
                source: id,
                receipts,
                repeat: ScheduleRepeat::OncePerSource,
            }
        }
        AbilityEffect::ChooseNewActionResource => {
            if !ctx.card_facts.owner_final_action_available
                || ctx.card_facts.new_direct_action_resources.is_empty()
            {
                return Ok(None);
            }
            Effect::ChooseReceive {
                source: id,
                options: ctx
                    .card_facts
                    .new_direct_action_resources
                    .iter()
                    .map(|&g| goods(&[(g, 1)]))
                    .collect(),
            }
        }
        AbilityEffect::ChooseMissingBuildingResources => {
            let missing: Vec<_> = [Good::Wood, Good::Clay, Good::Reed, Good::Stone]
                .into_iter()
                .filter(|good| ctx.owner_inventory.get(good).copied().unwrap_or(0) == 0)
                .collect();
            if missing.is_empty() {
                return Ok(None);
            }
            let mut options = Vec::new();
            for (index, &good) in missing.iter().enumerate() {
                options.push(goods(&[(good, 1)]));
                options.extend(
                    missing[index + 1..]
                        .iter()
                        .map(|&other| goods(&[(good, 1), (other, 1)])),
                );
            }
            Effect::ChooseReceive {
                source: id,
                options,
            }
        }
        AbilityEffect::PlowPerRemainingHarvest => {
            let maximum_fields = ctx.card_facts.remaining_full_harvests;
            if maximum_fields == 0 {
                return Ok(None);
            }
            Effect::GrantAction {
                source: id,
                action: GrantedAction::Plow {
                    maximum_fields,
                    cost: Inventory::new(),
                },
            }
        }
        AbilityEffect::SowVegetablesInPlowedFields => {
            let cells = ctx.card_facts.just_plowed_cells;
            if cells.is_empty() {
                return Ok(None);
            }
            Effect::GrantAction {
                source: id,
                action: GrantedAction::SowInFields {
                    cells: cells.to_vec(),
                    crop: crate::farm::Crop::Vegetable,
                },
            }
        }
        AbilityEffect::PoorhouseDraw => Effect::PoorhouseDraw,
        AbilityEffect::DrawContortionistResources => Effect::DrawContortionistResources,
        AbilityEffect::EastIndiaCompanyDraw => Effect::EastIndiaCompanyDraw,
        AbilityEffect::StockpileRoundGoods => {
            let food = ctx.owner_inventory.get(&Good::Food).copied().unwrap_or(0);
            let good = match food {
                0..=1 => Good::Wood,
                2..=3 => Good::Clay,
                4..=5 => Good::Reed,
                _ => Good::Stone,
            };
            Effect::Receive {
                source: id,
                goods: goods(&[(good, 1)]),
            }
        }
        AbilityEffect::ChooseZeroStockReward => {
            let options = zero_stock_reward_options(
                ctx.owner_inventory,
                ctx.card_facts.owner_card_supply_food,
            );
            if options.is_empty() {
                return Ok(None);
            }
            Effect::ChooseReceive {
                source: id,
                options,
            }
        }
        AbilityEffect::TakeMatchedAccumulation { minimum_round } => {
            if ctx.round < minimum_round {
                return Ok(None);
            }
            Effect::TakeMatchedAccumulation { source: id }
        }
        AbilityEffect::GrowFromHousedOffspring => {
            let Some(births) = ctx.card_facts.housed_offspring else {
                return Ok(None);
            };
            let species = [Good::Sheep, Good::Boar, Good::Cattle];
            let mut actions = Vec::new();
            for (index, first) in species.into_iter().enumerate() {
                for &second in &species[index..] {
                    let mut payment = goods(&[(first, 1)]);
                    *payment.entry(second).or_default() += 1;
                    if affordable(births, &payment).is_ok() {
                        actions.push(GrantedAction::AfterPayingSupply {
                            payment,
                            action: Box::new(GrantedAction::FamilyGrowth {
                                source: id,
                                room_rule: FamilyGrowthRoomRule::WithoutRoom,
                                count: 1,
                            }),
                        });
                    }
                }
            }
            if actions.is_empty() {
                return Ok(None);
            }
            Effect::ChooseGrantAction {
                source: id,
                actions,
            }
        }
        AbilityEffect::ChooseAdditionalPlacement => {
            Effect::ChooseAdditionalPlacement { source: id }
        }
        AbilityEffect::ChooseGrantAction { actions } => Effect::ChooseGrantAction {
            source: id,
            actions,
        },
    };
    if matches!(&effect, Effect::Receive { goods, .. } if goods.is_empty()) {
        return Ok(None);
    }
    Ok(Some(effect))
}

fn house_material_rank(material: HouseMaterial) -> u8 {
    match material {
        HouseMaterial::Wood => 0,
        HouseMaterial::Clay => 1,
        HouseMaterial::Stone => 2,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lumber_mill_reduces_major_and_minor_improvement_costs_and_stacks_with_other_material_discounts()
     {
        let owned = [CardId::LumberMill, CardId::Bricklayer];
        let base = goods(&[(Good::Wood, 1), (Good::Clay, 2)]);
        for card in [CardId::Well, CardId::Flagon] {
            assert_eq!(
                quote_cost(base.clone(), CostOperation::Improvement { card }, &owned).unwrap(),
                goods(&[(Good::Clay, 1)]),
            );
        }
        assert_eq!(
            quote_cost(
                goods(&[(Good::Wood, 2)]),
                CostOperation::Room {
                    material: HouseMaterial::Wood
                },
                &owned,
            )
            .unwrap(),
            goods(&[(Good::Wood, 2)]),
        );
    }

    #[test]
    fn k_sawhorse_fence_payment_orders_prefix_before_hedge_suffix() {
        for (existing, new, base, wood, hedge) in [
            (0, 0, 0, 0, 0),
            (0, 4, 0, 1, 3),
            (0, 15, 0, 8, 3),
            (2, 4, 0, 0, 3),
            (8, 4, 0, 0, 3),
            (0, 4, 4, 0, 0),
            (0, 7, 4, 0, 3),
            (0, 8, 4, 1, 2),
            (0, 5, 0, 2, 2),
        ] {
            let payment = fence_payment(new, base, 3, Some(existing), false);
            assert_eq!(
                payment.cost.get(&Good::Wood).copied().unwrap_or(0),
                wood,
                "existing={existing}, new={new}, base={base}"
            );
            assert_eq!(
                payment.free_additional_used, hedge,
                "existing={existing}, new={new}, base={base}"
            );
        }
        assert_eq!(
            fence_payment(5, 3, 3, None, false),
            FencePayment {
                cost: Inventory::new(),
                free_additional_used: 2,
            }
        );
    }

    #[test]
    fn k_educator_foreign_actual_card_boundary_and_physical_occupation_fee() {
        let empty = Inventory::new();
        let all = [
            CardId::Educator,
            CardId::Academic,
            CardId::Cook,
            CardId::MasterBaker,
        ];
        for count in 1..=4 {
            let mut ctx = TriggerContext {
                target: Target::CardPlay,
                boundary: Boundary::After,
                actor_is_owner: false,
                owner_inventory: &empty,
                owner_farm: FarmFacts::default(),
                action_space: Some("occupation"),
                current_round_action_space: None,
                card_facts: TriggerFacts {
                    owner_cards: &all[..count],
                    owner_occupation_count: count as u32,
                    ..Default::default()
                },
                played_card: Some(CardId::Cook),
                conversion_source_card: None,
                cause_is_action: true,
                taken: &empty,
                taken_from_action_space: &empty,
                retained_from_action_space: None,
                actual_conversion_input: &empty,
                actual_conversion_output: &empty,
                farm_change: FarmChangeFacts::default(),
                family_counts: FamilyCountFacts::default(),
                completed_action_branches: &[],
                take_requested_goods: &[],
                round: 2,
            };
            let expected = Effect::GrantAction {
                source: CardId::Educator,
                action: GrantedAction::PlayCard {
                    occupation_food_cost: if count >= 3 { 2 } else { 3 },
                    allow_occupation: true,
                    allow_minor: false,
                },
            };
            assert_eq!(
                trigger_effect(CardId::Educator, 0, &ctx).unwrap(),
                Some(expected.clone())
            );
            ctx.action_space = Some("card_grant");
            ctx.cause_is_action = false;
            assert_eq!(
                trigger_effect(CardId::Educator, 0, &ctx).unwrap(),
                Some(expected)
            );
            for (target, boundary, owner, card) in [
                (
                    Target::CardPlay,
                    Boundary::Before,
                    false,
                    Some(CardId::Cook),
                ),
                (Target::CardPlay, Boundary::After, true, Some(CardId::Cook)),
                (
                    Target::CardPlay,
                    Boundary::After,
                    false,
                    Some(CardId::BreadPaddle),
                ),
                (Target::CardPlay, Boundary::After, false, None),
                (
                    Target::ActionUse,
                    Boundary::After,
                    false,
                    Some(CardId::Cook),
                ),
            ] {
                ctx.target = target;
                ctx.boundary = boundary;
                ctx.actor_is_owner = owner;
                ctx.played_card = card;
                assert!(trigger_effect(CardId::Educator, 0, &ctx).unwrap().is_none());
            }
        }
    }

    #[test]
    fn k_cattle_breeder_printed_contract_and_immediate_actual_cattle() {
        let id = CardId::try_from(101295).unwrap();
        let d = card(id).expect("classic K Cattle Breeder executes");
        assert_eq!(d.kind, CardKind::Occupation);
        assert_eq!(d.cost, CardCost::OccupationActionFee);
        assert_eq!(d.prerequisite, Prerequisite::None);
        assert_eq!(d.printed_points, 0);
        assert_eq!(metadata(id).min_players, Some(4));
        assert_eq!(
            on_play(id, 1).unwrap(),
            vec![Effect::Receive {
                source: id,
                goods: goods(&[(Good::Cattle, 1)]),
            }]
        );
    }

    #[test]
    fn k_sleeping_corner_definition_is_classic_minor_with_wood_cost_and_grain_prerequisite() {
        let id: CardId = "101139".parse().unwrap();
        let definition = card(id).expect("Sleeping Corner must be executable");
        assert_eq!(definition.kind, CardKind::MinorImprovement);
        assert_eq!(
            definition.cost,
            CardCost::Resources {
                goods: goods(&[(Good::Wood, 1)])
            }
        );
        assert_eq!(definition.printed_points, 1);
        assert_eq!(
            definition.prerequisite,
            Prerequisite::GrainFields { minimum: 2 }
        );
        assert_eq!(metadata(id).deck, Some(Deck::K));
        assert!(!definition.modifiers.is_empty());
        let inventory = goods(&[(Good::Wood, 1)]);
        assert_eq!(
            quote_play(
                id,
                &PlayContext {
                    inventory: &inventory,
                    owned_cards: &[],
                    occupations: 0,
                    other_player_occupations: &[],
                    farm: FarmFacts::default(),
                    occupation_food_cost: None,
                    round: 1
                },
                CostChoice::Resources
            ),
            Err(CardError::PrerequisiteNotMet)
        );
    }

    #[test]
    fn i_corn_profiteer_printed_terms_require_actual_offers() {
        let d = card(CardId::try_from(101239).unwrap()).unwrap();
        assert_eq!(d.printed_points, 0);
        assert!(matches!(d.cost, CardCost::OccupationActionFee));
        assert_eq!(d.abilities[0].trigger.target, Target::Game);
        assert_eq!(d.abilities[0].trigger.boundary, Boundary::During);
        assert!(
            d.conversions.is_empty(),
            "a recipe must not bypass opposing offers"
        );
    }

    #[test]
    fn i_businessman_printed_definition_is_registered() {
        let id = CardId::try_from(101228).unwrap();
        assert!(CardId::IMPLEMENTED.contains(&id));
        let definition = card(id).unwrap();
        assert_eq!(definition.kind, CardKind::Occupation);
        assert_eq!(definition.cost, CardCost::OccupationActionFee);
        assert_eq!(definition.printed_points, 0);
        assert_eq!(metadata(id).min_players, Some(3));
        assert_eq!(definition.prerequisite, Prerequisite::None);
    }

    #[test]
    fn i_layabout_printed_definition_is_registered() {
        let id = CardId::try_from(101244).unwrap();
        let d = card(id).unwrap();
        assert!(CardId::IMPLEMENTED.contains(&id));
        assert_eq!(d.kind, CardKind::Occupation);
        assert_eq!(d.cost, CardCost::OccupationActionFee);
        assert_eq!(d.printed_points, 0);
        assert_eq!(d.prerequisite, Prerequisite::None);
        assert_eq!(metadata(id).min_players, Some(1));
    }

    #[test]
    fn i_watermill_printed_definition_is_registered() {
        let id = CardId::try_from(101103).unwrap();
        assert!(CardId::IMPLEMENTED.contains(&id));
        let definition = card(id).unwrap();
        assert_eq!(definition.kind, CardKind::MinorImprovement);
        assert_eq!(definition.printed_points, 2);
        assert_eq!(
            definition.cost,
            CardCost::Resources {
                goods: goods(&[
                    (Good::Wood, 1),
                    (Good::Clay, 2),
                    (Good::Reed, 1),
                    (Good::Stone, 2)
                ])
            }
        );
        assert_eq!(definition.prerequisite, Prerequisite::None);
        assert!(!has_bread_icon(id));
        assert!(!has_pan_icon(id));
    }

    #[test]
    fn k_traveling_salesman_source_contract() {
        let id = CardId::try_from(101281).unwrap();
        let d = card(id).unwrap();
        assert_eq!(d.kind, CardKind::Occupation);
        assert_eq!(d.cost, CardCost::OccupationActionFee);
        assert_eq!(d.printed_points, 0);
        assert_eq!(metadata(id).min_players, Some(1));
        assert_eq!(d.prerequisite, Prerequisite::None);
        assert!(
            d.modifiers.iter().any(|modifier| matches!(
                modifier,
                Modifier::ReplaceOriginalImprovementOpportunity
            ))
        );
    }

    #[test]
    fn k_traveling_salesman_pure_original_sequence_replacement() {
        use ImprovementOpportunity::*;
        assert_eq!(
            replace_improvement_opportunity(&[Minor], 0),
            Some((vec![Major { major_food_cost: 0 }], 1, 0))
        );
        assert_eq!(
            replace_improvement_opportunity(&[MajorOrMinor { major_food_cost: 0 }], 0),
            Some((vec![Minor, Minor], 2, 0))
        );
        assert_eq!(
            replace_improvement_opportunity(&[Minor, MajorOrMinor { major_food_cost: 0 }], 1),
            Some((vec![Minor, Minor, Minor], 1, 1))
        );
        assert!(replace_improvement_opportunity(&[Minor], 1).is_none());
        assert!(
            card(CardId::Merchant)
                .unwrap()
                .unresolved_clauses
                .is_empty()
        );
    }

    #[test]
    fn i_animal_feed_printed_contract_and_owned_species_are_exact() {
        let id = CardId::try_from(101101).unwrap();
        let d = card(id).unwrap();
        assert_eq!(d.kind, CardKind::MinorImprovement);
        assert_eq!(
            d.cost,
            CardCost::Resources {
                goods: Inventory::new()
            }
        );
        assert_eq!(d.printed_points, 0);
        assert!(on_play(id, 1).unwrap().is_empty());
        assert_eq!(d.abilities.len(), 1);
        assert_eq!(
            d.abilities[0].trigger,
            Trigger {
                target: Target::FinalScoring,
                boundary: Boundary::Before
            }
        );
        assert_eq!(d.abilities[0].execution, Execution::Mandatory);
    }

    #[test]
    fn i_animal_feed_types_quantity_and_cultivation_prerequisite() {
        let empty = Inventory::new();
        for (stock, expected) in [
            (empty.clone(), empty.clone()),
            (goods(&[(Good::Sheep, 7)]), goods(&[(Good::Sheep, 1)])),
            (
                goods(&[(Good::Sheep, 1), (Good::Boar, 2), (Good::Cattle, 8)]),
                goods(&[(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 1)]),
            ),
        ] {
            let mut ctx = TriggerContext {
                target: Target::FinalScoring,
                boundary: Boundary::Before,
                actor_is_owner: true,
                owner_inventory: &stock,
                owner_farm: FarmFacts::default(),
                action_space: Some("test_space"),
                current_round_action_space: None,
                card_facts: TriggerFacts::default(),
                played_card: None,
                conversion_source_card: None,
                cause_is_action: true,
                taken: &empty,
                taken_from_action_space: &empty,
                retained_from_action_space: None,
                actual_conversion_input: &empty,
                actual_conversion_output: &empty,
                farm_change: FarmChangeFacts::default(),
                family_counts: FamilyCountFacts::default(),
                completed_action_branches: &[],
                take_requested_goods: &[],
                round: 14,
            };
            ctx.target = Target::FinalScoring;
            ctx.boundary = Boundary::Before;
            let extras = [
                CardId::try_from(101120).unwrap(),
                CardId::try_from(101135).unwrap(),
            ];
            ctx.card_facts.owner_cards = &extras;
            match trigger_effect(CardId::AnimalFeed, 0, &ctx).unwrap() {
                None => assert!(expected.is_empty()),
                Some(Effect::Receive { goods, .. }) => assert_eq!(goods, expected),
                other => panic!("unexpected feed effect: {other:?}"),
            }
        }
        for (physical, card_fields, allowed) in [
            (3, 0, false),
            (4, 0, true),
            (3, 1, true),
            (2, 2, true),
            (0, 3, false),
        ] {
            let ctx = PlayContext {
                inventory: &empty,
                owned_cards: &[],
                occupations: 0,
                other_player_occupations: &[],
                farm: FarmFacts {
                    fields: physical,
                    planted_fields: physical,
                    grain_fields: physical,
                    grain_plantings: physical,
                    card_vegetable_fields: card_fields,
                    ..Default::default()
                },
                occupation_food_cost: None,
                round: 1,
            };
            assert_eq!(
                quote_play(CardId::AnimalFeed, &ctx, CostChoice::Resources).is_ok(),
                allowed
            );
        }
    }

    #[test]
    fn i_manure_printed_rule_and_nonharvest_round_end_only() {
        let id = CardId::try_from(101092).unwrap();
        let d = card(id).expect("classic Manure is executable");
        assert_eq!(d.kind, CardKind::MinorImprovement);
        assert_eq!(
            d.cost,
            CardCost::Resources {
                goods: Inventory::new()
            }
        );
        assert_eq!(d.prerequisite, Prerequisite::TotalAnimals { minimum: 2 });
        assert_eq!(d.printed_points, 0);
        assert_eq!(d.abilities[0].execution, Execution::Optional);
        let empty = Inventory::new();
        let mut ctx = TriggerContext {
            target: Target::Round,
            boundary: Boundary::End,
            actor_is_owner: true,
            owner_inventory: &empty,
            owner_farm: FarmFacts::default(),
            action_space: None,
            current_round_action_space: None,
            card_facts: TriggerFacts::default(),
            played_card: None,
            conversion_source_card: None,
            cause_is_action: false,
            taken: &empty,
            taken_from_action_space: &empty,
            retained_from_action_space: None,
            actual_conversion_input: &empty,
            actual_conversion_output: &empty,
            farm_change: FarmChangeFacts::default(),
            family_counts: FamilyCountFacts::default(),
            completed_action_branches: &[],
            take_requested_goods: &[],
            round: 1,
        };
        ctx.target = Target::Round;
        ctx.boundary = Boundary::End;
        for round in 1..=14 {
            ctx.round = round;
            let effect = trigger_effect(id, 0, &ctx).unwrap();
            if [4, 7, 9, 11, 13, 14].contains(&round) {
                assert!(effect.is_none());
            } else {
                assert_eq!(
                    serde_json::to_value(effect.unwrap()).unwrap()["kind"],
                    "extra_field_harvest"
                );
            }
        }
        ctx.round = 1;
        ctx.boundary = Boundary::Start;
        assert!(trigger_effect(id, 0, &ctx).unwrap().is_none());
        ctx.boundary = Boundary::End;
        ctx.actor_is_owner = false;
        assert!(trigger_effect(id, 0, &ctx).unwrap().is_none());
    }

    #[test]
    fn i_harvest_printed_contracts_are_classic_occupations() {
        for (id, players) in [(CardId::Gardener, 1), (CardId::HarvestHelper, 3)] {
            let d = card(id).unwrap();
            assert_eq!(metadata(id).deck, Some(crate::Deck::I));
            assert_eq!(metadata(id).min_players, Some(players));
            assert_eq!(d.kind, CardKind::Occupation);
            assert_eq!(d.cost, CardCost::OccupationActionFee);
            assert_eq!(d.prerequisite, Prerequisite::None);
            assert_eq!(d.printed_points, 0);
            assert!(on_play(id, 1).unwrap().is_empty());
        }
        let gardener = card(CardId::Gardener).unwrap();
        assert_eq!(
            gardener.modifiers,
            vec![Modifier::PreserveHarvestedVegetables]
        );
        assert!(gardener.abilities.is_empty());
        let helper = card(CardId::HarvestHelper).unwrap();
        assert_eq!(helper.abilities.len(), 1);
        assert_eq!(
            helper.abilities[0].trigger,
            Trigger {
                target: Target::HarvestFeeding,
                boundary: Boundary::Start
            }
        );
        assert_eq!(helper.abilities[0].execution, Execution::Optional);
        assert_eq!(
            helper.abilities[0].effect,
            AbilityEffect::HarvestOtherGrainField
        );
    }
    #[test]
    fn i_corn_storehouse_printed_cost_and_harvest_grain_opportunity() {
        let d = card(CardId::CornStorehouse).expect("classic Corn Storehouse is executable");
        assert_eq!(d.kind, CardKind::MinorImprovement);
        assert_eq!(d.printed_points, 1);
        assert_eq!(d.prerequisite, Prerequisite::None);
        assert_eq!(
            d.cost,
            CardCost::ResourceAlternatives {
                options: vec![
                    goods(&[(Good::Wood, 2), (Good::Reed, 2)]),
                    goods(&[(Good::Clay, 2), (Good::Reed, 2)]),
                ]
            }
        );
        assert!(d.modifiers.is_empty());
        assert!(on_play(CardId::CornStorehouse, 4).unwrap().is_empty());
        assert_eq!(d.abilities.len(), 1);
        assert_eq!(d.abilities[0].execution, Execution::Optional);
        let empty = Inventory::new();
        let mut ctx = TriggerContext {
            target: Target::HarvestField,
            boundary: Boundary::End,
            actor_is_owner: true,
            owner_inventory: &empty,
            owner_farm: FarmFacts::default(),
            action_space: None,
            current_round_action_space: None,
            card_facts: TriggerFacts::default(),
            played_card: None,
            conversion_source_card: None,
            cause_is_action: false,
            taken: &empty,
            taken_from_action_space: &empty,
            retained_from_action_space: None,
            actual_conversion_input: &empty,
            actual_conversion_output: &empty,
            farm_change: FarmChangeFacts::default(),
            family_counts: FamilyCountFacts::default(),
            completed_action_branches: &[],
            take_requested_goods: &[],
            round: 4,
        };
        let effect = trigger_effect(CardId::CornStorehouse, 0, &ctx)
            .unwrap()
            .unwrap();
        let value = serde_json::to_value(effect).unwrap();
        assert_eq!(value["kind"], "grant_action");
        assert_eq!(value["action"]["kind"], "sow_reduced_grain");
        ctx.boundary = Boundary::Start;
        assert!(
            trigger_effect(CardId::CornStorehouse, 0, &ctx)
                .unwrap()
                .is_none()
        );
        ctx.boundary = Boundary::End;
        ctx.actor_is_owner = false;
        assert!(
            trigger_effect(CardId::CornStorehouse, 0, &ctx)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn i_hide_farmer_printed_rule_is_an_optional_final_payment() {
        let id = CardId::try_from(101236).unwrap();
        let d = card(id).expect("classic Hide Farmer is executable");
        assert_eq!(d.kind, CardKind::Occupation);
        assert_eq!(d.cost, CardCost::OccupationActionFee);
        assert_eq!(metadata(id).min_players, Some(3));
        assert_eq!(d.printed_points, 0);
        assert_eq!(d.prerequisite, Prerequisite::None);
        assert!(d.modifiers.is_empty());
        assert!(on_play(id, 1).unwrap().is_empty());
        assert_eq!(d.abilities.len(), 1);
        assert_eq!(d.abilities[0].trigger.target, Target::FinalScoring);
        assert_eq!(d.abilities[0].trigger.boundary, Boundary::Start);
        assert_eq!(d.abilities[0].execution, Execution::Optional);
        assert_eq!(
            serde_json::to_value(&d.abilities[0].effect).unwrap()["kind"],
            "pay_unused_cells"
        );
    }

    #[test]
    fn i_hide_farmer_quotes_current_food_and_unused_land_only_at_final_start() {
        let id = CardId::try_from(101236).unwrap();
        let empty = Inventory::new();
        for (food, unused, expected) in [(0, 13, 0), (3, 13, 3), (20, 13, 13), (20, 0, 0)] {
            let stock = goods(&[(Good::Food, food)]);
            let players = [PlayerBoundaryFacts {
                unused_farm_spaces: unused,
                ..Default::default()
            }];
            let mut ctx = TriggerContext {
                target: Target::FinalScoring,
                boundary: Boundary::Start,
                actor_is_owner: true,
                owner_inventory: &stock,
                owner_farm: FarmFacts::default(),
                action_space: None,
                current_round_action_space: None,
                card_facts: TriggerFacts {
                    players: &players,
                    ..TriggerFacts::default()
                },
                played_card: None,
                conversion_source_card: None,
                cause_is_action: false,
                taken: &empty,
                taken_from_action_space: &empty,
                retained_from_action_space: None,
                actual_conversion_input: &empty,
                actual_conversion_output: &empty,
                farm_change: FarmChangeFacts::default(),
                family_counts: FamilyCountFacts::default(),
                completed_action_branches: &[],
                take_requested_goods: &[],
                round: 14,
            };
            let effect = trigger_effect(id, 0, &ctx).unwrap();
            if expected == 0 {
                assert!(effect.is_none());
            } else {
                let value = serde_json::to_value(effect.unwrap()).unwrap();
                assert_eq!(value["kind"], "pay_unused_cells");
                assert_eq!(value["maximum"], expected);
            }
            for (target, boundary, owner) in [
                (Target::Game, Boundary::End, true),
                (Target::FinalScoring, Boundary::End, true),
                (Target::FinalScoring, Boundary::Start, false),
            ] {
                ctx.target = target;
                ctx.boundary = boundary;
                ctx.actor_is_owner = owner;
                assert!(trigger_effect(id, 0, &ctx).unwrap().is_none());
            }
        }
    }

    use super::*;

    #[test]
    fn mixed_house_cards_printed_definition_contract() {
        for (numeric, kind, occupations) in [
            (101136, CardKind::MinorImprovement, 2),
            (101294, CardKind::Occupation, 0),
            (101272, CardKind::Occupation, 0),
        ] {
            let d = card(CardId::try_from(numeric).unwrap()).unwrap();
            assert_eq!(d.kind, kind);
            assert_eq!(d.printed_points, 0);
            assert_eq!(
                d.cost,
                if kind == CardKind::Occupation {
                    CardCost::OccupationActionFee
                } else {
                    CardCost::Resources {
                        goods: Inventory::new(),
                    }
                }
            );
            if occupations > 0 {
                assert_eq!(
                    d.prerequisite,
                    Prerequisite::Occupations {
                        minimum: occupations
                    }
                );
            }
        }
    }

    #[test]
    fn mixed_house_cost_quantities_and_nonregenerating_reductions() {
        assert_eq!(
            card(CardId::FrameBuilder).unwrap().modifiers,
            vec![Modifier::FrameMaterialSubstitution {
                room_material: 2,
                renovation_material: 1,
                wood: 1
            }]
        );
        assert_eq!(metadata(CardId::BrushwoodCollector).min_players, Some(3));
        let ids = [
            CardId::ClayRoof,
            CardId::BrushwoodRoof,
            CardId::BrushwoodCollector,
            CardId::FrameBuilder,
        ];
        let plan = |reed, frame| HouseCostPlan {
            spars: None,
            reed,
            frame,
            construction_discount: None,
            contractor_resource: None,
            designer: None,
        };
        let room = |material, substitutions, owned: &[CardId]| {
            quote_room_cost(
                material,
                RoomCostChoice::Modified {
                    base_card: None,
                    substitutions,
                },
                owned,
            )
        };
        assert_eq!(
            room(
                HouseMaterial::Wood,
                plan(ReedCostPlan::Roofs { clay: 1, wood: 1 }, None),
                &ids
            )
            .unwrap(),
            goods(&[(Good::Wood, 6), (Good::Clay, 1)])
        );
        assert_eq!(
            room(
                HouseMaterial::Clay,
                plan(ReedCostPlan::Collector, Some(FrameMaterial::Clay)),
                &ids
            )
            .unwrap(),
            goods(&[(Good::Wood, 2), (Good::Clay, 3)])
        );
        assert_eq!(
            quote_renovation_cost(
                goods(&[(Good::Stone, 2), (Good::Reed, 1)]),
                HouseMaterial::Stone,
                Some(plan(ReedCostPlan::Collector, Some(FrameMaterial::Stone))),
                &ids
            )
            .unwrap(),
            goods(&[(Good::Stone, 1), (Good::Wood, 2)])
        );
        assert_eq!(
            room(
                HouseMaterial::Stone,
                plan(ReedCostPlan::Ordinary, Some(FrameMaterial::Stone)),
                &ids
            )
            .unwrap(),
            goods(&[(Good::Stone, 3), (Good::Reed, 2), (Good::Wood, 1)])
        );
        assert!(
            house_cost_plans(
                &goods(&[(Good::Reed, 2)]),
                CostOperation::Improvement { card: CardId::Well },
                &ids
            )
            .is_err()
        );
        let mut budgets = cost_reduction_budgets(
            CostOperation::Room {
                material: HouseMaterial::Clay,
            },
            &[CardId::Bricklayer],
        )
        .unwrap();
        let mut first = goods(&[(Good::Clay, 1)]);
        apply_cost_reductions(&mut first, &mut budgets);
        assert_eq!(budgets[0].source, CardId::Bricklayer);
        assert_eq!(budgets[0].remaining, 1);
        let mut later = goods(&[(Good::Clay, 2)]);
        apply_cost_reductions(&mut later, &mut budgets);
        assert_eq!(later[&Good::Clay], 1);
        assert_eq!(budgets[0].remaining, 0);
        apply_cost_reductions(&mut later, &mut budgets);
        assert_eq!(later[&Good::Clay], 1);
        let reduced = [CardId::Carpenter, CardId::Bricklayer, CardId::FrameBuilder];
        assert_eq!(
            quote_room_cost(
                HouseMaterial::Clay,
                RoomCostChoice::Modified {
                    base_card: Some(CardId::Carpenter),
                    substitutions: plan(ReedCostPlan::Ordinary, Some(FrameMaterial::Clay))
                },
                &reduced
            ),
            Err(CardError::InvalidCostChoice)
        );
        assert_eq!(
            quote_room_cost(
                HouseMaterial::Wood,
                RoomCostChoice::Modified {
                    base_card: Some(CardId::Axe),
                    substitutions: plan(ReedCostPlan::Roofs { clay: 2, wood: 0 }, None)
                },
                &[CardId::Axe, CardId::ClayRoof, CardId::Bricklayer]
            )
            .unwrap(),
            goods(&[(Good::Wood, 2)])
        );
        // Bricklayer's two clay budget is already consumed before Frame Builder;
        // it cannot reduce the remaining clay a second time.
        assert_eq!(
            room(
                HouseMaterial::Clay,
                plan(ReedCostPlan::Ordinary, Some(FrameMaterial::Clay)),
                &[CardId::FrameBuilder, CardId::Bricklayer]
            )
            .unwrap(),
            goods(&[(Good::Clay, 1), (Good::Reed, 2), (Good::Wood, 1)])
        );
        assert!(
            room(
                HouseMaterial::Wood,
                plan(ReedCostPlan::Roofs { clay: 1, wood: 2 }, None),
                &ids
            )
            .is_err()
        );
        assert!(
            room(
                HouseMaterial::Wood,
                plan(ReedCostPlan::Collector, None),
                &[]
            )
            .is_err()
        );
        assert!(
            room(
                HouseMaterial::Wood,
                plan(ReedCostPlan::Collector, None),
                &[CardId::BrushwoodCollector, CardId::StrawThatchedRoof]
            )
            .is_err()
        );
        assert!(
            room(
                HouseMaterial::Wood,
                plan(ReedCostPlan::Ordinary, None),
                &ids
            )
            .is_err()
        );
        let choices = room_cost_choices(HouseMaterial::Clay, &ids).unwrap();
        for choice in choices {
            assert!(quote_room_cost(HouseMaterial::Clay, choice, &ids).is_ok());
        }
    }

    #[test]
    fn implemented_catalog_matches_current_metadata() {
        let definitions = catalog();

        assert_eq!(definitions.len(), CardId::IMPLEMENTED.len());
        for (definition, id) in definitions.iter().zip(CardId::IMPLEMENTED) {
            assert_eq!(definition.id, id);
            assert_eq!(definition.source_id, id.source_id());
            assert_eq!(definition.kind, metadata(id).kind);
        }
    }

    #[test]
    fn metadata_only_card_remains_unsupported() {
        let id = all_metadata()
            .iter()
            .map(|entry| entry.id)
            .find(|id| !CardId::IMPLEMENTED.contains(id))
            .expect("metadata contains unsupported cards");

        assert_eq!(card(id), Err(CardError::UnsupportedCard(id)));
    }

    fn base_score(farm: &Farm, inventory: &Inventory) -> BaseScore {
        BaseScore {
            farm: farm.score(inventory),
            family: 6,
            begging: 0,
            animals: crate::animal_actions::score_animals(inventory),
        }
    }

    #[test]
    fn alpha_contractor_substitutes_one_resource_in_rooms_renovations_and_major_improvements() {
        let owner = &[CardId::Contractor];
        let choose = |base| HouseCostPlan {
            spars: None,
            reed: ReedCostPlan::Ordinary,
            frame: None,
            construction_discount: None,
            contractor_resource: Some(base),
            designer: None,
        };
        let room = RoomCostChoice::Modified {
            base_card: None,
            substitutions: choose(Good::Wood),
        };
        let room_cost = goods(&[(Good::Wood, 4), (Good::Reed, 2), (Good::Food, 1)]);
        assert!(
            room_cost_choices(HouseMaterial::Wood, owner)
                .unwrap()
                .contains(&room)
        );
        assert_eq!(
            quote_room_cost(HouseMaterial::Wood, room, owner).unwrap(),
            room_cost
        );
        assert!(quote_room_cost(HouseMaterial::Wood, room, &[]).is_err());

        let renovation = goods(&[(Good::Clay, 2), (Good::Reed, 1)]);
        let selected = Some(choose(Good::Reed));
        assert!(
            house_cost_plans(
                &renovation,
                CostOperation::Renovation {
                    to: HouseMaterial::Clay
                },
                owner,
            )
            .unwrap()
            .contains(&selected)
        );
        assert_eq!(
            quote_renovation_cost(renovation, HouseMaterial::Clay, selected, owner).unwrap(),
            goods(&[(Good::Clay, 2), (Good::Food, 1)]),
        );

        let payment = goods(&[(Good::Clay, 1), (Good::Food, 1)]);
        let context = PlayContext {
            inventory: &payment,
            owned_cards: owner,
            occupations: 1,
            other_player_occupations: &[],
            farm: FarmFacts::default(),
            occupation_food_cost: None,
            round: 1,
        };
        let swap = |from| CostChoice::ResourceSubstitution {
            source: CardId::Contractor,
            from,
            to: Good::Food,
            base: Box::new(CostChoice::Resources),
        };
        assert!(
            play_cost_choices(CardId::Fireplace2, owner, context.farm)
                .unwrap()
                .contains(&swap(Good::Clay))
        );
        assert_eq!(
            quote_play(CardId::Fireplace2, &context, swap(Good::Clay))
                .unwrap()
                .pay,
            payment
        );
        assert_eq!(
            quote_play(CardId::Keys, &context, swap(Good::Stone)),
            Err(CardError::InvalidCostChoice)
        );
    }

    #[test]
    fn fr_full_bottomed_wig_removes_only_renovation_reed_before_substitution() {
        let cards = [CardId::FullBottomedWig, CardId::ClayRoof];
        let renovate = CostOperation::Renovation {
            to: HouseMaterial::Clay,
        };
        let house = goods(&[(Good::Clay, 2), (Good::Reed, 1)]);
        assert_eq!(
            quote_cost(house.clone(), renovate, &cards).unwrap(),
            goods(&[(Good::Clay, 2)])
        );
        let substitute = HouseCostPlan {
            spars: None,
            reed: ReedCostPlan::Roofs { clay: 1, wood: 0 },
            frame: None,
            construction_discount: None,
            contractor_resource: None,
            designer: None,
        };
        assert_eq!(
            quote_house_cost(
                house,
                renovate,
                Some(substitute),
                &cards,
                RoomDiscount::default()
            ),
            Err(CardError::InvalidCostChoice)
        );
        let build = CostOperation::Room {
            material: HouseMaterial::Wood,
        };
        let room = goods(&[(Good::Wood, 5), (Good::Reed, 2)]);
        assert_eq!(quote_cost(room.clone(), build, &cards).unwrap(), room);
    }

    #[test]
    fn fr_apple_garden_adds_one_bonus_without_changing_crop_categories() {
        use crate::farm::{CellId, Crop, FarmPlan, Planting};
        let card = CardId::AppleGarden;
        let cell = CellId::new(0, 1).unwrap();
        let farm = Farm::new()
            .plan(FarmPlan::Plow {
                cells: vec![cell],
                source: crate::PlowSource::Ordinary,
            })
            .unwrap()
            .0
            .plan(FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                }],
            })
            .unwrap()
            .0;
        let inventory = Inventory::new();
        for (farm, veg, bonus) in [(&Farm::new(), 0, 2), (&farm, 0, 2), (&farm, 1, 0)] {
            let score = base_score(farm, &inventory);
            let ctx = ScoreContext {
                players: &[ScorePlayerContext {
                    family_members: 2,
                    worked_people_in_round14: 0,
                    hand_size: 0,
                    external_crops: goods(&[(Good::Vegetable, veg)]),
                    farm,
                    inventory: &inventory,
                    housing: &[],
                    owned_cards: &[card],
                    played_cards: &[(card, 1)],
                }],
                card_animal_states: &[],
            };
            let result = evaluate_end_score(&ctx, 0, score.clone()).unwrap();
            assert_eq!(result.cards, bonus);
            assert_eq!(result.farm, score.farm);
        }
    }

    #[test]
    fn german_by_choice_scores_two_separate_nonempty_footprints() {
        use crate::farm::{CellId, FarmPlan};

        let cell = |x, y| CellId::new(x, y).unwrap();
        let occupation = CardId::GermanByChoice;
        let inventory = Inventory::new();
        let score = |farm: &Farm| {
            let context = ScoreContext {
                players: &[ScorePlayerContext {
                    family_members: 2,
                    worked_people_in_round14: 0,
                    hand_size: 0,
                    external_crops: goods(&[(Good::Grain, 3)]),
                    farm,
                    inventory: &inventory,
                    housing: &[],
                    owned_cards: &[occupation],
                    played_cards: &[(occupation, 1)],
                }],
                card_animal_states: &[],
            };
            evaluate_end_score(&context, 0, base_score(farm, &inventory))
                .unwrap()
                .cards
        };
        let plow = |farm: &Farm, cells| {
            farm.plan(FarmPlan::Plow {
                cells,
                source: crate::PlowSource::Ordinary,
            })
            .unwrap()
            .0
        };
        let farm = plow(
            &Farm::new(),
            vec![cell(0, 1), cell(1, 1), cell(0, 2), cell(1, 2)],
        );
        assert_eq!(score(&farm), 0);
        let (farm, _) = farm
            .plan(FarmPlan::Fence {
                edges: [cell(3, 0).edges(), cell(4, 0).edges()]
                    .into_iter()
                    .flatten()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
            })
            .unwrap();
        assert_eq!(farm.pastures().len(), 2);
        assert_eq!(score(&farm), 3);
        let irregular = plow(&farm, vec![cell(2, 2)]);
        assert_eq!(score(&irregular), 0);
    }

    #[test]
    fn fl_courtyard_garden_scores_each_unused_orthogonal_neighbor_of_the_stone_home() {
        use crate::farm::{CellId, FarmPlan, RenovationRoute};
        let card = CardId::CourtyardGarden;
        let inventory = Inventory::new();
        let wood = Farm::new()
            .mark_poppy_field(CellId::new(2, 0).unwrap())
            .unwrap();
        let stone = wood
            .plan(FarmPlan::Renovate {
                route: RenovationRoute::DirectToStone,
            })
            .unwrap()
            .0;
        let developed = stone
            .plan(FarmPlan::Build {
                rooms: vec![CellId::new(1, 1).unwrap()],
                stables: vec![CellId::new(2, 1).unwrap()],
            })
            .unwrap()
            .0;
        for (farm, bonus) in [(&wood, 0), (&stone, 6), (&developed, 6)] {
            let players = [ScorePlayerContext {
                hand_size: 0,
                farm,
                inventory: &inventory,
                external_crops: Inventory::new(),
                family_members: 2,
                worked_people_in_round14: 0,
                housing: &[],
                owned_cards: &[card],
                played_cards: &[(card, 1)],
            }];
            let base = base_score(farm, &inventory);
            let score = evaluate_end_score(
                &ScoreContext {
                    players: &players,
                    card_animal_states: &[],
                },
                0,
                base.clone(),
            )
            .unwrap();
            assert_eq!(score.cards, bonus);
            assert_eq!(score.farm.unused_cells, base.farm.unused_cells);
        }
    }

    #[test]
    fn front_garden_counts_each_unused_home_neighbor_once_and_preserves_its_penalty() {
        use crate::farm::{CellId, FarmPlan};

        let starting = Farm::new();
        let (developed, _) = starting
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![CellId::new(0, 1).unwrap()],
            })
            .unwrap();
        let (developed, _) = developed
            .plan(FarmPlan::Plow {
                cells: vec![CellId::new(2, 1).unwrap()],
                source: crate::PlowSource::Ordinary,
            })
            .unwrap();
        let inventory = Inventory::new();
        for (farm, bonus, unused) in [(&starting, 4, -13), (&developed, 2, -11)] {
            let context = ScoreContext {
                players: &[ScorePlayerContext {
                    hand_size: 0,
                    family_members: 2,
                    worked_people_in_round14: 0,
                    external_crops: Inventory::new(),
                    farm,
                    inventory: &inventory,
                    housing: &[],
                    owned_cards: &[CardId::FrontGarden],
                    played_cards: &[(CardId::FrontGarden, 1)],
                }],
                card_animal_states: &[],
            };
            let result = evaluate_end_score(&context, 0, base_score(farm, &inventory)).unwrap();
            assert_eq!(result.cards, bonus);
            assert_eq!(farm.score(&inventory).unused_cells, unused);
        }
    }

    #[test]
    fn brabant_uses_the_owners_negative_animal_categories() {
        let farm = Farm::new();
        for (animals, owned, bonus) in [
            (vec![], vec![CardId::Brabant], 5),
            (vec![Good::Sheep], vec![CardId::Brabant], 5),
            (vec![Good::Sheep, Good::Boar], vec![CardId::Brabant], 0),
            (vec![], vec![CardId::Brabant, CardId::YeomanFarmer], 0),
        ] {
            let inventory: Inventory = animals.into_iter().map(|g| (g, 1)).collect();
            let played: Vec<_> = owned
                .iter()
                .enumerate()
                .map(|(i, &c)| (c, i as u64 + 1))
                .collect();
            let player = ScorePlayerContext {
                hand_size: 0,
                family_members: 2,
                worked_people_in_round14: 0,
                external_crops: Inventory::new(),
                farm: &farm,
                inventory: &inventory,
                housing: &[],
                owned_cards: &owned,
                played_cards: &played,
            };
            let ctx = ScoreContext {
                players: &[player],
                card_animal_states: &[],
            };
            let base = base_score(&farm, &inventory);
            let expected_animals = if owned.contains(&CardId::YeomanFarmer) {
                0
            } else {
                base.animals
            };
            let score = evaluate_end_score(&ctx, 0, base).unwrap();
            assert_eq!(score.cards, bonus);
            assert_eq!(score.animals, expected_animals);
        }
    }

    #[test]
    fn alpha_cloister_dweller_scores_columns_of_one_kind_or_one_pasture() {
        use crate::farm::{CellId, FarmPlan};

        let cell = |x, y| CellId::new(x, y).unwrap();
        let (farm, _) = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![cell(0, 1), cell(0, 2)],
                stables: vec![],
            })
            .unwrap();
        let (farm, _) = farm
            .plan(FarmPlan::Plow {
                cells: (0..3).map(|y| cell(2, y)).collect(),
                source: crate::PlowSource::Ordinary,
            })
            .unwrap();
        let mut edges = BTreeSet::new();
        for x in [3, 4] {
            for y in 0..3 {
                for edge in cell(x, y).edges() {
                    if !edges.insert(edge) {
                        edges.remove(&edge);
                    }
                }
            }
        }
        let (farm, _) = farm
            .plan(FarmPlan::Fence {
                edges: edges.into_iter().collect(),
            })
            .unwrap();
        assert_eq!(farm.pastures().len(), 1);
        let inventory = Inventory::new();
        let context = ScoreContext {
            players: &[ScorePlayerContext {
                hand_size: 0,
                family_members: 2,
                worked_people_in_round14: 0,
                external_crops: Inventory::new(),
                farm: &farm,
                inventory: &inventory,
                housing: &[],
                owned_cards: &[CardId::CloisterDweller],
                played_cards: &[(CardId::CloisterDweller, 1)],
            }],
            card_animal_states: &[],
        };
        let score = evaluate_end_score(&context, 0, base_score(&farm, &inventory)).unwrap();
        assert_eq!(score.cards, 4);
    }

    #[test]
    fn nl_governor_general_doubles_each_actual_penalty_and_rounds_down_stone_rooms() {
        use crate::farm::{CellId, FarmPlan, RenovationRoute};

        let (farm, _) = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![CellId::new(2, 0).unwrap()],
                stables: vec![],
            })
            .unwrap();
        let renovate = FarmPlan::Renovate {
            route: RenovationRoute::NextMaterial,
        };
        let (farm, _) = farm.plan(renovate.clone()).unwrap();
        let (farm, _) = farm.plan(renovate).unwrap();
        let inventory = goods(&[(Good::Sheep, 1)]);
        let active = [
            CardId::GovernorGeneral,
            CardId::TenantFarmer,
            CardId::YeomanFarmer,
        ];
        for keep_yeoman in [false, true] {
            let owned = if keep_yeoman {
                &active[..]
            } else {
                &active[..2]
            };
            let context = ScoreContext {
                players: &[ScorePlayerContext {
                    hand_size: 0,
                    family_members: 2,
                    worked_people_in_round14: 0,
                    external_crops: Inventory::new(),
                    farm: &farm,
                    inventory: &inventory,
                    housing: &[],
                    owned_cards: owned,
                    played_cards: &[(CardId::GovernorGeneral, 1), (CardId::TenantFarmer, 2)],
                }],
                card_animal_states: &[],
            };
            let mut base = base_score(&farm, &inventory);
            base.begging = -3;
            let score = evaluate_end_score(&context, 0, base).unwrap();
            assert_eq!(score.farm.rooms, 6);
            assert_eq!(score.farm.unused_cells, -24);
            assert_eq!(score.begging, -6);
            assert_eq!(score.farm.fields, if keep_yeoman { 0 } else { -2 });
            assert_eq!(score.animals, if keep_yeoman { 1 } else { -3 });
            assert_eq!(score.cards, if keep_yeoman { 4 } else { 4 - 6 });
        }
    }

    #[test]
    fn nl_general_counts_unused_rectangles_once_without_canceling_farm_penalties() {
        use crate::farm::{CellId, FarmPlan};

        let open = Farm::new();
        let (blocked, _) = open
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![CellId::new(1, 1).unwrap(), CellId::new(3, 1).unwrap()],
            })
            .unwrap();
        let inventory = Inventory::new();
        for (farm, cards, unused) in [(&open, 9, 13), (&blocked, 0, 11)] {
            let context = ScoreContext {
                players: &[ScorePlayerContext {
                    hand_size: 0,
                    family_members: 2,
                    worked_people_in_round14: 0,
                    external_crops: Inventory::new(),
                    farm,
                    inventory: &inventory,
                    housing: &[],
                    owned_cards: &[CardId::General],
                    played_cards: &[(CardId::General, 1)],
                }],
                card_animal_states: &[],
            };
            let score = evaluate_end_score(&context, 0, base_score(farm, &inventory)).unwrap();
            assert_eq!(score.cards, cards);
            assert_eq!(score.farm.unused_cells, -unused);
        }
    }

    #[test]
    fn beta_petting_zoo_needs_all_species_and_counts_each_qualifying_pair_once() {
        let farm = Farm::new();
        for (sheep, boar, cattle, points) in
            [(4, 2, 0, 1), (1, 1, 2, 1), (1, 2, 1, 2), (4, 2, 1, 3)]
        {
            let inventory = goods(&[
                (Good::Sheep, sheep),
                (Good::Boar, boar),
                (Good::Cattle, cattle),
            ]);
            let ctx = ScoreContext {
                players: &[ScorePlayerContext {
                    hand_size: 0,
                    family_members: 2,
                    worked_people_in_round14: 0,
                    external_crops: Inventory::new(),
                    farm: &farm,
                    inventory: &inventory,
                    housing: &[],
                    owned_cards: &[CardId::PettingZoo],
                    played_cards: &[(CardId::PettingZoo, 1)],
                }],
                card_animal_states: &[],
            };
            assert_eq!(
                evaluate_end_score(&ctx, 0, base_score(&farm, &inventory))
                    .unwrap()
                    .cards,
                points
            );
        }
    }
    #[test]
    fn room_score_rules_compose_and_mansion_suppresses_half_timbered_house() {
        use crate::farm::{CellId, FarmPlan};
        let (farm, _) = Farm::new()
            .plan(FarmPlan::Build {
                rooms: [(2, 0), (3, 0), (4, 0), (0, 1)]
                    .into_iter()
                    .map(|(x, y)| CellId::new(x, y).unwrap())
                    .collect(),
                stables: vec![],
            })
            .unwrap();
        let (farm, _) = farm
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap();
        let (farm, _) = farm
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap();
        let inventory = goods(&[(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 1)]);
        let owned = [
            CardId::HalfTimberedHouse,
            CardId::Mansion,
            CardId::WoodenStrongbox,
        ];
        let played = [
            (CardId::HalfTimberedHouse, 1),
            (CardId::Mansion, 2),
            (CardId::WoodenStrongbox, 3),
        ];
        let players = [ScorePlayerContext {
            hand_size: 0,
            family_members: 2,
            worked_people_in_round14: 0,
            external_crops: Inventory::new(),
            farm: &farm,
            inventory: &inventory,
            housing: &[],
            owned_cards: &owned,
            played_cards: &played,
        }];
        let evaluated = evaluate_end_score(
            &ScoreContext {
                players: &players,
                card_animal_states: &[],
            },
            0,
            base_score(&farm, &inventory),
        )
        .unwrap();
        assert_eq!(
            evaluated.cards, 16,
            "12 for the Mansion + 4 for six rooms; Half-timbered House is suppressed"
        );
    }

    #[test]
    fn highest_road_scores_all_tied_highest_cards_but_not_a_lower_road() {
        let farms = [Farm::new(), Farm::new(), Farm::new()];
        let inventories = [Inventory::new(), Inventory::new(), Inventory::new()];
        let cards = [
            vec![CardId::ClayPath],
            vec![CardId::ClayPath],
            vec![CardId::WoodenPath],
        ];
        let played = [
            vec![(CardId::ClayPath, 1)],
            vec![(CardId::ClayPath, 2)],
            vec![(CardId::WoodenPath, 3)],
        ];
        let players = (0..3)
            .map(|index| ScorePlayerContext {
                hand_size: 0,
                family_members: 2,
                worked_people_in_round14: 0,
                external_crops: Inventory::new(),
                farm: &farms[index],
                inventory: &inventories[index],
                housing: &[],
                owned_cards: &cards[index],
                played_cards: &played[index],
            })
            .collect::<Vec<_>>();
        let ctx = ScoreContext {
            players: &players,
            card_animal_states: &[],
        };
        assert_eq!(
            evaluate_end_score(&ctx, 0, base_score(&farms[0], &inventories[0]))
                .unwrap()
                .cards,
            3
        );
        assert_eq!(
            evaluate_end_score(&ctx, 1, base_score(&farms[1], &inventories[1]))
                .unwrap()
                .cards,
            3
        );
        assert_eq!(
            evaluate_end_score(&ctx, 2, base_score(&farms[2], &inventories[2]))
                .unwrap()
                .cards,
            0
        );
    }

    #[test]
    fn provider_occupations_improvements_and_rooms_reward_every_tied_leader() {
        let farms = [Farm::new(), Farm::new(), Farm::new()];
        let inventories = [Inventory::new(), Inventory::new(), Inventory::new()];
        let owned = [
            vec![
                CardId::Reeve,
                CardId::VillageElder,
                CardId::Constable,
                CardId::HouseSteward,
            ],
            vec![CardId::Academic, CardId::SchnapsDistillery, CardId::Brewery],
            vec![
                CardId::Woodcutter,
                CardId::Patron,
                CardId::ClayWorker,
                CardId::Weaver,
            ],
        ];
        let played = [
            owned[0]
                .iter()
                .enumerate()
                .map(|(index, &card)| (card, index as u64 + 1))
                .collect::<Vec<_>>(),
            owned[1]
                .iter()
                .enumerate()
                .map(|(index, &card)| (card, index as u64 + 10))
                .collect::<Vec<_>>(),
            owned[2]
                .iter()
                .enumerate()
                .map(|(index, &card)| (card, index as u64 + 20))
                .collect::<Vec<_>>(),
        ];
        let players = (0..3)
            .map(|player| ScorePlayerContext {
                hand_size: 0,
                family_members: 2,
                worked_people_in_round14: 0,
                external_crops: Inventory::new(),
                farm: &farms[player],
                inventory: &inventories[player],
                housing: &[],
                owned_cards: &owned[player],
                played_cards: &played[player],
            })
            .collect::<Vec<_>>();
        let ctx = ScoreContext {
            players: &players,
            card_animal_states: &[],
        };
        let cards = (0..3)
            .map(|player| {
                evaluate_end_score(
                    &ctx,
                    player,
                    base_score(&farms[player], &inventories[player]),
                )
                .unwrap()
                .cards
            })
            .collect::<Vec<_>>();
        assert_eq!(cards, vec![6, 10, 6]);
    }

    #[test]
    fn beta_humble_farmboy_rewards_every_tied_player_by_physical_card_count() {
        let farm = Farm::new();
        let inventory = Inventory::new();
        let cards: [&[_]; 3] = [
            &[CardId::HumbleFarmboy, CardId::Woodcutter],
            &[CardId::Academic],
            &[CardId::Well],
        ];
        let played = cards.map(|hand| {
            hand.iter()
                .enumerate()
                .map(|(index, &card)| (card, index as u64 + 1))
                .collect::<Vec<_>>()
        });
        let players = (0..3)
            .map(|index| ScorePlayerContext {
                hand_size: 0,
                family_members: 2,
                worked_people_in_round14: 0,
                external_crops: Inventory::new(),
                farm: &farm,
                inventory: &inventory,
                housing: &[],
                owned_cards: cards[index],
                played_cards: &played[index],
            })
            .collect::<Vec<_>>();
        let ctx = ScoreContext {
            players: &players,
            card_animal_states: &[],
        };
        let points = [0, 1, 2].map(|player| {
            let score = evaluate_end_score(&ctx, player, base_score(&farm, &inventory)).unwrap();
            score.cards
                - cards[player]
                    .iter()
                    .map(|&id| card(id).unwrap().printed_points)
                    .sum::<i32>()
        });
        assert_eq!(points, [0, 3, 3]);
    }
    #[test]
    fn academic_counts_as_two_occupations_for_reeve_and_tutor_scoring() {
        let farm = Farm::new();
        let inventory = Inventory::new();
        let owned = [CardId::Tutor, CardId::Academic];
        let played = [(CardId::Tutor, 1), (CardId::Academic, 2)];
        let players = [ScorePlayerContext {
            hand_size: 0,
            family_members: 2,
            worked_people_in_round14: 0,
            external_crops: Inventory::new(),
            farm: &farm,
            inventory: &inventory,
            housing: &[],
            owned_cards: &owned,
            played_cards: &played,
        }];
        assert_eq!(
            evaluate_end_score(
                &ScoreContext {
                    players: &players,
                    card_animal_states: &[]
                },
                0,
                base_score(&farm, &inventory),
            )
            .unwrap()
            .cards,
            2,
            "Academic is one card play but counts as two occupations for Tutor"
        );

        let reeve_owned = [
            vec![CardId::Reeve],
            vec![CardId::Academic],
            vec![CardId::Woodcutter, CardId::Patron],
        ];
        let reeve_played = [
            vec![(CardId::Reeve, 10)],
            vec![(CardId::Academic, 11)],
            vec![(CardId::Woodcutter, 12), (CardId::Patron, 13)],
        ];
        let reeve_farms = [Farm::new(), Farm::new(), Farm::new()];
        let reeve_inventories = [Inventory::new(), Inventory::new(), Inventory::new()];
        let reeve_players = (0..3)
            .map(|player| ScorePlayerContext {
                hand_size: 0,
                family_members: 2,
                worked_people_in_round14: 0,
                external_crops: Inventory::new(),
                farm: &reeve_farms[player],
                inventory: &reeve_inventories[player],
                housing: &[],
                owned_cards: &reeve_owned[player],
                played_cards: &reeve_played[player],
            })
            .collect::<Vec<_>>();
        let reeve_ctx = ScoreContext {
            players: &reeve_players,
            card_animal_states: &[],
        };
        assert_eq!(
            evaluate_end_score(
                &reeve_ctx,
                1,
                base_score(&reeve_farms[1], &reeve_inventories[1]),
            )
            .unwrap()
            .cards,
            3
        );
        assert_eq!(
            evaluate_end_score(
                &reeve_ctx,
                2,
                base_score(&reeve_farms[2], &reeve_inventories[2]),
            )
            .unwrap()
            .cards,
            3
        );
        assert_eq!(on_play(CardId::Academic, 1).unwrap(), vec![]);
    }

    #[test]
    fn constable_checks_each_post_modifier_negative_category_without_point_offsets() {
        use crate::farm::{CellId, FarmPlan};
        let rooms = CellId::all()
            .filter(|cell| !matches!(u8::from(*cell), 0 | 1))
            .collect();
        let full_stone_house = Farm::new()
            .plan(FarmPlan::Build {
                rooms,
                stables: vec![],
            })
            .unwrap()
            .0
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
        let farms = [Farm::new(), full_stone_house.clone(), full_stone_house];
        let inventories = [Inventory::new(), Inventory::new(), Inventory::new()];
        let owned = [
            vec![CardId::Constable],
            vec![CardId::YeomanFarmer],
            vec![CardId::Horse],
        ];
        let played = [
            vec![(CardId::Constable, 1)],
            vec![(CardId::YeomanFarmer, 2)],
            vec![(CardId::Horse, 3)],
        ];
        let players = (0..3)
            .map(|player| ScorePlayerContext {
                hand_size: 0,
                family_members: 2,
                worked_people_in_round14: 0,
                external_crops: Inventory::new(),
                farm: &farms[player],
                inventory: &inventories[player],
                housing: &[],
                owned_cards: &owned[player],
                played_cards: &played[player],
            })
            .collect::<Vec<_>>();
        let ctx = ScoreContext {
            players: &players,
            card_animal_states: &[],
        };
        let scores = (0..3)
            .map(|player| {
                evaluate_end_score(
                    &ctx,
                    player,
                    base_score(&farms[player], &inventories[player]),
                )
                .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(scores[1].cards, 5, "Yeoman Farmer removes the negatives");
        assert_eq!(scores[2].cards, 0, "Constable does not award its bonus");
        assert_eq!(scores[2].animals, -1, "Horse does not cancel missing types");
        assert!(
            scores[2].total > 0,
            "stone rooms make the net score positive"
        );
    }
    #[test]
    fn wa_signed_printed_points_are_checked_before_other_card_points_and_yeoman_can_offset_them() {
        let farm = Farm::new();
        let inventory = goods(&[
            (Good::Sheep, 1),
            (Good::Boar, 1),
            (Good::Cattle, 1),
            (Good::Vegetable, 1),
            (Good::Grain, 1),
        ]);
        for (cards, expected) in [
            (
                vec![CardId::Constable, CardId::IdealLandscape, CardId::ClayOven],
                1,
            ),
            (
                vec![
                    CardId::Constable,
                    CardId::IdealLandscape,
                    CardId::ClayOven,
                    CardId::YeomanFarmer,
                ],
                7,
            ),
        ] {
            let players = [ScorePlayerContext {
                family_members: 2,
                worked_people_in_round14: 0,
                hand_size: 0,
                external_crops: Inventory::new(),
                farm: &farm,
                inventory: &inventory,
                housing: &[],
                owned_cards: &cards,
                played_cards: &[],
            }];
            let context = ScoreContext {
                players: &players,
                card_animal_states: &[],
            };
            let mut base = base_score(&farm, &inventory);
            base.farm.fields = 1;
            base.farm.pastures = 1;
            base.farm.unused_cells = 0;
            assert_eq!(
                evaluate_end_score(&context, 0, base).unwrap().cards,
                expected
            );
        }
    }

    #[test]
    fn tenant_brush_marker_points_cap_at_three_and_require_current_activation() {
        use crate::card_animals::{CardAnimalHolding, CardAnimalState};
        let farm = Farm::default();
        let inventory = Inventory::new();
        let owned = [CardId::BrushMaker];
        let played = [(CardId::BrushMaker, 42)];
        for (count, expected) in [0, 0, 1, 2, 3, 3, 3].into_iter().enumerate() {
            for activation_event_id in [41, 42] {
                let states = [CardAnimalState {
                    source: crate::occupation_sources::RuleSource::Physical {
                        source: crate::occupation_sources::PhysicalRuleSource {
                            card: CardId::BrushMaker,
                            owner: 0,
                            activation_event_id,
                        },
                    },
                    holding: CardAnimalHolding::StoredConverted {
                        animals: goods(&[(Good::Boar, count as u32)]),
                    },
                }];
                let players = [ScorePlayerContext {
                    hand_size: 0,
                    family_members: 2,
                    worked_people_in_round14: 0,
                    farm: &farm,
                    inventory: &inventory,
                    housing: &[],
                    owned_cards: &owned,
                    played_cards: &played,
                    external_crops: Inventory::new(),
                }];
                let context = ScoreContext {
                    players: &players,
                    card_animal_states: &states,
                };
                let score = evaluate_end_score(&context, 0, base_score(&farm, &inventory)).unwrap();
                assert_eq!(
                    score.cards,
                    if activation_event_id == 42 {
                        expected
                    } else {
                        0
                    }
                );
                assert_eq!(score.animals, -3, "markers are not held animals");
            }
        }
    }
    #[test]
    fn i_special_animals_printed_definitions() {
        let pig = CardId::try_from(101252).unwrap();
        let crook = CardId::try_from(101077).unwrap();
        assert!(card(pig).is_ok(), "Pig Breeder must be supported");
        assert!(card(crook).is_ok(), "Shepherd's Crook must be supported");
        assert_eq!(card(pig).unwrap().printed_points, 0);
        assert_eq!(
            card(crook).unwrap().cost,
            CardCost::Resources {
                goods: goods(&[(Good::Wood, 1)])
            }
        );
        assert_eq!(
            on_play(pig, 12).unwrap(),
            vec![Effect::Receive {
                source: pig,
                goods: goods(&[(Good::Boar, 1)])
            }]
        );
        assert_eq!(card(pig).unwrap().cost, CardCost::OccupationActionFee);
        assert_eq!(metadata(pig).min_players, Some(4));
        assert_eq!(metadata(pig).deck, Some(crate::card_metadata::Deck::I));
        assert_eq!(card(pig).unwrap().prerequisite, Prerequisite::None);
        assert_eq!(card(crook).unwrap().prerequisite, Prerequisite::None);
        assert_eq!(card(crook).unwrap().printed_points, 0);
    }
}

#[cfg(test)]
mod net_fisherman_tests {
    use super::*;

    #[test]
    fn net_fisherman_printed_definition_is_executable() {
        let id = CardId::try_from(101248).unwrap();
        let definition = card(id).expect("Net Fisherman must be executable");
        assert_eq!(definition.kind, CardKind::Occupation);
        assert_eq!(definition.cost, CardCost::OccupationActionFee);
        assert_eq!(definition.prerequisite, Prerequisite::None);
        assert_eq!(definition.printed_points, 0);
        assert_eq!(metadata(id).min_players, Some(1));
        assert_eq!(definition.abilities.len(), 1);
        assert_eq!(definition.abilities[0].execution, Execution::Optional);
    }
}

#[cfg(test)]
mod i_resource_buyer_tests {
    use super::*;
    #[test]
    fn i_resource_buyers_printed_definitions_are_executable() {
        for (raw, minimum) in [(101234, 3), (101251, 4), (101255, 4)] {
            let id = CardId::try_from(raw).unwrap();
            let definition = card(id).expect("classic I buyer must be executable");
            assert_eq!(definition.kind, CardKind::Occupation);
            assert_eq!(definition.cost, CardCost::OccupationActionFee);
            assert_eq!(definition.prerequisite, Prerequisite::None);
            assert_eq!(definition.printed_points, 0);
            assert_eq!(metadata(id).min_players, Some(minimum));
            assert_eq!(
                definition.abilities.len(),
                if id == CardId::WoodBuyer { 1 } else { 2 }
            );
            assert_eq!(definition.abilities[0].execution, Execution::Optional);
            assert_eq!(definition.abilities[0].trigger.target, Target::GoodsReceive);
            if id != CardId::WoodBuyer {
                assert_eq!(definition.abilities[1].trigger.target, Target::GoodsTake);
                assert_eq!(definition.abilities[1].trigger.boundary, Boundary::After);
            }
        }
    }
}

#[cfg(test)]
mod fence_deliveryman_tests {
    use super::*;

    #[test]
    fn fence_deliveryman_reserves_real_rounds_and_earliest_available_pieces() {
        let id = CardId::try_from(101265).unwrap();
        let definition = card(id).unwrap();
        assert_eq!(definition.kind, CardKind::Occupation);
        assert_eq!(definition.cost, CardCost::OccupationActionFee);
        assert_eq!(metadata(id).min_players, Some(1));
        assert_eq!(definition.printed_points, 0);
        let effects = on_play(id, 1).unwrap();
        assert_eq!(effects.len(), 2);
        assert!(
            matches!(&effects[0], Effect::ScheduleReceive { round: 7, goods, resolution: ReservationResolution::GrantAction { .. }, .. } if goods.is_empty())
        );
        assert!(matches!(
            &effects[1],
            Effect::ScheduleReceive { round: 11, .. }
        ));
        assert_eq!(on_play(id, 9).unwrap(), vec![]);
        for (available, counts) in [(0, vec![]), (3, vec![3]), (6, vec![4, 2]), (8, vec![4, 4])] {
            let effects = on_play_with_facts(
                id,
                1,
                OnPlayFacts {
                    well_has_goblet: false,
                    farm: FarmFacts {
                        unbuilt_fences: available,
                        ..FarmFacts::default()
                    },
                    active_ploughs: 0,
                    uniquely_fewest_occupations: false,
                    timing: CardPlayTiming::Ordinary,
                },
            )
            .unwrap();
            let actual: Vec<_> = effects
                .into_iter()
                .map(|effect| match effect {
                    Effect::ScheduleReceive {
                        resolution:
                            ReservationResolution::GrantAction {
                                action: GrantedAction::AfterPayingSupply { payment, action },
                            },
                        ..
                    } => {
                        assert_eq!(payment, goods(&[(Good::Food, 2)]));
                        match *action {
                            GrantedAction::FenceDelivery { maximum } => maximum,
                            _ => panic!("fence delivery"),
                        }
                    }
                    _ => panic!("scheduled grant"),
                })
                .collect();
            assert_eq!(actual, counts);
        }
    }
    #[test]
    fn fence_placer_identity_is_distinct_and_marker_requires_an_unbuilt_piece() {
        let id = CardId::try_from(101263).unwrap();
        let definition = card(id).unwrap();
        assert_eq!(definition.kind, CardKind::Occupation);
        assert_eq!(definition.cost, CardCost::OccupationActionFee);
        assert_eq!(metadata(id).min_players, Some(1));
        assert_eq!(CardId::FenceBuilder, CardId::try_from(101264).unwrap());
        assert_eq!(on_play(id, 1).unwrap().len(), 1);
        assert_eq!(
            on_play_with_facts(
                id,
                1,
                OnPlayFacts {
                    well_has_goblet: false,
                    farm: FarmFacts {
                        unbuilt_fences: 0,
                        ..FarmFacts::default()
                    },
                    active_ploughs: 0,
                    uniquely_fewest_occupations: false,
                    timing: CardPlayTiming::Ordinary,
                }
            )
            .unwrap()
            .len(),
            0
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersonPlacementDestination<'a> {
    ActionSpace(&'a str),
    Card(CardId),
}

/// Select the source whose printed pair rule permits both real person turns.
pub fn person_pair_card(
    owned: &std::collections::BTreeSet<CardId>,
    first: PersonPlacementDestination<'_>,
    second: PersonPlacementDestination<'_>,
    rounds: &[String],
    green: Option<&[String; 6]>,
) -> Option<CardId> {
    owned.iter().copied().find(|&id| {
        card(id).is_ok_and(|d| {
            d.modifiers.iter().any(|m| match m {
                Modifier::PersonPlacementPair { required_spaces } => {
                    [first, second].iter().any(|destination| {
                        matches!(destination, PersonPlacementDestination::ActionSpace(space) if required_spaces.contains(space))
                    })
                }
                Modifier::SameBoardPersonPair => {
                    match (first, second) {
                        (PersonPlacementDestination::ActionSpace(first), PersonPlacementDestination::ActionSpace(second)) =>
                            crate::board_layout::adjacent_on_same_board(first, second, rounds, green),
                        _ => false,
                    }
                }
                _ => false,
            })
        })
    })
}
pub(crate) fn same_board_neighbors(
    first: &str,
    second: &str,
    rounds: &[String],
    green: Option<&[String; 6]>,
) -> bool {
    action_space_board(first, rounds)
        .is_some_and(|board| Some(board) == action_space_board(second, rounds))
        && topology_edge(first, second, rounds, green)
}

#[cfg(test)]
mod sycophant_tests {
    use super::*;
    #[test]
    fn i_sycophant_printed_terms_and_original_action_bonus() {
        let id = CardId::try_from(101229).unwrap();
        let d = card(id).unwrap();
        assert_eq!(d.kind, CardKind::Occupation);
        assert!(matches!(d.cost, CardCost::OccupationActionFee));
        assert_eq!(d.printed_points, 0);
        assert!(matches!(d.prerequisite, Prerequisite::None));
        assert_eq!(d.abilities.len(), 1);
        assert_eq!(d.abilities[0].trigger.target, Target::ActionUse);
        assert_eq!(d.abilities[0].trigger.boundary, Boundary::After);
        assert!(matches!(
            d.abilities[0].selector,
            Selector::AnyPlayerActionSpace {
                space: "grain_seeds"
            }
        ));
    }
}

#[cfg(test)]
mod k_magician_tests {
    use super::*;
    #[test]
    fn k_magician_definition_is_classic_four_player_occupation() {
        let id: CardId = "101311".parse().unwrap();
        let definition = card(id).expect("Magician must be executable");
        assert_eq!(definition.kind, CardKind::Occupation);
        assert_eq!(definition.cost, CardCost::OccupationActionFee);
        assert_eq!(definition.prerequisite, Prerequisite::None);
        assert_eq!(definition.printed_points, 0);
        assert_eq!(metadata(id).min_players, Some(4));
        assert_eq!(metadata(id).deck, Some(Deck::K));
    }
}

#[cfg(test)]
mod k_smallholder_tests {
    use super::*;
    #[test]
    fn k_smallholder_base_two_pastures_add_before_trough_and_pipe() {
        let pasture = crate::farm::CellId::new(4, 2).unwrap();
        let stable = crate::farm::CellId::new(3, 2).unwrap();
        for fenced_stable in [false, true] {
            let farm = Farm::new()
                .plan(crate::farm::FarmPlan::Build {
                    rooms: vec![],
                    stables: vec![stable]
                        .into_iter()
                        .chain(fenced_stable.then_some(pasture))
                        .collect(),
                })
                .unwrap()
                .0
                .plan(crate::farm::FarmPlan::Fence {
                    edges: pasture.edges().into(),
                })
                .unwrap()
                .0;
            let cards = [
                CardId::Smallholder,
                CardId::DrinkingTrough,
                CardId::ShepherdsPipe,
                CardId::AnimalYard,
            ];
            let capacities = animal_capacities(&farm, &cards).unwrap();
            let physical = capacities
                .iter()
                .find(|pen| matches!(pen.pen, AnimalPen::Pasture { .. }))
                .unwrap();
            assert_eq!(
                physical.capacities,
                if fenced_stable { [8, 6, 6] } else { [7, 5, 5] }
            );
            assert_eq!(
                capacities
                    .iter()
                    .find(|pen| matches!(pen.pen, AnimalPen::House {}))
                    .unwrap()
                    .capacities,
                [1; 3]
            );
            assert_eq!(
                capacities
                    .iter()
                    .find(|pen| matches!(pen.pen, AnimalPen::UnfencedStable { .. }))
                    .unwrap()
                    .capacities,
                [2, 1, 1]
            );
            assert_eq!(
                capacities
                    .iter()
                    .find(|pen| matches!(
                        pen.pen,
                        AnimalPen::Card {
                            card: CardId::AnimalYard
                        }
                    ))
                    .unwrap()
                    .capacities,
                [4, 2, 2]
            );
            let reversed =
                animal_capacities(&farm, &cards.into_iter().rev().collect::<Vec<_>>()).unwrap();
            assert_eq!(capacities, reversed);
        }
    }
}

#[cfg(test)]
mod k_family_growth_tests {
    use super::*;
    #[test]
    fn k_family_growth_definitions_preserve_classic_occupation_costs() {
        for (numeric, min, extra) in [(101267, 1, 0), (101291, 3, 4)] {
            let id = CardId::try_from(numeric).unwrap();
            let d = card(id).expect("classic K family occupation must execute");
            assert_eq!(d.kind, CardKind::Occupation);
            assert_eq!(d.cost, CardCost::OccupationActionFee);
            assert_eq!(d.prerequisite, Prerequisite::None);
            assert_eq!(d.printed_points, 0);
            assert_eq!(metadata(id).min_players, Some(min));
            assert_eq!(
                d.additional_play_cost
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0),
                extra
            );
        }
    }
}

#[cfg(test)]
mod k_clapper_tests {
    use super::*;
    #[test]
    fn k_market_woman_pure_receipt_source_and_flat_quantity_contract() {
        let empty = Inventory::new();
        let mut ctx = test_take_trigger(&empty, &empty, &empty, &empty, 3);
        ctx.target = Target::GoodsReceive;
        for (cause, amount, expected) in [
            (GoodsReceiptCause::Action, 1, true),
            (GoodsReceiptCause::Action, 2, true),
            (GoodsReceiptCause::Action, 0, false),
            (
                GoodsReceiptCause::Card {
                    card: CardId::MarketStall,
                },
                1,
                true,
            ),
            (
                GoodsReceiptCause::Card {
                    card: CardId::WeeklyMarket,
                },
                2,
                true,
            ),
            (
                GoodsReceiptCause::Card {
                    card: CardId::Greenhouse,
                },
                1,
                true,
            ),
            (
                GoodsReceiptCause::Card {
                    card: CardId::HobbyFarmer,
                },
                1,
                false,
            ),
            (
                GoodsReceiptCause::Card {
                    card: CardId::LandAgent,
                },
                1,
                false,
            ),
            (
                GoodsReceiptCause::Card {
                    card: CardId::Fireplace2,
                },
                1,
                false,
            ),
        ] {
            let mut ctx = ctx.clone();
            let fact = GoodsReceiveFact {
                goods: goods(&[(Good::Vegetable, amount)]),
                from: crate::GoodsSource::GeneralStock,
                cause,
            };
            ctx.card_facts.goods_receipt = Some(&fact);
            let effect = trigger_effect(CardId::MarketWoman, 0, &ctx).unwrap();
            assert_eq!(
                effect,
                expected.then(|| Effect::Receive {
                    source: CardId::MarketWoman,
                    goods: goods(&[(Good::Grain, 2)])
                })
            );
        }
        ctx.card_facts.goods_receipt = None;
        assert!(
            trigger_effect(CardId::MarketWoman, 0, &ctx)
                .unwrap()
                .is_none()
        );
        let fact = GoodsReceiveFact {
            goods: goods(&[(Good::Vegetable, 1)]),
            from: crate::GoodsSource::ActionSpace {
                space: "vegetable".into(),
            },
            cause: GoodsReceiptCause::Action,
        };
        ctx.card_facts.goods_receipt = Some(&fact);
        ctx.actor_is_owner = false;
        assert!(
            trigger_effect(CardId::MarketWoman, 0, &ctx)
                .unwrap()
                .is_none()
        );
        ctx.actor_is_owner = true;
        ctx.target = Target::CropSow;
        assert!(
            trigger_effect(CardId::MarketWoman, 0, &ctx)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn love_letter_uses_the_play_round_for_each_later_growth_action() {
        use crate::rounds::{FamilyGrowthFact, FamilyGrowthOrigin};
        let empty = Inventory::new();
        let mut ctx = test_take_trigger(&empty, &empty, &empty, &empty, 4);
        let source = crate::occupation_sources::RuleSource::Physical {
            source: crate::occupation_sources::PhysicalRuleSource {
                card: CardId::LoveLetter,
                owner: 0,
                activation_event_id: 1,
            },
        };
        ctx.target = Target::FamilyGrowth;
        ctx.boundary = Boundary::After;
        ctx.card_facts.source_play = Some((source, 4));
        let growth = FamilyGrowthFact {
            origin: FamilyGrowthOrigin::ActionSpace,
            reed_hut_admission: None,
            before_count: 2,
            after_count: 3,
            requires_room: true,
            newborn_workers: vec![2],
        };
        ctx.card_facts.family_growth = Some(&growth);
        for (round, amount) in [(4, 0), (5, 2), (6, 3), (7, 5), (8, 0)] {
            ctx.round = round;
            assert_eq!(
                trigger_effect(CardId::LoveLetter, 0, &ctx).unwrap(),
                (amount > 0).then(|| Effect::Receive {
                    source: CardId::LoveLetter,
                    goods: goods(&[(Good::Food, amount)])
                })
            );
        }
        ctx.round = 5;
        let adult = FamilyGrowthFact {
            origin: FamilyGrowthOrigin::ImmediateAdult {
                source,
                worker: Some(2),
            },
            ..growth.clone()
        };
        ctx.card_facts.family_growth = Some(&adult);
        assert!(
            trigger_effect(CardId::LoveLetter, 0, &ctx)
                .unwrap()
                .is_none()
        );
        let granted_growth = FamilyGrowthFact {
            origin: FamilyGrowthOrigin::CardEffect {
                source: CardId::WetNurse,
            },
            ..growth.clone()
        };
        ctx.card_facts.family_growth = Some(&granted_growth);
        assert!(
            trigger_effect(CardId::LoveLetter, 0, &ctx)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn k_clapper_source_play_and_real_family_space_trigger_contract() {
        let empty = Inventory::new();
        let mut ctx = test_take_trigger(&empty, &empty, &empty, &empty, 4);
        ctx.target = Target::ActionUse;
        ctx.card_facts.completed_placement = Some(crate::WorkerPlacementFact {
            work_placement_ordinal: None,
            worker: crate::WorkerRef::Family { index: 0 },
            last_person: false,
        });
        for (space, round, expected) in [
            ("family_growth_then_minor", 4, true),
            ("family_growth_without_room", 14, true),
            ("p5_occupation_or_family_growth", 4, false),
            ("p5_occupation_or_family_growth", 5, true),
            ("farm_grant", 5, false),
        ] {
            ctx.action_space = Some(space);
            ctx.round = round;
            assert_eq!(
                trigger_effect(CardId::Clapper, 0, &ctx).unwrap().is_some(),
                expected
            );
        }
        ctx.actor_is_owner = false;
        assert!(trigger_effect(CardId::Clapper, 0, &ctx).unwrap().is_none());
        ctx.actor_is_owner = true;
        ctx.target = Target::FamilyGrowth;
        assert!(trigger_effect(CardId::Clapper, 0, &ctx).unwrap().is_none());
        ctx.target = Target::CardPlay;
        ctx.played_card = Some(CardId::Clapper);
        assert!(trigger_effect(CardId::Clapper, 1, &ctx).unwrap().is_none());
        ctx.card_facts.owner_used_family_growth_space = true;
        assert!(trigger_effect(CardId::Clapper, 1, &ctx).unwrap().is_some());
        ctx.card_facts.source_used_this_turn = true;
        assert!(trigger_effect(CardId::Clapper, 1, &ctx).unwrap().is_none());
        ctx.target = Target::ActionUse;
        assert!(trigger_effect(CardId::Clapper, 0, &ctx).unwrap().is_none());
        ctx.card_facts.source_used_this_turn = false;
        ctx.target = Target::CardPlay;
        ctx.played_card = Some(CardId::Beanfield);
        assert!(trigger_effect(CardId::Clapper, 1, &ctx).unwrap().is_none());
    }

    fn test_take_trigger<'a>(
        owner_inventory: &'a Inventory,
        taken: &'a Inventory,
        from_space: &'a Inventory,
        empty: &'a Inventory,
        round: u8,
    ) -> TriggerContext<'a> {
        TriggerContext {
            target: Target::GoodsTake,
            boundary: Boundary::After,
            actor_is_owner: true,
            owner_inventory,
            owner_farm: FarmFacts::default(),
            action_space: Some("test_space"),
            current_round_action_space: None,
            card_facts: TriggerFacts::default(),
            played_card: None,
            conversion_source_card: None,
            cause_is_action: true,
            taken,
            taken_from_action_space: from_space,
            retained_from_action_space: None,
            actual_conversion_input: empty,
            actual_conversion_output: empty,
            farm_change: FarmChangeFacts::default(),
            family_counts: FamilyCountFacts::default(),
            completed_action_branches: &[],
            take_requested_goods: &[],
            round,
        }
    }
}

#[cfg(test)]
mod k_manufacturer_cost_tests {
    use super::*;

    #[test]
    fn k_manufacturer_reduction_allocates_only_printed_resources_with_checked_totals() {
        let printed = goods(&[(Good::Wood, 1), (Good::Stone, 1), (Good::Food, 10)]);
        let both = goods(&[(Good::Wood, 1), (Good::Stone, 1)]);
        assert_eq!(
            building_resource_allocations(&printed, 2).unwrap(),
            vec![both.clone()]
        );
        assert_eq!(
            building_resource_allocations(&printed, 3).unwrap(),
            vec![both]
        );
        assert_eq!(
            building_resource_allocations(&goods(&[(Good::Wood, u32::MAX), (Good::Clay, 1)]), 2),
            Err(CardError::QuantityOverflow)
        );
    }

    #[test]
    fn k_manufacturer_selected_reduction_is_strict_and_precedes_stonecutter() {
        let owned = [CardId::Manufacturer, CardId::Stonecutter];
        let context = PlayPlanContext {
            owned_cards: &owned,
            occupations: 2,
            other_player_occupations: &[],
            farm: FarmFacts {
                house_material: HouseMaterial::Clay,
                ..FarmFacts::default()
            },
            occupation_food_cost: None,
            round: 1,
        };
        for selected in [
            Inventory::new(),
            goods(&[(Good::Wood, 0), (Good::Stone, 2)]),
            goods(&[(Good::Wood, 1)]),
            goods(&[(Good::Wood, 3)]),
            goods(&[(Good::Food, 2)]),
            goods(&[(Good::Wood, u32::MAX), (Good::Stone, u32::MAX)]),
        ] {
            assert_eq!(
                plan_play(
                    CardId::Joinery,
                    &context,
                    CostChoice::ResourceReduction {
                        base: Box::new(CostChoice::Resources),
                        goods: selected
                    }
                ),
                Err(CardError::InvalidCostChoice)
            );
        }
        assert_eq!(
            plan_play(
                CardId::Joinery,
                &context,
                CostChoice::ResourceReduction {
                    base: Box::new(CostChoice::Resources),
                    goods: goods(&[(Good::Wood, 1), (Good::Stone, 1)])
                },
            )
            .unwrap()
            .pay,
            goods(&[(Good::Wood, 1)])
        );
        let mixed = CostChoice::ResourceReduction {
            base: Box::new(CostChoice::Resources),
            goods: goods(&[(Good::Wood, 1), (Good::Stone, 1)]),
        };
        assert_eq!(
            serde_json::from_value::<CostChoice>(serde_json::to_value(&mixed).unwrap()).unwrap(),
            mixed
        );
        for rejected in [
            serde_json::json!({ "kind": "resource_reduction", "good": "wood" }),
            serde_json::json!({ "kind": "resource_reduction", "goods": { "wood": 1, "stone": 1 }, "good": "wood" }),
        ] {
            assert!(serde_json::from_value::<CostChoice>(rejected).is_err());
        }
    }
}

#[cfg(test)]
mod scholar_on_play_timing_tests {
    use super::*;

    #[test]
    fn scholar_current_round_entitlement_only_extends_fixed_absolute_schedules() {
        let facts = OnPlayFacts {
            timing: CardPlayTiming::RoundStart {
                round_event_id: 900,
            },
            ..OnPlayFacts::default()
        };
        for (card, round, good) in [
            (CardId::Hayrick, 7, Good::Grain),
            (CardId::StoneCarrier, 8, Good::Stone),
            (CardId::AnimalHandler, 7, Good::Sheep),
            (CardId::Granary, 8, Good::Grain),
        ] {
            let ordinary = on_play(card, round).unwrap();
            let scholar = on_play_with_facts(card, round, facts).unwrap();
            assert_eq!(scholar.len(), ordinary.len() + 1);
            assert!(
                matches!(&scholar[0], Effect::ScheduleReceive { round: due, goods: received, .. }
                if *due == round && received == &goods(&[(good, 1)]))
            );
            assert_eq!(scholar[1..], ordinary);
        }
        for card in [CardId::ReedCollector, CardId::Greenhouse, CardId::AnimalPen] {
            assert_eq!(
                on_play_with_facts(card, 7, facts).unwrap(),
                on_play(card, 7).unwrap()
            );
        }
    }
}

#[cfg(test)]
mod k_wet_nurse_tests {
    use super::*;
    #[test]
    fn k_wet_nurse_classic_definition_is_executable() {
        let id = CardId::try_from(101270).unwrap();
        let definition = card(id).expect("classic Wet Nurse must execute");
        assert_eq!(definition.cost, CardCost::OccupationActionFee);
        assert!(definition.additional_play_cost.is_empty());
        assert_eq!(definition.printed_points, 0);
        assert_eq!(definition.prerequisite, Prerequisite::None);
        assert_eq!(metadata(id).min_players, Some(1));
    }
}
