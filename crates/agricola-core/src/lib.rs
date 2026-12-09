//! Deterministic supported-rule engine for the 2007 five-player normal game.
//!
//! This is deliberately not a complete Agricola engine. Unsupported action
//! branches remain visible and reject execution. The trace exposes extension
//! points. Ten majors and 1022 handcards execute through explicit effects;
//! the remaining physical cards are dealt but reject unsupported play.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub mod abilities;
mod adult_family_growth;
mod back_door;
mod gold_medal;
mod raspberries;
pub use gold_medal::MedalCategory;
pub use raspberries::{IslandsFood, RaspberryPatch};
mod animal_actions;
mod animal_purchases;
pub mod auctions;
mod badger;
mod baking;
mod begging;
mod begging_letter;
pub mod bountiful_harvest;
mod mailman;
pub mod year_of_disaster;
pub use mailman::MailLot;
mod branch_collector;
pub mod card_random;
pub mod chisel_maker;
pub use begging::BeggingOrigin;
mod card_resource_storage;
mod conversion_batches;
mod conversion_permissions;
pub mod crop_storage;
pub use crop_storage::{StoredCropConversionMethod, StoredCropConversionQuote};
mod contortionist;
mod east_india_company;
mod field_shelter;
pub mod individual_feeding;
pub mod irrigation;
pub mod late_sleep;
pub mod marked_baking;
mod meeting_post;
mod minor_redraw;
pub mod mooch;
mod occupation_fees;
mod occupation_replacement;
mod offspring;
mod opportunist;
mod personal_returns;
mod poorhouse;
pub use personal_returns::PersonalReturnDomain;
mod improvement_usage;
mod played_worker_returns;
pub mod returnee;

pub use backyard::BackyardResidence;
pub use crown_prince::CrownPrinceChoice;
pub use played_worker_returns::FamilyAbsence;
pub use work_movements::TravelingPlayersMovement;
mod expert_builder;
mod printed_materials;
pub use expert_builder::ExpertBuilderMaterials;
mod random_occupation;
pub mod veterinarian;
#[cfg(test)]
mod z_pumpkin_oil_window_tests;
#[cfg(test)]
mod z_seed_trader_window_tests;
pub use animal_actions::{
    AnimalChoice, BreedingObservation, HousingDomain, HousingObservation, HousingReceiptConstraint,
};
pub use baking::{BakedConversion, BakingEquipment, BakingObservation, BakingSource};
pub use conversion_batches::{
    CardConversionSelection, ConversionContribution, ConversionDraftMode,
    ConversionDraftObservation,
};
use random_occupation::RandomOccupationSelection;
pub mod z_animal_fences;
use z_animal_fences::FarmCardMovement;
mod card_actions;
pub mod card_animals;
mod reed_nursery;
mod storehouse_minder;
use card_animals::{CardAnimalMovement, CardAnimalState};
mod compound_actions;
pub use compound_actions::{ActionBranch, ActionProgress, ActionUseFact, WorkerPlacementFact};
pub mod action_food;
pub mod action_space_claims;
pub mod action_spaces;
mod backyard;
pub mod board_layout;
pub mod card_metadata;
mod card_player;
pub mod card_table;
mod card_worker_placements;
pub mod cards;
mod carriage_trip;
pub mod crop_fields;
mod crown_prince;
pub mod deferred_conversions;
mod early_work_turns;
mod earned_points;
pub mod farm;
mod fishing_purchases;
mod flemish_patriot;
pub mod grain_sales;
mod harvest_order;
mod headmaster;
mod master_detective;
pub mod matched_accumulation;
mod minimum_wage;
mod mother_of_two;
mod neutrality;
mod pelt_roof;
mod pitchfork;
mod resource_lender;
mod spittoon;
mod stone_bank;
mod stored_materials;
mod street_chansonnier;
pub mod styrian_oak;
mod surrealist;
pub mod table_conversions;
mod wood_worker;
pub mod work_movements;
mod work_resources;
pub mod worker_availability;
pub use crop_fields::{
    CardCropState, CropStackRef, HarvestObservation, HarvestReceiptRef, HarvestUse, SowSite,
};
pub use saxophone::SaxophonePlacement;
pub use worker_availability::{GuestWorker, ReedHutResident, WorkerIdentity, WorkerRef};
pub mod crop_withdrawals;
mod cypress;
pub mod draisine;
mod farm_actions;
mod farm_cart;
mod final_housing_search;
mod hash_with_fries;
pub mod immediate_animal_purchase;
mod joy_house;
pub mod major_food_markers;
mod passing_fences;
pub mod ploughs;
pub mod remodeling;
pub mod winter_garden;
pub use ploughs::PlowSource;
pub mod future_rounds;
pub mod livestock;
pub mod mail_coach;
mod observation_policy;
mod record;
mod rounds;
mod rule_actions;
pub use abilities::BoundaryKey;
pub mod action_purchases;
mod action_receipts;
mod agrarian;
mod delayed_guests;
#[cfg(test)]
mod delayed_guests_tests;
mod pieceworker;
mod resource_seller;
#[cfg(test)]
mod resource_seller_tests;
mod shared_conversions;
pub use action_receipts::{
    ActionAdvanceStatus, ActionReceiptAdvance, ActionReceiptFacts, ActionUseCause, AdvanceBacking,
};
pub use rule_actions::{
    AbilityReceiptSource, EffectOption, PhaseGuestDestination, TimingChoice, TimingEffect,
    TimingObservation,
};
#[cfg(test)]
mod e_crop_tests;
#[cfg(test)]
mod e_fishing_worker_tests;
#[cfg(test)]
mod e_plow_tests;
#[cfg(test)]
mod e_shared_space_tests;
#[cfg(test)]
mod g_bread_bonus_tests;
#[cfg(test)]
mod g_bread_reservation_tests;
#[cfg(test)]
mod g_chronicle_tests;
#[cfg(test)]
mod g_construction_cost_tests;
#[cfg(test)]
mod g_farm_animal_pen_tests;
#[cfg(test)]
mod g_farm_marker_housing_tests;
#[cfg(test)]
mod g_fence_passing_tests;
#[cfg(test)]
mod g_partial_harvest_tests;
#[cfg(test)]
mod g_pine_forest_tests;
#[cfg(test)]
mod g_private_school_tests;
pub mod golem;
#[cfg(test)]
mod hand_tests;
#[cfg(test)]
mod i_family_renovation_tests;
#[cfg(test)]
mod i_take_card_tests;
#[cfg(test)]
mod k_card_fields_tests;
#[cfg(test)]
mod o_action_space_tests;
#[cfg(test)]
mod o_animal_conversion_tests;
#[cfg(test)]
mod o_coffee_house_interaction_tests;
#[cfg(test)]
mod o_family_singers_interaction_tests;
#[cfg(test)]
mod o_waltzer_interaction_tests;

mod foie_gras;
mod hovering_stone;
#[cfg(test)]
mod o_animal_conversion_interaction_tests;
mod rules_revision;
mod saxophone;
mod schoolhouse;
mod sow_domain;
pub use schoolhouse::SchoolReplacement;
pub mod additional_persons;
mod cut_willows;
mod setup;
pub mod stored_goods;
mod temporary_guests;
pub mod vegetable_loans;
mod village_school;
mod virtuous_hero;
mod wine_closet;
mod work_turn_skips;
pub use action_spaces::CardActionSpaceChoice;
use board_layout::ActionIntersection;
pub use card_actions::{
    CardObservation, CardPlayFact, CardPlayResult, CardStockObservation, CardStockSelection,
    ConversionUsage, ConversionUsageScope, ScheduledOccupationObservation, SelfBeforePaymentSource,
};
use card_table::{CardTable, PreparedPlay};
pub use cards::Deck;
use cards::{CardId, CostChoice};
use farm::Farm;
use farm_actions::FarmStep;
pub use farm_actions::{FarmFact, FarmPaymentDomain, FarmResult};
pub use reed_nursery::ReedNurseryPayment;
pub use sow_domain::SowDomain;
pub mod construction_payments;
pub use construction_payments::ConstructionPayment;
pub use observation_policy::command_player;
pub use record::{
    CropSelection, EffectReference, GameRecord, OccupationFeeReference, PhysicalCardReference,
    RecordCostChoice, RecordDecision, RecordedDecision, ReplayResult, StoredCropConversionChoice,
};
pub use rounds::{
    CardFeedingRequirement, FamilyGrowthDestination, FamilyGrowthFact, FamilyGrowthOrigin,
    FeedingObservation, GameOutcome, ImmediateCardChoiceObservation, LifecycleEvent,
    LifecycleObservation, LifecycleResult, LifecycleSubject, PlayerScore, ReedHutAdmissionFact,
};
use rounds::{LifecycleStep, RoundContext};
pub use rules_revision::{CURRENT_RULES_REVISION, LEGACY_RULES_REVISION, RulesRevision};

pub const PLAYER_COUNT: usize = 5;
pub const WORKERS_PER_PLAYER: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ImmediateCardOption {
    KeepGeodeMinor { position: u8 },
    StockMarketSquare { goods: Inventory },
    StoreFutureFood { target: card_table::FutureFood },
    KeepFutureFood,
    KeepDrawnResource { good: Good },
    PlaceChiselArrow { space: String },
    SpittoonNeighbor { player: usize },
    FarmLawyerRecipient { player: usize },
    ParlorRoom { cell: Option<farm::CellId> },
    MarkNeighborCell { owner: usize, cell: farm::CellId },
    BeggingLetterCard { position: usize },
    ContributeOccupation { position: usize },
    FrankiStone { cell: farm::CellId },
    FinishFrankiStones,
    FishPondSite { cell: farm::CellId },
    Cosmography { markers: farm::CosmographyMarkers },
    ReturnEmptyField { cell: farm::CellId },
    ParkCemeteryStone { take: bool },
    StoreKitchenTableFood,
    WinterDeadwood { keep: bool },
    MarkActionSpace { space: String },
    MarkIntersection { intersection: ActionIntersection },
    DistributeVisitorFood { space: String },
    BackDoorFamily { worker: WorkerRef },
    CarriageBoardPlacement { worker: WorkerRef, space: String },
    CarriageCardPlacement { worker: WorkerRef, card: CardId },
    LeaveWildAnimals,
    TakeWildAnimal { space: String, animal: farm::Animal },
    RaspberrySites { cells: Vec<farm::CellId> },
    PlaceTulipFood { cell: farm::CellId },
    MedalCategory { category: MedalCategory },
    Receive { goods: Inventory },
    DiscardBegging { amount: u32 },
    ScheduleGoods { order: [Good; 4] },
    StrollerMaterial { good: Good },
    DebtCollectorRound { round: u8 },
    WritingManiacSlot { round: u8, position: usize },
    PlaceMail { good: Good, space: String },
    ReserveStableDeliveries { rounds: Vec<u8> },
    HarvestCropRotatorField { source: CropStackRef },
    RetireFamily { worker: usize },
    AcceptSpinningMillFood { accept: bool },
    ReserveFamily { rounds: Vec<u8> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Good {
    Wood,
    Clay,
    Reed,
    Stone,
    Grain,
    Vegetable,
    Food,
    Sheep,
    Boar,
    Cattle,
}
pub type Inventory = BTreeMap<Good, u32>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    ChooseLateSleep {
        player: usize,
        source: crate::occupation_sources::RuleSource,
        sleep: bool,
    },
    ChooseBakingMarker {
        player: usize,
        source_card: CardId,
        space: String,
    },
    ChooseMarkedAction {
        player: usize,
        choice: marked_baking::MarkedActionChoice,
    },
    GrowAdultFamily {
        player: usize,
        source: crate::occupation_sources::RuleSource,
        #[serde(skip_serializing_if = "Option::is_none")]
        backyard_corner: Option<farm::CellId>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        field_shelter: bool,
    },
    ReturnChoirBoyResource {
        player: usize,
        good: Good,
        amount: u32,
    },
    ReturnPersonalGood {
        player: usize,
        source: crate::occupation_sources::RuleSource,
        good: Good,
        amount: u32,
    },
    ActivateTemporaryGuest {
        player: usize,
        card: CardId,
        animal: Option<Good>,
    },
    CommitTemporaryGuest {
        player: usize,
        card: CardId,
    },
    PassOptionalGuestTurn {
        player: usize,
    },
    UseStoredGood {
        player: usize,
        source: card_table::CardPlayHistory,
        action: stored_goods::StoredGoodAction,
    },
    VegetableSellerLoan {
        player: usize,
        action: vegetable_loans::VegetableLoanAction,
    },
    SkipOysterTurn {
        player: usize,
    },
    SkipWorkTurn {
        player: usize,
        source: occupation_sources::RuleSource,
        good: Good,
    },
    ChooseTableConversion {
        player: usize,
        offer: table_conversions::TableConversionRef,
        accept: bool,
    },
    BidAuction {
        player: usize,
        auction: auctions::AuctionRef,
        food: u32,
    },
    OfferGrain {
        player: usize,
        sale: grain_sales::GrainSaleRef,
        buy: bool,
    },
    SelectGrainBuyer {
        player: usize,
        sale: grain_sales::GrainSaleRef,
        buyer: Option<usize>,
    },
    PlacePersonOnCard {
        player: usize,
        worker: WorkerRef,
        card: CardId,
    },
    Place {
        player: usize,
        worker: usize,
        space: String,
    },
    PlaceBetweenRounds {
        player: usize,
        worker: WorkerRef,
        first: String,
        second: String,
    },
    MoveFamily {
        player: usize,
        worker: usize,
        source: CardId,
        space: String,
    },
    MovePerson {
        player: usize,
        worker: WorkerRef,
        source: CardId,
        space: String,
    },
    FinishWorkMovements {
        player: usize,
    },
    DeclineCoffeePriority {
        player: usize,
    },
    PayPitchforkReed {
        player: usize,
        piles: std::collections::BTreeMap<String, u32>,
    },
    ChooseFamilyGrowthDestination {
        player: usize,
        destination: FamilyGrowthDestination,
    },
    PlaceReedHut {
        player: usize,
        space: String,
    },
    PlaceGuest {
        player: usize,
        guest: usize,
        space: String,
    },
    ChooseDelayedGuest {
        player: usize,
        guest: usize,
        use_guest: bool,
    },
    Advance,
    ChooseFarm {
        player: usize,
        plan: farm::FarmPlan,
        room_costs: Vec<cards::RoomCostChoice>,
        wood_substitution: Option<cards::WoodReplacement>,
        wood_carver: Option<wood_carver::FarmDiscount>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        decline_hedge_keeper: bool,
        renovation_cost: Option<cards::HouseCostPlan>,
        construction_payment: Option<ConstructionPayment>,
    },
    ChooseHarvest {
        player: usize,
        receipt: HarvestReceiptRef,
        choice: HarvestUse,
    },
    FeedWithClay {
        player: usize,
        source: crate::action_spaces::CardActionSpaceRef,
        worker: WorkerRef,
        food: u32,
    },
    Feed {
        player: usize,
        food: u32,
    },
    ConvertRaw {
        player: usize,
        good: Good,
        amount: u32,
    },
    UseSchoolhouse {
        player: usize,
    },
    ChooseRandomOccupation {
        player: usize,
        cost: CostChoice,
    },
    ChooseImprovementReplacement {
        player: usize,
        opportunity_index: usize,
    },
    ChooseGovernor {
        player: usize,
        choice: governor::GovernorChoice,
    },
    ChooseCard {
        player: usize,
        card: CardId,
        cost: CostChoice,
    },
    InspectFutureRounds {
        player: usize,
        source_card: CardId,
    },
    ReorderFutureRounds {
        player: usize,
        order: future_rounds::PrivateRoundOrder,
    },
    ChooseFutureRoundOrder {
        player: usize,
        order: future_rounds::StageFiveOrder,
    },
    ChooseImmediateCardEffect {
        player: usize,
        source_card: CardId,
        option: ImmediateCardOption,
    },
    ChooseImmediateAnimalPurchase {
        player: usize,
        source_card: CardId,
        purchase: immediate_animal_purchase::ImmediateAnimalPurchase,
    },
    ChooseImmediateRemodel {
        player: usize,
        source_card: CardId,
        choice: remodeling::RemodelChoice,
    },
    ChooseCropWithdrawal {
        player: usize,
        source_card: CardId,
        source: Option<CropStackRef>,
        amount: u32,
    },
    ChooseFenceMarker {
        player: usize,
        source_card: CardId,
        space: String,
    },
    ConvertCard {
        player: usize,
        card: CardId,
        recipe_index: usize,
        units: u32,
    },
    ConvertCardBatch {
        player: usize,
        selections: Vec<CardConversionSelection>,
    },
    ChooseAnimal {
        player: usize,
        choice: AnimalChoice,
    },
    ChooseHousing {
        player: usize,
        plan: livestock::HousingPlan,
    },
    BeginBake {
        player: usize,
        card: CardId,
        recipe_index: usize,
        units: u32,
    },
    BeginBakeBatch {
        player: usize,
        selections: Vec<CardConversionSelection>,
    },
    FinishBake {
        player: usize,
    },
    ConvertForcedGrain {
        player: usize,
        amount: u32,
    },
    FinishAction {
        player: usize,
    },
    ChooseTravelingPlayers {
        player: usize,
    },
    ChooseCardActionSpace {
        player: usize,
        choice: CardActionSpaceChoice,
    },
    ChooseFamilyGrowth {
        player: usize,
    },
    ChooseEffect {
        player: usize,
        key: BoundaryKey,
    },
    ChooseEffectOption {
        player: usize,
        key: BoundaryKey,
        option: EffectOption,
    },
    FinishTiming {
        player: usize,
    },
    ChooseEarlyBreeding {
        player: usize,
        offspring: Inventory,
    },
    ChooseBreeding {
        player: usize,
        offspring: Inventory,
        placements: Vec<farm::AnimalPlacement>,
    },
    Undo {
        player: usize,
    },
}

// Serde ignores unknown fields on a tagged unit variant. An empty struct on
// the input side makes Advance just as strict as the parameterized commands.
impl<'de> Deserialize<'de> for Command {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
        enum Input {
            ChooseLateSleep {
                player: usize,
                source: crate::occupation_sources::RuleSource,
                sleep: bool,
            },
            ChooseBakingMarker {
                player: usize,
                source_card: CardId,
                space: String,
            },
            ChooseMarkedAction {
                player: usize,
                choice: marked_baking::MarkedActionChoice,
            },
            GrowAdultFamily {
                player: usize,
                source: crate::occupation_sources::RuleSource,
                #[serde(default)]
                backyard_corner: Option<farm::CellId>,
                #[serde(default, skip_serializing_if = "std::ops::Not::not")]
                field_shelter: bool,
            },
            ReturnChoirBoyResource {
                player: usize,
                good: Good,
                amount: u32,
            },
            ReturnPersonalGood {
                player: usize,
                source: crate::occupation_sources::RuleSource,
                good: Good,
                amount: u32,
            },
            ActivateTemporaryGuest {
                player: usize,
                card: CardId,
                animal: Option<Good>,
            },
            CommitTemporaryGuest {
                player: usize,
                card: CardId,
            },
            PassOptionalGuestTurn {
                player: usize,
            },
            UseStoredGood {
                player: usize,
                source: card_table::CardPlayHistory,
                action: stored_goods::StoredGoodAction,
            },
            VegetableSellerLoan {
                player: usize,
                action: vegetable_loans::VegetableLoanAction,
            },
            SkipOysterTurn {
                player: usize,
            },
            SkipWorkTurn {
                player: usize,
                source: occupation_sources::RuleSource,
                good: Good,
            },
            ChooseTableConversion {
                player: usize,
                offer: table_conversions::TableConversionRef,
                accept: bool,
            },
            BidAuction {
                player: usize,
                auction: auctions::AuctionRef,
                food: u32,
            },
            OfferGrain {
                player: usize,
                sale: grain_sales::GrainSaleRef,
                buy: bool,
            },
            SelectGrainBuyer {
                player: usize,
                sale: grain_sales::GrainSaleRef,
                buyer: Option<usize>,
            },
            PlacePersonOnCard {
                player: usize,
                worker: WorkerRef,
                card: CardId,
            },
            Place {
                player: usize,
                worker: usize,
                space: String,
            },
            PlaceBetweenRounds {
                player: usize,
                worker: WorkerRef,
                first: String,
                second: String,
            },
            MoveFamily {
                player: usize,
                worker: usize,
                source: CardId,
                space: String,
            },
            MovePerson {
                player: usize,
                worker: WorkerRef,
                source: CardId,
                space: String,
            },
            FinishWorkMovements {
                player: usize,
            },
            DeclineCoffeePriority {
                player: usize,
            },
            PayPitchforkReed {
                player: usize,
                piles: std::collections::BTreeMap<String, u32>,
            },
            ChooseFamilyGrowthDestination {
                player: usize,
                destination: FamilyGrowthDestination,
            },
            PlaceReedHut {
                player: usize,
                space: String,
            },
            PlaceGuest {
                player: usize,
                guest: usize,
                space: String,
            },
            ChooseDelayedGuest {
                player: usize,
                guest: usize,
                use_guest: bool,
            },
            Advance {},
            ChooseFarm {
                player: usize,
                plan: farm::FarmPlan,
                #[serde(default)]
                room_costs: cards::RoomCostInput,
                wood_substitution: Option<cards::WoodReplacement>,
                wood_carver: Option<wood_carver::FarmDiscount>,
                #[serde(default)]
                decline_hedge_keeper: bool,
                renovation_cost: Option<cards::HouseCostPlan>,
                construction_payment: Option<ConstructionPayment>,
            },
            ChooseHarvest {
                player: usize,
                receipt: HarvestReceiptRef,
                choice: HarvestUse,
            },
            FeedWithClay {
                player: usize,
                source: crate::action_spaces::CardActionSpaceRef,
                worker: WorkerRef,
                food: u32,
            },
            Feed {
                player: usize,
                food: u32,
            },
            ConvertRaw {
                player: usize,
                good: Good,
                amount: u32,
            },
            UseSchoolhouse {
                player: usize,
            },
            ChooseRandomOccupation {
                player: usize,
                cost: CostChoice,
            },
            ChooseImprovementReplacement {
                player: usize,
                opportunity_index: usize,
            },
            ChooseGovernor {
                player: usize,
                choice: governor::GovernorChoice,
            },
            ChooseCard {
                player: usize,
                card: CardId,
                cost: CostChoice,
            },
            InspectFutureRounds {
                player: usize,
                source_card: CardId,
            },
            ReorderFutureRounds {
                player: usize,
                order: future_rounds::PrivateRoundOrder,
            },
            ChooseFutureRoundOrder {
                player: usize,
                order: future_rounds::StageFiveOrder,
            },
            ChooseImmediateCardEffect {
                player: usize,
                source_card: CardId,
                option: ImmediateCardOption,
            },
            ChooseImmediateAnimalPurchase {
                player: usize,
                source_card: CardId,
                purchase: immediate_animal_purchase::ImmediateAnimalPurchase,
            },
            ChooseImmediateRemodel {
                player: usize,
                source_card: CardId,
                choice: remodeling::RemodelChoice,
            },
            ChooseCropWithdrawal {
                player: usize,
                source_card: CardId,
                source: Option<CropStackRef>,
                amount: u32,
            },
            ChooseFenceMarker {
                player: usize,
                source_card: CardId,
                space: String,
            },
            ConvertCard {
                player: usize,
                card: CardId,
                recipe_index: usize,
                units: u32,
            },
            ConvertCardBatch {
                player: usize,
                selections: Vec<CardConversionSelection>,
            },
            ChooseAnimal {
                player: usize,
                choice: AnimalChoice,
            },
            ChooseHousing {
                player: usize,
                plan: livestock::HousingPlan,
            },
            BeginBake {
                player: usize,
                card: CardId,
                recipe_index: usize,
                units: u32,
            },
            BeginBakeBatch {
                player: usize,
                selections: Vec<CardConversionSelection>,
            },
            FinishBake {
                player: usize,
            },
            ConvertForcedGrain {
                player: usize,
                amount: u32,
            },
            FinishAction {
                player: usize,
            },
            ChooseTravelingPlayers {
                player: usize,
            },
            ChooseCardActionSpace {
                player: usize,
                choice: CardActionSpaceChoice,
            },
            ChooseFamilyGrowth {
                player: usize,
            },
            ChooseEffect {
                player: usize,
                key: BoundaryKey,
            },
            ChooseEffectOption {
                player: usize,
                key: BoundaryKey,
                option: EffectOption,
            },
            FinishTiming {
                player: usize,
            },
            ChooseEarlyBreeding {
                player: usize,
                offspring: Inventory,
            },
            ChooseBreeding {
                player: usize,
                offspring: Inventory,
                placements: Vec<farm::AnimalPlacement>,
            },
            Undo {
                player: usize,
            },
        }
        Ok(match Input::deserialize(deserializer)? {
            Input::ChooseLateSleep {
                player,
                source,
                sleep,
            } => Self::ChooseLateSleep {
                player,
                source,
                sleep,
            },
            Input::ChooseBakingMarker {
                player,
                source_card,
                space,
            } => Self::ChooseBakingMarker {
                player,
                source_card,
                space,
            },
            Input::ChooseMarkedAction { player, choice } => {
                Self::ChooseMarkedAction { player, choice }
            }
            Input::GrowAdultFamily {
                player,
                source,
                backyard_corner,
                field_shelter,
            } => Self::GrowAdultFamily {
                player,
                source,
                backyard_corner,
                field_shelter,
            },
            Input::VegetableSellerLoan { player, action } => {
                Self::VegetableSellerLoan { player, action }
            }
            Input::UseStoredGood {
                player,
                source,
                action,
            } => Self::UseStoredGood {
                player,
                source,
                action,
            },
            Input::ActivateTemporaryGuest {
                player,
                card,
                animal,
            } => Self::ActivateTemporaryGuest {
                player,
                card,
                animal,
            },
            Input::CommitTemporaryGuest { player, card } => {
                Self::CommitTemporaryGuest { player, card }
            }
            Input::PassOptionalGuestTurn { player } => Self::PassOptionalGuestTurn { player },
            Input::ReturnChoirBoyResource {
                player,
                good,
                amount,
            } => Self::ReturnChoirBoyResource {
                player,
                good,
                amount,
            },
            Input::ReturnPersonalGood {
                player,
                source,
                good,
                amount,
            } => Self::ReturnPersonalGood {
                player,
                source,
                good,
                amount,
            },
            Input::SkipOysterTurn { player } => Self::SkipOysterTurn { player },
            Input::SkipWorkTurn {
                player,
                source,
                good,
            } => Self::SkipWorkTurn {
                player,
                source,
                good,
            },
            Input::PlacePersonOnCard {
                player,
                worker,
                card,
            } => Self::PlacePersonOnCard {
                player,
                worker,
                card,
            },
            Input::ChooseTableConversion {
                player,
                offer,
                accept,
            } => Self::ChooseTableConversion {
                player,
                offer,
                accept,
            },
            Input::ChooseDelayedGuest {
                player,
                guest,
                use_guest,
            } => Self::ChooseDelayedGuest {
                player,
                guest,
                use_guest,
            },
            Input::PlaceBetweenRounds {
                player,
                worker,
                first,
                second,
            } => Self::PlaceBetweenRounds {
                player,
                worker,
                first,
                second,
            },
            Input::MoveFamily {
                player,
                worker,
                source,
                space,
            } => Self::MoveFamily {
                player,
                worker,
                source,
                space,
            },
            Input::MovePerson {
                player,
                worker,
                source,
                space,
            } => Self::MovePerson {
                player,
                worker,
                source,
                space,
            },
            Input::FinishWorkMovements { player } => Self::FinishWorkMovements { player },
            Input::DeclineCoffeePriority { player } => Self::DeclineCoffeePriority { player },
            Input::PayPitchforkReed { player, piles } => Self::PayPitchforkReed { player, piles },
            Input::ChooseFamilyGrowthDestination {
                player,
                destination,
            } => Self::ChooseFamilyGrowthDestination {
                player,
                destination,
            },
            Input::PlaceReedHut { player, space } => Self::PlaceReedHut { player, space },
            Input::BidAuction {
                player,
                auction,
                food,
            } => Self::BidAuction {
                player,
                auction,
                food,
            },
            Input::OfferGrain { player, sale, buy } => Self::OfferGrain { player, sale, buy },
            Input::SelectGrainBuyer {
                player,
                sale,
                buyer,
            } => Self::SelectGrainBuyer {
                player,
                sale,
                buyer,
            },
            Input::PlaceGuest {
                player,
                guest,
                space,
            } => Self::PlaceGuest {
                player,
                guest,
                space,
            },
            Input::Place {
                player,
                worker,
                space,
            } => Self::Place {
                player,
                worker,
                space,
            },
            Input::Advance {} => Self::Advance,
            Input::ChooseFarm {
                decline_hedge_keeper,
                construction_payment,
                wood_substitution,
                wood_carver,
                renovation_cost,
                player,
                plan,
                room_costs,
            } => Self::ChooseFarm {
                decline_hedge_keeper,
                construction_payment,
                wood_substitution,
                wood_carver,
                renovation_cost,
                player,
                room_costs: room_costs.for_plan(&plan),
                plan,
            },
            Input::ChooseHarvest {
                player,
                receipt,
                choice,
            } => Self::ChooseHarvest {
                player,
                receipt,
                choice,
            },
            Input::FeedWithClay {
                player,
                source,
                worker,
                food,
            } => Self::FeedWithClay {
                player,
                source,
                worker,
                food,
            },
            Input::Feed { player, food } => Self::Feed { player, food },
            Input::ConvertRaw {
                player,
                good,
                amount,
            } => Self::ConvertRaw {
                player,
                good,
                amount,
            },
            Input::UseSchoolhouse { player } => Self::UseSchoolhouse { player },
            Input::ChooseRandomOccupation { player, cost } => {
                Self::ChooseRandomOccupation { player, cost }
            }
            Input::ChooseImprovementReplacement {
                player,
                opportunity_index,
            } => Self::ChooseImprovementReplacement {
                player,
                opportunity_index,
            },
            Input::ChooseGovernor { player, choice } => Self::ChooseGovernor { player, choice },
            Input::ChooseCard { player, card, cost } => Self::ChooseCard { player, card, cost },
            Input::InspectFutureRounds {
                player,
                source_card,
            } => Self::InspectFutureRounds {
                player,
                source_card,
            },
            Input::ReorderFutureRounds { player, order } => {
                Self::ReorderFutureRounds { player, order }
            }
            Input::ChooseFutureRoundOrder { player, order } => {
                Self::ChooseFutureRoundOrder { player, order }
            }
            Input::ChooseFenceMarker {
                player,
                source_card,
                space,
            } => Self::ChooseFenceMarker {
                player,
                source_card,
                space,
            },
            Input::ChooseImmediateCardEffect {
                player,
                source_card,
                option,
            } => Self::ChooseImmediateCardEffect {
                player,
                source_card,
                option,
            },
            Input::ChooseImmediateAnimalPurchase {
                player,
                source_card,
                purchase,
            } => Self::ChooseImmediateAnimalPurchase {
                player,
                source_card,
                purchase,
            },
            Input::ChooseImmediateRemodel {
                player,
                source_card,
                choice,
            } => Self::ChooseImmediateRemodel {
                player,
                source_card,
                choice,
            },
            Input::ChooseCropWithdrawal {
                player,
                source_card,
                source,
                amount,
            } => Self::ChooseCropWithdrawal {
                player,
                source_card,
                source,
                amount,
            },
            Input::ConvertCard {
                player,
                card,
                recipe_index,
                units,
            } => Self::ConvertCard {
                player,
                card,
                recipe_index,
                units,
            },
            Input::ConvertCardBatch { player, selections } => {
                Self::ConvertCardBatch { player, selections }
            }
            Input::ChooseAnimal { player, choice } => Self::ChooseAnimal { player, choice },
            Input::ChooseHousing { player, plan } => Self::ChooseHousing { player, plan },
            Input::BeginBake {
                player,
                card,
                recipe_index,
                units,
            } => Self::BeginBake {
                player,
                card,
                recipe_index,
                units,
            },
            Input::BeginBakeBatch { player, selections } => {
                Self::BeginBakeBatch { player, selections }
            }
            Input::FinishBake { player } => Self::FinishBake { player },
            Input::ConvertForcedGrain { player, amount } => {
                Self::ConvertForcedGrain { player, amount }
            }
            Input::FinishAction { player } => Self::FinishAction { player },
            Input::ChooseTravelingPlayers { player } => Self::ChooseTravelingPlayers { player },
            Input::ChooseCardActionSpace { player, choice } => {
                Self::ChooseCardActionSpace { player, choice }
            }
            Input::ChooseFamilyGrowth { player } => Self::ChooseFamilyGrowth { player },
            Input::ChooseEffect { player, key } => Self::ChooseEffect { player, key },
            Input::ChooseEffectOption {
                player,
                key,
                option,
            } => Self::ChooseEffectOption {
                player,
                key,
                option,
            },
            Input::FinishTiming { player } => Self::FinishTiming { player },
            Input::ChooseEarlyBreeding { player, offspring } => {
                Self::ChooseEarlyBreeding { player, offspring }
            }
            Input::ChooseBreeding {
                player,
                offspring,
                placements,
            } => Self::ChooseBreeding {
                player,
                offspring,
                placements,
            },
            Input::Undo { player } => Self::Undo { player },
        })
    }
}

/// Set by the execution adapter, not by a move selected by the policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandSource {
    Human,
    Bot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", content = "detail", rename_all = "snake_case")]
pub enum RuleError {
    EventIdExhausted,
    InvalidSetup(String),
    InvalidPlayer(usize),
    InvalidWorker(usize),
    WrongPlayer {
        expected: usize,
        actual: usize,
    },
    UnknownSpace(String),
    OccupiedSpace(String),
    UnsupportedAction(String),
    WorkerAlreadyPlaced(usize),
    WorkerRestricted {
        worker: usize,
        source: worker_availability::WorkerRestrictionSource,
    },
    ResolutionPending,
    DecisionRequired,
    InvalidFarmPlan(String),
    InsufficientGoods,
    InvalidDecision(String),
    NoLegalAction(String),
    NoResolutionPending,
    SliceComplete,
    UndoUnavailable,
    BotUndoForbidden,
    CommandIdEmpty,
    CommandIdConflict(String),
    InvalidSnapshot(String),
    InvalidRecord(String),
    UnsupportedRulesRevision(String),
    IncompatibleLegacyCardAnimals {
        player: usize,
        container: CardId,
    },
    IncompatibleLegacyMaypole,
    IncompatibleLegacyCardRuling(CardId),
}
impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EventIdExhausted => write!(f, "event ID space exhausted"),
            Self::InvalidSetup(message) => write!(f, "invalid setup: {message}"),
            Self::InvalidPlayer(p) => write!(f, "player {p} is outside 0..5"),
            Self::InvalidWorker(w) => write!(f, "worker {w} is outside this player's family"),
            Self::WrongPlayer { expected, actual } => {
                write!(f, "player {expected} must act, not {actual}")
            }
            Self::UnknownSpace(s) => write!(f, "unknown or unrevealed action space: {s}"),
            Self::OccupiedSpace(s) => write!(f, "action space is occupied: {s}"),
            Self::UnsupportedAction(s) => write!(f, "action is not implemented: {s}"),
            Self::WorkerAlreadyPlaced(w) => write!(f, "worker {w} is already placed"),
            Self::WorkerRestricted { worker, source } => write!(
                f,
                "worker {worker} cannot act because player {} owns card {}",
                source.owner, source.card
            ),
            Self::DecisionRequired => write!(f, "choose a legal action plan before advancing"),
            Self::InvalidFarmPlan(reason) => write!(f, "invalid farm plan: {reason}"),
            Self::InsufficientGoods => write!(f, "insufficient goods for the planned action"),
            Self::InvalidDecision(reason) => write!(f, "invalid decision: {reason}"),
            Self::NoLegalAction(space) => write!(f, "no executable action is available at {space}"),
            Self::ResolutionPending => write!(f, "advance or undo the pending operation first"),
            Self::NoResolutionPending => write!(f, "there is no pending operation"),
            Self::SliceComplete => write!(f, "the game is complete"),
            Self::UndoUnavailable => write!(
                f,
                "only the latest actor's attempt can be undone before another player's choice"
            ),
            Self::BotUndoForbidden => write!(f, "bot operations cannot undo"),
            Self::CommandIdEmpty => write!(f, "command ID must not be empty"),
            Self::CommandIdConflict(id) => write!(
                f,
                "command ID {id:?} was already used for a different command"
            ),
            Self::InvalidSnapshot(s) => write!(f, "invalid game snapshot: {s}"),
            Self::InvalidRecord(s) => write!(f, "invalid game record: {s}"),
            Self::UnsupportedRulesRevision(revision) => {
                write!(f, "unsupported rules revision: {revision}")
            }
            Self::IncompatibleLegacyCardAnimals { player, container } => write!(
                f,
                "legacy save or record cannot be loaded: player {player} owned Drinking Trough and card animal container {container} together; RUL-037 removed Trough capacity on cards"
            ),
            Self::IncompatibleLegacyCardRuling(card) => write!(
                f,
                "legacy save or record reaches a changed ruling for {card}. Open it with its original engine version"
            ),
            Self::IncompatibleLegacyMaypole => write!(
                f,
                "legacy save or record contains a Maypole decision under the previous rules. Open it with its original engine version"
            ),
        }
    }
}
impl std::error::Error for RuleError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Work,
    WorkPhaseComplete,
    ReturnHome,
    Harvest,
    Feeding,
    RoundEnd,
    RoundStart,
    Replenish,
    GameComplete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Boundary {
    Before,
    Start,
    During,
    End,
    After,
}

/// A body/handoff step is not a trigger boundary. Only `boundary()` supplies
/// an exploration address, and only the addresses used by this slice appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    WorkerMoveBody,
    WorkerPlaceBefore,
    WorkerPlaceBody,
    WorkerPlaceAfter,
    ActionUseBefore,
    ActionUseBody,
    FamilyGrowthChoice,
    FamilyGrowBefore,
    FamilyGrowBody,
    FamilyGrowAfter,
    ActionChoice,
    CardBefore,
    CardPaymentBefore,
    CardPaymentBody,
    CardPaymentAfter,
    CardBody,
    CardDisposition,
    CardAfter,
    FarmBoundary,
    FarmBefore,
    FarmBody,
    FarmDuring,
    FarmAfter,
    PaymentBefore,
    PaymentBody,
    PaymentAfter,
    GoodsTakeBefore,
    GoodsTakeBody,
    GoodsReceiptReactions,
    GoodsTakeDuring,
    GoodsTakeAfter,
    GoodsTakeSettlement,
    GoodsReceiveBefore,
    GoodsReceiveBody,
    GoodsReceiveAfter,
    AnimalSettlementEnd,
    ActionUseAfter,
    ActionUseEnd,
    Handoff,
}
impl Stage {
    pub fn boundary(self) -> Option<Boundary> {
        match self {
            Self::WorkerPlaceBefore
            | Self::ActionUseBefore
            | Self::GoodsTakeBefore
            | Self::GoodsReceiveBefore
            | Self::FarmBefore
            | Self::PaymentBefore
            | Self::FamilyGrowBefore
            | Self::CardBefore
            | Self::CardPaymentBefore => Some(Boundary::Before),
            Self::WorkerPlaceAfter
            | Self::ActionUseAfter
            | Self::GoodsTakeAfter
            | Self::GoodsReceiveAfter
            | Self::FarmAfter
            | Self::PaymentAfter
            | Self::FamilyGrowAfter
            | Self::CardAfter
            | Self::CardPaymentAfter => Some(Boundary::After),
            Self::GoodsTakeDuring | Self::FarmDuring => Some(Boundary::During),
            Self::ActionUseEnd => Some(Boundary::End),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerPlacement {
    pub player: usize,
    pub worker: WorkerRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub id: usize,
    pub inventory: Inventory,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gift_sheep: Vec<crate::card_table::CardPlayHistory>,
    pub farm: Farm,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raspberries: Option<RaspberryPatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub islands_food: Option<IslandsFood>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fruitcake_harvest: Option<u8>,
    #[serde(default)]
    pub card_crops: CardCropState,
    /// Board locations; successful card-placement bodies separately qualify placed families.
    /// Newborn indexes cannot act until next round.
    pub workers: Vec<Option<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub family_absences: BTreeMap<usize, FamilyAbsence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backyard_residence: Option<BackyardResidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field_shelter_resident: Option<usize>,
    pub newborns: BTreeSet<usize>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    unicycle_roads: BTreeSet<board_layout::ActionRoad>,
    pub guest_workers: Vec<GuestWorker>,
    pub reed_hut_resident: Option<ReedHutResident>,
    pub begging: u32,
    pub housing: Vec<farm::AnimalPlacement>,
    /// When true, housing is the previous layout, not a confirmed current one.
    pub housing_pending: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImplementationStatus {
    Supported,
    Partial {
        supported_branch: String,
        unsupported_branches: Vec<String>,
    },
    Unsupported {
        reason: String,
    },
}
impl ImplementationStatus {
    fn usable(&self) -> bool {
        !matches!(self, Self::Unsupported { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionSpace {
    pub id: String,
    pub name: String,
    pub accumulation: Inventory,
    pub refill: Inventory,
    pub immediate: Inventory,
    pub source: action_spaces::ActionSpaceSource,
    pub implementation: ImplementationStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionSpaceObservation {
    pub early_access: Option<future_rounds::EarlyRoundAccess>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grand_pensionary_marked_by: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chisel_arrow: Option<chisel_maker::ChiselArrow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grand_pensionary_reserved_for: Vec<usize>,
    pub id: String,
    pub name: String,
    pub accumulation: Inventory,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Food on the space collected by its next visitor.
    pub wood_worker_food: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub returnee_grain: Vec<returnee::ReservedGrain>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agrarian_food: Option<usize>,
    pub refill: Inventory,
    pub immediate: Inventory,
    pub source: action_spaces::ActionSpaceSource,
    pub occupants: Vec<WorkerPlacement>,
    pub implementation: ImplementationStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GoodsSource {
    MajorImprovementMarker {
        card: CardId,
        source: occupation_sources::PhysicalRuleSource,
    },
    CardStock {
        card: CardId,
        activation_event_id: u64,
    },
    ActionSpace {
        space: String,
    },
    GeneralStock,
    PlayerStock {
        player: usize,
    },
    CropField {
        player: usize,
        source: CropStackRef,
    },
    CropFields {
        player: usize,
        sources: Vec<CropStackRef>,
    },
    FarmFieldStock {
        player: usize,
        cell: farm::CellId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionCause {
    pub event_id: u64,
    pub space: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoodsFact {
    pub bundle_id: u64,
    pub goods: Inventory,
    pub from: GoodsSource,
    pub cause: ActionCause,
    pub take_event_id: u64,
    pub receive_event_id: u64,
    pub base: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationRef {
    pub event_id: u64,
    pub parent_event_id: Option<u64>,
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceEntry {
    pub action_cause: Option<ActionUseCause>,
    pub work_turn: OperationRef,
    /// Handoff is progress, not an invented rule event.
    pub operation: Option<OperationRef>,
    pub stage: Stage,
    pub boundary: Option<Boundary>,
    pub actor: usize,
    pub space: String,
    pub goods: Vec<GoodsFact>,
    pub action_use: Option<ActionUseFact>,
    pub farm: Option<FarmFact>,
    pub family: Option<FamilyGrowthFact>,
    pub card: Option<CardPlayFact>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum PendingCompletion {
    DeferredBoardAction,
    BackDoor {
        activation_event_id: u64,
        turn_event_id: u64,
    },
    CarriagePlacement {
        turn_event_id: u64,
    },
    WorkHandoff,
    DetectiveRoundMove {
        source: action_spaces::CardActionSpaceRef,
        turn_event_id: u64,
    },
    WorkMovement {
        source: crate::occupation_sources::RuleSource,
    },
    PersonPairSecond {
        resume_player: usize,
        source: crate::board_layout::PersonPairSource,
        first_work_turn_event_id: u64,
    },
    TimingEffect {
        frame_id: u64,
        key: BoundaryKey,
    },
    RepeatedAction {
        frame_id: u64,
        key: BoundaryKey,
    },
    PhaseGuestAction {
        frame_id: u64,
        key: BoundaryKey,
        guest_index: usize,
        phase_event_id: u64,
    },
    MovedAction {
        frame_id: u64,
        key: BoundaryKey,
        source: occupation_sources::RuleSource,
    },
    WorkerlessAction {
        frame_id: u64,
        key: BoundaryKey,
    },
    AdditionalTimingPlacement {
        frame_id: u64,
        key: BoundaryKey,
    },
    CrownPrinceAction {
        frame_id: u64,
        key: BoundaryKey,
        source: occupation_sources::RuleSource,
    },
    ImmediateCardEffect {
        optional: bool,
    },
}

impl PendingCompletion {
    fn enclosing_work_turn(self) -> Option<u64> {
        match self {
            Self::BackDoor { turn_event_id, .. }
            | Self::CarriagePlacement { turn_event_id }
            | Self::DetectiveRoundMove { turn_event_id, .. } => Some(turn_event_id),
            _ => None,
        }
    }

    fn is_work_turn(self) -> bool {
        matches!(
            self,
            Self::WorkHandoff
                | Self::DeferredBoardAction
                | Self::BackDoor { .. }
                | Self::CarriagePlacement { .. }
                | Self::PersonPairSecond { .. }
                | Self::WorkMovement { .. }
                | Self::DetectiveRoundMove { .. }
                | Self::RepeatedAction { .. }
                | Self::PhaseGuestAction { .. }
                | Self::MovedAction { .. }
                | Self::WorkerlessAction { .. }
                | Self::AdditionalTimingPlacement { .. }
                | Self::CrownPrinceAction { .. }
        )
    }
}

struct BoardPlacement {
    space: ActionSpace,
    permission: Option<stored_goods::PlacementPermission>,
    fee: Option<action_spaces::ActionSpaceFee>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Pending {
    player: usize,
    worker: WorkerRef,
    space: String,
    golem_repeat: Option<golem::GolemRepeat>,
    placement_permission: Option<stored_goods::PlacementPermission>,
    early_round_permission: Option<occupation_sources::RuleSource>,
    action_space_fee: Option<action_spaces::ActionSpaceFee>,
    stage: Stage,
    action_cause: Option<ActionUseCause>,
    work_turn_event_id: u64,
    worker_event_id: u64,
    action_event_id: u64,
    take_event_id: Option<u64>,
    bundles: Vec<GoodsFact>,
    original_take_snapshot: Option<Vec<GoodsFact>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resource_lender_source: Option<occupation_sources::RuleSource>,
    pieceworker: Option<pieceworker::Opportunity>,
    #[serde(default)]
    take_retentions: Vec<rule_actions::TakeRetention>,
    action_food_double: Option<action_food::ActionFoodDouble>,
    receive_index: usize,
    taken: bool,
    received_count: usize,
    farm_steps: Vec<FarmStep>,
    farm_step_index: usize,
    family_event_id: Option<u64>,
    family_result: Option<FamilyGrowthFact>,
    growth_destination: Option<FamilyGrowthDestination>,
    growth_amendment: Option<AbilityReceiptSource>,
    card_play: Option<PreparedPlay>,
    wood_carver_activation: Option<occupation_sources::RuleSource>,
    card_event_id: Option<u64>,
    card_payment_event_id: Option<u64>,
    card_result: Option<CardPlayResult>,
    random_occupation: Option<RandomOccupationSelection>,
    occupation_replacement: Option<occupation_replacement::OccupationReplacement>,
    forced_occupation_payment: Option<card_actions::OccupationPayment>,
    progress: ActionProgress,
    marked_bake: Option<marked_baking::BakingActionMarker>,
    action_use: ActionUseFact,
    receipt_advance: Option<ActionReceiptAdvance>,
    completion: PendingCompletion,
    school_replacement: Option<schoolhouse::SchoolReplacement>,
    original_improvements: Option<cards::OriginalImprovementPlan>,
    granted_action: Option<cards::GrantedAction>,
    suspended_pending: Option<Box<Pending>>,
    #[serde(default, skip_serializing_if = "std::collections::VecDeque::is_empty")]
    suspended_lifecycle: std::collections::VecDeque<rounds::LifecycleStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingObservation {
    pub placement_permission: Option<stored_goods::PlacementPermission>,
    pub early_round_permission: Option<occupation_sources::RuleSource>,
    pub golem_repeat: Option<golem::GolemRepeat>,
    pub action_food_double: Option<action_food::ActionFoodDouble>,
    pub player: usize,
    pub worker: WorkerRef,
    pub space: String,
    pub next_stage: Stage,
    pub progress: ActionProgress,
    pub action_use: ActionUseFact,
    pub receipt_advance: Option<ActionReceiptAdvance>,
    pub work_turn_event_id: u64,
    pub action_event_id: u64,
    pub receive_index: usize,
    pub farm_step_index: usize,
    pub card: Option<CardPlayFact>,
    /// Already removed from the source, not yet credited to the player.
    pub holding: Inventory,
}
impl Pending {
    fn observation(&self) -> PendingObservation {
        let mut holding = Inventory::new();
        if self.taken {
            for bundle in self.bundles.iter().skip(self.received_count) {
                add_goods(&mut holding, &bundle.goods);
            }
        }
        PendingObservation {
            placement_permission: self.placement_permission,
            early_round_permission: self.early_round_permission,
            golem_repeat: self.golem_repeat,
            action_food_double: self.action_food_double.clone(),
            player: self.player,
            worker: self.worker,
            space: self.space.clone(),
            next_stage: self.stage,
            progress: self.progress.clone(),
            action_use: self.action_use.clone(),
            receipt_advance: self
                .receipt_facts()
                .and_then(|facts| facts.advance.cloned()),
            work_turn_event_id: self.work_turn_event_id,
            action_event_id: self.action_event_id,
            receive_index: self.receive_index,
            farm_step_index: self.farm_step_index,
            card: self.card_fact(),
            holding,
        }
    }
    pub(crate) fn action_operation(&self) -> OperationRef {
        let parent = match self.completion {
            PendingCompletion::TimingEffect { .. } | PendingCompletion::RepeatedAction { .. } => {
                self.worker_event_id
            }
            PendingCompletion::ImmediateCardEffect { .. } => self
                .suspended_pending
                .as_ref()
                .and_then(|pending| pending.card_event_id)
                .expect("an immediate action retains its card-play parent"),
            _ => self.work_turn_event_id,
        };
        OperationRef {
            event_id: self.action_event_id,
            parent_event_id: Some(parent),
            target: "action-use".into(),
        }
    }
    fn trace(&self) -> TraceEntry {
        let operation = match self.stage {
            Stage::WorkerMoveBody => Some(OperationRef {
                event_id: self.worker_event_id,
                parent_event_id: Some(self.work_turn_event_id),
                target: "worker-move".into(),
            }),
            Stage::WorkerPlaceBefore | Stage::WorkerPlaceBody | Stage::WorkerPlaceAfter => {
                Some(OperationRef {
                    event_id: self.worker_event_id,
                    parent_event_id: Some(self.work_turn_event_id),
                    target: "worker-place".into(),
                })
            }
            Stage::ActionUseBefore
            | Stage::ActionUseBody
            | Stage::ActionUseAfter
            | Stage::ActionUseEnd => Some(self.action_operation()),
            Stage::GoodsTakeBefore
            | Stage::GoodsTakeBody
            | Stage::GoodsTakeDuring
            | Stage::GoodsTakeAfter => Some(OperationRef {
                event_id: self.take_event_id.expect("goods stage has take ID"),
                parent_event_id: Some(self.action_event_id),
                target: "goods-take".into(),
            }),
            Stage::GoodsReceiveBefore | Stage::GoodsReceiveBody | Stage::GoodsReceiveAfter => {
                Some(OperationRef {
                    event_id: self.bundles[self.receive_index].receive_event_id,
                    parent_event_id: Some(self.action_event_id),
                    target: "goods-receive".into(),
                })
            }
            Stage::FarmBoundary
            | Stage::FarmBefore
            | Stage::FarmBody
            | Stage::FarmDuring
            | Stage::FarmAfter
            | Stage::PaymentBefore
            | Stage::PaymentBody
            | Stage::PaymentAfter => self.farm_trace_operation(),
            Stage::FamilyGrowBefore | Stage::FamilyGrowBody | Stage::FamilyGrowAfter => {
                Some(OperationRef {
                    event_id: self.family_event_id.expect("family growth has an event ID"),
                    parent_event_id: Some(self.action_event_id),
                    target: "family-growth".into(),
                })
            }
            Stage::CardBefore | Stage::CardBody | Stage::CardDisposition | Stage::CardAfter => {
                Some(OperationRef {
                    event_id: self.card_event_id.expect("card operation has an ID"),
                    parent_event_id: Some(self.action_event_id),
                    target: "card-play".into(),
                })
            }
            Stage::CardPaymentBefore | Stage::CardPaymentBody | Stage::CardPaymentAfter => {
                Some(OperationRef {
                    event_id: self.card_payment_event_id.expect("card payment has an ID"),
                    parent_event_id: self.card_event_id,
                    target: "goods-pay".into(),
                })
            }
            Stage::FamilyGrowthChoice
            | Stage::ActionChoice
            | Stage::GoodsReceiptReactions
            | Stage::GoodsTakeSettlement
            | Stage::AnimalSettlementEnd
            | Stage::Handoff => None,
        };
        let goods = match self.stage {
            Stage::GoodsTakeBefore
            | Stage::GoodsTakeBody
            | Stage::GoodsTakeDuring
            | Stage::GoodsTakeAfter => {
                if matches!(self.stage, Stage::GoodsTakeDuring | Stage::GoodsTakeAfter) {
                    self.original_take_snapshot
                        .clone()
                        .expect("completed original take snapshot")
                } else {
                    self.bundles.clone()
                }
            }
            Stage::GoodsReceiveBefore | Stage::GoodsReceiveBody | Stage::GoodsReceiveAfter => {
                vec![self.bundles[self.receive_index].clone()]
            }
            _ => Vec::new(),
        };
        let action_use = operation
            .as_ref()
            .is_some_and(|operation| {
                matches!(operation.target.as_str(), "action-use" | "worker-move")
                    || self.stage == Stage::WorkerPlaceBody
            })
            .then(|| self.action_use.clone());
        TraceEntry {
            action_cause: self.action_cause(),
            work_turn: OperationRef {
                event_id: self.work_turn_event_id,
                parent_event_id: match self.completion {
                    PendingCompletion::PhaseGuestAction { phase_event_id, .. } => {
                        Some(phase_event_id)
                    }
                    _ => None,
                },
                target: "work-turn".into(),
            },
            operation,
            stage: self.stage,
            boundary: self.farm_boundary().or_else(|| self.stage.boundary()),
            actor: self.player,
            space: self.space.clone(),
            goods,
            action_use,
            farm: self.farm_fact(),
            card: self.card_fact(),
            family: if matches!(
                self.stage,
                Stage::FamilyGrowBefore | Stage::FamilyGrowBody | Stage::FamilyGrowAfter
            ) {
                self.family_result.clone()
            } else {
                None
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StateWire")]
struct State {
    phase: Phase,
    round: u8,
    round_context: RoundContext,
    lifecycle: std::collections::VecDeque<LifecycleStep>,
    lifecycle_trace: Vec<LifecycleEvent>,
    timing_frames: Vec<rule_actions::TimingFrame>,
    outcome: Option<GameOutcome>,
    card_table: CardTable,
    #[serde(skip_serializing_if = "Option::is_none")]
    chisel_arrow: Option<chisel_maker::ChiselArrow>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    mail_lots: Vec<mailman::MailLot>,
    card_random: card_random::CardRandomStream,
    conversion_usage: Vec<ConversionUsage>,
    mooch_access: Option<mooch::MoochAccess>,
    deferred_conversion_outputs: Vec<deferred_conversions::DeferredConversionOutput>,
    card_animal_states: Vec<CardAnimalState>,
    source_ability_uses: Vec<rule_actions::SourceAbilityUse>,
    plow_uses: BTreeMap<u64, BTreeMap<usize, u32>>,
    baking: Option<baking::BakingContext>,
    starting_player: usize,
    round_starting_player: usize,
    current_player: Option<usize>,
    players: Vec<Player>,
    #[serde(skip_serializing_if = "Option::is_none")]
    begging_origins: Option<[begging::BeggingOrigins; PLAYER_COUNT]>,
    spaces: Vec<ActionSpace>,
    #[serde(
        rename = "wood_worker_food",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    next_visitor_food: BTreeMap<String, u32>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    virtuous_hero_fences: BTreeMap<usize, BTreeSet<usize>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    returnee_grain: Vec<returnee::ReturneeGrain>,

    #[serde(skip_serializing_if = "Vec::is_empty")]
    ground_pickaxe_wood: Vec<ploughs::PickaxeSlot>,
    pending: Option<Pending>,
    trace: Vec<TraceEntry>,
    private_round_view: Option<future_rounds::PrivateRoundView>,
    work_phase_facts: cards::WorkPhaseFacts,
}

#[derive(Deserialize)]
struct StateWire {
    phase: Phase,
    round: u8,
    round_context: RoundContext,
    lifecycle: std::collections::VecDeque<LifecycleStep>,
    lifecycle_trace: Vec<LifecycleEvent>,
    timing_frames: Vec<rule_actions::TimingFrame>,
    outcome: Option<GameOutcome>,
    card_table: CardTable,
    #[serde(default)]
    chisel_arrow: Option<chisel_maker::ChiselArrow>,
    #[serde(default)]
    mail_lots: Vec<mailman::MailLot>,
    card_random: card_random::CardRandomStream,
    conversion_usage: Vec<ConversionUsage>,
    mooch_access: Option<mooch::MoochAccess>,
    deferred_conversion_outputs: Vec<deferred_conversions::DeferredConversionOutput>,
    card_animal_states: Vec<CardAnimalState>,
    #[serde(default)]
    source_ability_uses: Vec<rule_actions::SourceAbilityUse>,
    plow_uses: BTreeMap<u64, BTreeMap<usize, u32>>,
    baking: Option<baking::BakingContext>,
    starting_player: usize,
    round_starting_player: usize,
    current_player: Option<usize>,
    players: Vec<Player>,
    #[serde(default)]
    begging_origins: Option<[begging::BeggingOrigins; PLAYER_COUNT]>,
    spaces: Vec<ActionSpace>,
    #[serde(default, rename = "wood_worker_food")]
    next_visitor_food: BTreeMap<String, u32>,
    #[serde(default)]
    virtuous_hero_fences: BTreeMap<usize, BTreeSet<usize>>,
    #[serde(default)]
    returnee_grain: Vec<returnee::ReturneeGrain>,
    #[serde(default)]
    ground_pickaxe_wood: Vec<ploughs::PickaxeSlot>,
    pending: Option<Pending>,
    trace: Vec<TraceEntry>,
    private_round_view: Option<future_rounds::PrivateRoundView>,
    work_phase_facts: cards::WorkPhaseFacts,
}

impl From<StateWire> for State {
    fn from(mut wire: StateWire) -> Self {
        // Recover omitted placement provenance from immutable rule evidence.
        // The snapshot version is checked independently during validation.
        for frame in &mut wire.timing_frames {
            frame.restore_work_turn_provenance(&wire.trace);
            frame.restore_baking_provenance(&wire.lifecycle_trace);
        }
        Self {
            phase: wire.phase,
            round: wire.round,
            round_context: wire.round_context,
            lifecycle: wire.lifecycle,
            lifecycle_trace: wire.lifecycle_trace,
            timing_frames: wire.timing_frames,
            outcome: wire.outcome,
            card_table: wire.card_table,
            chisel_arrow: wire.chisel_arrow,
            mail_lots: wire.mail_lots,
            card_random: wire.card_random,
            conversion_usage: wire.conversion_usage,
            mooch_access: wire.mooch_access,
            deferred_conversion_outputs: wire.deferred_conversion_outputs,
            card_animal_states: wire.card_animal_states,
            source_ability_uses: wire.source_ability_uses,
            plow_uses: wire.plow_uses,
            baking: wire.baking,
            starting_player: wire.starting_player,
            round_starting_player: wire.round_starting_player,
            current_player: wire.current_player,
            players: wire.players,
            begging_origins: wire.begging_origins,
            spaces: wire.spaces,
            next_visitor_food: wire.next_visitor_food,
            returnee_grain: wire.returnee_grain,
            virtuous_hero_fences: wire.virtuous_hero_fences,
            ground_pickaxe_wood: wire.ground_pickaxe_wood,
            pending: wire.pending,
            trace: wire.trace,
            private_round_view: wire.private_round_view,
            work_phase_facts: wire.work_phase_facts,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct UndoCheckpoint {
    actor: usize,
    /// Length in the surviving internal command branch. This includes Advance
    /// and never uses the public decision-record index space.
    history_len: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    round_order_before: Option<Vec<String>>,
    state: State,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct AcceptedCommand {
    id: String,
    allocator_start: u64,
    history_cut_to: Option<usize>,
    command: Command,
    /// Semantic public decision captured while its runtime references are live.
    /// Advance and Undo are internal/admin commands and therefore store None.
    decision: Option<RecordDecision>,
    source: CommandSource,
    transition: Transition,
}

/// Administrative snapshot. This includes hidden setup information and must
/// never be sent to an agent/player: use `observe` for that. After external
/// deserialization, call `validate` before using the snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    #[serde(skip)]
    frame_exchange: cards::FrameExchange,
    #[serde(skip)]
    repeat_projection: Option<golem::RepeatProjection>,
    schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rules_revision: Option<String>,
    seed: u64,
    initial_starting_player: usize,
    decks: Vec<Deck>,
    round_order: Vec<String>,
    next_event_id: u64,
    state: State,
    undo: Option<UndoCheckpoint>,
    ledger: Vec<AcceptedCommand>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    pub late_sleep: Option<late_sleep::LateSleepObservation>,
    pub action_space_claim: Option<action_space_claims::ActionSpaceClaim>,
    pub viewer: usize,
    pub decision_player: Option<usize>,
    pub ruleset: String,
    pub decks: Vec<Deck>,
    pub implementation_scope: String,
    pub round: u8,
    pub phase: Phase,
    pub starting_player: usize,
    pub round_starting_player: usize,
    pub current_player: Option<usize>,
    pub players: Vec<Player>,
    pub worker_availability: Vec<Vec<worker_availability::WorkerAvailability>>,
    pub spaces: Vec<ActionSpaceObservation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unicycle_roads: Vec<board_layout::UnicycleRoadObservation>,
    pub pending: Option<PendingObservation>,
    pub deferred_action_receipts: Vec<mail_coach::DeferredActionReceipt>,
    pub trace: Vec<TraceEntry>,
    pub legal_actions: Vec<Command>,
    pub undo_available_for: Option<usize>,
    pub lifecycle: Option<LifecycleObservation>,
    pub lifecycle_trace: Vec<LifecycleEvent>,
    pub feeding: Option<FeedingObservation>,
    pub harvest: Option<HarvestObservation>,
    pub outcome: Option<GameOutcome>,
    pub cards: CardObservation,
    pub governor: Option<governor::GovernorObservation>,
    pub private_rounds: Option<future_rounds::PrivateRoundObservation>,
    pub future_round_order: Option<future_rounds::FutureRoundOrderObservation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ground_pickaxe_wood: Vec<ploughs::PickaxeSlot>,
    pub immediate_card_choice: Option<ImmediateCardChoiceObservation>,
    pub auction: Option<auctions::AuctionObservation>,
    pub immediate_remodel: Option<remodeling::RemodelObservation>,
    pub immediate_animal_purchase:
        Option<immediate_animal_purchase::ImmediateAnimalPurchaseObservation>,
    pub crop_withdrawal: Option<crop_withdrawals::CropWithdrawalObservation>,
    pub table_conversion: Option<table_conversions::TableConversionObservation>,
    pub fence_marker_choice: Option<rounds::FenceMarkerChoiceObservation>,
    pub baking_marker_choice: Option<marked_baking::BakingMarkerObservation>,
    pub marked_action_choice: Option<marked_baking::MarkedActionObservation>,
    pub housing: Option<HousingObservation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub housing_domain: Option<HousingDomain>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub farm_payment_domain: Option<FarmPaymentDomain>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sow_domain: Option<SowDomain>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personal_return_domain: Option<PersonalReturnDomain>,
    pub breeding: Option<BreedingObservation>,
    pub baking: Option<BakingObservation>,
    #[serde(default)]
    pub conversion_drafts: Vec<ConversionDraftObservation>,
    pub timing: Option<TimingObservation>,
    pub undo_barrier_warning: Option<String>,
}

/// Hidden setup facts for trusted replay/logging infrastructure.
///
/// This contains every private opening hand and the unrevealed round order. It
/// must never be sent to a player or policy during play. The snapshot is only
/// available before the first player decision; automatic setup progression is
/// allowed because it cannot change these facts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialSetupSnapshot {
    pub decks: Vec<Deck>,
    pub starting_player: usize,
    pub hands: Vec<Vec<CardId>>,
    pub round_order: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transition {
    pub command_id: String,
    pub events: Vec<TraceEntry>,
    pub lifecycle_events: Vec<LifecycleEvent>,
    pub round: u8,
    pub phase: Phase,
    pub current_player: Option<usize>,
    pub pending: Option<PendingObservation>,
    pub deferred_action_receipts: Vec<mail_coach::DeferredActionReceipt>,
}

impl Game {
    pub fn new(seed: u64, starting_player: usize) -> Result<Self, RuleError> {
        Self::with_decks(seed, starting_player, Deck::BASE.to_vec())
    }

    /// Current engine phase without constructing a player observation.
    pub fn phase(&self) -> Phase {
        self.state.phase
    }

    /// Current round without constructing a player observation.
    pub fn round(&self) -> u8 {
        self.state.round
    }

    /// Initial deterministic setup seed.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Read-only access to one player's authoritative farm state.
    pub fn player_farm(&self, player: usize) -> Result<&Farm, RuleError> {
        check_player(player)?;
        Ok(&self.state.players[player].farm)
    }

    /// Export the complete hidden opening setup for a trusted raw-game log.
    ///
    /// Call this while creating the game-start record. Once any player
    /// decision has been accepted, the original hands can no longer be
    /// reconstructed from mutable hand state and this method rejects the call.
    pub fn initial_setup_snapshot(&self) -> Result<InitialSetupSnapshot, RuleError> {
        if self.ledger.iter().any(|entry| entry.decision.is_some()) {
            return Err(RuleError::InvalidDecision(
                "initial setup is only available before the first player decision".into(),
            ));
        }
        let hands = (0..PLAYER_COUNT)
            .map(|player| {
                self.state
                    .card_table
                    .hand(player)
                    .expect("known player")
                    .iter()
                    .copied()
                    .collect()
            })
            .collect();
        Ok(InitialSetupSnapshot {
            decks: self.decks.clone(),
            starting_player: self.initial_starting_player,
            hands,
            round_order: self.round_order.clone(),
        })
    }

    /// Final result once the engine has reached [`Phase::GameComplete`].
    pub fn outcome(&self) -> Option<&GameOutcome> {
        self.state.outcome.as_ref()
    }

    /// Whether an idempotency key is already present in the command ledger.
    pub fn has_command_id(&self, command_id: &str) -> bool {
        self.ledger.iter().any(|entry| entry.id == command_id)
    }

    /// Normal 7+7 hands from the chosen original E/I/K decks. Unsupported hand
    /// effects remain unavailable; their cards are still dealt without redraw.
    pub fn with_decks(
        seed: u64,
        starting_player: usize,
        decks: Vec<Deck>,
    ) -> Result<Self, RuleError> {
        Self::with_decks_and_hand_pool(seed, starting_player, decks, None)
    }

    pub fn with_decks_and_hand_pool(
        seed: u64,
        starting_player: usize,
        decks: Vec<Deck>,
        hand_pool: Option<&[CardId]>,
    ) -> Result<Self, RuleError> {
        let decks = setup::normalize_decks(decks)?;
        let dealt = setup::deal_cards_from_pool(seed, &decks, hand_pool)?;

        check_player(starting_player)?;
        let round_order = shuffled_round_order(seed);
        let mut spaces = fixed_spaces();
        spaces.push(round_space(&round_order[0]));
        let players = (0..PLAYER_COUNT)
            .map(|id| Player {
                id,
                inventory: goods(&[(Good::Food, if id == starting_player { 2 } else { 3 })]),
                workers: vec![None; WORKERS_PER_PLAYER],
                unicycle_roads: BTreeSet::new(),
                family_absences: BTreeMap::new(),
                backyard_residence: None,
                field_shelter_resident: None,
                farm: Farm::new(),
                raspberries: None,
                islands_food: None,
                fruitcake_harvest: None,
                card_crops: CardCropState::default(),
                newborns: BTreeSet::new(),
                guest_workers: Vec::new(),
                gift_sheep: Vec::new(),
                reed_hut_resident: None,
                begging: 0,
                housing: Vec::new(),
                housing_pending: false,
            })
            .collect();
        let mut game = Self {
            frame_exchange: cards::FrameExchange::PerMaterial,
            repeat_projection: None,
            schema_version: 239,
            rules_revision: Some(CURRENT_RULES_REVISION.into()),
            seed,
            initial_starting_player: starting_player,
            decks,
            round_order,
            next_event_id: 1,
            state: State {
                phase: Phase::Work,
                round: 1,
                round_context: RoundContext::default(),
                lifecycle: std::collections::VecDeque::new(),
                lifecycle_trace: Vec::new(),
                timing_frames: Vec::new(),
                outcome: None,
                card_table: CardTable::from_deal(dealt)
                    .map_err(|error| RuleError::InvalidSetup(error.to_string()))?,
                chisel_arrow: None,
                mail_lots: Vec::new(),
                card_random: card_random::CardRandomStream::new(seed),
                conversion_usage: Vec::new(),
                mooch_access: None,
                deferred_conversion_outputs: Vec::new(),
                card_animal_states: Vec::new(),
                source_ability_uses: Vec::new(),
                plow_uses: BTreeMap::new(),
                baking: None,
                starting_player,
                round_starting_player: starting_player,
                current_player: Some(starting_player),
                players,
                begging_origins: None,
                spaces,
                next_visitor_food: BTreeMap::new(),
                returnee_grain: Vec::new(),
                virtuous_hero_fences: BTreeMap::new(),
                ground_pickaxe_wood: Vec::new(),
                pending: None,
                trace: Vec::new(),
                private_round_view: None,
                work_phase_facts: cards::WorkPhaseFacts::default(),
            },
            undo: None,
            ledger: Vec::new(),
        };
        game.initialize_first_round()?;
        Ok(game)
    }

    /// Rejected commands have no side effects. Retrying an accepted ID returns
    /// its original result even if the attempt has since been undone.
    pub fn apply(&mut self, command_id: &str, command: Command) -> Result<Transition, RuleError> {
        self.apply_from(command_id, command, CommandSource::Human)
    }

    /// Entry point for automatic play, search simulations, and learning.
    /// Bot commands cannot undo and accepted new moves close the undo window.
    pub fn apply_bot(
        &mut self,
        command_id: &str,
        command: Command,
    ) -> Result<Transition, RuleError> {
        self.apply_from(command_id, command, CommandSource::Bot)
    }

    fn apply_from(
        &mut self,
        command_id: &str,
        command: Command,
        source: CommandSource,
    ) -> Result<Transition, RuleError> {
        // Authorization must precede command-ID lookup: a prior human undo
        // must never be exposed as a successful bot operation.
        if source == CommandSource::Bot && matches!(command, Command::Undo { .. }) {
            return Err(RuleError::BotUndoForbidden);
        }
        if command_id.trim().is_empty() {
            return Err(RuleError::CommandIdEmpty);
        }
        let revision = RulesRevision::parse(self.rules_revision.as_deref())?;
        if revision != RulesRevision::CURRENT {
            self.validate()?;
        }
        if let Some(old) = self.ledger.iter().find(|entry| entry.id == command_id) {
            return if old.command == command && old.source == source {
                Ok(old.transition.clone())
            } else {
                Err(RuleError::CommandIdConflict(command_id.into()))
            };
        }
        let mut draft = self.clone();
        let history_cut_to = if matches!(command, Command::Undo { .. }) {
            draft.undo.as_ref().map(|c| c.history_len)
        } else {
            None
        };
        let allocator_start = draft.next_event_id;
        let transition = draft.execute(command_id, &command, source)?;
        // Only a newly accepted mutation promotes admitted legacy data. Failed
        // commands and ID retries preserve the old header and command history.
        if revision != RulesRevision::CURRENT {
            draft.rules_revision = Some(CURRENT_RULES_REVISION.into());
        }
        let decision = self.record_decision(&command)?;
        draft.ledger.push(AcceptedCommand {
            id: command_id.into(),
            allocator_start,
            history_cut_to,
            command,
            decision,
            source,
            transition: transition.clone(),
        });
        *self = draft;
        Ok(transition)
    }

    fn is_delayed_guest_growth_command(&self, command: &Command) -> bool {
        let Command::ChooseEffect { player, key } = command else {
            return false;
        };
        self.during_ability_sources()
            .iter()
            .any(|&(owner, card, candidate)| {
                owner == *player
                    && matches!(card, CardId::Hero | CardId::VillageBeauty)
                    && candidate == *key
            })
    }

    fn execute(
        &mut self,
        id: &str,
        command: &Command,
        source: CommandSource,
    ) -> Result<Transition, RuleError> {
        if source == CommandSource::Bot && matches!(command, Command::Undo { .. }) {
            return Err(RuleError::BotUndoForbidden);
        }
        if self.delayed_guest_offer().is_some()
            && !matches!(
                command,
                Command::ChooseDelayedGuest { .. }
                    | Command::UseStoredGood { .. }
                    | Command::InspectFutureRounds { .. }
                    | Command::ReorderFutureRounds { .. }
                    | Command::Undo { .. }
            )
            && !self.is_delayed_guest_growth_command(command)
        {
            return Err(RuleError::InvalidDecision(
                "a delayed guest use decision is pending".into(),
            ));
        }
        // A newly accepted choice by another player closes the previous
        // actor's attempt, including when resuming an interrupted decision.
        // Live commands and accepted-history reconstruction share this rule;
        // failed commands discard the draft and retries never execute again.
        if !matches!(command, Command::Undo { .. })
            && let Some(player) = command_player(command)
            && self
                .undo
                .as_ref()
                .is_some_and(|checkpoint| checkpoint.actor != player)
        {
            self.undo = None;
        }
        let farm_completion_races = self.farm_completion_races();
        let previous_courtyard = self.occupied_beguine_courtyard();
        let hunter_stock = self.open_hunter_stock();
        let previous_lease = self.state.card_table.occupation_lease();
        let previous_feeding_order = self.feeding_order();
        let work_stock = self.work_resource_stock_before(command);
        let receipt_stock = self.open_receipt_stock();
        if self.repeat_projection.is_none()
            && self.golem_first_choice_needs_check(command)
            && !self.golem_choice_preserves_repeat(command)
        {
            return Err(RuleError::InvalidDecision(
                "the first Golem action must leave a legal second action".into(),
            ));
        }
        let lifecycle_start = self.state.lifecycle_trace.len();
        if self.secret_auction_waiting()
            && !matches!(command, Command::BidAuction { .. } | Command::Undo { .. })
            && !(self.active_auction().is_none() && matches!(command, Command::Advance))
        {
            return Err(RuleError::InvalidDecision(
                "secret auction must finish before other operations".into(),
            ));
        }
        let events = match command {
            Command::ChooseLateSleep {
                player,
                source,
                sleep,
            } => {
                self.choose_late_sleep(*player, *source, *sleep)?;
                Vec::new()
            }
            Command::ChooseBakingMarker {
                player,
                source_card,
                space,
            } => {
                self.choose_baking_marker(*player, *source_card, space.clone())?;
                Vec::new()
            }
            Command::ChooseMarkedAction { player, choice } => {
                self.choose_marked_action(*player, *choice)?;
                Vec::new()
            }
            Command::GrowAdultFamily {
                player,
                source,
                backyard_corner,
                field_shelter,
            } => {
                self.grow_adult_family(*player, *source, *backyard_corner, *field_shelter)?;
                Vec::new()
            }
            Command::VegetableSellerLoan { player, action } => {
                self.choose_vegetable_loan(*player, *action)?;
                Vec::new()
            }
            Command::UseStoredGood {
                player,
                source,
                action,
            } => {
                self.use_stored_good(*player, *source, *action)?;
                Vec::new()
            }
            Command::ActivateTemporaryGuest {
                player,
                card,
                animal,
            } => {
                self.activate_temporary_guest(*player, *card, *animal)?;
                Vec::new()
            }
            Command::CommitTemporaryGuest { player, card } => {
                self.commit_temporary_guest(*player, *card)?;
                Vec::new()
            }
            Command::PassOptionalGuestTurn { player } => {
                self.pass_optional_guest_turn(*player)?;
                Vec::new()
            }
            Command::ReturnChoirBoyResource {
                player,
                good,
                amount,
            } => {
                self.return_choir_boy_resource(*player, *good, *amount)?;
                Vec::new()
            }
            Command::ReturnPersonalGood {
                player,
                source,
                good,
                amount,
            } => {
                self.return_personal_good(*player, *source, *good, *amount)?;
                Vec::new()
            }
            Command::SkipOysterTurn { player } => {
                self.skip_oyster_turn(*player)?;
                Vec::new()
            }
            Command::SkipWorkTurn {
                player,
                source,
                good,
            } => {
                self.skip_work_turn(*player, *source, *good)?;
                Vec::new()
            }
            Command::PlacePersonOnCard {
                player,
                worker,
                card,
            } => {
                self.place_person_on_card(*player, *worker, *card)?;
                Vec::new()
            }
            Command::ChooseTableConversion {
                player,
                offer,
                accept,
            } => {
                self.choose_table_conversion(*player, *offer, *accept)?;
                Vec::new()
            }
            Command::ChooseDelayedGuest {
                player,
                guest,
                use_guest,
            } => {
                self.choose_delayed_guest(*player, *guest, *use_guest)?;
                Vec::new()
            }
            Command::PlaceBetweenRounds {
                player,
                worker,
                first,
                second,
            } => {
                self.place_mother_pair(*player, *worker, first, second)?;
                Vec::new()
            }
            Command::MoveFamily {
                player,
                worker,
                source,
                space,
            } => {
                self.move_person(
                    *player,
                    WorkerRef::Family { index: *worker },
                    *source,
                    space,
                )?;
                Vec::new()
            }
            Command::MovePerson {
                player,
                worker,
                source,
                space,
            } => {
                self.move_person(*player, *worker, *source, space)?;
                Vec::new()
            }
            Command::FinishWorkMovements { player } => {
                self.finish_work_movements(*player)?;
                Vec::new()
            }
            Command::DeclineCoffeePriority { player } => {
                self.decline_coffee_priority(*player)?;
                Vec::new()
            }
            Command::PayPitchforkReed { player, piles } => {
                vec![self.pay_with_pitchfork(*player, piles)?]
            }
            Command::ChooseFamilyGrowthDestination {
                player,
                destination,
            } => {
                self.choose_growth_destination(*player, *destination)?;
                Vec::new()
            }
            Command::PlaceReedHut { player, space } => {
                self.place(*player, WorkerRef::ReedHut, space)?;
                Vec::new()
            }
            Command::PlaceGuest {
                player,
                guest,
                space,
            } => {
                self.place(*player, WorkerRef::Guest { index: *guest }, space)?;
                Vec::new()
            }
            Command::Place {
                player,
                worker,
                space,
            } => {
                self.place(*player, WorkerRef::Family { index: *worker }, space)?;
                Vec::new()
            }
            Command::Advance => {
                if self.state.lifecycle.is_empty()
                    && self
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == Stage::ActionUseEnd)
                    && self
                        .action_receipt_facts()
                        .and_then(|facts| facts.advance)
                        .is_some_and(ActionReceiptAdvance::fee_due)
                {
                    self.enter_action_advance_settlement()?;
                    Vec::new()
                } else if let Some((player, guest)) = self.eligible_delayed_guest_offer() {
                    self.open_delayed_guest_offer(player, guest)?;
                    Vec::new()
                } else if self.state.lifecycle.is_empty() && self.state.pending.is_some() {
                    vec![self.advance()?]
                } else {
                    self.advance_rounds()?;
                    Vec::new()
                }
            }
            Command::ChooseFarm {
                decline_hedge_keeper,
                construction_payment,
                wood_substitution,
                wood_carver,
                renovation_cost,
                player,
                plan,
                room_costs,
            } => {
                self.choose_farm(
                    *player,
                    plan.clone(),
                    room_costs.clone(),
                    *renovation_cost,
                    *wood_substitution,
                    *wood_carver,
                    *decline_hedge_keeper,
                    *construction_payment,
                )?;
                Vec::new()
            }
            Command::ChooseHarvest {
                player,
                receipt,
                choice,
            } => {
                self.choose_harvest(*player, *receipt, *choice)?;
                Vec::new()
            }
            Command::FeedWithClay {
                player,
                source,
                worker,
                food,
            } => {
                self.choose_feed_plan(*player, *food, Some((*source, *worker)))?;
                Vec::new()
            }
            Command::Feed { player, food } => {
                self.choose_feed(*player, *food)?;
                Vec::new()
            }
            Command::ConvertRaw {
                player,
                good,
                amount,
            } => {
                self.choose_raw_conversion(*player, *good, *amount)?;
                Vec::new()
            }
            Command::ChooseFenceMarker {
                player,
                source_card,
                space,
            } => {
                self.choose_fence_marker(*player, *source_card, space.clone())?;
                Vec::new()
            }
            Command::UseSchoolhouse { player } => {
                self.use_schoolhouse(*player)?;
                Vec::new()
            }
            Command::ChooseRandomOccupation { player, cost } => {
                self.choose_random_occupation(*player, cost.clone())?;
                Vec::new()
            }
            Command::ChooseImprovementReplacement {
                player,
                opportunity_index,
            } => {
                self.choose_improvement_replacement(*player, *opportunity_index)?;
                Vec::new()
            }
            Command::ChooseGovernor { player, choice } => {
                self.choose_governor(*player, choice.clone())?;
                Vec::new()
            }
            Command::ChooseCard { player, card, cost } => {
                self.choose_card(*player, *card, cost.clone())?;
                Vec::new()
            }
            Command::InspectFutureRounds {
                player,
                source_card,
            } => {
                self.inspect_future_rounds(*player, *source_card)?;
                Vec::new()
            }
            Command::ReorderFutureRounds { player, order } => {
                self.reorder_future_rounds(*player, order)?;
                Vec::new()
            }
            Command::ChooseFutureRoundOrder { player, order } => {
                self.choose_future_round_order(*player, *order)?;
                Vec::new()
            }
            Command::ChooseImmediateCardEffect {
                player,
                source_card,
                option,
            } => {
                self.choose_immediate_card_effect(*player, *source_card, option.clone())?;
                Vec::new()
            }
            Command::ChooseImmediateRemodel {
                player,
                source_card,
                choice,
            } => {
                self.choose_immediate_remodel(*player, *source_card, *choice)?;
                Vec::new()
            }
            Command::ChooseImmediateAnimalPurchase {
                player,
                source_card,
                purchase,
            } => {
                self.choose_immediate_animal_purchase(*player, *source_card, purchase.clone())?;
                Vec::new()
            }
            Command::ChooseCropWithdrawal {
                player,
                source_card,
                source,
                amount,
            } => {
                self.choose_crop_withdrawal(*player, *source_card, *source, *amount)?;
                Vec::new()
            }
            Command::ConvertCard {
                player,
                card,
                recipe_index,
                units,
            } => {
                self.choose_card_conversion(*player, *card, *recipe_index, *units)?;
                Vec::new()
            }
            Command::ConvertCardBatch { player, selections } => {
                self.choose_conversion_batch(*player, selections)?;
                Vec::new()
            }
            Command::ChooseAnimal { player, choice } => {
                self.choose_animal(*player, *choice)?;
                Vec::new()
            }
            Command::ChooseHousing { player, plan } => {
                self.choose_housing(*player, plan.clone())?;
                Vec::new()
            }
            Command::BeginBake {
                player,
                card,
                recipe_index,
                units,
            } => {
                self.begin_bake(*player, *card, *recipe_index, *units)?;
                Vec::new()
            }
            Command::BeginBakeBatch { player, selections } => {
                self.begin_bake_batch(*player, selections)?;
                Vec::new()
            }
            Command::FinishBake { player } => {
                self.finish_bake(*player)?;
                Vec::new()
            }
            Command::BidAuction {
                player,
                auction,
                food,
            } => {
                self.bid_auction(*player, *auction, *food)?;
                Vec::new()
            }
            Command::ConvertForcedGrain { player, amount } => {
                self.choose_forced_grain_fallback(*player, *amount)?;
                Vec::new()
            }
            Command::OfferGrain { player, sale, buy } => {
                self.offer_grain(*player, *sale, *buy)?;
                Vec::new()
            }
            Command::SelectGrainBuyer {
                player,
                sale,
                buyer,
            } => {
                self.select_grain_buyer(*player, *sale, *buyer)?;
                Vec::new()
            }
            Command::ChooseEffect { player, key } => {
                self.choose_effect(*player, *key)?;
                Vec::new()
            }
            Command::ChooseEffectOption {
                player,
                key,
                option,
            } => {
                self.choose_effect_option(*player, *key, option)?;
                Vec::new()
            }
            Command::FinishTiming { player } => {
                self.finish_timing(*player)?;
                Vec::new()
            }
            Command::ChooseFamilyGrowth { player } => {
                self.choose_family_growth(*player)?;
                Vec::new()
            }
            Command::ChooseCardActionSpace { player, choice } => {
                self.choose_card_action_space(*player, *choice)?;
                Vec::new()
            }
            Command::ChooseTravelingPlayers { player } => {
                self.choose_traveling_players(*player)?;
                Vec::new()
            }
            Command::FinishAction { player } => {
                self.finish_action(*player)?;
                Vec::new()
            }
            Command::ChooseEarlyBreeding { player, offspring } => {
                self.choose_early_breeding(*player, offspring.clone())?;
                Vec::new()
            }
            Command::ChooseBreeding {
                player,
                offspring,
                placements,
            } => {
                self.choose_breeding(*player, offspring.clone(), placements.clone())?;
                Vec::new()
            }
            Command::Undo { player } => {
                self.undo(*player)?;
                Vec::new()
            }
        };
        if !matches!(command, Command::Undo { .. }) {
            self.consume_receipt_stock(receipt_stock);
            self.collect_farm_site_food(&events, lifecycle_start)?;
            self.reconcile_backyard_residences()?;
            self.queue_courtyard_adults(previous_courtyard, &events, lifecycle_start)?;
            if let Some(races) = farm_completion_races {
                self.award_farm_completion(races, &events, lifecycle_start)?;
            }
            self.consume_hunter_stock(hunter_stock);
        }
        let table = &self.state.card_table;
        for player in &mut self.state.players {
            player
                .farm
                .discard_temporary_grain(|source| !table.rule_source_live(source));
        }
        let current_round_action_space = self
            .state
            .round
            .checked_sub(1)
            .and_then(|index| self.round_order.get(usize::from(index)))
            .map(String::as_str);
        let contexts: Vec<_> = events
            .iter()
            .filter_map(|event| {
                rule_actions::TimingContext::from_work(
                    event,
                    self.state.round,
                    current_round_action_space,
                )
            })
            .chain(
                self.state
                    .lifecycle_trace
                    .get(lifecycle_start..)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(rule_actions::TimingContext::from_lifecycle),
            )
            .collect();
        for context in contexts {
            if context.target() == Some(cards::Target::WorkPhase)
                && context.boundary == Boundary::End
            {
                self.capture_work_phase_end();
            }
            self.enter_timing(context)?;
        }
        self.clear_expired_borrowed_goods();
        if !matches!(command, Command::Undo { .. })
            && let Some(lease) = previous_lease
            && !self.state.card_table.rule_source_live(lease.rule_source())
        {
            let player = lease.source.jack.owner;
            self.invalidate_housing(player);
            if self.state.players[player].housing_pending {
                let cause = self.operation("occupation-lease-end", Some(lease.source.event_id))?;
                self.open_housing(player, cause, 0, None);
            }
        }
        if !matches!(command, Command::Undo { .. }) {
            let feeding_order = self.feeding_order();
            if previous_feeding_order != feeding_order {
                self.refresh_pending_feeding_order(&feeding_order);
            }
            self.refresh_delayed_guest_eligibility();
            self.settle_minimum_wage()?;
            self.resolve_docker_work_deferrals()?;
        }
        self.preserve_action_advance_backing()?;
        self.cap_pieceworker_funding();
        if let Some(before) = work_stock {
            self.record_work_resource_gains(before, lifecycle_start);
        }
        if source == CommandSource::Bot {
            self.undo = None;
        }
        Ok(Transition {
            command_id: id.into(),
            events,
            lifecycle_events: self
                .state
                .lifecycle_trace
                .get(lifecycle_start..)
                .unwrap_or_default()
                .to_vec(),
            round: self.state.round,
            phase: self.state.phase,
            current_player: self.state.current_player,
            pending: self.state.pending.as_ref().map(Pending::observation),
            deferred_action_receipts: self.deferred_action_receipts(),
        })
    }

    fn allocate_id(&mut self) -> Result<u64, RuleError> {
        let id = self.next_event_id;
        self.next_event_id = id.checked_add(1).ok_or(RuleError::EventIdExhausted)?;
        Ok(id)
    }
    fn restore_allocator_start(&mut self, start: u64) -> Result<(), RuleError> {
        if start == 0 || start < self.next_event_id {
            return Err(RuleError::InvalidRecord(
                "allocator cursor must be nonzero and cannot reuse IDs".into(),
            ));
        }
        self.next_event_id = start;
        Ok(())
    }

    fn place(&mut self, player: usize, worker: WorkerRef, space_id: &str) -> Result<(), RuleError> {
        if self.person_pair_origin().is_some() {
            return self.place_person_pair(
                player,
                worker,
                cards::PersonPlacementDestination::ActionSpace(space_id),
            );
        }
        self.begin_board_person_turn(player, worker, space_id, PendingCompletion::WorkHandoff)
    }

    fn begin_board_person_turn(
        &mut self,
        player: usize,
        worker: WorkerRef,
        space_id: &str,
        completion: PendingCompletion,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if self.state.pending.is_some() || !self.state.lifecycle.is_empty() {
            return Err(RuleError::ResolutionPending);
        }
        if self.state.phase != Phase::Work {
            return Err(RuleError::InvalidDecision(
                "workers can only be placed during the work phase".into(),
            ));
        }
        let expected = self.state.current_player.ok_or(RuleError::SliceComplete)?;
        if expected != player {
            return Err(RuleError::WrongPlayer {
                expected,
                actual: player,
            });
        }
        if self.active_work_movement_window().is_some() && !self.has_unplaced_worker(player) {
            return Err(RuleError::InvalidDecision(
                "ordinary placement is closed during work movements".into(),
            ));
        }
        self.require_available_person(player, worker)?;
        // The next queued early permission belongs to a later turn, after this pair.
        if completion.enclosing_work_turn().is_none()
            && !matches!(completion, PendingCompletion::PersonPairSecond { .. })
            && !self.early_work_worker_allowed(player, worker)
        {
            return Err(RuleError::InvalidDecision(
                "the early turn requires its authorized person".into(),
            ));
        }
        let first_turn = match completion {
            PendingCompletion::PersonPairSecond {
                first_work_turn_event_id,
                ..
            } => Some(first_work_turn_event_id),
            _ => None,
        };
        let placement = self.quote_board_placement(player, worker, space_id, first_turn)?;
        if self.repeat_projection.is_none()
            && !self.golem_placement_is_legal(player, worker, space_id)
        {
            return Err(RuleError::NoLegalAction(space_id.into()));
        }
        self.begin_person_action(
            player,
            worker,
            placement.space,
            placement.permission,
            placement.fee,
            completion,
        )
    }

    fn quote_board_placement(
        &self,
        player: usize,
        worker: WorkerRef,
        space_id: &str,
        first_turn: Option<u64>,
    ) -> Result<BoardPlacement, RuleError> {
        let space = self
            .state
            .spaces
            .iter()
            .find(|s| s.id == space_id)
            .ok_or_else(|| RuleError::UnknownSpace(space_id.into()))?;
        let placement_permission =
            self.placement_permission_after_pair_origin(player, worker, space_id, first_turn)?;
        let action_space_fee = self.action_space_fee(player, space_id)?;
        if self.marked_empty_accumulation(player, space)
            && !self.marked_space_bake_available(player, space_id)
        {
            return Err(RuleError::NoLegalAction(space_id.into()));
        }
        if !space.implementation.usable() {
            return Err(RuleError::UnsupportedAction(space_id.into()));
        }
        if !self.printed_space_action_available(player, worker, space_id)
            && !self.marked_space_bake_available(player, space_id)
        {
            return Err(RuleError::NoLegalAction(space_id.into()));
        }
        Ok(BoardPlacement {
            space: space.clone(),
            permission: placement_permission,
            fee: action_space_fee,
        })
    }

    pub(crate) fn begin_person_action(
        &mut self,
        player: usize,
        worker: WorkerRef,
        space: ActionSpace,
        placement_permission: Option<stored_goods::PlacementPermission>,
        action_space_fee: Option<action_spaces::ActionSpaceFee>,
        completion: PendingCompletion,
    ) -> Result<(), RuleError> {
        let repeat = (!matches!(
            completion,
            PendingCompletion::WorkMovement { .. } | PendingCompletion::DetectiveRoundMove { .. }
        ))
        .then(|| self.golem_first_repeat(player, worker))
        .flatten();
        self.begin_action_resolution(
            WorkerPlacement { player, worker },
            space,
            placement_permission,
            action_space_fee,
            completion,
            repeat,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn begin_action_resolution(
        &mut self,
        person: WorkerPlacement,
        mut space: ActionSpace,
        placement_permission: Option<stored_goods::PlacementPermission>,
        action_space_fee: Option<action_spaces::ActionSpaceFee>,
        completion: PendingCompletion,
        golem_repeat: Option<golem::GolemRepeat>,
        repeated_placement: Option<(u64, u64)>,
    ) -> Result<(), RuleError> {
        let WorkerPlacement { player, worker } = person;
        let existing_placement = repeated_placement.or_else(|| {
            golem_repeat
                .filter(|repeat| repeat.stage == golem::RepeatStage::Second)
                .map(|repeat| (repeat.work_turn_event_id, repeat.worker_event_id))
        });
        let space_id = space.id.clone();
        let (work_turn_event_id, worker_event_id) =
            if let Some(turn_event_id) = completion.enclosing_work_turn() {
                (turn_event_id, self.allocate_id()?)
            } else if let Some(ids) = existing_placement {
                ids
            } else {
                // The attempt covers the physical person's complete pair of uses.
                if !matches!(
                    completion,
                    PendingCompletion::PhaseGuestAction { .. }
                        | PendingCompletion::AdditionalTimingPlacement { .. }
                        | PendingCompletion::CrownPrinceAction { .. }
                ) {
                    self.begin_attempt(player);
                }
                (self.allocate_id()?, self.allocate_id()?)
            };
        if existing_placement.is_none() && completion.enclosing_work_turn().is_none() {
            self.state.card_table.bind_occupation_lease_turn(
                self.state.round_context.work_id,
                player,
                work_turn_event_id,
            );
        }
        let action_event_id = self.allocate_id()?;
        let golem_repeat = golem_repeat.map(|mut repeat| {
            if repeat.stage == golem::RepeatStage::First {
                repeat.work_turn_event_id = work_turn_event_id;
                repeat.worker_event_id = worker_event_id;
                repeat.first_action_event_id = action_event_id;
            }
            repeat
        });
        if let Some(stored_goods::PlacementPermission::SourceAccess(source)) = placement_permission
            && source.card() == CardId::Cowboy
            && let Some(animal) = Self::cowboy_animal(&space_id)
        {
            space.accumulation.clear();
            space.immediate = goods(&[(animal, 1)]);
        }
        let defer_goods = space_id == "p5_build_room_or_traveling_players"
            || self.card_space_owner_bonus(player, &space_id).is_some()
            || self.chapel_source(&space_id).is_some();
        let has_goods =
            !defer_goods && (!space.accumulation.is_empty() || !space.immediate.is_empty());
        let take_event_id = if has_goods {
            Some(self.allocate_id()?)
        } else {
            None
        };
        let immediate = self.card_space_immediate(player, &space);
        let mut bundles = Vec::new();
        for (from, inventory) in [
            (
                GoodsSource::ActionSpace {
                    space: space_id.clone(),
                },
                space.accumulation,
            ),
            (GoodsSource::GeneralStock, immediate),
        ] {
            if !inventory.is_empty() && !defer_goods {
                bundles.push(GoodsFact {
                    bundle_id: self.allocate_id()?,
                    goods: inventory,
                    from,
                    cause: ActionCause {
                        event_id: action_event_id,
                        space: space_id.clone(),
                    },
                    take_event_id: take_event_id.expect("goods have a take ID"),
                    receive_event_id: self.allocate_id()?,
                    base: true,
                });
            }
        }
        let family_event_id = if Self::family_space(&space_id) {
            Some(self.allocate_id()?)
        } else {
            None
        };
        let action_use = ActionUseFact {
            additional_space_owner_rule: self.additional_space_owner_rule_source(player, &space_id),
            card_space_bonus: self.card_space_fixed_bonus(&space_id),
            card_space_visit: self.card_space_visit(player, &space_id, worker),
            ..ActionUseFact::default()
        };
        self.state.pending = Some(Pending {
            player,
            worker,
            space: space_id.clone(),
            golem_repeat,
            placement_permission,
            early_round_permission: self.early_round_rule_source(player, &space_id),
            action_space_fee,
            stage: if existing_placement.is_some() {
                Stage::ActionUseBefore
            } else if matches!(
                completion,
                PendingCompletion::WorkMovement { .. }
                    | PendingCompletion::DetectiveRoundMove { .. }
            ) {
                Stage::WorkerMoveBody
            } else {
                Stage::WorkerPlaceBefore
            },
            work_turn_event_id,
            worker_event_id,
            action_event_id,
            take_event_id,
            bundles,
            original_take_snapshot: None,
            resource_lender_source: None,
            pieceworker: None,
            take_retentions: vec![],
            action_food_double: None,
            receive_index: 0,
            taken: false,
            received_count: 0,
            farm_steps: Vec::new(),
            farm_step_index: 0,
            family_event_id,
            family_result: None,
            growth_destination: None,
            growth_amendment: None,
            card_play: None,
            wood_carver_activation: None,
            card_event_id: None,
            card_payment_event_id: None,
            card_result: None,
            random_occupation: None,
            occupation_replacement: None,
            forced_occupation_payment: None,
            progress: self.initial_action_progress(player, &space_id),
            marked_bake: None,
            action_use,
            action_cause: Some(ActionUseCause {
                player,
                work_turn_event_id,
                action_event_id,
            }),
            receipt_advance: None,
            completion,
            school_replacement: None,
            original_improvements: None,
            granted_action: None,
            suspended_pending: None,
            suspended_lifecycle: Default::default(),
        });
        Ok(())
    }

    fn record_diplomat_entry(&mut self, pending: &Pending) -> Result<(), RuleError> {
        if let Some(stored_goods::PlacementPermission::SourceAccess(source)) =
            pending.placement_permission
            && source.card() == CardId::Diplomat
        {
            self.record_source_use(source.use_key(), Some(pending.work_turn_event_id))?;
        }
        Ok(())
    }

    fn advance(&mut self) -> Result<TraceEntry, RuleError> {
        let mut pending = self
            .state
            .pending
            .take()
            .ok_or(RuleError::NoResolutionPending)?;
        self.validate_five_year_plan_grant(&pending)?;
        self.validate_golem_pending(&pending)?;
        pending.finalize_farm_boundary(&self.state.players[pending.player].farm);
        let mut event = pending.trace();
        let next = match pending.stage {
            Stage::WorkerMoveBody => {
                self.forget_previous_draisine(&pending);
                if let PendingCompletion::DetectiveRoundMove { source, .. } = pending.completion {
                    self.move_detective_body(&mut pending, source)?;
                } else {
                    self.move_person_body(&mut pending)?;
                }
                self.record_diplomat_entry(&pending)?;
                event = pending.trace();
                Stage::ActionUseBefore
            }
            Stage::WorkerPlaceBefore => {
                self.pay_mink_breeder_toll(&pending)?;
                self.queue_placement_stock_payment(&mut pending)?;
                Stage::WorkerPlaceBody
            }
            Stage::WorkerPlaceBody => {
                self.require_available_person(pending.player, pending.worker)?;
                if let PendingCompletion::PersonPairSecond {
                    source,
                    first_work_turn_event_id,
                    ..
                } = pending.completion
                {
                    if source.user() != pending.player
                        || matches!(source, board_layout::PersonPairSource::CardRule(rule)
                            if rule.card() == CardId::ObedientBrother
                                && self.obedient_brother_source(pending.player, pending.worker, first_work_turn_event_id) != Some(rule))
                    {
                        return Err(RuleError::InvalidDecision(
                            "person pair source owner changed".into(),
                        ));
                    }
                    self.validate_person_pair_source(source)?;
                    if !self.suffragette_pair_has_paid(source, pending.worker_event_id) {
                        return Err(RuleError::InvalidDecision(
                            "consecutive placement requires its food payment".into(),
                        ));
                    }
                }
                self.validate_early_round_permission(&pending)?;
                self.validate_placement_permission(&pending)?;
                self.forget_previous_draisine(&pending);
                self.check_draisine_placement(&pending)?;
                self.record_diplomat_entry(&pending)?;
                *self.state.players[pending.player]
                    .person_location_mut(pending.worker)
                    .expect("qualified person") = Some(pending.space.clone());
                let in_work = !matches!(
                    pending.completion,
                    PendingCompletion::PhaseGuestAction { .. }
                );
                let work_placement_ordinal = in_work.then(|| {
                    std::num::NonZeroU32::new(
                        u32::try_from(self.current_round_placements(pending.player).count())
                            .expect("finite work placements")
                            + 1,
                    )
                    .expect("a work placement has a positive ordinal")
                });
                pending.action_use.placement = Some(WorkerPlacementFact {
                    worker: pending.worker,
                    work_placement_ordinal,
                    last_person: in_work && !self.has_remaining_placement_person(pending.player),
                });
                if in_work {
                    self.capture_regular_placement(pending.player);
                }
                event = pending.trace();
                Stage::WorkerPlaceAfter
            }
            Stage::WorkerPlaceAfter => Stage::ActionUseBefore,
            Stage::ActionUseBefore => {
                self.point_chisel_arrow(&pending)?;
                pending.action_use.round_stock_matches =
                    self.action_round_stock_matches(pending.player, &pending.space);
                self.queue_badger_food(&pending)?;
                self.queue_next_visitor_food(&pending)?;
                self.queue_returnee_grain_receipt(&pending)?;
                self.queue_agrarian_food_for_visitor(&pending)?;
                self.queue_pickaxe_wood(&pending)?;
                self.queue_action_space_fee(&mut pending)?;
                self.queue_marked_action_choice(&pending)?;
                self.queue_park_cemetery_visit(&pending)?;
                if self.prepare_draisine_take(&mut pending)? {
                    Stage::GoodsTakeBefore
                } else if Self::family_space(&pending.space)
                    && pending.space != "p5_occupation_or_family_growth"
                {
                    Stage::FamilyGrowthChoice
                } else if self
                    .card_space_owner_bonus(pending.player, &pending.space)
                    .is_some()
                    || self.chapel_source(&pending.space).is_some()
                    || Self::farm_only_space(&pending.space)
                    || self.card_only_space(&pending.space)
                    || pending.space == "p5_take_animals"
                    || pending.space == "p5_occupation_or_family_growth"
                {
                    Stage::ActionChoice
                } else if pending.bundles.is_empty()
                    || pending.action_use.card_space_bonus.is_some()
                {
                    Stage::ActionUseBody
                } else {
                    Stage::GoodsTakeBefore
                }
            }
            Stage::FamilyGrowthChoice => {
                let destinations = self.pending_growth_destinations(&pending);
                if destinations.len() != 1 {
                    return Err(RuleError::DecisionRequired);
                }
                pending.growth_destination = Some(destinations[0]);
                Stage::FamilyGrowBefore
            }
            Stage::FamilyGrowBefore => {
                self.pay_schoolmaster_growth_toll(&pending)?;
                Stage::FamilyGrowBody
            }
            Stage::FamilyGrowBody => {
                self.grow_family(&mut pending)?;
                event = pending.trace();
                Stage::FamilyGrowAfter
            }
            Stage::FamilyGrowAfter => {
                pending.progress.complete_main();
                if pending.progress.may_minor() {
                    Stage::ActionChoice
                } else {
                    Stage::ActionUseAfter
                }
            }
            Stage::ActionChoice => return Err(RuleError::DecisionRequired),
            Stage::CardBefore
            | Stage::CardPaymentBefore
            | Stage::CardPaymentBody
            | Stage::CardPaymentAfter
            | Stage::CardBody
            | Stage::CardDisposition
            | Stage::CardAfter => {
                let next = self.advance_card(&mut pending)?;
                if matches!(
                    pending.stage,
                    Stage::CardBody | Stage::CardPaymentBefore | Stage::CardPaymentBody
                ) {
                    event = pending.trace();
                }
                next
            }
            Stage::FarmBoundary
            | Stage::FarmBefore
            | Stage::FarmBody
            | Stage::FarmDuring
            | Stage::FarmAfter
            | Stage::PaymentBefore
            | Stage::PaymentBody
            | Stage::PaymentAfter => {
                let next = self.advance_farm(&mut pending)?;
                if matches!(
                    pending.stage,
                    Stage::FarmBody | Stage::PaymentBefore | Stage::PaymentBody
                ) {
                    event = pending.trace();
                }
                if pending.stage == Stage::FarmBody {
                    self.invalidate_housing(pending.player);
                }
                if pending.stage == Stage::FarmAfter
                    && self.state.players[pending.player].housing_pending
                {
                    self.open_housing(
                        pending.player,
                        event.operation.clone().expect("farm operation"),
                        0,
                        pending.action_cause(),
                    );
                }
                next
            }
            Stage::ActionUseBody => {
                self.validate_additional_space_owner_rule(&pending)?;
                self.record_comic_shop_visit(&pending)?;
                self.queue_card_space_dynamic_receipt(&pending)?;
                self.schedule_educational_materials(&pending)?;
                self.repeat_well_on_visit(&pending)?;
                if pending.space == action_spaces::BOBBIN_TABLE_SPACE {
                    pending.action_use.bobbin_table_lifecycle_index =
                        Some(self.state.lifecycle_trace.len());
                    event = pending.trace();
                }
                if pending.space == "starting_player"
                    && !self
                        .state
                        .trace
                        .iter()
                        .skip(self.state.round_context.work_trace_start)
                        .any(|entry| {
                            entry.stage == Stage::ActionUseBody && entry.space == "starting_player"
                        })
                {
                    if self.can_offer_lovers_tryst(&pending) {
                        pending.action_use.starting_player_claim_deferred = true;
                    } else {
                        self.state.starting_player = pending.player;
                    }
                }
                pending.progress.complete_main();
                if pending.action_use.card_space_bonus.is_some() && !pending.bundles.is_empty() {
                    Stage::GoodsTakeBefore
                } else if pending.progress.may_minor() {
                    Stage::ActionChoice
                } else {
                    Stage::ActionUseAfter
                }
            }
            Stage::GoodsTakeBefore => Stage::GoodsTakeBody,
            Stage::GoodsTakeBody => {
                self.validate_additional_space_owner_rule(&pending)?;
                let mut taken_from_space = Inventory::new();
                for bundle in &pending.bundles {
                    if matches!(&bundle.from, GoodsSource::ActionSpace { space } if space == &pending.space)
                    {
                        add_goods(&mut taken_from_space, &bundle.goods);
                    }
                }
                farm_actions::pay_inventory(
                    &mut self
                        .state
                        .spaces
                        .iter_mut()
                        .find(|space| space.id == pending.space)
                        .expect("validated space")
                        .accumulation,
                    &taken_from_space,
                )?;
                pending.original_take_snapshot = Some(pending.bundles.clone());
                if let Some(source) = self
                    .state
                    .card_table
                    .rule_source(pending.player, CardId::Pieceworker)
                {
                    pending.pieceworker = Some(pieceworker::Opportunity {
                        source,
                        funding: self.state.players[pending.player].inventory.clone(),
                        purchase: None,
                    });
                }
                pending.taken = true;
                if pending.completion.is_work_turn() {
                    for bundle in &pending.bundles {
                        add_goods(&mut pending.action_use.taken, &bundle.goods);
                    }
                }
                if pending.space == "p5_build_room_or_traveling_players" {
                    pending.action_use.complete(ActionBranch::TravelingPlayers);
                }
                self.bank_taken_stone(&mut pending)?;
                self.route_bielefeld_card_stock(&mut pending)?;
                self.defer_mail_coach_goods(&mut pending)?;
                pending.resource_lender_source = self.resource_lender_source(&pending);
                let next = Self::receive_stage(&mut pending);
                if next == Stage::ActionUseAfter {
                    Stage::GoodsTakeDuring
                } else {
                    next
                }
            }
            Stage::GoodsTakeDuring => Stage::GoodsReceiptReactions,
            Stage::GoodsReceiptReactions => {
                self.release_resource_lender_hold(&mut pending);
                pending.receive_index = 0;
                Self::original_receipt_after_stage(&mut pending)
            }
            Stage::GoodsTakeAfter => {
                self.queue_take_retention_rewards(&pending, false)?;
                Stage::GoodsTakeSettlement
            }
            Stage::GoodsTakeSettlement => {
                self.queue_action_food_fees(&mut pending)?;
                match pending.space.as_str() {
                    "starting_player" => Stage::ActionUseBody,
                    "plow_field" => Stage::ActionChoice,
                    _ => Stage::ActionUseAfter,
                }
            }
            Stage::GoodsReceiveBefore => Stage::GoodsReceiveBody,
            Stage::GoodsReceiveBody => {
                let bundle = &pending.bundles[pending.receive_index];
                let mut received = bundle.goods.clone();
                if pending.resource_lender_source.is_some()
                    && resource_lender::eligible_bundle(bundle)
                {
                    resource_lender::remove_building_resources(&mut received);
                    event.goods[0].goods = received.clone();
                }
                self.reduce_card_player_board_receipt(&mut pending, &mut received)?;
                event.goods[0].goods = received.clone();
                add_goods(&mut self.state.players[pending.player].inventory, &received);
                if animal_actions::has_animals(&received) {
                    self.state.players[pending.player].housing_pending = true;
                }
                if pending.bundles[pending.receive_index].base
                    && let Some(opportunity) = &mut pending.pieceworker
                {
                    add_goods(&mut opportunity.funding, &received);
                }
                pending.received_count += 1;
                if let Some(cause) = pending.action_cause() {
                    pending.record_receipt(cause, pending.player, &received);
                }
                pending.receive_index += 1;
                let next = Self::receive_stage(&mut pending);
                if next == Stage::ActionUseAfter {
                    Stage::GoodsTakeDuring
                } else {
                    next
                }
            }
            Stage::GoodsReceiveAfter => {
                self.card_player_board_bonus(&pending)?;
                self.queue_night_watch_exchange(
                    pending.player,
                    &pending.bundles[pending.receive_index],
                    0,
                )?;
                if animal_actions::has_animals(&pending.bundles[pending.receive_index].goods) {
                    let cause = OperationRef {
                        event_id: pending.bundles[pending.receive_index].receive_event_id,
                        parent_event_id: Some(pending.action_event_id),
                        target: "goods-receive".into(),
                    };
                    self.open_housing(pending.player, cause, 0, pending.action_cause());
                    Stage::AnimalSettlementEnd
                } else {
                    Self::next_receive_stage(&mut pending)
                }
            }
            Stage::AnimalSettlementEnd => Self::next_receive_stage(&mut pending),
            Stage::ActionUseAfter => {
                self.settle_foie_gras_action(&pending)?;
                self.claim_deferred_starting_player(&mut pending);
                if pending.space == "sow_and_bake" {
                    self.mark_baking_powder_grain(pending.player)?;
                }
                if pending.completion.is_work_turn() {
                    Stage::ActionUseEnd
                } else {
                    Stage::Handoff
                }
            }
            Stage::ActionUseEnd => {
                self.close_action_advance(&mut pending)?;
                Stage::Handoff
            }
            Stage::Handoff => {
                if self.begin_mother_second_action(&pending)? {
                    self.state.trace.push(event.clone());
                    return Ok(event);
                }
                if pending
                    .golem_repeat
                    .is_some_and(|repeat| repeat.stage == golem::RepeatStage::First)
                {
                    self.state.trace.push(event.clone());
                    self.begin_golem_second_action(pending)?;
                    return Ok(event);
                }
                if let Some(pair) = self.draisine_continuation(&pending) {
                    self.state.trace.push(event.clone());
                    self.begin_draisine_second(pending, pair)?;
                    return Ok(event);
                }
                if pending.action_use.placement.is_some()
                    && !matches!(
                        pending.completion,
                        PendingCompletion::RepeatedAction { .. }
                            | PendingCompletion::MovedAction { .. }
                    )
                {
                    self.retire_speculoos_guest(pending.player, pending.worker);
                }
                match pending.completion {
                    PendingCompletion::DeferredBoardAction => {
                        self.state
                            .lifecycle
                            .append(&mut pending.suspended_lifecycle);
                        self.state.trace.push(event.clone());
                        self.state.pending = pending.suspended_pending.map(|pending| *pending);
                        self.refresh_lifecycle_state();
                        return Ok(event);
                    }
                    PendingCompletion::TimingEffect { frame_id, key }
                    | PendingCompletion::RepeatedAction { frame_id, key }
                    | PendingCompletion::MovedAction { frame_id, key, .. }
                    | PendingCompletion::WorkerlessAction { frame_id, key }
                    | PendingCompletion::AdditionalTimingPlacement { frame_id, key }
                    | PendingCompletion::CrownPrinceAction { frame_id, key, .. } => {
                        if let PendingCompletion::CrownPrinceAction { source, .. } =
                            pending.completion
                        {
                            self.complete_crown_prince_action(&pending, source)?;
                        }
                        if matches!(
                            pending.completion,
                            PendingCompletion::AdditionalTimingPlacement { .. }
                        ) {
                            self.state.card_table.expire_occupation_lease(
                                crate::occupation_sources::LeaseExpiry::WorkTurnEnd {
                                    event_id: pending.work_turn_event_id,
                                },
                            );
                        }
                        self.state.trace.push(event.clone());
                        // Sibling reactions must see their enclosing action
                        // when grant completion revalidates the timing window.
                        self.state.pending = pending.suspended_pending.map(|pending| *pending);
                        self.resume_granted_timing_effect(frame_id, key)?;
                        self.refresh_lifecycle_state();
                        return Ok(event);
                    }
                    PendingCompletion::PhaseGuestAction {
                        frame_id,
                        key,
                        guest_index,
                        ..
                    } => {
                        self.state.trace.push(event.clone());
                        self.finish_phase_guest_action(pending.player, guest_index, frame_id, key)?;
                        return Ok(event);
                    }
                    PendingCompletion::BackDoor { .. }
                    | PendingCompletion::CarriagePlacement { .. }
                    | PendingCompletion::DetectiveRoundMove { .. }
                    | PendingCompletion::ImmediateCardEffect { .. } => {
                        self.state
                            .lifecycle
                            .append(&mut pending.suspended_lifecycle);
                        self.state.trace.push(event.clone());
                        self.state.pending = pending.suspended_pending.map(|pending| *pending);
                        if matches!(
                            pending.completion,
                            PendingCompletion::CarriagePlacement { .. }
                        ) {
                            self.queue_remaining_stuck_cart_placements();
                        }
                        self.refresh_lifecycle_state();
                        return Ok(event);
                    }
                    PendingCompletion::PersonPairSecond { resume_player, .. } => {
                        self.state.card_table.expire_occupation_lease(
                            crate::occupation_sources::LeaseExpiry::WorkTurnEnd {
                                event_id: pending.work_turn_event_id,
                            },
                        );
                        self.handoff_person_pair(resume_player);
                        self.state.trace.push(event.clone());
                        if self.state.current_player.is_none() {
                            self.open_work_movements();
                        }
                        return Ok(event);
                    }
                    PendingCompletion::WorkMovement { source } => {
                        self.state.card_table.expire_occupation_lease(
                            crate::occupation_sources::LeaseExpiry::WorkTurnEnd {
                                event_id: pending.work_turn_event_id,
                            },
                        );
                        self.state.trace.push(event.clone());
                        self.finish_work_movement_action(source);
                        return Ok(event);
                    }
                    PendingCompletion::WorkHandoff => {}
                }
                self.state.card_table.expire_occupation_lease(
                    crate::occupation_sources::LeaseExpiry::WorkTurnEnd {
                        event_id: pending.work_turn_event_id,
                    },
                );
                self.handoff_person_turn(pending.player);
                self.state.trace.push(event.clone());
                if self.state.current_player.is_none() {
                    self.open_work_movements();
                }
                return Ok(event);
            }
        };
        if next == Stage::ActionUseAfter {
            self.queue_marked_action_bake(&mut pending)?;
            self.queue_card_space_owner_receipt(&pending)?;
        }
        if next == Stage::GoodsTakeAfter {
            self.queue_take_retention_rewards(&pending, true)?;
            self.queue_pieceworker_receipt(&mut pending)?;
        }
        pending.stage = next;
        self.state.pending = Some(pending);
        self.state.trace.push(event.clone());
        Ok(event)
    }

    fn next_receive_stage(pending: &mut Pending) -> Stage {
        pending.receive_index += 1;
        Self::original_receipt_after_stage(pending)
    }

    fn original_receipt_after_stage(pending: &mut Pending) -> Stage {
        while pending
            .bundles
            .get(pending.receive_index)
            .is_some_and(|bundle| bundle.goods.is_empty())
        {
            pending.receive_index += 1;
        }
        if pending.receive_index < pending.bundles.len() {
            Stage::GoodsReceiveAfter
        } else {
            Stage::GoodsTakeAfter
        }
    }

    fn receive_stage(pending: &mut Pending) -> Stage {
        while pending
            .bundles
            .get(pending.receive_index)
            .is_some_and(|bundle| bundle.goods.is_empty())
        {
            pending.receive_index += 1;
            pending.received_count = pending.receive_index;
        }
        if pending.receive_index < pending.bundles.len() {
            Stage::GoodsReceiveBefore
        } else {
            Stage::ActionUseAfter
        }
    }

    fn undo(&mut self, player: usize) -> Result<(), RuleError> {
        check_player(player)?;
        let checkpoint = self
            .undo
            .as_ref()
            .filter(|c| c.actor == player)
            .ok_or(RuleError::UndoUnavailable)?
            .clone();
        if let Some(order) = checkpoint.round_order_before {
            self.round_order = order;
        }
        self.state = checkpoint.state;
        self.undo = None;
        // IDs and the command ledger intentionally survive an undo.
        Ok(())
    }

    pub fn observe(&self, viewer: usize) -> Result<Observation, RuleError> {
        check_player(viewer)?;
        let (decision_player, legal_actions) = self.observation_actions(viewer);
        let personal_return_domain = self.personal_return_domain(viewer, &legal_actions);
        Ok(Observation {
            late_sleep: self.late_sleep_observation(),
            action_space_claim: self.public_action_space_claim(),
            viewer,
            decision_player,
            decks: self.decks.clone(),
            ruleset: "agricola-original-2007/normal-5-player".into(),
            implementation_scope: "fourteen_rounds_with_farm_livestock_baking_and_supported_cards"
                .into(),
            round: self.state.round,
            phase: self.state.phase,
            starting_player: self.state.starting_player,
            round_starting_player: self.state.round_starting_player,
            current_player: self.state.current_player,
            players: self.state.players.clone(),
            worker_availability: self.worker_availability_observations(),
            spaces: self.action_space_observations(),
            unicycle_roads: self.unicycle_road_observations(),
            pending: self.state.pending.as_ref().map(Pending::observation),
            deferred_action_receipts: self.deferred_action_receipts(),
            trace: self.state.trace.clone(),
            legal_actions,
            undo_available_for: self.undo.as_ref().map(|c| c.actor),
            lifecycle: self.lifecycle_observation(),
            lifecycle_trace: self.visible_lifecycle_trace(viewer),
            feeding: self.feeding_observation(),
            harvest: self.harvest_observation(),
            outcome: self.state.outcome.clone(),
            cards: self.card_observation(viewer),
            governor: self.governor_observation(viewer),
            private_rounds: self.private_round_observation(viewer),
            future_round_order: self.future_round_order_observation(),
            ground_pickaxe_wood: self.state.ground_pickaxe_wood.clone(),
            immediate_card_choice: self.immediate_card_choice_for(viewer),
            auction: self.auction_observation(viewer),
            immediate_remodel: self.immediate_remodel_observation(),
            immediate_animal_purchase: self.immediate_animal_purchase_observation(),
            crop_withdrawal: self.crop_withdrawal_observation(),
            table_conversion: self.table_conversion_observation(),
            fence_marker_choice: self.fence_marker_choice_observation(),
            baking_marker_choice: self.baking_marker_observation(),
            marked_action_choice: self
                .marked_action_observation()
                .filter(|choice| choice.player == viewer),
            housing: self.housing_observation(),
            housing_domain: self.housing_domain(viewer),
            farm_payment_domain: self.farm_payment_domain(viewer),
            sow_domain: self.sow_domain(viewer),
            personal_return_domain,
            breeding: self.breeding_observation(),
            baking: self.baking_observation(),
            conversion_drafts: self.conversion_draft_observations(viewer),
            timing: self.timing_observation_for(viewer),
            undo_barrier_warning: self.undo_barrier_warning(),
        })
    }

    /// Policy input omits the administrative human undo affordance.
    pub fn observe_bot(&self, viewer: usize) -> Result<Observation, RuleError> {
        let mut observation = self.observe(viewer)?;
        observation.undo_available_for = None;
        Ok(observation)
    }

    /// Game moves for the active decision. Undo is administrative and is exposed
    /// separately in the observation so simulation policies cannot loop on it.
    pub fn legal_actions(&self) -> Vec<Command> {
        if self.active_auction().is_some() {
            return self.auction_choices();
        }
        if self.secret_auction_waiting() {
            return vec![Command::Advance];
        }
        if let Some((player, guest)) = self.delayed_guest_offer() {
            let mut choices = vec![Command::ChooseDelayedGuest {
                player,
                guest,
                use_guest: false,
            }];
            if self.delayed_guest_can_place(player, guest) {
                choices.insert(
                    0,
                    Command::ChooseDelayedGuest {
                        player,
                        guest,
                        use_guest: true,
                    },
                );
            }
            choices.extend(
                self.during_ability_choices()
                    .into_iter()
                    .filter(|command| self.is_delayed_guest_growth_command(command)),
            );
            if self.repeat_projection.is_none() {
                choices.retain(|command| {
                    !self.golem_first_choice_needs_check(command)
                        || self.golem_choice_preserves_repeat(command)
                });
            }
            return choices;
        }
        let mut actions = self.active_decision_actions();
        let return_window = self.personal_return_window(&actions);
        if self.state.lifecycle.is_empty()
            && let Some(facts) = self
                .action_receipt_facts()
                .filter(|facts| facts.advance.is_some())
            && self
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage != Stage::Handoff)
        {
            actions.extend(self.raw_conversion_candidates(facts.cause.player));
            actions.extend(self.card_conversion_candidates(facts.cause.player));
        }
        actions.extend(self.during_ability_choices());
        actions.extend(self.temporary_guest_choices());
        for player in 0..PLAYER_COUNT {
            actions.extend(self.personal_return_choices(player, return_window));
            actions.extend(self.choir_boy_return_choices(player, return_window));
            actions.extend(self.adult_family_growth_choices(player));
            actions.extend(self.vegetable_loan_choices(player));
        }
        if let Some(player) = self.state.current_player {
            actions.extend(self.stored_good_choices(player));
        }
        if self.repeat_projection.is_none() {
            actions.retain(|command| {
                !self.golem_first_choice_needs_check(command)
                    || self.golem_choice_preserves_repeat(command)
            });
        }
        actions
    }

    fn active_decision_actions(&self) -> Vec<Command> {
        if !self.state.lifecycle.is_empty() {
            return self.round_legal_actions();
        }
        if self.state.pending.is_none()
            && self.active_work_movement_window().is_some()
            && !(0..PLAYER_COUNT).any(|player| self.has_unplaced_worker(player))
        {
            let mut actions = self.work_movement_actions();
            if let Some(player) = self.state.current_player {
                actions.push(Command::FinishWorkMovements { player });
            }
            return actions;
        }
        if let Some(pending) = &self.state.pending {
            if pending.stage == Stage::PaymentBody
                && let Some(choices) = self.pitchfork_payment_choices(pending)
            {
                return choices;
            }
            if pending.stage == Stage::FamilyGrowthChoice {
                let destinations = self.pending_growth_destinations(pending);
                return if destinations.len() == 1 {
                    vec![Command::Advance]
                } else {
                    destinations
                        .into_iter()
                        .map(|destination| Command::ChooseFamilyGrowthDestination {
                            player: pending.player,
                            destination,
                        })
                        .collect()
                };
            }
            if pending.stage == Stage::ActionChoice {
                if matches!(
                    pending.completion,
                    PendingCompletion::ImmediateCardEffect { .. }
                ) {
                    let mut choices: Vec<_> = if self.card_only_space(&pending.space) {
                        self.card_choices(pending.player)
                    } else {
                        self.farm_choices(pending.player, &pending.space)
                            .into_iter()
                            .map(|choice| Command::ChooseFarm {
                                construction_payment: choice.construction_payment,
                                wood_substitution: choice.wood_substitution,
                                wood_carver: choice.wood_carver,
                                decline_hedge_keeper: choice.decline_hedge_keeper,
                                renovation_cost: choice.renovation_cost,
                                player: pending.player,
                                plan: choice.plan,
                                room_costs: choice.room_costs,
                            })
                            .collect()
                    };
                    if self.immediate_granted_action_may_finish(pending) {
                        choices.push(Command::FinishAction {
                            player: pending.player,
                        });
                    }
                    return self.governor_position_commands(choices);
                }
                if self
                    .card_space_owner_bonus(pending.player, &pending.space)
                    .is_some()
                {
                    return [
                        CardActionSpaceChoice::Goods,
                        CardActionSpaceChoice::BonusPoints,
                    ]
                    .into_iter()
                    .map(|choice| Command::ChooseCardActionSpace {
                        player: pending.player,
                        choice,
                    })
                    .collect();
                }
                if self.chapel_source(&pending.space).is_some() {
                    return self.chapel_choices(pending.player, &pending.space);
                }
                if Self::compound_space(&pending.space)
                    || matches!(
                        pending.progress,
                        ActionProgress::RenovateOrBuildThenStables { .. }
                    )
                {
                    return self.compound_choices(pending.player);
                }
                if pending.space == "p5_take_animals" {
                    return self.animal_choices(pending.player);
                }
                if self.card_only_space(&pending.space)
                    || pending.space == "p5_occupation_or_family_growth"
                {
                    let mut choices = self.card_choices(pending.player);
                    if choices.is_empty() && self.sunday_lessons_may_finish(pending) {
                        choices.push(Command::FinishAction {
                            player: pending.player,
                        });
                    }
                    if pending.space == "p5_occupation_or_family_growth"
                        && self.can_grow_family_with_person(
                            pending.player,
                            &pending.space,
                            pending.worker,
                        )
                    {
                        choices.push(Command::ChooseFamilyGrowth {
                            player: pending.player,
                        });
                    }
                    return choices;
                }
                return self
                    .farm_choices(pending.player, &pending.space)
                    .into_iter()
                    .map(|choice| Command::ChooseFarm {
                        construction_payment: choice.construction_payment,
                        wood_substitution: choice.wood_substitution,
                        wood_carver: choice.wood_carver,
                        decline_hedge_keeper: choice.decline_hedge_keeper,
                        renovation_cost: choice.renovation_cost,
                        player: pending.player,
                        plan: choice.plan,
                        room_costs: choice.room_costs,
                    })
                    .collect();
            }
            let mut actions = self.person_pair_placement_actions();
            actions.push(Command::Advance);
            return actions;
        }
        if self.state.phase != Phase::Work || !self.state.lifecycle.is_empty() {
            return self.round_legal_actions();
        }
        let Some(player) = self.state.current_player else {
            return Vec::new();
        };
        let mut actions = self.normal_placement_actions(player);
        if self.coffee_priority_player() == Some(player) {
            actions.push(Command::DeclineCoffeePriority { player });
        }
        actions
    }

    pub(crate) fn has_available_family(&self, player: usize) -> bool {
        self.state.players[player]
            .family_worker_indexes()
            .any(|index| {
                self.person_availability(player, WorkerRef::Family { index })
                    .is_ok_and(|a| a.is_available())
            })
    }

    fn placement_actions(&self, player: usize) -> Vec<Command> {
        self.placement_actions_after_pair_origin(player, None)
    }

    fn placement_actions_after_pair_origin(
        &self,
        player: usize,
        first_turn: Option<u64>,
    ) -> Vec<Command> {
        let available_workers: Vec<_> = self.state.players[player]
            .people()
            .into_iter()
            .filter(|&worker| {
                self.early_work_worker_allowed(player, worker)
                    && self
                        .person_availability(player, worker)
                        .is_ok_and(|availability| availability.is_available())
            })
            .collect();
        self.state
            .spaces
            .iter()
            .filter(|s| s.implementation.usable() && self.action_space_fee(player, &s.id).is_ok())
            .filter(|s| {
                !Self::family_space(&s.id)
                    || self.can_grow_family(player, &s.id)
                    || (s.id == "p5_occupation_or_family_growth"
                        && (self.has_card_opportunity_at(player, &s.id)
                            || self.mail_unlocks_space(
                                player,
                                WorkerRef::Family { index: 0 },
                                &s.id,
                            )))
                    || self.marked_space_bake_available(player, &s.id)
            })
            .filter(|s| {
                !self.marked_empty_accumulation(player, s)
                    || self.marked_space_bake_available(player, &s.id)
            })
            .filter(|s| {
                !Self::farm_only_space(&s.id)
                    || self.has_farm_action(player, &s.id)
                    || self.mail_unlocks_space(player, WorkerRef::Family { index: 0 }, &s.id)
                    || self.marked_space_bake_available(player, &s.id)
            })
            .filter(|s| {
                !self.card_only_space(&s.id)
                    || self.has_card_opportunity_at(player, &s.id)
                    || self.mail_unlocks_space(player, WorkerRef::Family { index: 0 }, &s.id)
                    || self.marked_space_bake_available(player, &s.id)
            })
            .flat_map(|space| {
                available_workers
                    .iter()
                    .copied()
                    .filter(move |&worker| {
                        self.placement_permission_after_pair_origin(
                            player, worker, &space.id, first_turn,
                        )
                        .is_ok()
                            && (!Self::family_space(&space.id)
                                || self.can_grow_family_with_person(player, &space.id, worker)
                                || (space.id == "p5_occupation_or_family_growth"
                                    && (self.has_card_opportunity_at(player, &space.id)
                                        || self.mail_unlocks_space(player, worker, &space.id)))
                                || self.marked_space_bake_available(player, &space.id))
                            && (self.repeat_projection.is_some()
                                || self.golem_placement_is_legal(player, worker, &space.id))
                    })
                    .map(move |worker| match worker {
                        WorkerRef::Family { index } => Command::Place {
                            player,
                            worker: index,
                            space: space.id.clone(),
                        },
                        WorkerRef::ReedHut => Command::PlaceReedHut {
                            player,
                            space: space.id.clone(),
                        },
                        WorkerRef::Guest { index } => Command::PlaceGuest {
                            player,
                            guest: index,
                            space: space.id.clone(),
                        },
                    })
            })
            .collect()
    }

    fn normal_placement_actions(&self, player: usize) -> Vec<Command> {
        let placements = self.placement_actions(player);
        let mother_pairs = self.mother_pair_commands(player, &placements);
        placements
            .into_iter()
            .chain(mother_pairs)
            .chain(self.card_worker_placement_actions(player))
            .chain(self.skip_work_turn_choices(player))
            .chain(
                self.can_skip_oyster_turn(player)
                    .then_some(Command::SkipOysterTurn { player }),
            )
            .chain(self.raw_conversion_candidates(player))
            .chain(self.card_conversion_candidates(player))
            .chain(self.standalone_housing_candidates(player))
            .collect()
    }

    pub(crate) fn person_pair_placement_actions(&self) -> Vec<Command> {
        let Some((player, first)) = self.person_pair_origin() else {
            return vec![];
        };
        let first_turn = self
            .person_pair_first_turn()
            .expect("live first person turn");
        let mut placements: Vec<_> = self
            .placement_actions_after_pair_origin(player, Some(first_turn))
            .into_iter()
            .chain(self.card_worker_placement_actions(player))
            .filter(|command| {
                use cards::PersonPlacementDestination::{ActionSpace, Card};
                let (second, worker) = match command {
                    Command::Place { space, worker, .. } => {
                        (ActionSpace(space), WorkerRef::Family { index: *worker })
                    }
                    Command::PlaceGuest { space, guest, .. } => {
                        (ActionSpace(space), WorkerRef::Guest { index: *guest })
                    }
                    Command::PlaceReedHut { space, .. } => (ActionSpace(space), WorkerRef::ReedHut),
                    Command::PlacePersonOnCard { card, worker, .. } => (Card(*card), *worker),
                    _ => return false,
                };
                self.obedient_brother_source(player, worker, first_turn)
                    .map(board_layout::PersonPairSource::CardRule)
                    .or_else(|| self.person_pair_source(player, first, second))
                    .is_some()
            })
            .collect();
        placements.extend(self.mother_pair_commands(player, &placements));
        placements
    }

    fn place_person_pair(
        &mut self,
        player: usize,
        worker: WorkerRef,
        destination: cards::PersonPlacementDestination<'_>,
    ) -> Result<(), RuleError> {
        use cards::PersonPlacementDestination::{ActionSpace, Card};
        let command = match (destination, worker) {
            (ActionSpace(space), WorkerRef::Family { index }) => Command::Place {
                player,
                worker: index,
                space: space.into(),
            },
            (ActionSpace(space), WorkerRef::Guest { index }) => Command::PlaceGuest {
                player,
                guest: index,
                space: space.into(),
            },
            (ActionSpace(space), WorkerRef::ReedHut) => Command::PlaceReedHut {
                player,
                space: space.into(),
            },
            (Card(card), worker) => Command::PlacePersonOnCard {
                player,
                worker,
                card,
            },
        };
        if !self.person_pair_placement_actions().contains(&command) {
            return Err(RuleError::InvalidDecision(
                "illegal consecutive person placement".into(),
            ));
        }
        let (_, first) = self.person_pair_origin().expect("first person turn");
        let first_work_turn_event_id = self
            .person_pair_first_turn()
            .expect("live first person turn");
        let source = self
            .obedient_brother_source(player, worker, first_work_turn_event_id)
            .map(board_layout::PersonPairSource::CardRule)
            .or_else(|| self.person_pair_source(player, first, destination))
            .expect("legal person pair source");
        let checkpoint = self.undo.clone();
        let early_turn = self.early_work_turn_player() == Some(player);
        if self.state.pending.is_some() {
            self.advance()?;
        } else {
            self.advance_rounds()?;
        }
        let resume_player = if early_turn {
            self.state.round_starting_player
        } else {
            self.state
                .current_player
                .expect("second person is available")
        };
        self.state.current_player = Some(player);
        let completion = PendingCompletion::PersonPairSecond {
            resume_player,
            source,
            first_work_turn_event_id,
        };
        match destination {
            ActionSpace(space) => {
                self.begin_board_person_turn(player, worker, space, completion)?;
                self.queue_suffragette_pair_payment(source)?;
            }
            Card(card) => self.begin_card_person_turn(player, worker, card, completion)?,
        }
        self.undo = checkpoint;
        Ok(())
    }

    pub(crate) fn handoff_person_pair(&mut self, resume_player: usize) {
        self.state.current_player = self.next_early_work_turn_player().or_else(|| {
            (0..PLAYER_COUNT)
                .map(|offset| (resume_player + offset) % PLAYER_COUNT)
                .find(|&player| self.has_work_turn_opportunity(player))
        });
        if self.state.current_player.is_none() {
            self.state.phase = Phase::WorkPhaseComplete;
        } else {
            self.state.card_table.expire_occupation_lease(
                crate::occupation_sources::LeaseExpiry::WorkPhaseEnd {
                    event_id: self.state.round_context.work_id,
                },
            );
        }
    }

    /// A deterministic material-count baseline, not a trained/strong AI.
    pub fn recommend(&self) -> Option<Command> {
        let actions = self.legal_actions();
        if !self.state.lifecycle.is_empty() {
            return self.recommend_round_action(actions);
        }
        if self.state.pending.is_some() {
            return actions.into_iter().next();
        }
        if self.state.phase != Phase::Work || !self.state.lifecycle.is_empty() {
            return self.recommend_round_action(actions);
        }
        let optional_guest = actions
            .iter()
            .find(|c| matches!(c, Command::PassOptionalGuestTurn { .. }))
            .cloned();
        let mut best = None;
        let mut best_score = 0;
        for command in actions {
            let space = match &command {
                Command::Place { space, .. }
                | Command::PlaceGuest { space, .. }
                | Command::PlaceReedHut { space, .. } => space,
                _ => continue,
            };
            let action = self
                .state
                .spaces
                .iter()
                .find(|s| &s.id == space)
                .expect("legal action space");
            let score: u32 = action
                .accumulation
                .values()
                .chain(action.immediate.values())
                .sum();
            if best.is_none() || score > best_score {
                best = Some(command);
                best_score = score;
            }
        }
        best.or(optional_guest)
    }

    fn surviving_history(&self) -> Vec<&AcceptedCommand> {
        let mut history = Vec::new();
        for entry in &self.ledger {
            if matches!(entry.command, Command::Undo { .. }) {
                history.truncate(
                    entry
                        .history_cut_to
                        .expect("accepted undo records its internal branch start"),
                );
            } else {
                history.push(entry);
            }
        }
        history
    }

    pub(crate) fn surviving_history_len(&self) -> usize {
        self.surviving_history().len()
    }

    pub fn record(&self) -> GameRecord {
        let commands = self
            .surviving_history()
            .into_iter()
            .take_while(|entry| !self.pending_secret_bid(entry.decision.as_ref()))
            .filter_map(|entry| {
                entry.decision.clone().map(|command| RecordedDecision {
                    id: entry.id.clone(),
                    command,
                    source: entry.source,
                })
            })
            .collect();
        GameRecord {
            rules_revision: self.rules_revision.clone(),
            seed: self.seed,
            decks: self.decks.clone(),
            starting_player: self.initial_starting_player,
            commands,
        }
    }

    /// Validate an externally loaded administrative snapshot by deterministic
    /// reconstruction. This is an I/O boundary check, not a per-simulation-step
    /// routine. It also detects modified pending amounts, hidden deck, trace,
    /// checkpoint, replay results, and command-ID reuse.
    pub fn validate(&self) -> Result<(), RuleError> {
        let revision = RulesRevision::parse(self.rules_revision.as_deref())?;
        if revision != RulesRevision::CURRENT {
            for entry in &self.ledger {
                revision.check_recovery_command(&entry.command)?;
            }
        }
        for (player, actor) in self.state.players.iter().enumerate() {
            if actor
                .fruitcake_harvest
                .is_some_and(|r| !rounds::is_harvest_round(r))
            {
                return Err(RuleError::InvalidSnapshot(
                    "invalid Fruitcake harvest".into(),
                ));
            }
            self.validate_family_absences(player)?;
            self.validate_family_retirement(player, actor)?;
            self.validate_backyard_residence(player)?;
            self.validate_field_shelter_resident(player)?;
            if let Some(patch) = &actor.raspberries {
                patch.validate(self, player)?;
            }
            if let Some(patch) = &actor.islands_food {
                patch.validate(self, player)?;
            }
            if actor.farm.temporary_grain_fields().any(|(_, source)| {
                source.user() != player || !self.state.card_table.rule_source_live(source)
            }) {
                return Err(RuleError::InvalidSnapshot(
                    "temporary grain field differs from its active source".into(),
                ));
            }
            if actor
                .farm
                .detached_pasture_sources()
                .chain(actor.farm.stored_stable_sources())
                .any(|source| {
                    source.owner != player
                        || !self.state.card_table.successful_plays().any(|played| {
                            played.card == source.card
                                && played.owner == source.owner
                                && played.event_id == source.activation_event_id
                        })
                })
            {
                return Err(RuleError::InvalidSnapshot(
                    "farm piece source is absent from card history".into(),
                ));
            }
            if actor.farm.independent_field_plowing()
                != self
                    .state
                    .card_table
                    .owned(player)
                    .is_ok_and(|owned| owned.contains(&CardId::LandscapeDesign))
            {
                return Err(RuleError::InvalidSnapshot(
                    "field plowing rule differs from its improvement".into(),
                ));
            }
            if actor.farm.shared_wall_source()
                != self
                    .state
                    .card_table
                    .rule_source(player, CardId::SharedWall)
            {
                return Err(RuleError::InvalidSnapshot(
                    "farm boundary source differs from its active card".into(),
                ));
            }
        }

        if self.schema_version != 239 {
            return Err(RuleError::InvalidSnapshot(
                "unsupported schema version".into(),
            ));
        }
        let mut reconstructed =
            Self::with_decks(self.seed, self.initial_starting_player, self.decks.clone())
                .map_err(|e| RuleError::InvalidSnapshot(e.to_string()))?;
        reconstructed.rules_revision = self.rules_revision.clone();
        revision.check_reconstructed_state(&mut reconstructed)?;
        let mut ids = BTreeSet::new();
        for entry in &self.ledger {
            if entry.id.trim().is_empty() || !ids.insert(&entry.id) {
                return Err(RuleError::InvalidSnapshot(
                    "empty or duplicate command ID".into(),
                ));
            }
            reconstructed
                .restore_allocator_start(entry.allocator_start)
                .map_err(|error| RuleError::InvalidSnapshot(error.to_string()))?;
            let expected_cut = if matches!(entry.command, Command::Undo { .. }) {
                reconstructed.undo.as_ref().map(|c| c.history_len)
            } else {
                None
            };
            if entry.history_cut_to != expected_cut {
                return Err(RuleError::InvalidSnapshot(
                    "internal history truncation differs from undo checkpoint".into(),
                ));
            }
            let decision = reconstructed
                .record_decision(&entry.command)
                .map_err(|e| RuleError::InvalidSnapshot(format!("command {}: {e}", entry.id)))?;
            if entry.decision != decision {
                return Err(RuleError::InvalidSnapshot(format!(
                    "command {} recorded decision differs",
                    entry.id
                )));
            }
            let transition = reconstructed
                .execute(&entry.id, &entry.command, entry.source)
                .map_err(|e| RuleError::InvalidSnapshot(format!("command {}: {e}", entry.id)))?;
            revision.check_reconstructed_state(&mut reconstructed)?;
            if transition != entry.transition {
                return Err(RuleError::InvalidSnapshot(format!(
                    "command {} result differs",
                    entry.id
                )));
            }
            reconstructed.ledger.push(entry.clone());
        }
        if reconstructed != *self {
            return Err(RuleError::InvalidSnapshot(
                "snapshot differs from its accepted command history".into(),
            ));
        }
        Ok(())
    }
}

fn check_player(player: usize) -> Result<(), RuleError> {
    if player < PLAYER_COUNT {
        Ok(())
    } else {
        Err(RuleError::InvalidPlayer(player))
    }
}
fn goods(entries: &[(Good, u32)]) -> Inventory {
    entries.iter().copied().filter(|(_, n)| *n > 0).collect()
}
fn add_goods(to: &mut Inventory, from: &Inventory) {
    for (&good, &quantity) in from {
        *to.entry(good).or_default() += quantity;
    }
}

fn space(
    id: &str,
    name: &str,
    refill: &[(Good, u32)],
    immediate: &[(Good, u32)],
    implementation: ImplementationStatus,
) -> ActionSpace {
    ActionSpace {
        id: id.into(),
        name: name.into(),
        accumulation: goods(refill),
        refill: goods(refill),
        immediate: goods(immediate),
        source: action_spaces::ActionSpaceSource::Board,
        implementation,
    }
}
fn partial(branch: &str, other: &str) -> ImplementationStatus {
    ImplementationStatus::Partial {
        supported_branch: branch.into(),
        unsupported_branches: vec![other.into()],
    }
}
fn fixed_spaces() -> Vec<ActionSpace> {
    use Good::*;
    use ImplementationStatus::Supported;
    vec![
        space(
            "build_rooms_or_stables",
            "Build rooms or stables",
            &[],
            &[],
            Supported,
        ),
        space(
            "starting_player",
            "Take first turn",
            &[],
            &[],
            partial("starting_player_and_supported_minor", "remaining_handcards"),
        ),
        space("grain_seeds", "Get grain", &[], &[(Grain, 1)], Supported),
        space("plow_field", "Plow a field", &[], &[], Supported),
        space(
            "occupation",
            "Play an occupation",
            &[],
            &[],
            partial("supported_occupations", "remaining_occupations"),
        ),
        space("day_laborer", "Take food", &[], &[(Food, 2)], Supported),
        space("forest", "Gather wood", &[(Wood, 3)], &[], Supported),
        space("clay_pit", "Gather clay", &[(Clay, 1)], &[], Supported),
        space("reed_bank", "Gather reed", &[(Reed, 1)], &[], Supported),
        space("fishing", "Gather food", &[(Food, 1)], &[], Supported),
        space(
            "p5_reed_stone_wood",
            "Get reed, stone, and wood",
            &[(Reed, 1)],
            &[(Stone, 1), (Wood, 1)],
            Supported,
        ),
        space(
            "p5_take_animals",
            "Get livestock",
            &[],
            &[],
            ImplementationStatus::Supported,
        ),
        space(
            "p5_build_room_or_traveling_players",
            "Build a room or gather food",
            &[(Food, 1)],
            &[],
            Supported,
        ),
        space(
            "p5_occupation_or_family_growth",
            "Play an occupation or grow the household",
            &[],
            &[],
            partial(
                "supported_occupation_or_family_growth_from_round_5",
                "remaining_occupations",
            ),
        ),
        space(
            "p5_wood_4",
            "Gather wood (refill 4)",
            &[(Wood, 4)],
            &[],
            Supported,
        ),
        space(
            "p5_clay_3",
            "Gather clay (refill 3)",
            &[(Clay, 3)],
            &[],
            Supported,
        ),
    ]
}
fn round_space(id: &str) -> ActionSpace {
    match id {
        "sheep" => space(
            id,
            "Get sheep",
            &[(Good::Sheep, 1)],
            &[],
            ImplementationStatus::Supported,
        ),
        "fences" => space(
            id,
            "Build fencing",
            &[],
            &[],
            ImplementationStatus::Supported,
        ),
        "sow_and_bake" => space(
            id,
            "Plant crops or bake",
            &[],
            &[],
            ImplementationStatus::Supported,
        ),
        "major_or_minor" => space(
            id,
            "Play an improvement",
            &[],
            &[],
            partial("ten_majors_and_supported_minors", "remaining_minors"),
        ),
        "stone_1" | "stone_2" => space(
            id,
            "Gather stone",
            &[(Good::Stone, 1)],
            &[],
            ImplementationStatus::Supported,
        ),
        "vegetable" => space(
            id,
            "Get a vegetable",
            &[],
            &[(Good::Vegetable, 1)],
            ImplementationStatus::Supported,
        ),
        "wild_boar" => space(
            id,
            "Get boars",
            &[(Good::Boar, 1)],
            &[],
            ImplementationStatus::Supported,
        ),
        "cattle" => space(
            id,
            "Get cattle",
            &[(Good::Cattle, 1)],
            &[],
            ImplementationStatus::Supported,
        ),
        "family_growth_then_minor" => space(
            id,
            "Grow the household, then play a minor improvement",
            &[],
            &[],
            partial("family_growth_then_supported_minor", "remaining_minors"),
        ),
        "family_growth_without_room" => space(
            id,
            "Grow the household without a room",
            &[],
            &[],
            ImplementationStatus::Supported,
        ),
        "renovate_then_improvement" => space(
            id,
            "Renovate, then play an improvement",
            &[],
            &[],
            partial(
                "renovate_then_ten_majors_or_supported_minor",
                "remaining_minors",
            ),
        ),
        "renovate_then_fences" => space(
            id,
            "Renovate, then build fencing",
            &[],
            &[],
            ImplementationStatus::Supported,
        ),
        "plow_and_sow" => space(
            id,
            "Plow and plant",
            &[],
            &[],
            ImplementationStatus::Supported,
        ),
        _ => unreachable!("all round cards belong to the fixed fourteen-card deck"),
    }
}

#[cfg(test)]
pub(crate) fn schedule_round_space_for_test(game: &mut Game, space: &str) {
    let current = usize::from(game.state.round.saturating_sub(1));
    let Some(scheduled) = game.round_order.iter().position(|id| id == space) else {
        return;
    };
    if scheduled <= current {
        return;
    }

    let displaced = game.round_order[current].clone();
    assert!(game.space_occupants(&displaced).is_empty());
    game.round_order.swap(current, scheduled);
    game.state
        .spaces
        .retain(|candidate| candidate.id != displaced);
}

#[cfg(test)]
pub(crate) fn set_current_round_space_for_test(game: &mut Game, space: &str) {
    schedule_round_space_for_test(game, space);
    if !game
        .state
        .spaces
        .iter()
        .any(|candidate| candidate.id == space)
    {
        game.state.spaces.push(round_space(space));
    }
}

/// SplitMix64 and a stage-local Fisher–Yates shuffle. Rejection sampling avoids
/// modulo bias; all arithmetic and deck order are fixed for replay stability.
fn shuffled_round_order(seed: u64) -> Vec<String> {
    let stages: &[&[&str]] = &[
        &["sheep", "fences", "sow_and_bake", "major_or_minor"],
        &[
            "stone_1",
            "family_growth_then_minor",
            "renovate_then_improvement",
        ],
        &["vegetable", "wild_boar"],
        &["stone_2", "cattle"],
        &["plow_and_sow", "family_growth_without_room"],
        &["renovate_then_fences"],
    ];
    let mut state = seed;
    let mut order = Vec::new();
    for stage in stages {
        let mut cards = stage.to_vec();
        for i in (1..cards.len()).rev() {
            let bound = (i + 1) as u64;
            let threshold = bound.wrapping_neg() % bound;
            let value = loop {
                state = state.wrapping_add(0x9e3779b97f4a7c15);
                let mut z = state;
                z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
                z ^= z >> 31;
                if z >= threshold {
                    break z % bound;
                }
            };
            cards.swap(i, value as usize);
        }
        order.extend(cards.into_iter().map(str::to_owned));
    }
    order
}

#[cfg(test)]
mod transition_tests {
    use super::*;

    #[test]
    fn empty_ordinary_accumulation_hands_off_without_changing_starting_player() {
        let mut game = Game::new(17, 0).unwrap();
        game.state.current_player = Some(1);
        game.state
            .spaces
            .iter_mut()
            .find(|space| space.id == "forest")
            .unwrap()
            .accumulation
            .clear();

        game.place(1, WorkerRef::Family { index: 0 }, "forest")
            .unwrap();
        for _ in 0..10 {
            if game.state.pending.is_none() {
                break;
            }
            game.advance().unwrap();
        }

        assert!(game.state.pending.is_none());
        assert_eq!(game.state.starting_player, 0);
        assert_eq!(game.state.current_player, Some(2));
    }
}

#[cfg(test)]
mod i_chamberlain_tests;
#[cfg(test)]
mod k_animal_habitat_tests;

#[cfg(test)]
mod k_cattle_breeder_tests;

#[cfg(test)]
mod k_animal_trainer_tests;

#[cfg(test)]
mod k_veterinarian_tests;

#[cfg(test)]
mod k_reed_hut_tests;

#[cfg(test)]
mod k_sawhorse_tests;

#[cfg(test)]
mod k_traveling_salesman_tests;

#[cfg(test)]
mod k_work_movement_tests;

#[cfg(test)]
mod k_wood_carver_tests;

pub mod wood_carver;

#[cfg(test)]
mod k_fence_overseer_tests;

#[cfg(test)]
mod k_fence_overseer_chain_tests;

#[cfg(test)]
mod z_family_turn_tests;

#[cfg(test)]
mod z_score_tests;

#[cfg(test)]
mod z_village_beauty_tests;

#[cfg(test)]
mod z_mother_of_twins_tests;

#[cfg(test)]
mod z_giant_pumpkin_window_tests;

#[cfg(test)]
mod z_scarecrow_tests;

#[cfg(test)]
mod z_scarecrow_interaction_tests;

#[cfg(test)]
mod z_herald_tests;

#[cfg(test)]
mod z_herald_interaction_tests;

#[cfg(test)]
mod z_sower_tests;

#[cfg(test)]
mod z_sower_interaction_tests;

#[cfg(test)]
mod z_dance_instructor_interaction_tests;

#[cfg(test)]
mod z_mail_coach_tests;

#[cfg(test)]
mod o_emergency_housing_tests;

#[cfg(test)]
mod o_emergency_housing_interaction_tests;

#[cfg(test)]
mod z_mail_coach_interaction_tests;

#[cfg(test)]
mod z_final_acceptance_tests;

#[cfg(test)]
mod o_lovable_vagabond_tests;

#[cfg(test)]
mod o_lovable_vagabond_interaction_tests;

#[cfg(test)]
mod o_spielefest_interaction_tests;

#[cfg(test)]
mod o_child_prodigy_interaction_tests;
#[cfg(test)]
mod o_child_prodigy_tests;

#[cfg(test)]
mod o_environmentalist_tests;

#[cfg(test)]
mod o_environmentalist_interaction_tests;

#[cfg(test)]
mod o_animal_exchange_tests;

#[cfg(test)]
mod o_animal_exchange_interaction_tests;

#[cfg(test)]
mod o_compulsory_education_interaction_tests;
#[cfg(test)]
mod o_compulsory_education_tests;

#[cfg(test)]
mod o_farmers_ball_interaction_tests;
#[cfg(test)]
mod o_farmers_ball_tests;
#[cfg(test)]
mod o_neutrality_interaction_tests;
#[cfg(test)]
mod o_vineyard_interaction_tests;

#[cfg(test)]
mod o_opinion_leader_tests;

#[cfg(test)]
mod o_opinion_leader_interaction_tests;

#[cfg(test)]
mod o_opinion_leader_foreman_tests;

#[cfg(test)]
mod o_ski_instructor_tests;

#[cfg(test)]
mod o_ski_instructor_interaction_tests;

#[cfg(test)]
mod o_styrian_oak_tests;

#[cfg(test)]
mod o_styrian_oak_interaction_tests;

#[cfg(test)]
mod o_guest_worker_tests;

#[cfg(test)]
mod o_guest_worker_interaction_tests;

#[cfg(test)]
mod o_therapist_tests;

#[cfg(test)]
mod o_therapist_interaction_tests;

#[cfg(test)]
mod cz_family_food_tests;

mod cz_farm_markers;

#[cfg(test)]
mod cz_farm_markers_tests;

#[cfg(test)]
mod cz_golden_hands_tests;

#[cfg(test)]
mod cz_schoolhouse_tests;

#[cfg(test)]
mod cz_teacher_tests;
mod occupation_status;

#[cfg(test)]
mod cz_seeress_tests;

#[cfg(test)]
mod cz_jack_round_tests;

mod night_watch;
pub mod occupation_sources;
pub use occupation_sources::AbilityUseKey;
#[cfg(test)]
mod cz_snitch_tests;

#[cfg(test)]
mod cz_robber_tests;

pub mod governor;

#[cfg(test)]
mod cz_governor_tests;

#[cfg(test)]
mod cz_weekend_worker_tests;

#[cfg(test)]
mod cz_bagpiper_tests;

#[cfg(test)]
mod cz_family_extra_tests;

#[cfg(test)]
mod cz_chapel_tests;

#[cfg(test)]
mod cz_bureaucrat_tests;
#[cfg(test)]
mod cz_jack_permission_tests;

#[cfg(test)]
mod cz_hero_tests;

mod baking_powder;
#[cfg(test)]
mod beer_museum_tests;
mod bielefeld_cards;
#[cfg(test)]
mod cz_individual_feeding_tests;
mod home_zoo;
mod spielwiese;
mod spinning_mill;

#[cfg(test)]
mod cz_venus_tests;

#[cfg(test)]
mod cz_golem_tests;

#[cfg(test)]
mod cz_jack_tests;

#[cfg(test)]
mod cz_jack_newer_interaction_tests;

#[cfg(test)]
mod cz_jack_storage_tests;

#[cfg(test)]
mod cz_jack_timing_scope_tests;

#[cfg(test)]
mod cz_jack_harvest_tests;

#[cfg(test)]
mod g_action_grant_tests;
#[cfg(test)]
mod g_baking_tests;
#[cfg(test)]
mod g_crop_bonus_tests;
#[cfg(test)]
mod g_minor_grant_tests;
#[cfg(test)]
mod g_occupation_basics_tests;

#[cfg(test)]
mod g_auction_undo_tests;
#[cfg(test)]
mod g_auctioneer_tests;
#[cfg(test)]
mod g_birth_harvest_tests;
#[cfg(test)]
mod g_conversion_score_tests;
#[cfg(test)]
mod g_freeloader_tests;
#[cfg(test)]
mod g_glutton_tests;

#[cfg(test)]
mod g_occupied_space_tests;

#[cfg(test)]
mod g_fence_helper_tests;

#[cfg(test)]
mod g_holiday_present_tests;
#[cfg(test)]
mod g_improvement_grant_tests;
#[cfg(test)]
mod g_inventor_tests;
#[cfg(test)]
mod g_master_baker_apprentice_tests;
#[cfg(test)]
mod g_mathematician_tests;
#[cfg(test)]
mod g_pilgrim_tests;
#[cfg(test)]
mod g_pond_watchman_tests;
#[cfg(test)]
mod g_stonepiler_tests;
#[cfg(test)]
mod g_tree_house_tests;

#[cfg(test)]
mod g_fishing_resource_tests;

#[cfg(test)]
mod g_animal_farm_tests;
#[cfg(test)]
mod g_bartering_hut_tests;
#[cfg(test)]
mod g_hired_helpers_tests;
#[cfg(test)]
mod g_pelt_roof_tests;

#[cfg(test)]
mod g_baking_field_tests;
#[cfg(test)]
mod g_bountiful_harvest_tests;
#[cfg(test)]
mod g_crop_transfer_tests;
#[cfg(test)]
mod g_job_seeker_tests;
#[cfg(test)]
mod g_late_bloomer_tests;
#[cfg(test)]
mod g_miner_tests;
#[cfg(test)]
mod g_remodeling_tests;
#[cfg(test)]
mod g_tax_collector_tests;
#[cfg(test)]
mod g_vegetarian_tests;
#[cfg(test)]
mod g_winter_garden_tests;

#[cfg(test)]
mod g_scythe_tests;
mod miner;
mod tax_collector;

#[cfg(test)]
mod g_irrigation_tests;
#[cfg(test)]
mod g_late_sleeper_tests;
#[cfg(test)]
mod g_mooch_tests;
#[cfg(test)]
mod g_opportunist_tests;
#[cfg(test)]
mod g_shared_wall_tests;
