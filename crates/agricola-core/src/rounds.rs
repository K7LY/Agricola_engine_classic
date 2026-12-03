//! Round lifecycle operations are separate from work-turn traces. Each Advance
//! exposes one boundary or body, and feeding is an explicit player decision.
use super::*;
use crate::card_actions::card_error;
use crate::farm::FarmScore;
use crate::occupation_sources::RuleSource;
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FamilyGrowthOrigin {
    ActionSpace,
    CardEffect {
        source: CardId,
    },
    ImmediateAdult {
        source: RuleSource,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        worker: Option<usize>,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FamilyGrowthDestination {
    Supply,
    ReedHutResident,
    FieldShelter {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        backyard_corner: Option<farm::CellId>,
        reed_hut: bool,
    },
    CountryDoctor {
        reed_hut: bool,
    },
    Backyard {
        corner: farm::CellId,
        reed_hut: bool,
    },
}
impl FamilyGrowthDestination {
    pub(crate) fn uses_reed_hut(self) -> bool {
        matches!(
            self,
            Self::ReedHutResident
                | Self::CountryDoctor { reed_hut: true }
                | Self::FieldShelter { reed_hut: true, .. }
                | Self::Backyard { reed_hut: true, .. }
        )
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReedHutAdmissionFact {
    pub activation_event_id: u64,
    pub family_worker: usize,
    pub space_before: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilyGrowthFact {
    pub reed_hut_admission: Option<ReedHutAdmissionFact>,
    pub before_count: usize,
    pub after_count: usize,
    pub newborn_workers: Vec<usize>,
    pub origin: FamilyGrowthOrigin,
    pub requires_room: bool,
}
impl FamilyGrowthFact {
    pub fn offspring_workers(&self) -> impl Iterator<Item = usize> + '_ {
        let adults = match self.origin {
            FamilyGrowthOrigin::ImmediateAdult { worker, .. } => {
                let first = worker.unwrap_or(self.before_count);
                first..first.saturating_add(self.after_count.saturating_sub(self.before_count))
            }
            _ => 0..0,
        };
        self.newborn_workers
            .iter()
            .copied()
            .chain(adults)
            .filter(|worker| {
                !self
                    .reed_hut_admission
                    .as_ref()
                    .is_some_and(|admission| admission.family_worker == *worker)
            })
    }
    pub fn offspring_count(&self) -> u32 {
        self.offspring_workers().count() as u32
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LifecycleResult {
    WhiteBrazilianFlip {
        source: crate::occupation_sources::PhysicalRuleSource,
        cell: crate::farm::CellId,
        heads: bool,
    },
    LinenWeaverPassed {
        source: crate::occupation_sources::PhysicalRuleSource,
        recipient: usize,
    },
    FootmanDeferred {
        worker: WorkerRef,
        space: String,
    },
    FootmanResolved {
        worker: WorkerRef,
        space: String,
        begging: bool,
    },
    BackpackerStayed {
        worker: WorkerRef,
        space: String,
    },
    BackpackerResolved {
        worker: WorkerRef,
        space: String,
        begging: bool,
    },
    MovedToBothy {
        source: AbilityReceiptSource,
        person: WorkerIdentity,
    },
    CardPlayerReturn {
        source: RuleSource,
        good: Good,
    },
    AgrarianFoodPlaced {
        source: AbilityReceiptSource,
    },
    AgrarianFoodReceived {
        placement: u64,
        refund: bool,
    },
    UnicycleRoadBuilt {
        source: AbilityReceiptSource,
        road: crate::board_layout::RoadChoice,
    },
    MoveBadgerMarker {
        source: occupation_sources::PhysicalRuleSource,
        space: String,
    },
    RowedToFishing {
        source: AbilityReceiptSource,
        worker: WorkerRef,
        from: String,
    },
    TurkeyBreederSettlement {
        source: AbilityReceiptSource,
        wood: u32,
        begging: u32,
    },
    DisasterDues {
        source: crate::occupation_sources::PhysicalRuleSource,
        outcome: crate::year_of_disaster::DisasterPayment,
    },
    ContortionistDraw {
        source: AbilityReceiptSource,
        drawn: Inventory,
    },
    EastIndiaCompanyDraw {
        source: AbilityReceiptSource,
        good: Good,
    },
    PoorhouseDraw {
        source: AbilityReceiptSource,
        recipient: usize,
        random: bool,
    },
    BeggingLetterDeal {
        offer_count: usize,
    },
    CardPassedAfterUse {
        source: occupation_sources::PhysicalRuleSource,
        recipient: usize,
    },
    MailPurchase {
        lot: MailLot,
    },
    ReservedAdultAdmission {
        reservation_id: u64,
        worker: usize,
    },
    PawnImprovement {
        source: AbilityReceiptSource,
        card: CardId,
    },
    WoodWorkerFood {
        space: String,
        food: u32,
    },
    GroundPickaxeWood {
        space: String,
        wood: u32,
    },
    WoodWorkerTrade {
        space: String,
    },
    BackyardResidenceLost {
        source: crate::card_table::CardPlayHistory,
        worker: usize,
        returned_to_supply: bool,
    },
    MovedToTravelingPlayers {
        source: RuleSource,
        person: WorkerPlacement,
        from: String,
        to: String,
    },
    GoldenHelmetMarker {
        source: AbilityReceiptSource,
        space: String,
    },
    MinorDiscard {
        source: RuleSource,
        card: CardId,
    },
    MinorFoodDiscard {
        source: RuleSource,
        count: u32,
    },
    ArchivedHandCard {
        source: RuleSource,
    },
    ExchangedHandOccupation {
        source: RuleSource,
    },
    VegetableLoan {
        change: crate::vegetable_loans::VegetableLoanChange,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        food: Option<u32>,
    },
    VirtuousFenceTransfer {
        source: AbilityReceiptSource,
        change: crate::virtuous_hero::VirtuousFenceChange,
    },
    RoomMarkerPlacement {
        source: AbilityReceiptSource,
        room: crate::farm::CellId,
    },
    LateSleepDecision {
        source: RuleSource,
        sleep: bool,
    },
    MoochSelection {
        access: crate::mooch::MoochAccess,
    },
    IrrigationSeedTransfer {
        quote: crate::irrigation::IrrigationQuote,
        before: Box<Farm>,
        after: Box<Farm>,
        goods: Inventory,
    },
    IrrigationSow {
        quote: crate::irrigation::IrrigationQuote,
        before: Box<Farm>,
        after: Box<Farm>,
        sow: Box<crate::crop_fields::SowResult>,
        seeds: Inventory,
    },

    WinterRoomDiscard {
        source: crate::occupation_sources::RuleSource,
        before: Box<CardCropState>,
        after: Box<CardCropState>,
        goods: Inventory,
        to: GoodsSource,
    },
    Remodeling {
        source: crate::card_table::CardPlayHistory,
        choice: crate::remodeling::RemodelChoice,
        before: Box<Farm>,
        after: Box<Farm>,
    },
    CropWithdrawalChoice {
        cause: crate::crop_withdrawals::CropWithdrawalCause,
        player: usize,
        source: Option<CropStackRef>,
        amount: u32,
    },
    CropWithdrawal {
        cause: crate::crop_withdrawals::CropWithdrawalCause,
        player: usize,
        withdrawals: Vec<crate::crop_withdrawals::CropWithdrawalSelection>,
        goods: Inventory,
        before: Box<Farm>,
        after: Box<Farm>,
        before_card_crops: Box<CardCropState>,
        after_card_crops: Box<CardCropState>,
    },
    CropWithdrawalReceipt {
        cause: crate::crop_withdrawals::CropWithdrawalCause,
        player: usize,
        withdrawals: Vec<crate::crop_withdrawals::CropWithdrawalSelection>,
        goods: Inventory,
    },
    ImmediateAnimalPurchase {
        source: crate::card_table::CardPlayHistory,
        purchase: crate::immediate_animal_purchase::ImmediateAnimalPurchase,
    },
    TemporaryGuestCommitted {
        source: crate::occupation_sources::RuleSource,
        work_turn_event_id: u64,
    },
    FamilyGrowth {
        fact: FamilyGrowthFact,
        prior_work_trace_len: usize,
    },
    DeferredConversionFulfillment {
        output: crate::deferred_conversions::DeferredConversionOutput,
    },
    MajorFoodMarkers {
        source: crate::card_table::CardPlayHistory,
        improvements: Vec<CardId>,
    },
    TemporaryGuestCreated {
        source: crate::occupation_sources::RuleSource,
        worker: crate::WorkerIdentity,
        returned_animal: Option<Good>,
    },
    OptionalGuestTurnPassed {
        player: usize,
    },
    Auction {
        reservation_id: u64,
        bids: [u32; PLAYER_COUNT],
        winner: usize,
        owner: usize,
        goods: Inventory,
    },
    CardActionSpaceReceipt {
        claim: Option<crate::miner::MinerStoneClaim>,
        bundle_id: u64,
        source: AbilityReceiptSource,
        space: String,
        goods: Inventory,
    },
    OccupationLease {
        lease: crate::occupation_sources::OccupationLease,
        cost: Inventory,
    },
    GolemRefill {
        repeat: crate::golem::GolemRepeat,
        space: String,
        goods: Inventory,
    },
    HungerWallPayment {
        source: crate::action_spaces::CardActionSpaceRef,
        player: usize,
        person: WorkerIdentity,
    },
    StoredGoodChange {
        source: crate::card_table::CardPlayHistory,
        good: Good,
        amount: u32,
        change: crate::stored_goods::StoredGoodChange,
    },
    ChapelExchange {
        source: crate::action_spaces::CardActionSpaceRef,
        player: usize,
        stones: u8,
    },
    PlayingWorkerReturn {
        returned: crate::played_worker_returns::PlayedWorkerReturn,
    },
    DiscovererDeparture {
        traveler: crate::played_worker_returns::PlayedWorkerReturn,
        return_round: u8,
    },
    DiscovererArrival {
        source: crate::card_table::CardPlayHistory,
        worker: usize,
    },
    FamilyMemberRemoved {
        removed: crate::cypress::FamilyMemberRemoved,
    },
    JoyHouseLodging {
        lodging: crate::joy_house::JoyHouseLodging,
    },
    JoyHousePair {
        pair: crate::joy_house::JoyHousePair,
    },
    RevealedOccupations {
        owner: usize,
        cards: Vec<CardId>,
    },
    GovernorDraw {
        count: usize,
    },
    FieldMessengerCell {
        cell: crate::farm::CellId,
    },
    GovernorSelection {
        positions: Vec<u8>,
    },
    WorkTurnSkipped {
        source: RuleSource,
        good: Good,
    },
    DockerTurnSkipped {
        source: RuleSource,
    },
    WorkTurnSkipReceipt {
        bundle_id: u64,
        source: RuleSource,
        skip_event_id: u64,
        goods: Inventory,
    },
    OccupationReplacement {
        source: AbilityReceiptSource,
        original: CardId,
        selected: CardId,
        random: bool,
        cancelled_student_food: u32,
    },
    BoardActionLayout {
        source: crate::card_table::CardPlayHistory,
        green_actions: [String; 6],
    },
    HomoLudensSpace {
        source: crate::action_spaces::CardActionSpaceRef,
        space: String,
    },
    CardWorkerPlacement {
        source: crate::occupation_sources::RuleSource,
        person: WorkerIdentity,
        bonus_points: u32,
    },
    PriceMarkerReturn {
        source: AbilityReceiptSource,
        remaining_before: u8,
    },
    GrowthFoodTransfer {
        bundle_id: u64,
        source: AbilityReceiptSource,
        payer: usize,
        paid: u32,
        begging: u32,
        from: GoodsSource,
        goods: Inventory,
    },
    CardPoints {
        source: crate::card_table::CardPlayHistory,
        bonus_points: u32,
    },
    ActionSpaceClaim {
        claim: crate::action_space_claims::ActionSpaceClaim,
    },
    TableConversionDeclined {
        source: crate::action_spaces::CardActionSpaceRef,
    },
    TableConversion {
        source: crate::action_spaces::CardActionSpaceRef,
        input: Inventory,
        output: Inventory,
        bonus_points: u32,
    },
    AnimalReceiptPurchase {
        source: AbilityReceiptSource,
        purchase: crate::animal_purchases::AnimalReceiptPurchase,
    },
    AbilityPoints {
        source: AbilityReceiptSource,
        bonus_points: u32,
    },
    OysterEaterPoint {
        source: AbilityReceiptSource,
        bonus_points: u32,
        skip_owed: bool,
    },
    OysterEaterSkip {
        award_event_id: u64,
    },
    PlayerFoodForPoints {
        source: AbilityReceiptSource,
        trade: cards::FoodPointTrade,
    },
    VillageSchoolDiscount {
        source: AbilityReceiptSource,
        resource: Good,
    },
    DeferredActionReceipt {
        receipt: crate::mail_coach::DeferredActionReceipt,
        bundle_id: u64,
    },
    SelfBeforePaymentReceipt {
        source: crate::card_actions::SelfBeforePaymentSource,
        bundle_id: u64,
        goods: Inventory,
    },
    CardFarmMovement {
        source: AbilityReceiptSource,
        movement: FarmCardMovement,
        before: Box<Farm>,
        after: Box<Farm>,
    },
    DelayedGuestUse {
        guest: usize,
        use_guest: bool,
    },
    AnimalDraw {
        source: AbilityReceiptSource,
        drawn: [Good; 2],
        kept: Option<Good>,
    },
    RandomOccupation {
        player: usize,
        student_source: RuleSource,
        drawn: CardId,
    },
    OccupationHandRedraw {
        player: usize,
        discarded: usize,
        drawn: usize,
    },
    MinorHandRedraw {
        player: usize,
        card: CardId,
        activation_event_id: u64,
        discarded: Vec<CardId>,
        drawn: Vec<CardId>,
    },
    GeodeDraw {
        source: crate::card_table::CardPlayHistory,
        cards: Vec<CardId>,
    },
    PrivateRoundInspection {
        source: crate::occupation_sources::RuleSource,
        count: u8,
    },
    FutureRoundCards {
        schedule: Vec<crate::future_rounds::RoundCardSchedule>,
    },
    GrainTrade {
        source: AbilityReceiptSource,
        seller: usize,
        buyer: usize,
        grain: u32,
        food: u32,
    },
    NewbornAdoption {
        source: AbilityReceiptSource,
        workers: Vec<usize>,
        food_before: u32,
        food_after: u32,
    },
    CropPlacement {
        source: AbilityReceiptSource,
        stacks: Vec<CropStackRef>,
        amount: u32,
        before: Box<Farm>,
        after: Box<Farm>,
        before_card_crops: Box<CardCropState>,
        after_card_crops: Box<CardCropState>,
    },
    CardAnimals {
        source: AbilityReceiptSource,
        movement: CardAnimalMovement,
    },
    BeggingDiscard {
        source: AbilityReceiptSource,
        before: u32,
        after: u32,
    },
    BeggingReceipt {
        source: crate::card_table::CardPlayHistory,
        amount: u32,
    },
    CollectorBeggingReceipt {
        source: RuleSource,
    },
    BeggingRepayment {
        source: AbilityReceiptSource,
        origin: BeggingOrigin,
        food_paid: u32,
        before: u32,
        after: u32,
    },
    BakingMarkerPlacement {
        marker: crate::marked_baking::BakingActionMarker,
    },
    MarkedActionSelection {
        marker: crate::marked_baking::BakingActionMarker,
        choice: crate::marked_baking::MarkedActionChoice,
    },
    FenceMarkerPlacement {
        source_card: CardId,
        space: String,
    },
    MeetingPostContribution {
        card: CardId,
    },
    ImmediateCardChoice {
        source_card: CardId,
        option: ImmediateCardOption,
    },
    ImmediateCardReceipt {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stored_food: Option<cards::CardFoodPayment>,
        bundle_id: u64,
        card: CardId,
        activation_event_id: u64,
        from: GoodsSource,
        goods: Inventory,
    },
    AbilityReceipt {
        bundle_id: u64,
        source: AbilityReceiptSource,
        from: GoodsSource,
        goods: Inventory,
    },
    AbilityConversion {
        bonus_points: u32,
        source: AbilityReceiptSource,
        input: Inventory,
        output: Inventory,
        transfer_target: GoodsSource,
    },
    WineScheduled {
        reservation_id: u64,
        due: u8,
        vegetables: u32,
    },
    Baking {
        source: BakingSource,
        grain: u32,
        conversions: Vec<BakedConversion>,
    },
    Housing {
        before: Vec<crate::farm::AnimalPlacement>,
        after: Vec<crate::farm::AnimalPlacement>,
        released: Inventory,
    },
    HousedOffspring {
        available: Inventory,
    },
    Breeding {
        animal: Good,
        parents: u32,
        offspring: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        grasshopper_source: Option<crate::occupation_sources::PhysicalRuleSource>,
    },
    RamDiscarded {
        source: crate::occupation_sources::PhysicalRuleSource,
    },
    NurseryBirth {
        source: RuleSource,
        animal: Good,
        amount: u32,
    },
    AnimalReceipt {
        bundle_id: u64,
        goods: Inventory,
        from: GoodsSource,
        cause_event_id: u64,
    },
    Reveal {
        space: String,
    },
    HideRound {
        space: String,
    },
    StreetChansonnierPlacement {
        source: RuleSource,
        worker: WorkerRef,
        space: String,
    },
    FraudsterSettlement {
        source: RuleSource,
        forfeited: Inventory,
        begging: u32,
    },
    Replenishment {
        added: BTreeMap<String, Inventory>,
    },
    ActionSpaceGoodsDistribution {
        good: Good,
        from: String,
        destinations: Vec<String>,
        amount_each: u32,
    },
    ActionSpaceGoodsPlacement {
        goods: Inventory,
        space: String,
    },
    WorkerReturn {
        worker: WorkerRef,
        from: String,
        to: String,
    },
    CropHarvest {
        source: CropStackRef,
        source_player: usize,
        from: GoodsSource,
        before: Box<Farm>,
        after: Box<Farm>,
        before_card_crops: Box<CardCropState>,
        after_card_crops: Box<CardCropState>,
        goods: Inventory,
    },
    HarvestConversion {
        receipt: HarvestReceiptRef,
        source_card: CardId,
        input: Inventory,
        output: Inventory,
    },
    NightWatchExchange {
        source: crate::action_spaces::CardActionSpaceRef,
        bonus_points: u32,
    },
    SettledCardPlayConversion {
        source: crate::card_table::CardPlayHistory,
        input: Inventory,
        output: Inventory,
    },
    FarmFieldStockReceipt {
        from: GoodsSource,
        goods: Inventory,
    },
    FieldReceipt {
        from: GoodsSource,
        goods: Inventory,
        source_player: usize,
        source: CropStackRef,
        cause_event_id: u64,
    },
    CardReceipt {
        reservation_id: u64,
        bundle_id: u64,
        trigger_event_id: u64,
        source_card: CardId,
        cause_event_id: u64,
        from: GoodsSource,
        goods: Inventory,
    },
    CardConversionBatch {
        input: Inventory,
        output: Inventory,
        contributions: Vec<ConversionContribution>,
        transfer_target: GoodsSource,
    },
    StoredCropConversion {
        source: AbilityReceiptSource,
        quote: crate::crop_storage::StoredCropConversionQuote,
    },
    CardConversion {
        source: crate::mooch::ConversionSource,
        deferred_output: Inventory,
        bonus_points: u32,
        source_card: CardId,
        recipe_index: usize,
        opportunity_id: Option<u64>,
        input: Inventory,
        output: Inventory,
        transfer_target: GoodsSource,
    },
    Payment {
        goods: Inventory,
    },
    ActionFoodTransfers {
        payments: Vec<crate::action_food::ActionFoodPayment>,
    },
    PlayerTransfer {
        recipient: usize,
        goods: Inventory,
    },
    Feeding {
        required: u32,
        paid: u32,
        begging: u32,
    },
    Conversion {
        input: Inventory,
        output: Inventory,
        transfer_target: GoodsSource,
    },
    Scoring {
        outcome: GameOutcome,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LifecycleSubject {
    VirtuousFenceTransfer {
        source: AbilityReceiptSource,
    },
    AgrarianFoodReceipt {
        placement: u64,
        refund: bool,
    },
    PlantSupplyGrain {
        source: AbilityReceiptSource,
    },
    UnicycleRoad {
        source: AbilityReceiptSource,
        road: crate::board_layout::RoadChoice,
    },
    MarkedActionSpace {
        source: occupation_sources::PhysicalRuleSource,
        space: String,
    },
    FarmFieldStock {
        cell: crate::farm::CellId,
    },
    TravelingFoodFee {
        payer: usize,
        source: AbilityReceiptSource,
    },
    ContortionistDraw {
        source: RuleSource,
    },
    EastIndiaCompanyDraw {
        source: RuleSource,
    },
    PoorhouseDraw {
        source: RuleSource,
    },
    RenovationRemodel {
        source: AbilityReceiptSource,
        choice: crate::remodeling::RemodelChoice,
    },
    PawnImprovement {
        source: AbilityReceiptSource,
        card: CardId,
    },
    LivestockBreedingFee {
        source: RuleSource,
        animal: Good,
    },
    MinorDiscard {
        source: RuleSource,
        card: CardId,
    },
    MinorFoodDiscard {
        source: RuleSource,
    },
    HandArchive {
        source: RuleSource,
    },
    RoomMarkerPlacement {
        source: AbilityReceiptSource,
        room: crate::farm::CellId,
    },
    MoochChoice {
        source: RuleSource,
        other_player: usize,
    },
    WorkMovementPayment {
        source: crate::occupation_sources::RuleSource,
        action_event_id: u64,
    },
    PersonalStockReturn {
        source: crate::occupation_sources::RuleSource,
        goods: Inventory,
    },
    CropWithdrawal {
        cause: crate::crop_withdrawals::CropWithdrawalCause,
        player: usize,
        withdrawals: Vec<crate::crop_withdrawals::CropWithdrawalSelection>,
        goods: Inventory,
    },
    ImmediateAnimalPurchase {
        source: crate::card_table::CardPlayHistory,
        purchase: crate::immediate_animal_purchase::ImmediateAnimalPurchase,
    },
    MajorFoodMarkers {
        source: crate::card_table::CardPlayHistory,
        improvements: Vec<CardId>,
    },
    StoredGoodDeposit {
        source: crate::card_table::CardPlayHistory,
        good: Good,
        amount: u32,
        from: GoodsSource,
    },
    ImmediateCardPlayerPayment {
        source: crate::card_table::CardPlayHistory,
        recipient: usize,
        goods: Inventory,
    },
    EarlyHarvestBreeding {
        source: crate::occupation_sources::RuleSource,
    },
    WorkTurnSkipReceipt {
        bundle_id: u64,
        source: RuleSource,
        skip_event_id: u64,
        goods: Inventory,
    },
    GolemRefill {
        repeat: crate::golem::GolemRepeat,
        space: String,
    },
    StoredGoodPayment {
        source: crate::card_table::CardPlayHistory,
        good: Good,
        amount: u32,
        from: GoodsSource,
        to: GoodsSource,
    },
    CardStoragePayment {
        source: crate::action_spaces::CardActionSpaceRef,
        player: usize,
        goods: Inventory,
    },
    PlayingWorkerReturn {
        returned: crate::played_worker_returns::PlayedWorkerReturn,
    },
    FamilyMemberRemoved {
        removed: crate::cypress::FamilyMemberRemoved,
    },
    Governor {
        source: crate::card_table::CardPlayHistory,
    },
    CardWorkerPlacement {
        source: RuleSource,
        person: WorkerIdentity,
    },
    SuffragettePairPayment {
        source: RuleSource,
    },
    PriceMarkerReturn {
        source: AbilityReceiptSource,
        remaining_before: u8,
    },
    GrowthFoodFee {
        source: AbilityReceiptSource,
        payer: usize,
    },
    FamilyGrowthFoodToll {
        source: RuleSource,
        goods: Inventory,
    },
    PlacementFoodToll {
        source: RuleSource,
        goods: Inventory,
    },
    ActionSpaceClaim {
        source: AbilityReceiptSource,
        space: String,
    },
    TableConversion {
        source: crate::action_spaces::CardActionSpaceRef,
        input: Inventory,
        output: Inventory,
    },
    AnimalReceiptPurchase {
        source: AbilityReceiptSource,
        purchase: crate::animal_purchases::AnimalReceiptPurchase,
    },
    DeferredActionReceipt {
        receipt: crate::mail_coach::DeferredActionReceipt,
        bundle_id: u64,
    },
    SelfBeforePaymentReceipt {
        source: crate::card_actions::SelfBeforePaymentSource,
        bundle_id: u64,
        goods: Inventory,
    },
    CardFarmMovement {
        source: AbilityReceiptSource,
        movement: FarmCardMovement,
    },
    AnimalDraw {
        source: AbilityReceiptSource,
    },
    RandomOccupation {
        student_source: RuleSource,
    },
    OccupationHandRedraw {
        source: crate::occupation_sources::PhysicalRuleSource,
    },
    MinorHandRedraw {
        card: CardId,
        activation_event_id: u64,
        count: u8,
    },
    FutureRoundCards {
        source: crate::action_spaces::CardActionSpaceRef,
    },
    ActionPurchase {
        source: AbilityReceiptSource,
        purchase: crate::action_purchases::ActionGoodPurchase,
    },
    CropPlacement {
        source: AbilityReceiptSource,
        stacks: Vec<CropStackRef>,
        amount: u32,
    },
    ActionFoodDouble {
        contract: crate::action_food::ActionFoodDouble,
    },
    CardAnimals {
        source: AbilityReceiptSource,
        movement: CardAnimalMovement,
    },
    BeggingDiscard {
        source: AbilityReceiptSource,
        amount: u32,
    },
    ImmediateCardReceipt {
        bundle_id: u64,
        card: CardId,
        activation_event_id: u64,
        from: GoodsSource,
        goods: Inventory,
    },
    AbilityReceipt {
        bundle_id: u64,
        source: AbilityReceiptSource,
        from: GoodsSource,
        goods: Inventory,
    },
    AbilityPoints {
        source: AbilityReceiptSource,
        bonus_points: u32,
    },
    AbilityConversion {
        source: AbilityReceiptSource,
        input: Inventory,
        output: Inventory,
    },
    AnimalChoice {
        choice: crate::animal_actions::AnimalChoice,
    },
    Housing {
        plan: crate::livestock::HousingPlan,
    },
    AnimalBirth {
        animal: Good,
        parents: u32,
        offspring: u32,
    },
    AnimalReceipt {
        animal: Good,
        amount: u32,
        bundle_id: u64,
        cause_event_id: u64,
    },
    CardConversionBatch {
        selections: Vec<CardConversionSelection>,
    },
    StoredCropConversion {
        source: AbilityReceiptSource,
        quote: crate::crop_storage::StoredCropConversionQuote,
    },
    CardConversion {
        card: CardId,
        recipe_index: usize,
        units: u32,
        opportunity_id: Option<u64>,
    },
    CardReservation {
        id: u64,
        bundle_id: u64,
        trigger_event_id: u64,
        source_card: CardId,
        cause_event_id: u64,
        from: GoodsSource,
        goods: Inventory,
    },
    ReservationPayment {
        reservation_id: u64,
        source_card: CardId,
        goods: Inventory,
    },
    ActionSpaceGoodsDistribution {
        source_card: CardId,
        good: Good,
        from: String,
        destinations: Vec<String>,
        amount_each: u32,
    },
    ActionSpaceGoodsPlacement {
        source_card: CardId,
        goods: Inventory,
        space: String,
    },
    AbilityPayment {
        source: AbilityReceiptSource,
        goods: Inventory,
    },
    ActionSpaceFee {
        fee: crate::action_spaces::ActionSpaceFee,
    },
    Worker {
        worker: WorkerRef,
        from: String,
        to: String,
    },
    CropStack {
        source: CropStackRef,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleEvent {
    pub action_cause: Option<ActionUseCause>,
    pub operation: OperationRef,
    pub boundary: Option<Boundary>,
    pub round: u8,
    pub actor: Option<usize>,
    pub subject: Option<LifecycleSubject>,
    pub result: Option<LifecycleResult>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleObservation {
    pub operation: OperationRef,
    pub boundary: Option<Boundary>,
    pub actor: Option<usize>,
    pub subject: Option<LifecycleSubject>,
    pub requires_choice: bool,
    pub holding: Inventory,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedingObservation {
    pub player: usize,
    pub required: u32,
    pub available_food: u32,
    pub members: Vec<crate::individual_feeding::IndividualFeedingRequirement>,
    pub card_requirements: Vec<CardFeedingRequirement>,
    pub clay_options: Vec<crate::individual_feeding::ClayFeedingOption>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardFeedingRequirement {
    pub source: crate::occupation_sources::RuleSource,
    pub food: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerScore {
    pub player: usize,
    pub farm: FarmScore,
    pub family: i32,
    pub begging: i32,
    pub animals: i32,
    pub cards: i64,
    pub total: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameOutcome {
    pub scores: Vec<PlayerScore>,
    pub winners: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FenceMarkerChoiceObservation {
    pub player: usize,
    pub source_card: CardId,
    pub spaces: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImmediateCardChoiceObservation {
    pub player: usize,
    pub source_card: CardId,
    pub options: Vec<ImmediateCardOption>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub private_cards: Vec<CardId>,
}

/// A source activation consumes exactly one full-harvest operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HarvestSkipFact {
    player: usize,
    source_card: CardId,
    activation_event_id: u64,
    harvest_event_id: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub(crate) struct RoundContext {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    footman: Option<FootmanTurn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backpacker: Option<BackpackerStay>,
    pub(crate) late_sleep: Vec<crate::late_sleep::LateSleepDecision>,
    pub(crate) action_space_claim: Option<crate::action_space_claims::ActionSpaceClaim>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) comic_shop_visits: Vec<crate::action_spaces::ComicShopPass>,
    pub(crate) deferred_action_receipts: Vec<crate::mail_coach::DeferredActionReceipt>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) mother_pair_placements: Vec<crate::mother_of_two::MotherPairPlacement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) foie_gras_claims: Vec<crate::foie_gras::FoieGrasClaim>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) deferred_resource_loans: BTreeSet<u64>,
    pub(crate) early_work_turns: VecDeque<crate::early_work_turns::EarlyWorkTurn>,
    pub(crate) terminal_animal_receipts: BTreeMap<usize, Inventory>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) oyster_skip_awards: BTreeMap<usize, Vec<u64>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) grand_pensionary_marks: Vec<crate::action_spaces::GrandPensionaryMarks>,
    pub(crate) round_id: u64,
    pub(crate) work_id: u64,
    pub(crate) work_trace_start: usize,
    pub(crate) round_trace_start: usize,
    pub(crate) work_movements: crate::work_movements::WorkMovementPhase,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) detective_reveal: Option<crate::master_detective::DetectiveReveal>,
    harvest_holding: BTreeMap<usize, Inventory>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) potato_feeding_food: BTreeMap<usize, u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) crown_prince: Option<crate::crown_prince::CrownPrinceTour>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) cockaigne_work_skip: Option<crate::occupation_sources::RuleSource>,
    pub(crate) harvest_id: Option<u64>,
    harvest_skips: Vec<HarvestSkipFact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) joy_house_pair: Option<crate::joy_house::JoyHousePair>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) draisine_placements: Vec<crate::draisine::DraisinePlacement>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BackpackerStay {
    source: RuleSource,
    worker: WorkerRef,
    space: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FootmanTurn {
    source: RuleSource,
    worker: WorkerRef,
    space: String,
    turn: u64,
}
/// Scope belongs to a breeding opportunity, not a global round flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum BreedingScope {
    EarlyNormal {
        source: crate::occupation_sources::RuleSource,
    },
    Normal,
    SingleSpecies {
        animal: crate::farm::Animal,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PastureReceiptPlacement {
    pub animal: crate::farm::Animal,
    pub existing: u32,
    pub received: u32,
    pub destinations: Vec<crate::farm::CellId>,
    pub each: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum LifecycleEffect {
    Footman {
        source: AbilityReceiptSource,
        resume: bool,
    },
    ExpireFootman,
    HoldBackpacker {
        source: AbilityReceiptSource,
        worker: WorkerRef,
    },
    ResolveBackpacker {
        stay: BackpackerStay,
    },
    TradeAtMarketSquare {
        source: AbilityReceiptSource,
        player: usize,
        trade: crate::rule_actions::MarketTrade,
    },
    ExchangeReceivedGood {
        source: AbilityReceiptSource,
        origin: String,
        exchange: crate::rule_actions::ReceivedGoodExchange,
    },
    ServeHashWithFries {
        source: crate::card_table::CardPlayHistory,
    },
    PlaceAgrarianFood {
        source: AbilityReceiptSource,
    },
    ReceiveAgrarianFood {
        player: usize,
        placement: u64,
        refund: bool,
    },
    PlantSupplyGrain {
        source: AbilityReceiptSource,
    },
    BuildUnicycleRoad {
        source: AbilityReceiptSource,
        road: crate::board_layout::RoadChoice,
    },
    RevealNextRoundForOwner {
        source: AbilityReceiptSource,
    },
    MoveToBothy {
        source: AbilityReceiptSource,
        worker: WorkerRef,
    },
    RowToFishing {
        source: AbilityReceiptSource,
        worker: WorkerRef,
    },
    AwaitNightWatchExchange {
        player: usize,
        source: crate::action_spaces::CardActionSpaceRef,
        grain: u32,
    },
    HarvestTulipFood {
        player: usize,
        cell: crate::farm::CellId,
    },
    CollectTravelingFood {
        payer: usize,
        source: AbilityReceiptSource,
        bundle_id: u64,
    },
    DrawContortionistResources {
        source: AbilityReceiptSource,
    },
    EastIndiaCompanyDraw {
        source: AbilityReceiptSource,
    },
    PoorhouseDraw {
        source: AbilityReceiptSource,
    },
    BuyMail {
        player: usize,
        source: AbilityReceiptSource,
        lot: MailLot,
    },
    BuildRenovationRemodel {
        player: usize,
        source: AbilityReceiptSource,
        choice: crate::remodeling::RemodelChoice,
    },
    PawnImprovement {
        player: usize,
        source: AbilityReceiptSource,
        card: CardId,
    },
    TakeWoodWorkerFood {
        player: usize,
        space: String,
        food: u32,
    },
    TakeGroundPickaxeWood {
        player: usize,
        space: String,
    },
    MoveBadgerMarker {
        source: AbilityReceiptSource,
        space: String,
    },
    PlaceReservedVisitorFood {
        source: AbilityReceiptSource,
        space: String,
    },
    PlaceGoldenHelmetMarker {
        source: AbilityReceiptSource,
        space: String,
    },
    WoodWorkerTrade {
        player: usize,
        source: AbilityReceiptSource,
        space: String,
    },
    PayLivestockBreeding {
        player: usize,
        paid: crate::animal_actions::PaidOffspring,
    },
    PlaceRoomMarker {
        source: AbilityReceiptSource,
        room: crate::farm::CellId,
    },
    PlanLateSleepChoices,
    AwaitLateSleep {
        source: RuleSource,
    },
    SelectMoochPeer {
        source: AbilityReceiptSource,
        other_player: usize,
    },
    PlanEarlyHarvestBreeding,
    PlanAlmanacEarlyBreeding {
        source: crate::card_table::CardPlayHistory,
        breeding_event_id: u64,
    },
    GrowAdultFamily {
        player: usize,
        source: RuleSource,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        backyard_corner: Option<farm::CellId>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        field_shelter: bool,
    },
    TransferIrrigationSeeds {
        quote: crate::irrigation::IrrigationQuote,
    },
    SowIrrigation {
        quote: crate::irrigation::IrrigationQuote,
    },

    DiscardWinterRoom {
        source: crate::occupation_sources::RuleSource,
    },
    BeginForcedBake {
        player: usize,
        source: CropStackRef,
        grain: u32,
        receipt: OperationRef,
    },
    ConvertForcedGrain {
        player: usize,
        amount: u32,
        opportunity_id: u64,
    },
    AwaitCropWithdrawal {
        cause: crate::crop_withdrawals::CropWithdrawalCause,
        player: usize,
        sources: Vec<CropStackRef>,
        optional: bool,
        batch_id: u64,
    },
    CommitCropWithdrawals {
        cause: crate::crop_withdrawals::CropWithdrawalCause,
        player: usize,
        withdrawals: Vec<crate::crop_withdrawals::CropWithdrawalSelection>,
    },
    WithdrawCrop {
        cause: crate::crop_withdrawals::CropWithdrawalCause,
        player: usize,
        withdrawals: Vec<crate::crop_withdrawals::CropWithdrawalSelection>,
        goods: Inventory,
    },
    ReceiveWithdrawnCrop {
        cause: crate::crop_withdrawals::CropWithdrawalCause,
        player: usize,
        withdrawals: Vec<crate::crop_withdrawals::CropWithdrawalSelection>,
        goods: Inventory,
    },
    AwaitImmediateRemodel {
        source: crate::card_table::CardPlayHistory,
    },
    BuildImmediateRemodel {
        source: crate::card_table::CardPlayHistory,
        choice: crate::remodeling::RemodelChoice,
        extension: OperationRef,
    },
    AwaitImmediateAnimalPurchase {
        source: crate::card_table::CardPlayHistory,
    },
    PayImmediateAnimalPurchase {
        source: crate::card_table::CardPlayHistory,
        purchase: crate::immediate_animal_purchase::ImmediateAnimalPurchase,
    },
    DispatchDeferredConversionOutputs {
        owner: Option<usize>,
    },
    FulfillDeferredConversionOutput {
        output: crate::deferred_conversions::DeferredConversionOutput,
    },
    AwaitAuction {
        auction: crate::auctions::Auction,
    },
    MarkMajorFood {
        source: crate::card_table::CardPlayHistory,
        improvements: Vec<CardId>,
    },
    PayImmediateCardPlayer {
        source: crate::card_table::CardPlayHistory,
        recipient: usize,
        goods: Inventory,
    },
    ReceiveImmediateCardPlayer {
        source: crate::card_table::CardPlayHistory,
        recipient: usize,
        goods: Inventory,
        bundle_id: u64,
    },
    ReceiveActionSpaceGoods {
        claim: Option<crate::miner::MinerStoneClaim>,
        player: usize,
        bundle_id: u64,
        source: AbilityReceiptSource,
        space: String,
        goods: Inventory,
    },
    CompleteAuction {
        auction: crate::auctions::Auction,
    },
    PayAuction {
        reservation_id: u64,
        player: usize,
        goods: Inventory,
    },
    BeginGolemSecondAction {
        repeat: crate::golem::GolemRepeat,
        first: Box<Pending>,
    },
    RefillGolemAction {
        repeat: crate::golem::GolemRepeat,
        space: String,
    },
    HungerWallPayment {
        source: crate::action_spaces::CardActionSpaceRef,
        player: usize,
        person: WorkerIdentity,
    },
    ExchangeGiftSheep {
        source: crate::card_table::CardPlayHistory,
    },
    AwaitStoredGoodDeposit {
        source: crate::card_table::CardPlayHistory,
        maximum: u32,
    },
    ChangeStoredGood {
        source: crate::card_table::CardPlayHistory,
        good: Good,
        amount: u32,
        change: crate::stored_goods::StoredGoodChange,
    },
    WithdrawStoredGood {
        source: crate::card_table::CardPlayHistory,
        good: Good,
        amount: u32,
        bundle_id: u64,
    },
    PayWorkMovement {
        source: crate::occupation_sources::RuleSource,
        action_event_id: u64,
    },
    ReturnChoirBoyResource {
        player: usize,
        source: Option<RuleSource>,
        good: Good,
        amount: u32,
    },
    ReturnPersonalGood {
        player: usize,
        source: crate::occupation_sources::RuleSource,
        good: Good,
        amount: u32,
    },
    RestoreDecisionPlayer {
        player: Option<usize>,
    },
    ChapelExchange {
        player: usize,
        source: crate::action_spaces::CardActionSpaceRef,
        amount: u8,
    },
    ReturnPlayingWorker {
        returned: crate::played_worker_returns::PlayedWorkerReturn,
    },
    DrawFieldMessengerCell,
    FlipWhiteBrazilian {
        source: crate::occupation_sources::PhysicalRuleSource,
        cell: crate::farm::CellId,
    },
    OfferMatchmakerRetirement {
        source: crate::card_table::CardPlayHistory,
    },
    SendDiscovererWorker {
        traveler: crate::played_worker_returns::PlayedWorkerReturn,
    },
    ReturnDiscovererWorker {
        source: crate::card_table::CardPlayHistory,
        worker: usize,
    },
    RemovePlayingWorker {
        removed: crate::cypress::FamilyMemberRemoved,
    },
    LodgeInJoyHouse {
        lodging: crate::joy_house::JoyHouseLodging,
    },
    UseJoyHouseLowerSpace {
        pair: crate::joy_house::JoyHousePair,
    },
    DrawSpielwieseOccupations {
        player: usize,
        activation_event_id: u64,
    },
    DrawGovernorOccupations {
        player: usize,
        activation: u64,
        cards: Vec<CardId>,
    },
    AwaitGovernorSelection {
        player: usize,
        draw_event_id: u64,
    },
    KeepGovernorOccupations {
        player: usize,
        activation: u64,
        draw_event_id: u64,
        positions: Vec<u8>,
    },
    SkipWorkTurn {
        player: usize,
        source: RuleSource,
        good: Good,
    },
    PaySunriseCattle {
        player: usize,
        source: RuleSource,
        skip_event_id: u64,
    },
    ReceiveWorkTurnSkip {
        player: usize,
        bundle_id: u64,
        source: RuleSource,
        skip_event_id: u64,
        good: Good,
    },
    EndSkippedWorkTurn {
        player: usize,
    },
    HonorOysterSkip {
        player: usize,
        award_event_id: u64,
    },
    AwardAbilityPoints {
        source: AbilityReceiptSource,
        bonus_points: u32,
    },
    PayPlayerFoodForPoints {
        source: AbilityReceiptSource,
        trade: cards::FoodPointTrade,
    },
    AidFoodlessPlayer {
        source: AbilityReceiptSource,
        recipient: usize,
        reward: Good,
    },
    ExchangeNurseryReed {
        source: AbilityReceiptSource,
        payment: ReedNurseryPayment,
    },
    ArrangeBoardActions {
        source: crate::card_table::CardPlayHistory,
    },
    DrawHomoLudensSpace {
        source: crate::action_spaces::CardActionSpaceRef,
    },
    PaySuffragettePair {
        source: RuleSource,
        placement: u64,
    },
    PayCardWorkerFood {
        source: RuleSource,
        person: WorkerIdentity,
    },
    PlacePersonOnCard {
        source: RuleSource,
        person: WorkerIdentity,
        bonus_points: u32,
        pair_source: Option<crate::board_layout::PersonPairSource>,
    },
    EndCardWorkTurn {
        source: RuleSource,
        completion: PendingCompletion,
    },
    ReturnPriceMarker {
        player: usize,
        source: AbilityReceiptSource,
        remaining: u8,
    },
    CollectGrowthFood {
        player: usize,
        payer: usize,
        bundle_id: u64,
        source: AbilityReceiptSource,
    },
    AwardCardPoints {
        source: crate::card_table::CardPlayHistory,
        bonus_points: u32,
    },
    ClaimActionSpace {
        player: usize,
        source: AbilityReceiptSource,
        space: String,
    },
    AwaitTableConversion {
        offer: Box<crate::table_conversions::TableConversionObservation>,
    },
    CompleteTableConversion {
        offer: Box<crate::table_conversions::TableConversionObservation>,
    },
    OpenSettledAnimalReceiptPurchase {
        deferred: Box<crate::animal_purchases::DeferredAnimalReceiptPurchase>,
    },
    PayAnimalReceiptPurchase {
        buyer: usize,
        source: AbilityReceiptSource,
        purchase: crate::animal_purchases::AnimalReceiptPurchase,
    },
    ReceiveDeferredActionBundle {
        source: crate::mail_coach::DeferredActionBundleSource,
    },
    ReceiveSelfBeforePayment {
        source: crate::card_actions::SelfBeforePaymentSource,
        bundle_id: u64,
        goods: Inventory,
    },
    FarmCardMovement {
        player: usize,
        source: AbilityReceiptSource,
        movement: FarmCardMovement,
    },
    DrawAnimals {
        player: usize,
        source: AbilityReceiptSource,
    },
    DrawRandomOccupation {
        player: usize,
        action_event_id: u64,
        student_source: RuleSource,
        occupation_food_cost: u32,
        cost: CostChoice,
        candidates: Vec<CardId>,
    },
    RedrawOccupationHand {
        source: crate::occupation_sources::PhysicalRuleSource,
    },
    RedrawMinorHand {
        player: usize,
        card: CardId,
        activation_event_id: u64,
        candidates: Vec<CardId>,
    },
    InspectPrivateRounds {
        source: crate::occupation_sources::RuleSource,
    },
    AwaitPrivateRoundOrder {
        source: crate::occupation_sources::RuleSource,
    },
    AwaitBorrowedPrivateRoundOrder {
        order: crate::future_rounds::PrivateRoundOrder,
        resume_player: Option<usize>,
    },
    AwaitFutureRoundOrder {
        source: crate::action_spaces::CardActionSpaceRef,
    },
    RequestFutureRounds {
        source: crate::action_spaces::CardActionSpaceRef,
    },
    RevealFutureRounds {
        reveal: crate::future_rounds::FutureRoundReveal,
    },
    BeginOccupationReplacement {
        owner: usize,
        source: AbilityReceiptSource,
    },
    AwaitOccupationReplacement {
        player: usize,
        source: AbilityReceiptSource,
        original: CardId,
    },
    SelectOccupationReplacement {
        player: usize,
        source: AbilityReceiptSource,
        original: CardId,
        card: Option<CardId>,
    },
    AwaitGrainSale {
        sale: crate::grain_sales::GrainSale,
    },
    CompleteGrainSale {
        seller: usize,
        source: AbilityReceiptSource,
        buyer: Option<usize>,
    },
    TakeFirstWorkTurn {
        player: usize,
        recipient: usize,
        fee: u32,
        source: AbilityReceiptSource,
    },
    AdoptNewborns {
        player: usize,
        source: AbilityReceiptSource,
        workers: Vec<usize>,
    },
    PlaceCrops {
        player: usize,
        source: AbilityReceiptSource,
        stacks: Vec<CropStackRef>,
        amount: u32,
    },
    CardAnimals {
        player: usize,
        source: AbilityReceiptSource,
        movement: CardAnimalMovement,
    },
    DiscardBegging {
        player: usize,
        source: AbilityReceiptSource,
        amount: u32,
    },
    DiscardMinorForBuildingMaterial {
        player: usize,
        source: AbilityReceiptSource,
        choice: crate::rule_actions::MinorMaterialChoice,
    },
    DiscardMinorsForFood {
        player: usize,
        source: AbilityReceiptSource,
        choice: crate::rule_actions::MinorFoodDiscard,
    },
    ArchiveHandCard {
        player: usize,
        source: AbilityReceiptSource,
        position: usize,
    },
    ExchangeMinorForOccupation {
        player: usize,
        source: AbilityReceiptSource,
        minor: CardId,
    },
    ChangeVegetableLoan {
        player: usize,
        change: crate::vegetable_loans::VegetableLoanChange,
    },
    TransferVirtuousFence {
        source: AbilityReceiptSource,
        change: crate::virtuous_hero::VirtuousFenceChange,
    },
    VillageSchoolDiscount {
        player: usize,
        source: AbilityReceiptSource,
        resource: Good,
        position: usize,
    },
    ReceiveCollectorBegging {
        source: RuleSource,
    },
    ReceiveBegging {
        source: crate::card_table::CardPlayHistory,
        amount: u32,
    },
    ReceiveMonasticBegging {
        source: AbilityReceiptSource,
    },
    AwaitMonasticGuest {
        source: AbilityReceiptSource,
        frame_id: u64,
    },
    ReceiveActionAdvance {
        player: usize,
        bundle_id: u64,
        source: AbilityReceiptSource,
        cause: ActionUseCause,
    },
    SettleActionAdvance {
        player: usize,
        source: AbilityReceiptSource,
        pay_fee: bool,
    },
    BeginImmediateGrantedAction {
        player: usize,
        activation_event_id: u64,
        action: cards::GrantedAction,
        optional: bool,
    },
    AwaitBakingMarker {
        source: crate::occupation_sources::PhysicalRuleSource,
    },
    AwaitMarkedAction {
        player: usize,
        marker: crate::marked_baking::BakingActionMarker,
    },
    OfferMarkedActionBake {
        player: usize,
        marker: crate::marked_baking::BakingActionMarker,
    },
    AwaitFenceMarker {
        player: usize,
        source_card: CardId,
    },
    AwaitBeggingLetter {
        exchange: crate::begging_letter::BeggingLetterExchange,
    },
    DealBeggingLetter {
        exchange: crate::begging_letter::BeggingLetterExchange,
        keep: Option<usize>,
    },
    AwaitImmediateCardChoice {
        player: usize,
        source_card: CardId,
        activation_event_id: u64,
        options: Vec<ImmediateCardOption>,
    },
    ReceiveImmediateCard {
        player: usize,
        bundle_id: u64,
        card: CardId,
        activation_event_id: u64,
        goods: Inventory,
    },
    AwaitTiming {
        frame_id: u64,
    },
    AwaitDelayedGuest {
        player: usize,
        guest: usize,
    },
    CompleteTimingEffect {
        frame_id: u64,
        key: BoundaryKey,
    },
    ReceiveClaimedFood {
        player: usize,
        bundle_id: u64,
        source: AbilityReceiptSource,
        goods: Inventory,
    },
    HarvestFieldTransfer {
        player: usize,
        source_player: usize,
        source: CropStackRef,
        receive_id: u64,
    },
    ReceiveDivertedActionSpaceGoods {
        player: usize,
        actor: usize,
        space: String,
        bundle_id: u64,
        source: AbilityReceiptSource,
        goods: Inventory,
    },
    PayActionPurchase {
        buyer: usize,
        source: AbilityReceiptSource,
        purchase: crate::action_purchases::ActionGoodPurchase,
    },
    ReceiveAbility {
        from: GoodsSource,
        player: usize,
        bundle_id: u64,
        source: AbilityReceiptSource,
        goods: Inventory,
    },
    OfferPaidBake {
        source: AbilityReceiptSource,
        cost: Inventory,
    },
    AwaitBake {
        player: usize,
    },
    CompleteBake {
        player: usize,
    },
    PayAnimal {
        player: usize,
    },
    PayReservation {
        player: usize,
        reservation_id: u64,
        goods: Inventory,
    },
    AdmitReservedAdult {
        player: usize,
        reservation_id: u64,
    },
    BorrowOccupation {
        player: usize,
        source: AbilityReceiptSource,
        copied: crate::occupation_sources::PhysicalRuleSource,
        expiry: crate::occupation_sources::LeaseExpiry,
    },
    DeactivateOccupation {
        player: usize,
        bundle_id: u64,
        source: AbilityReceiptSource,
        card: CardId,
        activation: u64,
        goods: Inventory,
    },
    ReceiveResourceStock {
        player: usize,
        bundle_id: u64,
        source: AbilityReceiptSource,
        goods: Inventory,
        position: u32,
    },
    BuyActionGoods {
        player: usize,
        source: AbilityReceiptSource,
        cost: Inventory,
        goods: Inventory,
    },
    SettleTurkeyBreeder {
        source: AbilityReceiptSource,
    },
    ResolveDisasterDues {
        source: crate::occupation_sources::PhysicalRuleSource,
        payer: usize,
    },
    PayAbility {
        player: usize,
        source: AbilityReceiptSource,
        goods: Inventory,
    },
    TransferSharedConversionFee {
        player: usize,
        owner: usize,
        source: AbilityReceiptSource,
        conversion_event_id: u64,
        goods: Inventory,
    },
    TransferActionFoodFees {
        payer: usize,
        contract: crate::action_food::ActionFoodDouble,
    },
    PrepareActionSpaceFee {
        action_event_id: u64,
    },
    TransferActionSpaceFee {
        payer: usize,
        fee: crate::action_spaces::ActionSpaceFee,
    },
    AwaitHousing {
        player: usize,
        placement: Option<PastureReceiptPlacement>,
    },
    ApplyHousing {
        player: usize,
        plan: crate::livestock::HousingPlan,
    },
    AwaitBreeding {
        player: usize,
        scope: BreedingScope,
    },
    SettleOffspring {
        player: usize,
        previous_stock: Inventory,
    },
    Breed {
        animal: Good,
        parents: u32,
        offspring: u32,
    },
    StoreNurseryBirth {
        source: RuleSource,
        animal: Good,
        amount: u32,
    },
    ReceiveBirth {
        player: usize,
        animal: Good,
        amount: u32,
        bundle_id: u64,
    },
    None,
    ReturnWorker {
        player: usize,
        worker: WorkerRef,
    },
    RevealDetectiveRound {
        source: crate::action_spaces::CardActionSpaceRef,
    },
    HideDetectiveRound,
    PlaceStreetChansonnierPerson {
        source: AbilityReceiptSource,
        worker: WorkerRef,
    },
    SettleFraudsterMaterials {
        source: RuleSource,
    },
    HarvestOneField {
        source: AbilityReceiptSource,
        crop: CropStackRef,
    },
    HarvestCrop {
        player: usize,
        source: CropStackRef,
        receive_id: u64,
    },
    CashCropHarvest {
        player: usize,
        source: CropStackRef,
    },
    AwaitHarvestUse {
        player: usize,
        receipt: HarvestReceiptRef,
        receive_id: u64,
    },
    AwaitPartialHarvestConversion {
        player: usize,
    },
    ConvertHarvest {
        player: usize,
        receipt: HarvestReceiptRef,
        receive_id: u64,
    },
    ReceiveHarvest {
        player: usize,
    },
    AwaitFeed {
        player: usize,
    },
    DiscardUnfedRam {
        source: crate::occupation_sources::PhysicalRuleSource,
    },
    PayFeed {
        player: usize,
        food: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        potato_food: Option<std::num::NonZeroU32>,
    },
    Feed {
        player: usize,
        food: u32,
        required: u32,
        clay: Option<(crate::action_spaces::CardActionSpaceRef, WorkerIdentity)>,
    },
    ConvertRaw {
        player: usize,
        good: Good,
        amount: u32,
    },
    ReceiveCardReservation {
        id: u64,
        bundle_id: u64,
    },
    ConvertCardBatch {
        player: usize,
        prepared: Vec<crate::conversion_batches::PreparedCardConversion>,
    },
    ConvertStoredCrop {
        player: usize,
        source: AbilityReceiptSource,
        quote: crate::crop_storage::StoredCropConversionQuote,
    },
    ConvertCard {
        source: crate::mooch::ConversionSource,
        player: usize,
        recipe_index: usize,
        units: u32,
        target: cards::Target,
        opportunity_id: Option<u64>,
    },
    ConvertAbility {
        bonus_points: u32,
        player: usize,
        source: AbilityReceiptSource,
        input: Inventory,
        output: Inventory,
    },
    ScheduleWine {
        player: usize,
        source: AbilityReceiptSource,
        due: u8,
    },
    MatureWine {
        player: usize,
        source: AbilityReceiptSource,
        bonus_points: u32,
    },
    DistributeActionSpaceGoods {
        good: Good,
        from: String,
        destinations: Vec<String>,
        amount_each: u32,
    },
    PlaceReturneeGrain {
        marker: crate::returnee::ReturneeGrain,
        action_event_id: u64,
    },
    PlaceFlemishFood {
        source: AbilityReceiptSource,
        space: String,
    },
    PlaceGoodsOnActionSpace {
        goods: Inventory,
        space: String,
    },
    EndRound,
    PrepareNextRound,
    PassLinenWeaver,
    RevealRound,
    Replenish,
    StartWork,
    Score,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LifecycleStep {
    pub(crate) phase: Phase,
    pub(crate) event: LifecycleEvent,
    pub(crate) effect: LifecycleEffect,
}
impl LifecycleStep {
    pub(crate) fn new(
        phase: Phase,
        round: u8,
        operation: &OperationRef,
        boundary: Option<Boundary>,
        actor: Option<usize>,
        effect: LifecycleEffect,
    ) -> Self {
        Self {
            phase,
            event: LifecycleEvent {
                action_cause: None,
                operation: operation.clone(),
                boundary,
                round,
                actor,
                subject: None,
                result: None,
            },
            effect,
        }
    }
}

impl Game {
    fn sailboat_purchase_terms(
        &self,
        player: usize,
        source: &AbilityReceiptSource,
    ) -> Option<(Inventory, Inventory)> {
        if !self.harvest_field_purchase_active(player, source, Boundary::Start) {
            return None;
        }
        let stock = self.stored_materials(source.source)?;
        let index = usize::from(source.key.ability_index()?);
        let cards::AbilityEffect::BuySailboatStack { stack } = cards::card(source.card())
            .ok()?
            .abilities
            .get(index)?
            .effect
        else {
            return None;
        };
        cards::sailboat_stack_terms(stock, stack)
    }

    fn animal_breeder_purchase_terms(
        &self,
        player: usize,
        source: &AbilityReceiptSource,
    ) -> Result<(Inventory, Inventory), RuleError> {
        let invalid =
            || RuleError::InvalidDecision("animal breeder purchase lost its printed terms".into());
        if source.card() != CardId::AnimalBreeder || !self.ability_payment_active(player, source) {
            return Err(invalid());
        }
        let Some(ability_index) = source.key.ability_index() else {
            return Err(invalid());
        };
        if !source.key_matches_source() {
            return Err(invalid());
        }
        let definition = cards::card(source.card()).map_err(|_| invalid())?;
        let Some(cards::Ability {
            effect: cards::AbilityEffect::PayThenReceive { cost, gains },
            ..
        }) = definition.abilities.get(usize::from(ability_index))
        else {
            return Err(invalid());
        };
        let mut goods = Inventory::new();
        for gain in gains {
            let cards::Quantity::Fixed { amount } = gain.quantity else {
                return Err(invalid());
            };
            goods.insert(gain.good, amount);
        }
        Ok((cost.clone(), goods))
    }

    fn selected_animal_purchase_cost(
        &self,
        player: usize,
        source: &AbilityReceiptSource,
        animals: &Inventory,
    ) -> Result<Inventory, RuleError> {
        if source.card() == CardId::AnimalBuyer {
            if !self.harvest_field_purchase_active(player, source, Boundary::End) {
                return Err(RuleError::InvalidDecision(
                    "animal purchase requires the owner's field phase".into(),
                ));
            }
            return Ok(goods(&[(
                Good::Food,
                crate::animal_purchases::harvest_price(animals)?,
            )]));
        }
        let budget = self
            .animal_trainer_purchase_budget(player, source)
            .ok_or_else(|| {
                RuleError::InvalidDecision("animal trainer purchase lost its physical take".into())
            })?;
        let price = crate::animal_purchases::price(animals, budget)?;
        Ok(goods(&[(Good::Food, price)]))
    }

    fn selected_purchase_animals(
        &self,
        player: usize,
        source: &AbilityReceiptSource,
    ) -> Option<&Inventory> {
        let mut receipts = self.state.lifecycle.iter().filter_map(|step| {
            let LifecycleEffect::ReceiveAbility {
                player: recipient,
                source: receipt_source,
                bundle_id,
                goods,
                from: GoodsSource::GeneralStock,
            } = &step.effect
            else {
                return None;
            };
            (*recipient == player && receipt_source == source).then_some((step, bundle_id, goods))
        });
        let (receipt, bundle_id, animals) = receipts.next()?;
        if receipts.next().is_some()
            || receipt.event.boundary.is_some()
            || receipt.event.actor != Some(player)
            || receipt.event.operation.target != "goods-receive"
            || receipt.event.operation.parent_event_id != Some(source.trigger_event_id)
            || !self.state.lifecycle.iter().any(|step| {
                step.event.operation == receipt.event.operation
                    && step.event.boundary == Some(Boundary::Before)
                    && step.event.actor == Some(player)
                    && step.event.subject == receipt.event.subject
            })
            || !matches!(
                &receipt.event.subject,
                Some(LifecycleSubject::AbilityReceipt {
                    bundle_id: expected_bundle,
                    source: expected_source,
                    from: GoodsSource::GeneralStock,
                    goods: expected_animals,
                }) if expected_bundle == bundle_id && expected_source == source && expected_animals == animals
            )
        {
            return None;
        }
        Some(animals)
    }

    fn ability_purchase_payment_unconsumed(
        &self,
        player: usize,
        source: &AbilityReceiptSource,
        cost: &Inventory,
    ) -> bool {
        let Some(payment) = self.state.lifecycle_trace.iter().rposition(|event| {
            event.boundary.is_none()
                && event.actor == Some(player)
                && event.operation.target == "goods-pay"
                && event.operation.parent_event_id == Some(source.trigger_event_id)
                && matches!(
                    &event.subject,
                    Some(LifecycleSubject::AbilityPayment { source: paid_source, goods })
                        if paid_source == source && goods == cost
                )
                && matches!(
                    &event.result,
                    Some(LifecycleResult::Payment { goods }) if goods == cost
                )
        }) else {
            return false;
        };
        !self.state.lifecycle_trace[payment + 1..]
            .iter()
            .any(|event| {
                event.boundary.is_none()
                    && event.actor == Some(player)
                    && matches!(
                        &event.result,
                        Some(LifecycleResult::AbilityReceipt { source: received_source, .. })
                            if received_source == source
                    )
            })
    }

    pub(crate) fn operation(
        &mut self,
        target: &str,
        parent: Option<u64>,
    ) -> Result<OperationRef, RuleError> {
        Ok(OperationRef {
            event_id: self.allocate_id()?,
            parent_event_id: parent,
            target: target.into(),
        })
    }
    pub(crate) fn begin_attempt(&mut self, actor: usize) {
        self.undo = Some(UndoCheckpoint {
            actor,
            history_len: self.surviving_history_len(),
            round_order_before: None,
            state: self.state.clone(),
        });
    }
    pub(crate) fn begin_conversion_attempt(&mut self, player: usize) {
        self.close_foreign_timing_checkpoint(player);
        let standalone = self.housing_observation().is_none()
            && self.baking_observation().is_none()
            && self.timing_observation().is_none()
            && self.state.pending.is_none();
        // A timing owner can first act by converting goods. Keep an existing
        // same-owner attempt; a foreign decision's checkpoint stays closed.
        let first_timing_conversion = (self.timing_observation().is_some()
            || self.table_conversion_observation().is_some()
            || self.card_food_funding_player() == Some(player))
            && self.undo.is_none();
        let preserves_extra_field_attempt = self.has_in_flight_extra_field_harvest(player)
            && self
                .undo
                .as_ref()
                .is_some_and(|checkpoint| checkpoint.actor == player);
        if (standalone || first_timing_conversion) && !preserves_extra_field_attempt {
            self.begin_attempt(player);
        }
    }
    pub(crate) fn initialize_first_round(&mut self) -> Result<(), RuleError> {
        let round = self.operation("round", None)?;
        let start = self.operation("round-start-phase", Some(round.event_id))?;
        let refill = self.operation("replenish-phase", Some(round.event_id))?;
        let work = self.operation("work-phase", Some(round.event_id))?;
        self.state.round_context.round_id = round.event_id;
        self.state.round_context.work_id = work.event_id;
        for (operation, boundary, result) in [
            (round.clone(), Some(Boundary::Before), None),
            (round, Some(Boundary::Start), None),
            (start.clone(), Some(Boundary::Before), None),
            (start.clone(), Some(Boundary::Start), None),
            (
                start.clone(),
                None,
                Some(LifecycleResult::Reveal {
                    space: self.round_order[0].clone(),
                }),
            ),
            (start, Some(Boundary::End), None),
            (refill.clone(), Some(Boundary::Start), None),
            (
                refill.clone(),
                None,
                Some(LifecycleResult::Replenishment {
                    added: self
                        .state
                        .spaces
                        .iter()
                        .filter(|s| !s.refill.is_empty())
                        .map(|s| (s.id.clone(), s.refill.clone()))
                        .collect(),
                }),
            ),
            (refill, Some(Boundary::End), None),
            (work, Some(Boundary::Start), None),
        ] {
            self.state.lifecycle_trace.push(LifecycleEvent {
                action_cause: None,
                operation,
                boundary,
                round: 1,
                actor: None,
                subject: None,
                result,
            });
        }
        // Round 1 is constructed with its work phase already started, rather
        // than entering through `LifecycleEffect::StartWork` like later rounds.
        // Capture the same boundary facts here so the first work-phase end has
        // a complete and replay-stable snapshot.
        self.capture_work_phase_start();
        Ok(())
    }
    pub(crate) fn has_unplaced_worker(&self, player: usize) -> bool {
        self.has_committed_temporary_guest(player)
            || self.state.players[player]
                .people()
                .into_iter()
                .any(|worker| {
                    self.person_availability(player, worker)
                        .is_ok_and(|availability| availability.is_available())
                })
    }
    pub(crate) fn family_space(space: &str) -> bool {
        matches!(
            space,
            "family_growth_then_minor"
                | "family_growth_without_room"
                | "p5_occupation_or_family_growth"
        )
    }
    fn next_growth_without_room_source(
        &self,
        player: usize,
    ) -> Option<crate::occupation_sources::RuleSource> {
        self.state
            .card_table
            .rule_source(player, CardId::MemberOfCooperative)
            .filter(|source| self.source_uses(source.use_key()) == 1)
            .or_else(|| self.farm_steward_growth_source(player))
    }
    fn farm_steward_growth_source(
        &self,
        player: usize,
    ) -> Option<crate::occupation_sources::RuleSource> {
        if self.state.players[player].farm.material() == crate::farm::HouseMaterial::Wood {
            return None;
        }
        self.state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .iter()
            .find_map(|&card| {
                let definition = cards::card(card).expect("supported rule source");
                if !definition
                    .modifiers
                    .contains(&cards::Modifier::NextFamilyGrowthWithoutRoom)
                {
                    return None;
                }
                let source = self.state.card_table.rule_source(player, card)?;
                (self.source_uses(source.use_key()) == 0).then_some(source)
            })
    }
    pub(crate) fn family_growth_capacity(&self, player: usize, requires_room: bool) -> u32 {
        let actor = &self.state.players[player];
        let supply = 5usize
            .saturating_sub(actor.used_family_pieces() + self.reserved_family_pieces(player))
            as u32;
        if !requires_room {
            return supply;
        }
        let rooms = self.vacant_rooms_for_growth(player);
        supply.min(rooms + u32::from(self.next_growth_without_room_source(player).is_some()))
    }
    fn reserved_family_pieces(&self, player: usize) -> usize {
        self.state
            .card_table
            .reservations()
            .filter(|reservation| {
                reservation.owner == player
                    && reservation.status == card_table::ReservationStatus::Pending
                    && reservation.reserves_family()
            })
            .count()
    }
    pub(crate) fn free_family_pieces(&self, player: usize) -> u32 {
        let actor = &self.state.players[player];
        5usize.saturating_sub(
            actor.used_family_pieces()
                + usize::from(actor.reed_hut_resident.is_some())
                + self.reserved_family_pieces(player),
        ) as u32
    }

    fn due_family_reservation(&self, player: usize, id: Option<u64>) -> Option<u64> {
        self.state
            .card_table
            .reservations()
            .find(|reservation| {
                reservation.owner == player
                    && reservation.round == self.state.round
                    && reservation.status == card_table::ReservationStatus::Pending
                    && reservation.source == CardId::FamilyPlanner
                    && id.is_none_or(|id| reservation.id == id)
            })
            .map(|reservation| reservation.id)
    }

    pub(crate) fn can_claim_reserved_family(&self, player: usize) -> bool {
        self.due_family_reservation(player, None).is_some()
            && !self
                .growth_destinations_with_room_quota(
                    player,
                    None,
                    cards::FamilyGrowthRoomRule::Ordinary,
                    1,
                    1,
                    true,
                )
                .is_empty()
    }

    fn pending_family_reservation(&self, pending: &Pending) -> Option<u64> {
        let PendingCompletion::TimingEffect {
            key: abilities::BoundaryKey::Reservation { id },
            ..
        } = pending.completion
        else {
            return None;
        };
        self.due_family_reservation(pending.player, Some(id))
    }
    pub(crate) fn acting_worker_for_pending(
        &self,
        player: usize,
        pending: &Pending,
    ) -> Option<WorkerRef> {
        let cause = pending
            .action_cause()
            .filter(|cause| cause.player == player)?;
        let root = pending.worker_action()?;
        (root.player == player
            && root.action_cause() == Some(cause)
            && root.action_event_id == cause.action_event_id
            && root.work_turn_event_id == cause.work_turn_event_id
            && pending.work_turn_event_id == cause.work_turn_event_id
            && (self.state.players[player]
                .person_location(root.worker)
                .and_then(|location| location.as_deref())
                == Some(root.space.as_str())
                || self
                    .draisine_occupants(&root.space)
                    .any(|person| person.player == player && person.worker == root.worker)))
        .then_some(root.worker)
    }

    fn current_growth_actor(
        &self,
        player: usize,
        action_cause: Option<ActionUseCause>,
    ) -> Option<WorkerRef> {
        let action_cause = action_cause?;
        self.state
            .pending
            .as_ref()
            .filter(|pending| pending.action_cause() == Some(action_cause))
            .and_then(|pending| self.acting_worker_for_pending(player, pending))
    }
    pub(crate) fn growth_destinations_with_room_quota(
        &self,
        player: usize,
        person: Option<WorkerRef>,
        room_rule: cards::FamilyGrowthRoomRule,
        room_quota: u32,
        count: u32,
        reserved: bool,
    ) -> Vec<FamilyGrowthDestination> {
        let actor = &self.state.players[player];
        let unused = self.free_family_pieces(player) + u32::from(reserved);
        let supply = u32::from(reserved)
            + 5usize
                .saturating_sub(actor.used_family_pieces() + self.reserved_family_pieces(player))
                as u32;
        let rooms = self.vacant_rooms_for_growth(player);
        let room_capacity = match room_rule {
            cards::FamilyGrowthRoomRule::WithoutRoom => supply,
            cards::FamilyGrowthRoomRule::Ordinary => {
                rooms + u32::from(self.next_growth_without_room_source(player).is_some())
            }
            cards::FamilyGrowthRoomRule::VacantRoomsOnly => rooms,
        };
        if count == 0 || count > supply || room_quota > room_capacity {
            return vec![];
        }
        let supply_available = count <= unused;
        let reed_hut_available = matches!(person, Some(WorkerRef::Family { index })
            if actor.family_present(index) && !actor.newborns.contains(&index))
            && self.reed_hut_resident_active(player)
            && count - 1 <= unused;
        let rooms_without_new_backyard = self.family_rooms_without_new_backyard(player);
        let extra_room_exception = u32::from(
            room_rule == cards::FamilyGrowthRoomRule::Ordinary
                && self.next_growth_without_room_source(player).is_some(),
        );
        let needed = if room_rule.requires_room() {
            room_quota.saturating_sub(rooms_without_new_backyard + extra_room_exception)
        } else {
            0
        };
        let corners = if needed > 0 {
            self.backyard_growth_corners(player)
        } else {
            vec![]
        };
        let shelter = self.shelter_room_free(player);
        let mut destinations = Vec::new();
        for (reed_hut, available) in [(false, supply_available), (true, reed_hut_available)] {
            if !available {
                continue;
            }
            if needed == 0 {
                destinations.push(if reed_hut {
                    FamilyGrowthDestination::ReedHutResident
                } else {
                    FamilyGrowthDestination::Supply
                });
            }
            if needed == 1 {
                destinations.extend(
                    corners
                        .iter()
                        .map(|&corner| FamilyGrowthDestination::Backyard { corner, reed_hut }),
                );
            }
            if shelter && needed <= 1 {
                destinations.push(FamilyGrowthDestination::FieldShelter {
                    backyard_corner: None,
                    reed_hut,
                });
            } else if shelter && needed == 2 && count >= 2 {
                destinations.extend(corners.iter().map(|&corner| {
                    FamilyGrowthDestination::FieldShelter {
                        backyard_corner: Some(corner),
                        reed_hut,
                    }
                }));
            }
        }
        destinations
    }
    pub(crate) fn can_grant_family_growth(
        &self,
        player: usize,
        room_rule: cards::FamilyGrowthRoomRule,
        count: u32,
        action_cause: Option<ActionUseCause>,
    ) -> bool {
        !self
            .growth_destinations_with_room_quota(
                player,
                self.current_growth_actor(player, action_cause),
                room_rule,
                count,
                count,
                false,
            )
            .is_empty()
    }
    pub(crate) fn wet_nurse_growth_maximum(&self, player: usize, built_rooms: u32) -> u32 {
        let maximum = built_rooms
            .min(self.family_growth_capacity(player, true))
            .min(
                self.state.players[player]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0),
            );
        (1..=maximum)
            .rev()
            .find(|&count| {
                self.can_grant_family_growth(
                    player,
                    cards::FamilyGrowthRoomRule::Ordinary,
                    count,
                    self.state.pending.as_ref().and_then(Pending::action_cause),
                )
            })
            .unwrap_or(0)
    }
    fn family_growth_reservation_allows(&self, player: usize, action: Option<u64>) -> bool {
        let card = CardId::LoveMessenger;
        let Some(activation) =
            self.state.card_table.activation(card).filter(|activation| {
                activation.status == card_table::OccupationEffectStatus::Active
            })
        else {
            return true;
        };
        let round = self.state.round;
        !(matches!(round, 13 | 14) || activation.round.checked_add(1) == Some(round))
            || self
                .state
                .card_table
                .owned(player)
                .is_ok_and(|cards| cards.contains(&card))
            || self.has_placed_person_before_action(player, action)
    }

    fn country_doctor_growth_source(&self, player: usize, space: &str) -> Option<RuleSource> {
        if !matches!(
            space,
            "family_growth_then_minor" | "p5_occupation_or_family_growth"
        ) {
            return None;
        }
        let card = CardId::CountryDoctor;
        let source = self.state.card_table.rule_source(player, card)?;
        let definition = cards::card(card).expect("Country Doctor definition");
        let planted = self.card_farm_facts(player).crop_plantings();
        (self.source_uses(source.use_key()) == 0 && definition.modifiers.iter().any(|modifier| {
            matches!(modifier, cards::Modifier::NextBoardFamilyGrowthWithPlantedFields { minimum } if planted >= *minimum)
        })).then_some(source)
    }

    fn board_growth_destinations(
        &self,
        player: usize,
        person: Option<WorkerRef>,
        space: &str,
        count: u32,
    ) -> Vec<FamilyGrowthDestination> {
        let room_rule = if space == "family_growth_without_room" {
            cards::FamilyGrowthRoomRule::WithoutRoom
        } else {
            cards::FamilyGrowthRoomRule::Ordinary
        };
        let mut destinations =
            self.growth_destinations_with_room_quota(player, person, room_rule, 1, count, false);
        if self.country_doctor_growth_source(player, space).is_some() {
            destinations.extend(
                self.growth_destinations_with_room_quota(
                    player,
                    person,
                    cards::FamilyGrowthRoomRule::WithoutRoom,
                    1,
                    count,
                    false,
                )
                .into_iter()
                .filter_map(|destination| match destination {
                    FamilyGrowthDestination::Supply | FamilyGrowthDestination::ReedHutResident => {
                        Some(FamilyGrowthDestination::CountryDoctor {
                            reed_hut: destination.uses_reed_hut(),
                        })
                    }
                    _ => None,
                }),
            );
        }
        destinations
    }

    pub(crate) fn can_grow_family_with_person(
        &self,
        player: usize,
        space: &str,
        person: WorkerRef,
    ) -> bool {
        let action = self
            .state
            .pending
            .as_ref()
            .filter(|pending| pending.player == player && pending.space == space)
            .map(|pending| pending.work_turn_event_id);
        self.family_growth_reservation_allows(player, action)
            && (space != "p5_occupation_or_family_growth" || self.state.round >= 5)
            && !self
                .board_growth_destinations(player, Some(person), space, 1)
                .is_empty()
    }
    pub(crate) fn can_grow_family(&self, player: usize, space: &str) -> bool {
        self.can_grow_family_with_person(player, space, WorkerRef::Family { index: 0 })
    }
    pub(crate) fn pending_growth_destinations(
        &self,
        pending: &Pending,
    ) -> Vec<FamilyGrowthDestination> {
        let person = self.acting_worker_for_pending(pending.player, pending);
        let reserved = self.pending_family_reservation(pending).is_some();
        let (room_rule, count) = match pending
            .granted_action
            .as_ref()
            .map(cards::GrantedAction::base_action)
        {
            Some(cards::GrantedAction::FamilyGrowth {
                source,
                room_rule,
                count,
            }) => {
                if !self.granted_family_growth_source_active(pending, *source) {
                    return vec![];
                }
                if (*source == CardId::VenusFigure && person.is_none())
                    || (*source == CardId::FamilyPlanner && !reserved)
                {
                    return vec![];
                }
                (*room_rule, *count)
            }
            _ => {
                if Self::family_space(&pending.space)
                    && !self.family_growth_reservation_allows(
                        pending.player,
                        Some(pending.work_turn_event_id),
                    )
                {
                    return vec![];
                }
                return self.board_growth_destinations(
                    pending.player,
                    person,
                    &pending.space,
                    1 + u32::from(pending.growth_amendment.is_some()),
                );
            }
        };
        self.growth_destinations_with_room_quota(
            pending.player,
            person,
            room_rule,
            count,
            count + u32::from(pending.growth_amendment.is_some()),
            reserved,
        )
    }
    pub(crate) fn can_have_twins(&self, player: usize) -> bool {
        let Some(pending) = self.state.pending.as_ref().filter(|p| {
            p.player == player && p.stage == Stage::FamilyGrowBody && p.growth_amendment.is_none()
        }) else {
            return false;
        };
        let (room_rule, count) = match pending
            .granted_action
            .as_ref()
            .map(cards::GrantedAction::base_action)
        {
            Some(cards::GrantedAction::FamilyGrowth {
                room_rule, count, ..
            }) => (*room_rule, *count),
            _ => (
                if pending.space == "family_growth_without_room" {
                    cards::FamilyGrowthRoomRule::WithoutRoom
                } else {
                    cards::FamilyGrowthRoomRule::Ordinary
                },
                1,
            ),
        };
        if count != 1
            || self.state.players[player]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                < 3
        {
            return false;
        }
        let person = self.acting_worker_for_pending(player, pending);
        let reserved = self.pending_family_reservation(pending).is_some();
        pending.growth_destination.is_some_and(|destination| {
            self.pending_growth_destinations(pending)
                .contains(&destination)
                && if matches!(destination, FamilyGrowthDestination::CountryDoctor { .. }) {
                    self.board_growth_destinations(player, person, &pending.space, 2)
                        .contains(&destination)
                } else {
                    self.growth_destinations_with_room_quota(
                        player, person, room_rule, 1, 2, reserved,
                    )
                    .contains(&destination)
                }
        })
    }
    pub(crate) fn choose_growth_destination(
        &mut self,
        player: usize,
        destination: FamilyGrowthDestination,
    ) -> Result<(), RuleError> {
        let pending = self
            .state
            .pending
            .as_ref()
            .ok_or(RuleError::NoResolutionPending)?;
        if pending.player != player
            || pending.stage != Stage::FamilyGrowthChoice
            || !self.state.lifecycle.is_empty()
            || !self
                .pending_growth_destinations(pending)
                .contains(&destination)
        {
            return Err(RuleError::InvalidDecision(
                "unavailable family growth destination".into(),
            ));
        }
        let pending = self.state.pending.as_mut().expect("checked pending");
        pending.growth_destination = Some(destination);
        pending.stage = Stage::FamilyGrowBefore;
        Ok(())
    }
    pub(crate) fn choose_family_growth(&mut self, player: usize) -> Result<(), RuleError> {
        check_player(player)?;
        if !self.state.lifecycle.is_empty() {
            return Err(RuleError::ResolutionPending);
        }
        let pending = self
            .state
            .pending
            .as_ref()
            .ok_or(RuleError::NoResolutionPending)?;
        if pending.player != player {
            return Err(RuleError::WrongPlayer {
                expected: pending.player,
                actual: player,
            });
        }
        if pending.space != "p5_occupation_or_family_growth" || pending.stage != Stage::ActionChoice
        {
            return Err(RuleError::InvalidDecision(
                "family choice requires the five-player occupation/family action".into(),
            ));
        }
        if !self.can_grow_family_with_person(player, &pending.space, pending.worker) {
            return Err(RuleError::NoLegalAction(pending.space.clone()));
        }
        self.state.pending.as_mut().expect("checked pending").stage = Stage::FamilyGrowthChoice;
        Ok(())
    }
    pub(crate) fn pay_schoolmaster_growth_toll(
        &mut self,
        pending: &Pending,
    ) -> Result<(), RuleError> {
        if !Self::family_space(&pending.space) || pending.granted_action.is_some() {
            return Ok(());
        }
        let payer = pending.player;
        let available_food =
            |inventory: &Inventory| inventory.get(&Good::Food).copied().unwrap_or(0);
        for offset in 1..PLAYER_COUNT {
            let recipient = (payer + offset) % PLAYER_COUNT;
            let Some(source) = self
                .state
                .card_table
                .rule_source(recipient, CardId::Schoolmaster)
            else {
                continue;
            };
            let amount =
                cards::schoolmaster_food_toll(available_food(&self.state.players[payer].inventory));
            if amount == 0 {
                break;
            }
            let food_after = available_food(&self.state.players[recipient].inventory)
                .checked_add(amount)
                .ok_or_else(|| {
                    RuleError::InvalidDecision("family growth toll exceeds recipient stock".into())
                })?;
            let goods = goods(&[(Good::Food, amount)]);
            let operation = self.operation("goods-transfer", pending.family_event_id)?;
            farm_actions::pay_inventory(&mut self.state.players[payer].inventory, &goods)?;
            self.state.players[recipient]
                .inventory
                .insert(Good::Food, food_after);
            self.state.lifecycle_trace.push(LifecycleEvent {
                action_cause: pending.action_cause(),
                operation,
                boundary: None,
                round: self.state.round,
                actor: Some(payer),
                subject: Some(LifecycleSubject::FamilyGrowthFoodToll {
                    source,
                    goods: goods.clone(),
                }),
                result: Some(LifecycleResult::PlayerTransfer { recipient, goods }),
            });
        }
        Ok(())
    }

    pub(crate) fn grow_family(&mut self, pending: &mut Pending) -> Result<(), RuleError> {
        let (origin, room_rule, count) = match pending
            .granted_action
            .as_ref()
            .map(cards::GrantedAction::base_action)
        {
            Some(cards::GrantedAction::FamilyGrowth {
                source,
                room_rule,
                count,
            }) => (
                FamilyGrowthOrigin::CardEffect { source: *source },
                *room_rule,
                *count,
            ),
            _ => (
                FamilyGrowthOrigin::ActionSpace,
                if pending.space == "family_growth_without_room" {
                    cards::FamilyGrowthRoomRule::WithoutRoom
                } else {
                    cards::FamilyGrowthRoomRule::Ordinary
                },
                1,
            ),
        };
        let room_quota = count;
        let count = count + u32::from(pending.growth_amendment.is_some());
        let destination = pending
            .growth_destination
            .ok_or_else(|| RuleError::InvalidDecision("missing growth destination".into()))?;
        let legal = match origin {
            FamilyGrowthOrigin::ActionSpace => {
                pending.space != "p5_occupation_or_family_growth" || self.state.round >= 5
            }
            FamilyGrowthOrigin::CardEffect { source } => {
                self.granted_family_growth_source_active(pending, source)
            }
            FamilyGrowthOrigin::ImmediateAdult { .. } => false,
        } && self
            .pending_growth_destinations(pending)
            .contains(&destination);
        if !legal {
            return Err(RuleError::NoLegalAction(pending.space.clone()));
        }
        // The newborn and the reservation are the same piece during later growth effects.
        if let Some(id) = self.pending_family_reservation(pending) {
            self.state
                .card_table
                .complete_reservation(id, self.state.round)
                .map_err(card_error)?
                .ok_or_else(|| RuleError::NoLegalAction(pending.space.clone()))?;
        }
        let source = match destination {
            FamilyGrowthDestination::CountryDoctor { .. } => {
                self.country_doctor_growth_source(pending.player, &pending.space)
            }
            _ => match room_rule {
                cards::FamilyGrowthRoomRule::VacantRoomsOnly => None,
                cards::FamilyGrowthRoomRule::Ordinary => {
                    self.next_growth_without_room_source(pending.player)
                }
                cards::FamilyGrowthRoomRule::WithoutRoom => {
                    self.farm_steward_growth_source(pending.player)
                }
            },
        };
        if let Some(source) = source {
            self.record_source_use(source.use_key(), Some(pending.work_turn_event_id))?;
        }
        if let Some(source) = self
            .state
            .card_table
            .rule_source(pending.player, CardId::SkiInstructor)
            .filter(|source| self.source_uses(source.use_key()) == 0)
        {
            self.record_source_use(source.use_key(), Some(pending.work_turn_event_id))?;
        }
        let location = self
            .acting_worker_for_pending(pending.player, pending)
            .and_then(|worker| self.state.players[pending.player].person_location(worker))
            .cloned()
            .flatten();
        let admitted_on_card = destination.uses_reed_hut()
            && self
                .person_on_card(pending.player, WorkerRef::ReedHut)
                .is_some();
        let actor = &mut self.state.players[pending.player];
        let before_family = actor.family_count();
        let newborn_worker = actor.workers.len();
        let newborn_workers: Vec<_> = (newborn_worker..newborn_worker + count as usize).collect();
        let admission = if destination.uses_reed_hut() {
            let resident = actor.reed_hut_resident.take().expect("qualified resident");
            Some(ReedHutAdmissionFact {
                activation_event_id: resident.activation_event_id,
                family_worker: newborn_worker,
                space_before: resident.space,
            })
        } else {
            None
        };
        for &worker in &newborn_workers {
            let admitted = admission
                .as_ref()
                .filter(|admission| admission.family_worker == worker);
            let newborn_location = if admitted_on_card && admitted.is_some() {
                None
            } else {
                admitted
                    .and_then(|admission| admission.space_before.clone())
                    .or_else(|| location.clone())
            };
            actor.workers.push(newborn_location);
            actor.newborns.insert(worker);
        }
        let last_required = newborn_workers[room_quota as usize - 1];
        match destination {
            FamilyGrowthDestination::FieldShelter {
                backyard_corner, ..
            } => {
                self.state.players[pending.player].field_shelter_resident = Some(last_required);
                if let Some(corner) = backyard_corner {
                    self.admit_backyard_resident(pending.player, last_required - 1, corner)?;
                }
            }
            FamilyGrowthDestination::Backyard { corner, .. } => {
                self.admit_backyard_resident(pending.player, last_required, corner)?
            }
            _ => {}
        }
        if origin
            == (FamilyGrowthOrigin::CardEffect {
                source: CardId::LoversTryst,
            })
            && let Some(parent) = pending.suspended_pending.as_mut()
        {
            parent.action_use.starting_player_claim_deferred = false;
        }
        pending.family_result = Some(FamilyGrowthFact {
            reed_hut_admission: admission,
            before_count: before_family,
            after_count: before_family + count as usize,
            newborn_workers,
            origin,
            requires_room: room_rule.requires_room() && room_quota > u32::from(source.is_some()),
        });
        Ok(())
    }
    pub(crate) fn queue_boundary(
        queue: &mut VecDeque<LifecycleStep>,
        phase: Phase,
        round: u8,
        operation: &OperationRef,
        boundary: Boundary,
    ) {
        queue.push_back(LifecycleStep::new(
            phase,
            round,
            operation,
            Some(boundary),
            None,
            LifecycleEffect::None,
        ));
    }
    pub(crate) fn queue_operation(
        queue: &mut VecDeque<LifecycleStep>,
        phase: Phase,
        round: u8,
        operation: &OperationRef,
        actor: Option<usize>,
        effect: LifecycleEffect,
    ) {
        queue.push_back(LifecycleStep::new(
            phase,
            round,
            operation,
            Some(Boundary::Before),
            actor,
            LifecycleEffect::None,
        ));
        queue.push_back(LifecycleStep::new(
            phase, round, operation, None, actor, effect,
        ));
        queue.push_back(LifecycleStep::new(
            phase,
            round,
            operation,
            Some(Boundary::After),
            actor,
            LifecycleEffect::None,
        ));
    }
    fn freeze_harvest_participation(&mut self, harvest_event_id: u64) -> Result<(), RuleError> {
        for player in 0..PLAYER_COUNT {
            let owned: Vec<_> = self
                .state
                .card_table
                .active_owned(player)
                .expect("known player")
                .iter()
                .copied()
                .collect();
            for card in owned {
                let modifiers = cards::card(card)
                    .map_err(|e| RuleError::InvalidDecision(e.to_string()))?
                    .modifiers;
                let scheduled_skip = modifiers.iter().any(|modifier| {
                    matches!(modifier, cards::Modifier::SkipFullHarvestRounds { rounds } if rounds.contains(&self.state.round))
                });
                if !scheduled_skip && !modifiers.contains(&cards::Modifier::SkipNextFullHarvest) {
                    continue;
                }
                let activation = self
                    .state
                    .card_table
                    .activation(card)
                    .expect("owned source activation")
                    .event_id;
                if !scheduled_skip {
                    let key = AbilityUseKey::Physical {
                        activation_event_id: activation,
                    };
                    if self.source_uses(key) != 0 {
                        continue;
                    }
                    self.record_source_use(key, None)?;
                }
                self.state
                    .round_context
                    .harvest_skips
                    .push(HarvestSkipFact {
                        player,
                        source_card: card,
                        activation_event_id: activation,
                        harvest_event_id,
                    });
            }
        }
        Ok(())
    }
    pub(crate) fn harvest_phases_skipped(&self, player: usize, harvest: u64) -> bool {
        self.state
            .round_context
            .harvest_skips
            .iter()
            .any(|fact| fact.player == player && fact.harvest_event_id == harvest)
    }

    fn skip_paid_harvest_phases(&mut self, source: &AbilityReceiptSource) {
        let player = source.source.user();
        let harvest_event_id = source.trigger_event_id;
        self.state
            .round_context
            .harvest_skips
            .push(HarvestSkipFact {
                player,
                source_card: source.card(),
                activation_event_id: source.activation_event_id(),
                harvest_event_id,
            });
        let mut operations = BTreeSet::new();
        self.state.lifecycle.retain(|step| {
            let operation = &step.event.operation;
            if operation.parent_event_id.is_some_and(|parent| {
                operations.contains(&parent)
                    || parent == harvest_event_id
                        && matches!(
                            operation.target.as_str(),
                            "harvest-field" | "harvest-feeding" | "harvest-breeding"
                        )
            }) {
                operations.insert(operation.event_id);
            }
            step.event.actor != Some(player) || !operations.contains(&operation.event_id)
        });
    }

    pub(crate) fn harvest_participates(&self, player: usize, operation: &OperationRef) -> bool {
        self.breeding_order_participates(player, operation)
            && !self.state.round_context.harvest_skips.iter().any(|fact| {
                fact.player == player
                    && (operation.event_id == fact.harvest_event_id
                        && fact.source_card != CardId::TrappistBeer
                        || operation.parent_event_id == Some(fact.harvest_event_id)
                            && matches!(
                                operation.target.as_str(),
                                "harvest-field" | "harvest-feeding" | "harvest-breeding"
                            ))
            })
    }
    fn queue_bowler_hat_refill(
        &mut self,
        queue: &mut VecDeque<LifecycleStep>,
        home: &OperationRef,
    ) -> Result<(), RuleError> {
        if !self.state.card_table.has_been_played(CardId::BowlerHat) {
            return Ok(());
        }
        let fishing_actions: BTreeSet<_> = self
            .state
            .trace
            .iter()
            .skip(self.state.round_context.work_trace_start)
            .filter(|entry| entry.space == "fishing" && entry.stage == Stage::ActionUseAfter)
            .filter_map(|entry| entry.operation.as_ref().map(|operation| operation.event_id))
            .collect();
        let visits = self
            .state
            .lifecycle_trace
            .iter()
            .rev()
            .take_while(|event| event.round == self.state.round)
            .filter(|event| {
                event.boundary.is_none()
                    && event
                        .operation
                        .parent_event_id
                        .is_some_and(|id| fishing_actions.contains(&id))
                    && matches!((&event.subject, &event.result),
                    (Some(LifecycleSubject::ActionSpaceFee { fee }),
                     Some(LifecycleResult::PlayerTransfer { recipient, goods }))
                     if fee.space == "fishing" && fee.source.card == CardId::BowlerHat
                        && fee.source.owner == *recipient && fee.goods == *goods)
            })
            .count();
        if visits > 0 {
            let operation = self.operation("action-space-goods-place", Some(home.event_id))?;
            Self::queue_operation(
                queue,
                Phase::ReturnHome,
                self.state.round,
                &operation,
                None,
                LifecycleEffect::PlaceGoodsOnActionSpace {
                    goods: goods(&[(Good::Food, 2 * visits as u32)]),
                    space: "fishing".into(),
                },
            );
        }
        Ok(())
    }

    fn plan_round_finish(&mut self) -> Result<(), RuleError> {
        let r = self.state.round;
        let round = OperationRef {
            event_id: self.state.round_context.round_id,
            parent_event_id: None,
            target: "round".into(),
        };
        let work = OperationRef {
            event_id: self.state.round_context.work_id,
            parent_event_id: Some(round.event_id),
            target: "work-phase".into(),
        };
        let mut queue = VecDeque::new();
        Self::queue_boundary(
            &mut queue,
            Phase::WorkPhaseComplete,
            r,
            &work,
            Boundary::End,
        );
        self.queue_returnee_grain_placements(&mut queue, &work)?;
        if let Some(footman) = &self.state.round_context.footman {
            let owner = footman.source.user();
            let expire = self.operation("footman-expire", Some(work.event_id))?;
            queue.push_back(LifecycleStep::new(
                Phase::WorkPhaseComplete,
                r,
                &expire,
                None,
                Some(owner),
                LifecycleEffect::ExpireFootman,
            ));
        }
        let home = self.operation("return-home-phase", Some(round.event_id))?;
        Self::queue_boundary(&mut queue, Phase::ReturnHome, r, &home, Boundary::Start);
        for offset in 0..PLAYER_COUNT {
            let player = (self.state.round_starting_player + offset) % PLAYER_COUNT;
            for worker in self.state.players[player].people() {
                let Some(from) = self.state.players[player]
                    .person_location(worker)
                    .cloned()
                    .flatten()
                else {
                    continue;
                };
                let return_op = self.operation("worker-return", Some(home.event_id))?;
                Self::queue_operation(
                    &mut queue,
                    Phase::ReturnHome,
                    r,
                    &return_op,
                    Some(player),
                    LifecycleEffect::ReturnWorker { player, worker },
                );
                for step in queue.iter_mut().rev().take(3) {
                    step.event.subject = Some(LifecycleSubject::Worker {
                        worker,
                        from: from.clone(),
                        to: "home".into(),
                    });
                }
            }
        }
        self.queue_mail_coach_receipts(&mut queue, r)?;
        self.queue_matchmaker_retirements(&mut queue, &home)?;
        self.queue_bowler_hat_refill(&mut queue, &home)?;
        if self.state.round_context.detective_reveal.is_some() {
            let operation = self.operation("round-card-hide", Some(home.event_id))?;
            queue.push_back(LifecycleStep::new(
                Phase::ReturnHome,
                r,
                &operation,
                None,
                None,
                LifecycleEffect::HideDetectiveRound,
            ));
        }
        Self::queue_boundary(&mut queue, Phase::ReturnHome, r, &home, Boundary::End);
        if is_harvest_round(r) {
            let harvest = self.operation("harvest", Some(round.event_id))?;
            self.state.round_context.harvest_id = Some(harvest.event_id);
            self.freeze_harvest_participation(harvest.event_id)?;
            Self::queue_boundary(&mut queue, Phase::Harvest, r, &harvest, Boundary::Before);
            Self::queue_boundary(&mut queue, Phase::Harvest, r, &harvest, Boundary::Start);
            queue.push_back(LifecycleStep::new(
                Phase::Harvest,
                r,
                &harvest,
                None,
                None,
                LifecycleEffect::PlanEarlyHarvestBreeding,
            ));
            let field_phase = self.operation("harvest-field", Some(harvest.event_id))?;
            Self::queue_boundary(
                &mut queue,
                Phase::Harvest,
                r,
                &field_phase,
                Boundary::Before,
            );
            Self::queue_boundary(&mut queue, Phase::Harvest, r, &field_phase, Boundary::Start);
            Self::queue_boundary(
                &mut queue,
                Phase::Harvest,
                r,
                &field_phase,
                Boundary::During,
            );
            if !self.state.deferred_conversion_outputs.is_empty() {
                queue.push_back(LifecycleStep::new(
                    Phase::Harvest,
                    r,
                    &field_phase,
                    None,
                    None,
                    LifecycleEffect::DispatchDeferredConversionOutputs { owner: None },
                ));
            }
            for offset in 0..PLAYER_COUNT {
                let player = (self.state.round_starting_player + offset) % PLAYER_COUNT;
                if !self.harvest_participates(player, &harvest) {
                    continue;
                }
                self.queue_player_crop_harvest(
                    &mut queue,
                    Phase::Harvest,
                    r,
                    &field_phase,
                    player,
                    true,
                )?;
            }
            if (0..PLAYER_COUNT).any(|player| {
                self.harvest_participates(player, &harvest)
                    && (self
                        .state
                        .card_table
                        .rule_source(player, CardId::CubeCutter)
                        .is_some()
                        || self
                            .state
                            .card_table
                            .physical_rule_source(player, CardId::JackOfAllTrades)
                            .is_some()
                            && (0..PLAYER_COUNT).any(|owner| {
                                owner != player
                                    && self
                                        .state
                                        .card_table
                                        .physical_rule_source(owner, CardId::CubeCutter)
                                        .is_some()
                            }))
            }) {
                // The phase's final during choice can spend newly harvested
                // inputs; its end effects, including Water Mill, come later.
                Self::queue_boundary(
                    &mut queue,
                    Phase::Harvest,
                    r,
                    &field_phase,
                    Boundary::During,
                );
            }
            Self::queue_boundary(&mut queue, Phase::Harvest, r, &field_phase, Boundary::End);
            let feeding = self.operation("harvest-feeding", Some(harvest.event_id))?;
            Self::queue_boundary(&mut queue, Phase::Feeding, r, &feeding, Boundary::Before);
            Self::queue_boundary(&mut queue, Phase::Feeding, r, &feeding, Boundary::Start);
            for player in self.feeding_order() {
                if !self.harvest_participates(player, &harvest) {
                    continue;
                }
                queue.push_back(LifecycleStep::new(
                    Phase::Feeding,
                    r,
                    &feeding,
                    Some(Boundary::During),
                    Some(player),
                    LifecycleEffect::None,
                ));
                // A decision placeholder never becomes a RuleEvent.
                queue.push_back(LifecycleStep::new(
                    Phase::Feeding,
                    r,
                    &feeding,
                    None,
                    Some(player),
                    LifecycleEffect::AwaitFeed { player },
                ));
            }
            Self::queue_boundary(&mut queue, Phase::Feeding, r, &feeding, Boundary::End);
            let breeding = self.operation("harvest-breeding", Some(harvest.event_id))?;
            Self::queue_boundary(&mut queue, Phase::Harvest, r, &breeding, Boundary::Before);
            Self::queue_boundary(&mut queue, Phase::Harvest, r, &breeding, Boundary::Start);
            for offset in 0..PLAYER_COUNT {
                let player = (self.state.round_starting_player + offset) % PLAYER_COUNT;
                if !self.harvest_participates(player, &harvest) {
                    continue;
                }
                queue.push_back(LifecycleStep::new(
                    Phase::Harvest,
                    r,
                    &breeding,
                    Some(Boundary::During),
                    Some(player),
                    LifecycleEffect::None,
                ));
                queue.push_back(LifecycleStep::new(
                    Phase::Harvest,
                    r,
                    &breeding,
                    None,
                    Some(player),
                    LifecycleEffect::AwaitBreeding {
                        player,
                        scope: BreedingScope::Normal,
                    },
                ));
            }
            Self::queue_boundary(&mut queue, Phase::Harvest, r, &breeding, Boundary::End);
            let fraudster_stock = self
                .state
                .card_animal_states
                .iter()
                .find(|holding| holding.source.card() == CardId::GoodsFraudster)
                .map(|holding| holding.source);
            if let Some(source) = fraudster_stock {
                let operation = self.operation("settle-material-stock", Some(harvest.event_id))?;
                queue.push_back(LifecycleStep::new(
                    Phase::Harvest,
                    r,
                    &operation,
                    None,
                    Some(source.user()),
                    LifecycleEffect::SettleFraudsterMaterials { source },
                ));
            }
            Self::queue_boundary(&mut queue, Phase::Harvest, r, &harvest, Boundary::End);
        }
        queue.push_back(LifecycleStep::new(
            Phase::RoundEnd,
            r,
            &round,
            Some(Boundary::End),
            None,
            LifecycleEffect::None,
        ));
        queue.push_back(LifecycleStep::new(
            Phase::RoundEnd,
            r,
            &round,
            None,
            None,
            LifecycleEffect::EndRound,
        ));
        if r == 14 {
            let scoring = self.operation("final-scoring", None)?;
            Self::queue_boundary(&mut queue, Phase::RoundEnd, r, &scoring, Boundary::Before);
            Self::queue_boundary(&mut queue, Phase::RoundEnd, r, &scoring, Boundary::Start);
            queue.push_back(LifecycleStep::new(
                Phase::RoundEnd,
                r,
                &scoring,
                None,
                None,
                LifecycleEffect::Score,
            ));
            Self::queue_boundary(&mut queue, Phase::RoundEnd, r, &scoring, Boundary::End);
        } else {
            // This is internal progression, emitted as no event. New round
            // operation IDs are allocated only after the previous round ends.
            queue.push_back(LifecycleStep::new(
                Phase::RoundStart,
                r,
                &round,
                None,
                None,
                LifecycleEffect::PrepareNextRound,
            ));
        }
        self.state.lifecycle = queue;
        Ok(())
    }
    pub(crate) fn queue_player_crop_harvest(
        &mut self,
        queue: &mut VecDeque<LifecycleStep>,
        phase: Phase,
        round: u8,
        field_phase: &OperationRef,
        player: usize,
        harvest_reed: bool,
    ) -> Result<(), RuleError> {
        // Manure does not treat Reed Nursery's crop as grain.
        let sources = self
            .harvest_sources(player)
            .into_iter()
            .filter(|&source| harvest_reed || self.crop_good(player, source) != Ok(Good::Reed))
            .collect::<Vec<_>>();
        self.queue_crop_harvest_sources(queue, phase, round, field_phase, player, sources)?;
        for cell in self.state.players[player].farm.tulip_food_fields() {
            let first = queue.len();
            let receive = self.operation("goods-receive", Some(field_phase.event_id))?;
            Self::queue_operation(
                queue,
                phase,
                round,
                &receive,
                Some(player),
                LifecycleEffect::HarvestTulipFood { player, cell },
            );
            for step in queue.iter_mut().skip(first) {
                step.event.subject = Some(LifecycleSubject::FarmFieldStock { cell });
            }
        }
        Ok(())
    }

    pub(crate) fn queue_crop_harvest_sources(
        &mut self,
        queue: &mut VecDeque<LifecycleStep>,
        phase: Phase,
        round: u8,
        field_phase: &OperationRef,
        player: usize,
        sources: Vec<CropStackRef>,
    ) -> Result<(), RuleError> {
        for source in sources {
            if matches!(
                source,
                CropStackRef::Card {
                    card: CardId::CashCrop,
                    ..
                }
            ) {
                let first = queue.len();
                let crop = self.operation("crop-harvest", Some(field_phase.event_id))?;
                Self::queue_operation(
                    queue,
                    phase,
                    round,
                    &crop,
                    Some(player),
                    LifecycleEffect::CashCropHarvest { player, source },
                );
                for step in queue.iter_mut().skip(first) {
                    step.event.subject = Some(LifecycleSubject::CropStack { source });
                }
                continue;
            }
            self.queue_crop_harvest(queue, phase, round, field_phase.event_id, player, source)?;
        }
        Ok(())
    }

    pub(crate) fn garden_harvest_crops(&self, player: usize) -> impl Iterator<Item = CropStackRef> {
        self.harvest_sources(player).into_iter().filter(|crop| {
            !matches!(*crop, CropStackRef::Card { card, .. } if !crate::crop_fields::is_card_field(card))
        })
    }

    fn queue_crop_harvest(
        &mut self,
        queue: &mut VecDeque<LifecycleStep>,
        phase: Phase,
        round: u8,
        parent_event_id: u64,
        player: usize,
        source: CropStackRef,
    ) -> Result<(), RuleError> {
        let first = queue.len();
        let crop = self.operation("crop-harvest", Some(parent_event_id))?;
        let receive = self.operation("goods-receive", Some(crop.event_id))?;
        Self::queue_operation(
            queue,
            phase,
            round,
            &crop,
            Some(player),
            LifecycleEffect::HarvestCrop {
                player,
                source,
                receive_id: receive.event_id,
            },
        );
        if matches!(
            source,
            CropStackRef::Card {
                card: CardId::LettucePatch,
                ..
            }
        ) {
            queue.push_back(LifecycleStep::new(
                phase,
                round,
                &crop,
                None,
                Some(player),
                LifecycleEffect::AwaitHarvestUse {
                    player,
                    receipt: HarvestReceiptRef {
                        source,
                        harvest_event_id: crop.event_id,
                    },
                    receive_id: receive.event_id,
                },
            ));
        }
        Self::queue_operation(
            queue,
            phase,
            round,
            &receive,
            Some(player),
            LifecycleEffect::ReceiveHarvest { player },
        );
        for step in queue.iter_mut().skip(first) {
            step.event.subject = Some(LifecycleSubject::CropStack { source });
        }
        Ok(())
    }

    pub(crate) fn queue_crop_rotator_harvest(
        &mut self,
        source: crate::card_table::CardPlayHistory,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        if source.card != CardId::CropRotator
            || !self
                .state
                .card_table
                .successful_plays()
                .any(|played| played == source)
        {
            return Err(RuleError::InvalidDecision(
                "crop harvest requires the completed Crop Rotator play".into(),
            ));
        }
        let mut fields = BTreeMap::<SowSite, Vec<CropStackRef>>::new();
        for source_crop in self.harvest_sources(source.owner) {
            if matches!(source_crop, CropStackRef::Card { card, .. } if !crate::crop_fields::is_card_field(card))
                || !matches!(
                    self.crop_good(source.owner, source_crop),
                    Ok(Good::Grain | Good::Vegetable)
                )
            {
                continue;
            }
            if let Some(site) = self.crop_site(source.owner, source_crop) {
                fields.entry(site).or_default().push(source_crop);
            }
        }
        let mut queue = VecDeque::new();
        for crops in fields.into_values() {
            if let [crop] = crops.as_slice() {
                self.queue_crop_harvest(
                    &mut queue,
                    self.state.phase,
                    self.state.round,
                    source.event_id,
                    source.owner,
                    *crop,
                )?;
            } else {
                let choice =
                    self.operation("crop-rotator-harvest-choice", Some(source.event_id))?;
                let options = crops
                    .into_iter()
                    .map(|source| ImmediateCardOption::HarvestCropRotatorField { source })
                    .collect();
                queue.push_back(LifecycleStep::new(
                    self.state.phase,
                    self.state.round,
                    &choice,
                    None,
                    Some(source.owner),
                    LifecycleEffect::AwaitImmediateCardChoice {
                        player: source.owner,
                        source_card: source.card,
                        activation_event_id: source.event_id,
                        options,
                    },
                ));
            }
        }
        for step in &mut queue {
            step.event.action_cause = cause;
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        Ok(())
    }

    pub(crate) fn choose_crop_rotator_harvest(
        &mut self,
        player: usize,
        activation_event_id: u64,
        source: CropStackRef,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        if self
            .state
            .card_table
            .physical_rule_source(player, CardId::CropRotator)
            .is_none_or(|source| source.activation_event_id != activation_event_id)
            || !matches!(
                self.crop_good(player, source),
                Ok(Good::Grain | Good::Vegetable)
            )
        {
            return Err(RuleError::InvalidDecision(
                "Crop Rotator lost its selected field".into(),
            ));
        }
        let mut queue = VecDeque::new();
        self.queue_crop_harvest(
            &mut queue,
            self.state.phase,
            self.state.round,
            activation_event_id,
            player,
            source,
        )?;
        for step in &mut queue {
            step.event.action_cause = cause;
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        Ok(())
    }

    pub(crate) fn queue_early_grain(
        &mut self,
        player: usize,
        origin: &OperationRef,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let mut sites = BTreeSet::new();
        let sources = self
            .harvest_sources(player)
            .into_iter()
            .filter(|&source| {
                self.crop_good(player, source) == Ok(Good::Grain)
                    && self
                        .crop_site(player, source)
                        .is_some_and(|site| sites.insert(site))
            })
            .collect();
        let mut steps = VecDeque::new();
        self.queue_crop_harvest_sources(
            &mut steps,
            self.state.phase,
            self.state.round,
            origin,
            player,
            sources,
        )?;
        for step in &mut steps {
            step.event.action_cause = action_cause;
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }
    pub(crate) fn queue_owner_partial_field_phase(
        &mut self,
        queue: &mut VecDeque<LifecycleStep>,
        field: &OperationRef,
        owner: usize,
    ) -> Result<(), RuleError> {
        let phase = self.state.phase;
        let round = self.state.round;
        for boundary in [Boundary::Before, Boundary::Start, Boundary::During] {
            queue.push_back(LifecycleStep::new(
                phase,
                round,
                field,
                Some(boundary),
                Some(owner),
                LifecycleEffect::None,
            ));
        }
        if !self.state.deferred_conversion_outputs.is_empty() {
            queue.push_back(LifecycleStep::new(
                phase,
                round,
                field,
                None,
                Some(owner),
                LifecycleEffect::DispatchDeferredConversionOutputs { owner: Some(owner) },
            ));
        }
        self.queue_player_crop_harvest(queue, phase, round, field, owner, true)?;
        queue.push_back(LifecycleStep::new(
            phase,
            round,
            field,
            None,
            Some(owner),
            LifecycleEffect::AwaitPartialHarvestConversion { player: owner },
        ));
        if self
            .state
            .card_table
            .rule_source(owner, CardId::CubeCutter)
            .is_some()
            || self
                .state
                .card_table
                .physical_rule_source(owner, CardId::JackOfAllTrades)
                .is_some()
                && (0..PLAYER_COUNT).any(|other| {
                    other != owner
                        && self
                            .state
                            .card_table
                            .physical_rule_source(other, CardId::CubeCutter)
                            .is_some()
                })
        {
            queue.push_back(LifecycleStep::new(
                phase,
                round,
                field,
                Some(Boundary::During),
                Some(owner),
                LifecycleEffect::None,
            ));
        }
        queue.push_back(LifecycleStep::new(
            phase,
            round,
            field,
            Some(Boundary::End),
            Some(owner),
            LifecycleEffect::None,
        ));
        Ok(())
    }
    pub(crate) fn queue_owner_field_and_breeding_harvest(
        &mut self,
        source: crate::card_table::CardPlayHistory,
    ) -> Result<(), RuleError> {
        if source.card != CardId::Almanac
            || !self
                .state
                .card_table
                .successful_plays()
                .any(|played| played == source)
        {
            return Err(RuleError::InvalidDecision(
                "partial harvest requires the completed Almanac play".into(),
            ));
        }
        let mut queue = VecDeque::new();
        let phase = self.state.phase;
        let round = self.state.round;
        let field = self.operation("harvest-field", Some(source.event_id))?;
        self.queue_owner_partial_field_phase(&mut queue, &field, source.owner)?;
        let early_source = self
            .state
            .card_table
            .rule_source(source.owner, CardId::EarlyRiser)
            .filter(|early| self.state.card_table.rule_source_live(*early));
        let breeding = self.operation("harvest-breeding", Some(source.event_id))?;
        let mut breeding_queue = VecDeque::new();
        for boundary in [Boundary::Before, Boundary::Start, Boundary::During] {
            breeding_queue.push_back(LifecycleStep::new(
                phase,
                round,
                &breeding,
                Some(boundary),
                Some(source.owner),
                LifecycleEffect::None,
            ));
        }
        breeding_queue.push_back(LifecycleStep::new(
            phase,
            round,
            &breeding,
            None,
            Some(source.owner),
            LifecycleEffect::AwaitPartialHarvestConversion {
                player: source.owner,
            },
        ));
        breeding_queue.push_back(LifecycleStep::new(
            phase,
            round,
            &breeding,
            None,
            Some(source.owner),
            LifecycleEffect::AwaitBreeding {
                player: source.owner,
                scope: early_source.map_or(BreedingScope::Normal, |source| {
                    BreedingScope::EarlyNormal { source }
                }),
            },
        ));
        breeding_queue.push_back(LifecycleStep::new(
            phase,
            round,
            &breeding,
            Some(Boundary::End),
            Some(source.owner),
            LifecycleEffect::None,
        ));
        if let Some(early_source) = early_source {
            for step in &mut breeding_queue {
                step.event.subject = Some(LifecycleSubject::EarlyHarvestBreeding {
                    source: early_source,
                });
            }
            breeding_queue.append(&mut queue);
            queue = breeding_queue;
        } else {
            queue.insert(
                1,
                LifecycleStep::new(
                    phase,
                    round,
                    &field,
                    None,
                    Some(source.owner),
                    LifecycleEffect::PlanAlmanacEarlyBreeding {
                        source,
                        breeding_event_id: breeding.event_id,
                    },
                ),
            );
            queue.append(&mut breeding_queue);
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        self.refresh_lifecycle_state();
        Ok(())
    }
    fn plan_almanac_early_breeding(
        &mut self,
        source: crate::card_table::CardPlayHistory,
        breeding_event_id: u64,
    ) -> Result<(), RuleError> {
        let Some(early_source) = self
            .state
            .card_table
            .rule_source(source.owner, CardId::EarlyRiser)
            .filter(|early| self.state.card_table.rule_source_live(*early))
        else {
            return Ok(());
        };
        let is_breeding = |step: &LifecycleStep| {
            step.event.operation.event_id == breeding_event_id
                && step.event.operation.parent_event_id == Some(source.event_id)
                && step.event.operation.target == "harvest-breeding"
                && step.event.actor == Some(source.owner)
        };
        if !self.state.lifecycle.iter().any(|step| {
            is_breeding(step)
                && matches!(
                    step.effect,
                    LifecycleEffect::AwaitBreeding {
                        player,
                        scope: BreedingScope::Normal,
                    } if player == source.owner
                )
        }) {
            return Err(RuleError::InvalidDecision(
                "Almanac breeding opportunity is no longer pending".into(),
            ));
        }
        let mut breeding = VecDeque::new();
        let mut remaining = VecDeque::new();
        while let Some(mut step) = self.state.lifecycle.pop_front() {
            if is_breeding(&step) {
                step.event.subject = Some(LifecycleSubject::EarlyHarvestBreeding {
                    source: early_source,
                });
                if let LifecycleEffect::AwaitBreeding { scope, .. } = &mut step.effect {
                    *scope = BreedingScope::EarlyNormal {
                        source: early_source,
                    };
                }
                breeding.push_back(step);
            } else {
                remaining.push_back(step);
            }
        }
        breeding.append(&mut remaining);
        self.state.lifecycle = breeding;
        Ok(())
    }
    pub(crate) fn feeding_order(&self) -> Vec<usize> {
        let base = (0..PLAYER_COUNT)
            .map(|offset| (self.state.round_starting_player + offset) % PLAYER_COUNT);
        let (ordinary, delayed): (Vec<_>, Vec<_>) = base.partition(|&player| {
            !self
                .state
                .card_table
                .rule_cards(player)
                .expect("known player")
                .iter()
                .any(|&card| {
                    cards::card(card)
                        .expect("owned cards have executable definitions")
                        .modifiers
                        .contains(&cards::Modifier::FeedLast)
                })
        });
        ordinary.into_iter().chain(delayed).collect()
    }
    pub(crate) fn reorder_pending_feeding_queue(
        queue: &mut VecDeque<LifecycleStep>,
        order: &[usize],
    ) -> bool {
        fn take_chunk(
            queue: &mut VecDeque<LifecycleStep>,
            operation: &OperationRef,
        ) -> Option<(usize, Vec<LifecycleStep>)> {
            let first = queue.front()?;
            if first.event.operation != *operation || operation.target != "harvest-feeding" {
                return None;
            }
            let (player, length) = match &first.effect {
                LifecycleEffect::AwaitFeed { player }
                    if first.event.boundary.is_none() && first.event.actor == Some(*player) =>
                {
                    (*player, 1)
                }
                LifecycleEffect::None if first.event.boundary == Some(Boundary::During) => {
                    let next = queue.get(1)?;
                    let LifecycleEffect::AwaitFeed { player } = next.effect else {
                        return None;
                    };
                    if next.event.operation != *operation
                        || next.event.boundary.is_some()
                        || first.event.actor != Some(player)
                        || next.event.actor != Some(player)
                    {
                        return None;
                    }
                    (player, 2)
                }
                _ => return None,
            };
            Some((player, queue.drain(..length).collect()))
        }

        let rank = |player: usize| {
            order
                .iter()
                .position(|&candidate| candidate == player)
                .expect("feeding order contains every player")
        };
        let mut pending = std::mem::take(queue);
        let mut changed = false;
        while let Some(first) = pending.front() {
            let operation = first.event.operation.clone();
            let Some(chunk) = take_chunk(&mut pending, &operation) else {
                queue.push_back(pending.pop_front().expect("remaining queue step"));
                continue;
            };
            let mut chunks = vec![chunk];
            // Child work and other operations retain their place between feeding runs.
            while let Some(chunk) = take_chunk(&mut pending, &operation) {
                chunks.push(chunk);
            }
            if chunks
                .windows(2)
                .any(|pair| rank(pair[0].0) > rank(pair[1].0))
            {
                chunks.sort_by_key(|(player, _)| rank(*player));
                changed = true;
            }
            queue.extend(chunks.into_iter().flat_map(|(_, steps)| steps));
        }
        changed
    }
    fn plan_next_round(&mut self) -> Result<(), RuleError> {
        let backpacker = self.state.round_context.backpacker.take();
        let coffee = self.coffee_next_round_turn();
        self.state.round += 1;
        let r = self.state.round;
        self.state
            .returnee_grain
            .retain(|marker| marker.due_round >= r);
        self.state.round_starting_player = self.state.starting_player;
        let round = self.operation("round", None)?;
        let start = self.operation("round-start-phase", Some(round.event_id))?;
        let refill = self.operation("replenish-phase", Some(round.event_id))?;
        let work = self.operation("work-phase", Some(round.event_id))?;
        self.state.round_context = RoundContext {
            footman: None,
            backpacker: None,
            late_sleep: vec![],
            action_space_claim: None,
            comic_shop_visits: self
                .state
                .round_context
                .comic_shop_visits
                .iter()
                .copied()
                .filter(|pass| pass.active(r))
                .collect(),
            deferred_action_receipts: vec![],
            mother_pair_placements: vec![],
            foie_gras_claims: vec![],
            deferred_resource_loans: BTreeSet::new(),
            early_work_turns: coffee.into_iter().collect(),
            round_id: round.event_id,
            work_id: work.event_id,
            work_trace_start: self.state.trace.len(),
            round_trace_start: self.state.trace.len(),
            work_movements: Default::default(),
            detective_reveal: None,
            harvest_holding: BTreeMap::new(),
            potato_feeding_food: BTreeMap::new(),
            crown_prince: None,
            cockaigne_work_skip: None,
            terminal_animal_receipts: BTreeMap::new(),
            oyster_skip_awards: BTreeMap::new(),
            grand_pensionary_marks: Vec::new(),
            harvest_id: None,
            harvest_skips: Vec::new(),
            joy_house_pair: None,
            draisine_placements: Vec::new(),
        };
        let mut queue = VecDeque::new();
        Self::queue_boundary(&mut queue, Phase::RoundStart, r, &round, Boundary::Before);
        if self.state.card_table.effect_is_active(CardId::LinenWeaver) {
            queue.push_back(LifecycleStep::new(
                Phase::RoundStart,
                r,
                &round,
                None,
                self.state.card_table.linen_weaver_holder(),
                LifecycleEffect::PassLinenWeaver,
            ));
        }
        queue.push_back(LifecycleStep::new(
            Phase::RoundStart,
            r,
            &round,
            None,
            None,
            LifecycleEffect::PlanLateSleepChoices,
        ));
        Self::queue_boundary(&mut queue, Phase::RoundStart, r, &round, Boundary::Start);
        self.queue_discoverer_returns(&mut queue, &round)?;
        self.queue_golem_round_fuel(&mut queue, &round)?;
        if let Some(source) = self.neutrality_source(r) {
            let points = self.operation("bonus-points", Some(round.event_id))?;
            queue.push_back(LifecycleStep::new(
                Phase::RoundStart,
                r,
                &points,
                None,
                Some(source.owner),
                LifecycleEffect::AwardCardPoints {
                    source,
                    bonus_points: self.state.players[source.owner].family_count() as u32,
                },
            ));
        }
        Self::queue_boundary(&mut queue, Phase::RoundStart, r, &start, Boundary::Before);
        Self::queue_boundary(&mut queue, Phase::RoundStart, r, &start, Boundary::Start);
        queue.push_back(LifecycleStep::new(
            Phase::RoundStart,
            r,
            &start,
            None,
            None,
            LifecycleEffect::RevealRound,
        ));
        Self::queue_boundary(&mut queue, Phase::RoundStart, r, &start, Boundary::End);
        if let Some(source) = self.homo_ludens_source() {
            let draw = self.operation("card-random-draw", Some(round.event_id))?;
            queue.push_back(LifecycleStep::new(
                Phase::RoundStart,
                r,
                &draw,
                None,
                Some(source.owner),
                LifecycleEffect::DrawHomoLudensSpace { source },
            ));
        }
        Self::queue_boundary(&mut queue, Phase::Replenish, r, &refill, Boundary::Start);
        queue.push_back(LifecycleStep::new(
            Phase::Replenish,
            r,
            &refill,
            None,
            None,
            LifecycleEffect::Replenish,
        ));
        Self::queue_boundary(&mut queue, Phase::Replenish, r, &refill, Boundary::End);
        if let Some(stay) = backpacker {
            self.queue_backpacker_replay(&mut queue, stay, &work, Phase::Replenish)?;
        }
        queue.push_back(LifecycleStep::new(
            Phase::Work,
            r,
            &work,
            Some(Boundary::Before),
            None,
            LifecycleEffect::StartWork,
        ));
        queue.push_back(LifecycleStep::new(
            Phase::Work,
            r,
            &work,
            Some(Boundary::Start),
            None,
            LifecycleEffect::StartWork,
        ));
        self.state.lifecycle = queue;
        Ok(())
    }

    pub(crate) fn queue_white_brazilian_flip(
        &mut self,
        player: usize,
        cell: crate::farm::CellId,
        cause: &OperationRef,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let source = self
            .state
            .card_table
            .physical_rule_source(player, CardId::WhiteBrazilian)
            .ok_or_else(|| {
                RuleError::InvalidDecision("White Brazilian lost its card source".into())
            })?;
        let operation = self.operation("card-random-draw", Some(cause.event_id))?;
        let mut steps = VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::FlipWhiteBrazilian { source, cell },
        );
        for step in &mut steps {
            step.event.action_cause = action_cause;
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }

    pub(crate) fn survivalist_fishing_due(
        &self,
        source: crate::mooch::ConversionSource,
        opportunity: Option<u64>,
    ) -> bool {
        source.card() == CardId::Survivalist
            && opportunity.is_some_and(|id| {
                !self
                    .state
                    .conversion_usage
                    .iter()
                    .any(|usage| usage.source == source && usage.opportunity_id == id)
            })
    }

    pub(crate) fn queue_survivalist_fishing_food(
        &mut self,
        player: usize,
        cause: &OperationRef,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let food = goods(&[(Good::Food, 1)]);
        let can_place = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == "fishing" && space.implementation.usable())
            .is_some_and(|space| space.accumulation.get(&Good::Food) != Some(&u32::MAX));
        if !can_place {
            return Err(RuleError::InvalidDecision(
                "Fishing cannot hold Survivalist’s Food".into(),
            ));
        }
        farm_actions::pay_inventory(&mut self.state.players[player].inventory, &food)?;
        let operation = self.operation("action-space-goods-place", Some(cause.event_id))?;
        let mut step = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &operation,
            None,
            Some(player),
            LifecycleEffect::PlaceGoodsOnActionSpace {
                goods: food,
                space: "fishing".into(),
            },
        );
        step.event.action_cause = action_cause;
        self.state.lifecycle.push_front(step);
        Ok(())
    }
    fn finish_lifecycle_work_turn(
        &mut self,
        step: &LifecycleStep,
        player: usize,
        completion: PendingCompletion,
    ) -> Result<(), RuleError> {
        if let PendingCompletion::AdditionalTimingPlacement { frame_id, key } = completion {
            self.state.card_table.expire_occupation_lease(
                crate::occupation_sources::LeaseExpiry::WorkTurnEnd {
                    event_id: step.event.operation.event_id,
                },
            );
            return self.resume_additional_card_placement(frame_id, key);
        }
        if let Some((guest_owner, guest)) = self.delayed_guest_after_person_turn(player) {
            self.state.lifecycle.push_front(step.clone());
            self.open_delayed_guest_offer(guest_owner, guest)?;
        } else {
            self.state.card_table.expire_occupation_lease(
                crate::occupation_sources::LeaseExpiry::WorkTurnEnd {
                    event_id: step.event.operation.event_id,
                },
            );
            match completion {
                PendingCompletion::WorkHandoff => self.handoff_person_turn(player),
                PendingCompletion::PersonPairSecond { resume_player, .. } => {
                    self.handoff_person_pair(resume_player)
                }
                _ => {
                    return Err(RuleError::InvalidDecision(
                        "invalid card turn completion".into(),
                    ));
                }
            }
            if self.state.current_player.is_none() {
                self.open_work_movements();
            }
        }
        Ok(())
    }

    pub(crate) fn backpacker_people(&self, player: usize) -> Vec<WorkerRef> {
        let actor = &self.state.players[player];
        actor
            .family_worker_indexes()
            .filter_map(|index| {
                let worker = WorkerRef::Family { index };
                let space = actor.person_location(worker)?.as_deref()?;
                self.state
                    .spaces
                    .iter()
                    .any(|board| {
                        board.id == space
                            && board.source == crate::action_spaces::ActionSpaceSource::Board
                    })
                    .then_some(worker)
            })
            .collect()
    }

    fn queue_backpacker_replay(
        &mut self,
        queue: &mut VecDeque<LifecycleStep>,
        stay: BackpackerStay,
        cause: &OperationRef,
        phase: Phase,
    ) -> Result<(), RuleError> {
        let replay = self.operation("backpacker-replay", Some(cause.event_id))?;
        queue.push_back(LifecycleStep::new(
            phase,
            self.state.round,
            &replay,
            None,
            Some(stay.source.user()),
            LifecycleEffect::ResolveBackpacker { stay },
        ));
        Ok(())
    }

    fn replay_backpacker(&mut self, stay: BackpackerStay) -> Result<LifecycleResult, RuleError> {
        let BackpackerStay {
            source,
            worker,
            space,
        } = stay;
        let player = source.user();
        let present = self.state.players[player]
            .person_location(worker)
            .is_some_and(|from| from.as_ref() == Some(&space));
        let replay = (!self.state.round.is_multiple_of(2))
            .then(|| self.deferred_board_replay(player, worker, &space))
            .flatten();
        let begging = replay.is_none();
        if let Some(replay) = replay {
            self.begin_deferred_board_replay(player, worker, replay)?;
        } else {
            self.receive_begging(player, crate::begging::BeggingOrigin::Other, 1)?;
            if present {
                *self.state.players[player]
                    .person_location_mut(worker)
                    .expect("present Backpacker family member") = None;
            }
        }
        Ok(LifecycleResult::BackpackerResolved {
            worker,
            space,
            begging,
        })
    }

    fn deferred_board_replay(
        &self,
        player: usize,
        worker: WorkerRef,
        space: &str,
    ) -> Option<BoardPlacement> {
        let placed = self.state.players[player]
            .person_location(worker)?
            .as_deref()?
            == space;
        let board = self
            .state
            .spaces
            .iter()
            .find(|board| board.id == space && board.implementation.usable())?;
        if !placed
            || (!board.refill.is_empty()
                && board.accumulation.is_empty()
                && space != "p5_build_room_or_traveling_players")
            || !(self.printed_space_action_available(player, worker, space)
                || self.marked_space_bake_available(player, space))
        {
            return None;
        }
        Some(BoardPlacement {
            space: board.clone(),
            permission: None,
            fee: self.action_space_fee(player, space).ok()?,
        })
    }

    fn begin_deferred_board_replay(
        &mut self,
        player: usize,
        worker: WorkerRef,
        replay: BoardPlacement,
    ) -> Result<(), RuleError> {
        let turn = self.allocate_id()?;
        let placement = self.allocate_id()?;
        let suspended = std::mem::take(&mut self.state.lifecycle);
        let parent = self.state.pending.take().map(Box::new);
        self.begin_action_resolution(
            WorkerPlacement { player, worker },
            replay.space,
            replay.permission,
            replay.fee,
            PendingCompletion::DeferredBoardAction,
            None,
            Some((turn, placement)),
        )?;
        let pending = self.state.pending.as_mut().expect("deferred board action");
        pending.action_use.retained_worker = Some(worker);
        pending.suspended_lifecycle = suspended;
        pending.suspended_pending = parent;
        Ok(())
    }

    pub(crate) fn footman_person(
        &self,
        player: usize,
        resume: bool,
    ) -> Option<(WorkerRef, String)> {
        let pending = self.state.pending.as_ref()?;
        if pending.player != player || pending.completion != PendingCompletion::WorkHandoff {
            return None;
        }
        if resume {
            let delayed = self.state.round_context.footman.as_ref()?;
            (pending.stage == Stage::Handoff
                && delayed.source.user() == player
                && pending.work_turn_event_id != delayed.turn)
                .then(|| (delayed.worker, delayed.space.clone()))
        } else {
            (pending.stage == Stage::ActionUseBefore
                && self.state.round_context.footman.is_none()
                && matches!(pending.worker, WorkerRef::Family { .. })
                && self.state.spaces.iter().any(|space| {
                    space.id == pending.space
                        && space.source == crate::action_spaces::ActionSpaceSource::Board
                }))
            .then(|| (pending.worker, pending.space.clone()))
        }
    }

    pub(crate) fn footman_available(&self, player: usize, resume: bool) -> bool {
        self.footman_person(player, resume)
            .is_some_and(|(worker, space)| {
                !resume || self.deferred_board_replay(player, worker, &space).is_some()
            })
    }

    pub(crate) fn advance_rounds(&mut self) -> Result<(), RuleError> {
        if self.state.phase == Phase::GameComplete {
            return Err(RuleError::SliceComplete);
        }
        if self.state.lifecycle.is_empty() {
            if self.state.phase != Phase::WorkPhaseComplete {
                return Err(RuleError::NoResolutionPending);
            }
            self.open_work_movements();
            if self.active_work_movement_window().is_some() {
                return Ok(());
            }
            self.plan_round_finish()?;
        }
        if matches!(
            self.state.lifecycle.front().map(|step| &step.effect),
            Some(LifecycleEffect::AwaitPartialHarvestConversion { .. })
        ) {
            self.state.lifecycle.pop_front();
            self.refresh_lifecycle_state();
            return Ok(());
        }
        if let Some(LifecycleEffect::AwaitBreeding { player, scope }) =
            self.state.lifecycle.front().map(|s| &s.effect)
            && self.eligible_breeding(*player, *scope).is_empty()
        {
            self.state.lifecycle.pop_front();
            self.refresh_lifecycle_state();
            return Ok(());
        }
        if self.state.lifecycle.front().is_some_and(|step| matches!(step.effect, LifecycleEffect::AwaitLateSleep { source } if !self.state.card_table.rule_source_live(source))) {
            self.state.lifecycle.pop_front();
            self.refresh_lifecycle_state();
            return Ok(());
        }
        if matches!(
            self.state.lifecycle.front().map(|s| &s.effect),
            Some(
                LifecycleEffect::AwaitLateSleep { .. }
                    | LifecycleEffect::AwaitStoredGoodDeposit { .. }
                    | LifecycleEffect::AwaitBakingMarker { .. }
                    | LifecycleEffect::AwaitMarkedAction { .. }
                    | LifecycleEffect::AwaitOccupationReplacement { .. }
                    | LifecycleEffect::AwaitGovernorSelection { .. }
                    | LifecycleEffect::AwaitAuction { .. }
                    | LifecycleEffect::AwaitPrivateRoundOrder { .. }
                    | LifecycleEffect::AwaitBorrowedPrivateRoundOrder { .. }
                    | LifecycleEffect::AwaitFutureRoundOrder { .. }
                    | LifecycleEffect::AwaitDelayedGuest { .. }
                    | LifecycleEffect::AwaitGrainSale { .. }
                    | LifecycleEffect::AwaitTableConversion { .. }
                    | LifecycleEffect::AwaitFenceMarker { .. }
                    | LifecycleEffect::AwaitBeggingLetter { .. }
                    | LifecycleEffect::AwaitImmediateCardChoice { .. }
                    | LifecycleEffect::AwaitNightWatchExchange { .. }
                    | LifecycleEffect::AwaitMonasticGuest { .. }
                    | LifecycleEffect::AwaitImmediateRemodel { .. }
                    | LifecycleEffect::AwaitImmediateAnimalPurchase { .. }
                    | LifecycleEffect::AwaitCropWithdrawal { .. }
                    | LifecycleEffect::AwaitHarvestUse { .. }
                    | LifecycleEffect::AwaitFeed { .. }
                    | LifecycleEffect::AwaitHousing { .. }
                    | LifecycleEffect::AwaitBreeding { .. }
                    | LifecycleEffect::AwaitBake { .. }
                    | LifecycleEffect::AwaitTiming { .. }
            )
        ) {
            return Err(RuleError::DecisionRequired);
        }
        let mut step = self
            .state
            .lifecycle
            .pop_front()
            .expect("planned lifecycle step");
        self.state.phase = step.phase;
        let mut emit = true;
        let claimed_food = matches!(&step.effect, LifecycleEffect::ReceiveClaimedFood { .. });
        let receipt_from = match &step.effect {
            LifecycleEffect::ReceiveAbility { from, .. } => from.clone(),
            _ => GoodsSource::GeneralStock,
        };
        let material_receipt = step.event.operation.target == "goods-receive"
            && step.event.boundary.is_none()
            && self.state.card_table.effect_is_active(CardId::CardPlayer);
        let previous_received = material_receipt
            .then(|| {
                self.action_receipt_facts().map(|fact| {
                    (
                        fact.goods.received.clone(),
                        fact.advance.map(|advance| advance.status),
                    )
                })
            })
            .flatten();
        match step.effect {
            LifecycleEffect::DispatchDeferredConversionOutputs { owner } => {
                let mut queue = VecDeque::new();
                self.queue_deferred_conversion_outputs(
                    &mut queue,
                    step.phase,
                    step.event.round,
                    &step.event.operation,
                    owner,
                )?;
                queue.append(&mut self.state.lifecycle);
                self.state.lifecycle = queue;
                emit = false;
            }
            LifecycleEffect::PlanLateSleepChoices => {
                let mut choices = VecDeque::new();
                self.queue_late_sleep_choices(&mut choices, &step.event.operation)?;
                choices.append(&mut self.state.lifecycle);
                self.state.lifecycle = choices;
                emit = false;
            }
            LifecycleEffect::AwaitLateSleep { .. } => return Err(RuleError::DecisionRequired),
            LifecycleEffect::FulfillDeferredConversionOutput { output } => {
                step.event.result = Some(self.fulfill_deferred_conversion_output(output)?);
            }
            LifecycleEffect::MarkMajorFood {
                source,
                improvements,
            } => {
                self.validate_major_food_marker_source(source)?;
                step.event.result = Some(LifecycleResult::MajorFoodMarkers {
                    source,
                    improvements,
                });
            }
            LifecycleEffect::HungerWallPayment {
                player,
                source,
                person,
            } => {
                self.complete_hunger_wall_payment(player, source, person, &step.event.operation)?;
                step.event.result = Some(LifecycleResult::HungerWallPayment {
                    source,
                    player,
                    person,
                });
            }
            LifecycleEffect::BeginGolemSecondAction { repeat, first } => {
                self.begin_refilled_golem_action(repeat, *first)?;
                emit = false;
            }
            LifecycleEffect::RefillGolemAction { repeat, space } => {
                let goods = self.refill_golem_action(&repeat, &space)?;
                step.event.result = Some(LifecycleResult::GolemRefill {
                    repeat,
                    space,
                    goods,
                });
            }
            LifecycleEffect::ExchangeGiftSheep { source } => {
                let player = source.owner;
                if self.state.players[player].gift_sheep.first() != Some(&source)
                    || self.vegetarian_animal_food_forbidden(player)
                {
                    return Err(RuleError::InvalidDecision(
                        "gift sheep is unavailable".into(),
                    ));
                }
                self.state.players[player].gift_sheep.remove(0);
                let food = self.state.players[player]
                    .inventory
                    .entry(Good::Food)
                    .or_default();
                *food = food
                    .checked_add(2)
                    .ok_or_else(|| RuleError::InvalidDecision("food count overflow".into()))?;
            }
            LifecycleEffect::AwaitStoredGoodDeposit { .. } => {
                return Err(RuleError::DecisionRequired);
            }
            LifecycleEffect::ChangeStoredGood {
                source,
                good,
                amount,
                change,
            } => {
                self.change_stored_good(
                    source,
                    good,
                    amount,
                    change,
                    step.event.operation.event_id,
                )?;
                if let crate::stored_goods::StoredGoodChange::AccountantPurchase {
                    product, ..
                } = change
                {
                    self.queue_card_receipts(
                        source.card,
                        source.event_id,
                        step.event.operation.event_id,
                        vec![(source.owner, goods(&[(product, 1)]))],
                        step.event.action_cause,
                    )?;
                }
                if source.card == CardId::PineForest
                    && matches!(
                        change,
                        crate::stored_goods::StoredGoodChange::SupplyDeposit { .. }
                    )
                {
                    self.queue_pine_forest_release(source, &step.event.operation)?;
                }
                step.event.result = Some(LifecycleResult::StoredGoodChange {
                    source,
                    good,
                    amount,
                    change,
                });
            }
            LifecycleEffect::WithdrawStoredGood {
                source,
                good,
                amount,
                bundle_id,
            } => {
                self.withdraw_stored_good_body(source, good, amount)?;
                step.event.result = Some(LifecycleResult::ImmediateCardReceipt {
                    stored_food: None,
                    bundle_id,
                    card: source.card,
                    activation_event_id: source.event_id,
                    from: GoodsSource::CardStock {
                        card: source.card,
                        activation_event_id: source.event_id,
                    },
                    goods: goods(&[(good, amount)]),
                });
            }
            LifecycleEffect::PlanEarlyHarvestBreeding => {
                self.plan_early_harvest_breeding(&step.event.operation)?;
                emit = false;
            }
            LifecycleEffect::PlanAlmanacEarlyBreeding {
                source,
                breeding_event_id,
            } => {
                self.plan_almanac_early_breeding(source, breeding_event_id)?;
                emit = false;
            }
            LifecycleEffect::SelectMoochPeer {
                source,
                other_player,
            } => {
                let access =
                    self.select_mooch_player(source, other_player, &step.event.operation)?;
                step.event.result = Some(LifecycleResult::MoochSelection { access });
            }
            LifecycleEffect::GrowAdultFamily {
                player,
                source,
                backyard_corner,
                field_shelter,
            } => {
                let fact =
                    self.grow_adult_family_body(player, source, backyard_corner, field_shelter)?;
                step.event.result = Some(LifecycleResult::FamilyGrowth {
                    fact,
                    prior_work_trace_len: self.state.trace.len(),
                });
            }
            LifecycleEffect::PayWorkMovement {
                source,
                action_event_id,
            } => {
                let goods =
                    self.pay_work_movement_body(source, action_event_id, &step.event.operation)?;
                step.event.result = Some(LifecycleResult::Payment { goods });
            }
            LifecycleEffect::ReturnChoirBoyResource {
                player,
                source,
                good,
                amount,
            } => {
                step.event.result = Some(LifecycleResult::Payment {
                    goods: self.return_choir_boy_resource_body(player, source, good, amount)?,
                });
            }
            LifecycleEffect::ReturnPersonalGood {
                player,
                source,
                good,
                amount,
            } => {
                self.return_personal_good_body(
                    player,
                    source,
                    good,
                    amount,
                    &step.event.operation,
                )?;
                step.event.result = Some(LifecycleResult::Payment {
                    goods: goods(&[(good, amount)]),
                });
            }
            LifecycleEffect::RestoreDecisionPlayer { player } => {
                self.state.current_player = player;
                emit = false;
            }
            LifecycleEffect::ChapelExchange {
                player,
                source,
                amount,
            } => {
                self.complete_chapel(player, source, amount, &step.event.operation)?;
                step.event.result = Some(LifecycleResult::ChapelExchange {
                    source,
                    player,
                    stones: amount,
                });
            }
            LifecycleEffect::SkipWorkTurn {
                player,
                source,
                good,
            } => {
                step.event.result = Some(self.resolve_work_turn_skip(
                    player,
                    source,
                    good,
                    &step.event.operation,
                )?);
            }
            LifecycleEffect::PaySunriseCattle {
                player,
                source,
                skip_event_id,
            } => {
                step.event.result = Some(LifecycleResult::Payment {
                    goods: self.pay_sunrise_cattle(player, source, skip_event_id)?,
                });
            }
            LifecycleEffect::ReceiveWorkTurnSkip {
                player,
                bundle_id,
                source,
                skip_event_id,
                good,
            } => {
                let goods = self.receive_work_turn_skip(
                    player,
                    source,
                    skip_event_id,
                    good,
                    &step.event.operation,
                )?;
                if crate::animal_actions::has_animals(&goods) {
                    self.open_housing(player, step.event.operation.clone(), 1, None);
                }
                step.event.result = Some(LifecycleResult::WorkTurnSkipReceipt {
                    bundle_id,
                    source,
                    skip_event_id,
                    goods,
                });
            }
            LifecycleEffect::HonorOysterSkip {
                player,
                award_event_id,
            } => {
                if !self.has_available_family(player)
                    || self.owed_oyster_skip(player) != Some(award_event_id)
                {
                    return Err(RuleError::InvalidDecision(
                        "oyster work-turn skip is unavailable".into(),
                    ));
                }
                self.honor_oyster_skip(player, award_event_id)?;
                step.event.result = Some(LifecycleResult::OysterEaterSkip { award_event_id });
            }
            LifecycleEffect::EndSkippedWorkTurn { player } => {
                self.finish_lifecycle_work_turn(&step, player, PendingCompletion::WorkHandoff)?;
                emit = false;
            }
            LifecycleEffect::ArrangeBoardActions { source } => {
                step.event.result = Some(self.draw_green_action_layout(source)?);
            }
            LifecycleEffect::DrawHomoLudensSpace { source } => {
                if self.homo_ludens_source() == Some(source) {
                    let space = self.draw_homo_ludens_space(source)?;
                    step.event.result = Some(LifecycleResult::HomoLudensSpace { source, space });
                } else {
                    emit = false;
                }
            }
            LifecycleEffect::PaySuffragettePair { source, placement } => {
                step.event.result = Some(LifecycleResult::Payment {
                    goods: self.pay_suffragette_pair(source, placement)?,
                });
            }
            LifecycleEffect::PayCardWorkerFood { source, person } => {
                step.event.result = Some(LifecycleResult::Payment {
                    goods: self.pay_card_worker_food(source, person)?,
                });
            }
            LifecycleEffect::PlacePersonOnCard {
                source,
                person,
                bonus_points,
                pair_source,
            } => {
                if let Some(pair_source) = pair_source {
                    if pair_source.user() != source.user() {
                        return Err(RuleError::InvalidDecision(
                            "person pair source owner changed".into(),
                        ));
                    }
                    self.validate_person_pair_source(pair_source)?;
                }
                let worker = self
                    .resolve_worker_identity(source.user(), person)
                    .ok_or_else(|| RuleError::InvalidDecision("placing person changed".into()))?;
                self.require_available_person(source.user(), worker)?;
                if self.card_worker_quote(source.user(), source.card())? != (source, bonus_points) {
                    return Err(RuleError::InvalidDecision(
                        "card placement source changed".into(),
                    ));
                }
                if !self.card_person_eligible(source.user(), worker, source.card())
                    || !self.card_worker_food_paid(source, person, step.event.operation.event_id)
                {
                    return Err(RuleError::InvalidDecision(
                        "card placement eligibility or payment changed".into(),
                    ));
                }
                if source.card() == CardId::GoldenEarring {
                    self.deposit_golden_earring_grain(source)?;
                }
                if source.card() == CardId::Chef {
                    if pair_source.is_some() {
                        return Err(RuleError::InvalidDecision(
                            "Chef requires the first Family member and a separate turn".into(),
                        ));
                    }
                    let WorkerRef::Family { index } = worker else {
                        unreachable!("qualified Chef placement")
                    };
                    let first_person = !self.has_placed_person_this_round(source.user());
                    self.state.players[source.user()]
                        .guest_workers
                        .push(GuestWorker {
                            timing: worker_availability::GuestPlacementTiming::Chef {
                                source,
                                family_index: index,
                                first_person,
                            },
                            use_decision: worker_availability::GuestUseDecision::Accepted,
                            round: self.state.round,
                            space: None,
                        });
                    self.queue_card_receipts(
                        source.card(),
                        source.physical().activation_event_id,
                        step.event.operation.event_id,
                        vec![(source.user(), goods(&[(Good::Food, 2)]))],
                        None,
                    )?;
                }
                if source.card() == CardId::Collector {
                    self.record_source_use(source.use_key(), step.event.operation.parent_event_id)?;
                    let receipt =
                        self.operation("begging-receive", Some(step.event.operation.event_id))?;
                    self.state.lifecycle.push_front(LifecycleStep::new(
                        step.phase,
                        step.event.round,
                        &receipt,
                        None,
                        Some(source.user()),
                        LifecycleEffect::ReceiveCollectorBegging { source },
                    ));
                }
                step.event.result = Some(LifecycleResult::CardWorkerPlacement {
                    source,
                    person,
                    bonus_points,
                });
                if self.state.phase == Phase::Work {
                    self.capture_regular_placement(source.user());
                }
            }
            LifecycleEffect::EndCardWorkTurn { source, completion } => {
                if let PendingCompletion::PhaseGuestAction {
                    frame_id,
                    key,
                    guest_index,
                    ..
                } = completion
                {
                    self.finish_phase_guest_action(source.user(), guest_index, frame_id, key)?;
                } else {
                    self.retire_speculoos_card_guest(source.user(), step.event.operation.event_id);
                    self.finish_lifecycle_work_turn(&step, source.user(), completion)?;
                }
                emit = false;
            }
            LifecycleEffect::AwardCardPoints {
                source,
                bonus_points,
            } => {
                if source.card == CardId::Neutrality && self.sleeps_late(source.owner) {
                    emit = false;
                } else {
                    step.event.result = Some(LifecycleResult::CardPoints {
                        source,
                        bonus_points,
                    });
                }
            }
            LifecycleEffect::ClaimActionSpace {
                player,
                source,
                space,
            } => {
                let claim = self.claim_action_space(player, source, space)?;
                step.event.result = Some(LifecycleResult::ActionSpaceClaim { claim });
            }
            LifecycleEffect::CompleteTableConversion { offer } => {
                if crate::animal_actions::has_animals(&offer.input) && self.resolving_breeding() {
                    if self.early_newborn_budget(offer.player).is_none()
                        || offer.output.get(&Good::Food).copied().unwrap_or(0) == 0
                    {
                        return Err(RuleError::InvalidDecision(
                            "animals are protected during breeding".into(),
                        ));
                    }
                    self.validate_early_newborn_conversion(offer.player, &offer.input)?;
                }
                self.require_permitted_conversion(offer.player, &offer.input, &offer.output)?;
                let mut inventory = self.state.players[offer.player].inventory.clone();
                farm_actions::pay_inventory(&mut inventory, &offer.input)?;
                for (&good, &amount) in &offer.output {
                    inventory
                        .get(&good)
                        .copied()
                        .unwrap_or(0)
                        .checked_add(amount)
                        .ok_or_else(|| {
                            RuleError::InvalidDecision("table conversion output overflow".into())
                        })?;
                }
                add_goods(&mut inventory, &offer.output);
                self.state.players[offer.player].inventory = inventory;
                step.event.result = Some(LifecycleResult::TableConversion {
                    source: offer.offer.source,
                    input: offer.input,
                    output: offer.output,
                    bonus_points: offer.bonus_points,
                });
            }
            LifecycleEffect::ReceiveDeferredActionBundle { source } => {
                step.event.result =
                    Some(self.receive_deferred_action_bundle(&source, &step.event.operation)?);
            }
            LifecycleEffect::RequestFutureRounds { source } => {
                self.request_future_rounds(
                    source,
                    step.event.operation.event_id,
                    step.event.action_cause,
                )?;
            }
            LifecycleEffect::InspectPrivateRounds { source } => {
                if step.event.boundary.is_some() || step.event.actor != Some(source.user()) {
                    return Err(RuleError::InvalidDecision(
                        "private round inspection must resolve at its body".into(),
                    ));
                }
                let count = self.reveal_private_round_order(
                    source,
                    &step.event.operation,
                    step.event.action_cause,
                )?;
                step.event.result = Some(LifecycleResult::PrivateRoundInspection { source, count });
            }
            LifecycleEffect::RevealNextRoundForOwner { source } => {
                let schedule = self.reveal_next_round_for_owner(&source)?;
                step.event.result = Some(LifecycleResult::FutureRoundCards {
                    schedule: vec![schedule],
                });
            }
            LifecycleEffect::RevealFutureRounds { reveal } => {
                self.reveal_future_rounds(&reveal)?;
                step.event.result = Some(LifecycleResult::FutureRoundCards {
                    schedule: reveal.schedule,
                });
            }
            LifecycleEffect::MoveToBothy { source, worker } => {
                let player = source.source.user();
                if source.card() != CardId::GardenersBothy
                    || !self.ability_payment_active(player, &source)
                    || self
                        .bothy_visitor(player, source.trigger_event_id)
                        .is_none_or(|(visitor, _)| visitor != worker)
                {
                    return Err(RuleError::InvalidDecision(
                        "Bothy visitor is no longer on the action space".into(),
                    ));
                }
                let person = self
                    .worker_identity(player, worker)
                    .expect("qualified visitor");
                *self.state.players[player]
                    .person_location_mut(worker)
                    .expect("qualified visitor") = None;
                step.event.result = Some(LifecycleResult::MovedToBothy { source, person });
            }
            LifecycleEffect::RowToFishing { source, worker } => {
                let owner = source.source.user();
                if source.card() != CardId::RowBoat
                    || !self.ability_payment_active(owner, &source)
                    || !self.row_boat_people(owner).contains(&worker)
                {
                    return Err(RuleError::InvalidDecision(
                        "rower is no longer eligible".into(),
                    ));
                }
                let place = self.state.players[owner]
                    .person_location_mut(worker)
                    .expect("eligible rower has a position");
                let from = place
                    .replace("fishing".into())
                    .expect("eligible rower has been placed");
                if !matches!(&step.event.subject,Some(LifecycleSubject::Worker { from: original, .. }) if *original == from)
                {
                    return Err(RuleError::InvalidDecision(
                        "rower moved away from its original space".into(),
                    ));
                }
                step.event.result = Some(LifecycleResult::RowedToFishing {
                    source,
                    worker,
                    from,
                });
            }
            LifecycleEffect::HoldBackpacker { source, worker } => {
                let player = source.source.user();
                if !self.ability_payment_active(player, &source)
                    || !self.backpacker_people(player).contains(&worker)
                    || self.state.round_context.backpacker.is_some()
                {
                    return Err(RuleError::InvalidDecision(
                        "Backpacker must keep one placed family member".into(),
                    ));
                }
                let space = self.state.players[player]
                    .person_location(worker)
                    .and_then(|space| space.clone())
                    .expect("placed Backpacker worker");
                self.state.round_context.backpacker = Some(BackpackerStay {
                    source: source.source,
                    worker,
                    space: space.clone(),
                });
                step.event.result = Some(LifecycleResult::BackpackerStayed { worker, space });
            }
            LifecycleEffect::ResolveBackpacker { stay } => {
                step.event.result = Some(self.replay_backpacker(stay)?)
            }
            LifecycleEffect::Footman { source, resume } => {
                let player = source.source.user();
                let (worker, space) = self
                    .footman_person(player, resume)
                    .filter(|_| self.ability_payment_active(player, &source))
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("Footman lost its active placement".into())
                    })?;
                if resume {
                    let replay = self
                        .deferred_board_replay(player, worker, &space)
                        .ok_or_else(|| RuleError::NoLegalAction(space.clone()))?;
                    self.state.round_context.footman = None;
                    self.begin_deferred_board_replay(player, worker, replay)?;
                    step.event.result = Some(LifecycleResult::FootmanResolved {
                        worker,
                        space,
                        begging: false,
                    });
                } else {
                    let pending = self
                        .state
                        .pending
                        .as_mut()
                        .expect("Footman qualifying placement");
                    self.state.round_context.footman = Some(FootmanTurn {
                        source: source.source,
                        worker,
                        space: space.clone(),
                        turn: pending.work_turn_event_id,
                    });
                    pending.stage = Stage::Handoff;
                    step.event.result = Some(LifecycleResult::FootmanDeferred { worker, space });
                }
            }
            LifecycleEffect::ExpireFootman => {
                let delayed = self.state.round_context.footman.take().ok_or_else(|| {
                    RuleError::InvalidDecision("Footman has no action to expire".into())
                })?;
                self.receive_begging(
                    delayed.source.user(),
                    crate::begging::BeggingOrigin::Other,
                    1,
                )?;
                step.event.result = Some(LifecycleResult::FootmanResolved {
                    worker: delayed.worker,
                    space: delayed.space,
                    begging: true,
                });
            }
            LifecycleEffect::PlaceRoomMarker { source, room } => {
                self.commit_room_marker(&source, room)?;
                step.event.result = Some(LifecycleResult::RoomMarkerPlacement { source, room });
            }
            LifecycleEffect::ExchangeNurseryReed { source, payment } => {
                step.event.result = Some(self.exchange_nursery_reed(source, payment)?);
            }
            LifecycleEffect::AidFoodlessPlayer {
                source,
                recipient,
                reward,
            } => {
                let player = source.source.user();
                if !self.foodless_aid_offer_active(&source, recipient, reward) {
                    return Err(RuleError::InvalidDecision(
                        "food aid lost its active offer".into(),
                    ));
                }
                let food = goods(&[(Good::Food, 1)]);
                farm_actions::pay_inventory(&mut self.state.players[player].inventory, &food)?;
                self.state.players[recipient]
                    .inventory
                    .insert(Good::Food, 1);
                self.queue_rule_card_receipts(
                    source.source,
                    step.event.operation.event_id,
                    vec![(player, goods(&[(reward, 1)]))],
                    step.event.action_cause,
                )?;
                step.event.result = Some(LifecycleResult::PlayerTransfer {
                    recipient,
                    goods: food,
                });
            }
            LifecycleEffect::PayPlayerFoodForPoints { source, trade } => {
                if step.event.actor != Some(trade.payer)
                    || self.active_player_food_for_points(trade.payer, &source) != Some(trade)
                {
                    return Err(RuleError::InvalidDecision(
                        "player payment lost its active offer".into(),
                    ));
                }
                if trade.payer != trade.recipient {
                    let payment = goods(&[(Good::Food, trade.food)]);
                    let mut payer_stock = self.state.players[trade.payer].inventory.clone();
                    let mut recipient_stock = self.state.players[trade.recipient].inventory.clone();
                    farm_actions::pay_inventory(&mut payer_stock, &payment)?;
                    crate::shared_conversions::checked_receive(&mut recipient_stock, &payment)?;
                    self.state.players[trade.payer].inventory = payer_stock;
                    self.state.players[trade.recipient].inventory = recipient_stock;
                }
                step.event.result = Some(LifecycleResult::PlayerFoodForPoints { source, trade });
            }
            LifecycleEffect::AwardAbilityPoints {
                source,
                bonus_points,
            } => {
                if bonus_points == 0 || !self.ability_payment_active(source.source.user(), &source)
                {
                    return Err(RuleError::InvalidDecision(
                        "point award lost its active ability source".into(),
                    ));
                }
                let player = source.source.user();
                if source.card() == CardId::Cockaigne {
                    let mut required_stock = self.state.players[player].inventory.clone();
                    if bonus_points != 7
                        || source.trigger_event_id != self.state.round_context.work_id
                        || self.state.round_context.cockaigne_work_skip.is_some()
                        || self.has_placed_person_this_round(player)
                        || farm_actions::pay_inventory(
                            &mut required_stock,
                            &cards::cockaigne_requirements(),
                        )
                        .is_err()
                    {
                        return Err(RuleError::InvalidDecision(
                            "Cockaigne requires its qualifying household at work start".into(),
                        ));
                    }
                    self.state.round_context.cockaigne_work_skip = Some(source.source);
                }
                step.event.result = Some(if source.card() == CardId::OysterEater {
                    let skip_owed = self.has_available_family(player);
                    if skip_owed {
                        self.state
                            .round_context
                            .oyster_skip_awards
                            .entry(player)
                            .or_default()
                            .push(step.event.operation.event_id);
                    }
                    LifecycleResult::OysterEaterPoint {
                        source,
                        bonus_points,
                        skip_owed,
                    }
                } else {
                    LifecycleResult::AbilityPoints {
                        source,
                        bonus_points,
                    }
                });
            }
            LifecycleEffect::CollectTravelingFood {
                payer,
                source,
                bundle_id,
            } => {
                if !self.traveling_food_fee_active(payer, &source) {
                    return Err(RuleError::InvalidDecision(
                        "Traveling Players fee lost its action".into(),
                    ));
                }
                let player = source.source.user();
                let paid = u32::from(self.unreserved_action_food(payer) > 0);
                self.state.players[player]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(paid + 1)
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("Traveling Players receipt overflow".into())
                    })?;
                let food = goods(&[(Good::Food, 1)]);
                if paid > 0 {
                    farm_actions::pay_inventory(&mut self.state.players[payer].inventory, &food)?;
                    add_goods(&mut self.state.players[player].inventory, &food);
                    step.event.result = Some(LifecycleResult::AbilityReceipt {
                        bundle_id,
                        source: source.clone(),
                        from: GoodsSource::PlayerStock { player: payer },
                        goods: food.clone(),
                    });
                }
                self.queue_follow_up_receipt(
                    player,
                    source,
                    food,
                    GoodsSource::GeneralStock,
                    &step.event.operation,
                )?;
            }
            LifecycleEffect::CollectGrowthFood {
                player,
                payer,
                bundle_id,
                source,
            } => {
                let eligible = self.growth_food_fee_active(player, payer, &source);
                if !eligible {
                    return Err(RuleError::InvalidDecision(
                        "growth fee lost its successful source".into(),
                    ));
                }
                let paid = self.state.players[payer]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0)
                    .min(1);
                let begging = 1 - paid;
                let received = self.state.players[player]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(1)
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("growth fee receipt overflow".into())
                    })?;
                let mut payment = Inventory::new();
                if paid > 0 {
                    payment.insert(Good::Food, paid);
                }
                farm_actions::pay_inventory(&mut self.state.players[payer].inventory, &payment)?;
                self.receive_begging(payer, BeggingOrigin::Other, begging)?;
                self.state.players[player]
                    .inventory
                    .insert(Good::Food, received);
                let from = if paid > 0 {
                    GoodsSource::PlayerStock { player: payer }
                } else {
                    GoodsSource::GeneralStock
                };
                let goods = goods(&[(Good::Food, 1)]);
                self.record_action_receipt(step.event.action_cause, player, &goods);
                step.event.result = Some(LifecycleResult::GrowthFoodTransfer {
                    bundle_id,
                    source,
                    payer,
                    paid,
                    begging,
                    from,
                    goods,
                });
            }
            LifecycleEffect::TakeFirstWorkTurn {
                player,
                recipient,
                fee,
                source,
            } => {
                if self.sleeps_late(player) || !self.ability_payment_active(player,&source) || recipient != self.state.round_starting_player
                    || recipient == player
                    || !self.has_available_family(player)
                    || self
                        .state
                        .round_context
                        .early_work_turns
                        .iter()
                        .any(|turn| {
                            matches!(turn, crate::early_work_turns::EarlyWorkTurn::Taster {player:queued} if *queued==player)
                        })
                {
                    return Err(RuleError::InvalidDecision(
                        "first-turn transfer is no longer eligible".into(),
                    ));
                }
                let payment = goods(&[(Good::Food, fee)]);
                let current = self.state.players[recipient]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0);
                let received = current
                    .checked_add(fee)
                    .ok_or_else(|| RuleError::InvalidDecision("transfer overflow".into()))?;
                farm_actions::pay_inventory(&mut self.state.players[player].inventory, &payment)?;
                self.state.players[recipient]
                    .inventory
                    .insert(Good::Food, received);
                self.state
                    .round_context
                    .early_work_turns
                    .push_back(crate::early_work_turns::EarlyWorkTurn::Taster { player });
                step.event.result = Some(LifecycleResult::PlayerTransfer {
                    recipient,
                    goods: payment,
                });
            }
            LifecycleEffect::PlantSupplyGrain { source } => {
                let player = source.source.user();
                let active = self
                    .in_flight_ability_operation(&source)
                    .is_some_and(|operation| operation.target == "action-use");
                if source.card() != CardId::Boatswain
                    || !active
                    || self.state.pending.as_ref().is_none_or(|pending| {
                        pending.player != player
                            || pending.space != "fishing"
                            || pending.action_event_id != source.trigger_event_id
                    })
                {
                    return Err(RuleError::InvalidDecision(
                        "lost Boatswain Fishing grounds".into(),
                    ));
                }
                let actor = &mut self.state.players[player];
                let before = actor.farm.clone();
                let mut after = before.clone();
                let stacks = after
                    .plant_supply_grain()
                    .map_err(|error| RuleError::InvalidFarmPlan(error.to_string()))?;
                let result = LifecycleResult::CropPlacement {
                    source,
                    stacks,
                    amount: 1,
                    before: Box::new(before),
                    after: Box::new(after.clone()),
                    before_card_crops: Box::new(actor.card_crops.clone()),
                    after_card_crops: Box::new(actor.card_crops.clone()),
                };
                actor.farm = after;
                if let Some(next) = self.state.lifecycle.iter_mut().find(|queued| {
                    queued.event.operation == step.event.operation
                        && queued.event.boundary == Some(Boundary::After)
                }) {
                    next.event.result = Some(result.clone());
                }
                step.event.result = Some(result);
            }
            LifecycleEffect::PlaceCrops {
                player,
                source,
                stacks,
                amount,
            } => {
                let result = self.place_crop_bonus(player, source, stacks, amount)?;
                if let Some(after) = self.state.lifecycle.iter_mut().find(|queued| {
                    queued.event.operation == step.event.operation
                        && queued.event.boundary == Some(Boundary::After)
                }) {
                    after.event.result = Some(result.clone());
                }
                step.event.result = Some(result);
            }
            LifecycleEffect::DrawContortionistResources { source } => {
                let drawn = self.draw_contortionist_resources(
                    &source,
                    &step.event.operation,
                    step.event.action_cause,
                )?;
                step.event.result = Some(LifecycleResult::ContortionistDraw { source, drawn });
            }
            LifecycleEffect::EastIndiaCompanyDraw { source } => {
                let good = self.draw_east_india_company(&source, &step.event.operation)?;
                step.event.result = Some(LifecycleResult::EastIndiaCompanyDraw { source, good });
            }
            LifecycleEffect::PoorhouseDraw { source } => {
                let (recipient, random) =
                    self.poorhouse_draw(source.clone(), &step.event.operation)?;
                step.event.result = Some(LifecycleResult::PoorhouseDraw {
                    source,
                    recipient,
                    random,
                });
            }
            LifecycleEffect::DrawAnimals { player, source } => {
                let (drawn, kept) = self.draw_veterinarian(player, &source)?;
                if let Some(animal) = kept {
                    self.queue_follow_up_receipt(
                        player,
                        source.clone(),
                        goods(&[(animal, 1)]),
                        GoodsSource::GeneralStock,
                        &step.event.operation,
                    )?;
                }
                step.event.result = Some(LifecycleResult::AnimalDraw {
                    source,
                    drawn,
                    kept,
                });
            }
            LifecycleEffect::FarmCardMovement {
                player,
                source,
                movement,
            } => {
                let (before, after) = self.move_card_farm(player, &source, &movement)?;
                if matches!(movement, FarmCardMovement::PlaceBackyardWell { .. }) {
                    self.state
                        .card_table
                        .create_reservations(card_table::ReservationBatch {
                            owner: player,
                            source: CardId::BackyardWell,
                            source_activation_event_id: source
                                .source
                                .physical()
                                .activation_event_id,
                            cause_event_id: step.event.operation.event_id,
                            created_round: self.state.round,
                            receipts: cards::backyard_well_receipts(self.state.round),
                            repeat: cards::ScheduleRepeat::OncePerSource,
                        })
                        .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
                }
                if let FarmCardMovement::PlaceHopsField { fences, .. } = &movement {
                    self.queue_hops_receipt(
                        player,
                        source.clone(),
                        *fences,
                        &step.event.operation,
                    )?;
                }
                if matches!(movement, FarmCardMovement::ReturnAlmStable { .. }) {
                    self.queue_follow_up_receipt(
                        player,
                        source.clone(),
                        goods(&[(Good::Cattle, 1)]),
                        GoodsSource::GeneralStock,
                        &step.event.operation,
                    )?;
                } else if !matches!(
                    movement,
                    FarmCardMovement::PlaceBackyardWell { .. }
                        | FarmCardMovement::PlaceBonfire { .. }
                        | FarmCardMovement::BurnBonfire {}
                        | FarmCardMovement::PlaceSkybridge { .. }
                ) {
                    self.invalidate_housing(player);
                    if self.state.players[player].housing_pending {
                        self.open_housing(
                            player,
                            step.event.operation.clone(),
                            0,
                            step.event.action_cause,
                        );
                    }
                }
                step.event.result = Some(LifecycleResult::CardFarmMovement {
                    source,
                    movement,
                    before: Box::new(before),
                    after: Box::new(after),
                });
            }
            LifecycleEffect::CardAnimals {
                player,
                source,
                movement,
            } => {
                let redemption = if matches!(movement, CardAnimalMovement::RedeemConverted {}) {
                    self.converted_animal_redemption(player)
                } else {
                    None
                };
                self.move_card_animals(player, &source, &movement)?;
                if let Some(food) = redemption {
                    self.queue_follow_up_receipt(
                        player,
                        source.clone(),
                        goods(&[(Good::Food, food)]),
                        GoodsSource::CardStock {
                            card: source.card(),
                            activation_event_id: source.activation_event_id(),
                        },
                        &step.event.operation,
                    )?;
                }
                step.event.result = Some(LifecycleResult::CardAnimals { source, movement });
            }
            LifecycleEffect::AdoptNewborns {
                player,
                source,
                workers,
            } => {
                let definition = cards::card(source.card())
                    .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
                let Some(ability_index) = source.key.ability_index() else {
                    return Err(RuleError::InvalidDecision(
                        "adoption requires an ability".into(),
                    ));
                };
                if !matches!(
                    definition.abilities.get(usize::from(ability_index)),
                    Some(cards::Ability {
                        effect: cards::AbilityEffect::AdoptNewborns,
                        ..
                    })
                ) || !self.ability_payment_active(player, &source)
                    || !self.newborn_adoption_matches_trigger(&source, &workers)
                    || !self
                        .state
                        .card_table
                        .rule_cards(player)
                        .is_ok_and(|owned| owned.contains(&source.card()))
                    || !self
                        .state
                        .card_table
                        .activation(source.card())
                        .is_some_and(|activation| {
                            activation.event_id == source.activation_event_id()
                        })
                    || workers.is_empty()
                    || workers.windows(2).any(|pair| pair[0] >= pair[1])
                    || workers
                        .iter()
                        .any(|worker| !self.state.players[player].newborns.contains(worker))
                {
                    return Err(RuleError::InvalidDecision(
                        "newborn adoption is no longer valid".into(),
                    ));
                }
                let worked_admission =
                    self.state
                        .trace
                        .iter()
                        .rev()
                        .find(|entry| {
                            entry.operation.as_ref().is_some_and(|operation| {
                                operation.event_id == source.trigger_event_id
                            }) && entry.family.is_some()
                        })
                        .and_then(|entry| entry.family.as_ref())
                        .and_then(|fact| fact.reed_hut_admission.as_ref())
                        .filter(|admission| {
                            admission.space_before.is_some()
                                || self
                                    .person_on_card(
                                        player,
                                        WorkerRef::Family {
                                            index: admission.family_worker,
                                        },
                                    )
                                    .is_some()
                        })
                        .map(|admission| admission.family_worker);
                let actor = &mut self.state.players[player];
                let food_before = actor.inventory.get(&Good::Food).copied().unwrap_or(0);
                let food_after =
                    food_before
                        .checked_sub(workers.len() as u32)
                        .ok_or_else(|| {
                            RuleError::InvalidDecision(
                                "adoption requires one food per newborn".into(),
                            )
                        })?;
                farm_actions::pay_inventory(
                    &mut actor.inventory,
                    &goods(&[(Good::Food, workers.len() as u32)]),
                )?;
                for worker in &workers {
                    actor.newborns.remove(worker);
                    if worked_admission != Some(*worker) {
                        actor.workers[*worker] = None;
                    }
                }
                step.event.result = Some(LifecycleResult::NewbornAdoption {
                    source,
                    workers,
                    food_before,
                    food_after,
                });
            }
            LifecycleEffect::VillageSchoolDiscount {
                player,
                source,
                resource,
                position,
            } => {
                step.event.result = Some(self.commit_village_school_discount(
                    player,
                    source,
                    position,
                    resource,
                    &step.event.operation,
                )?);
            }
            LifecycleEffect::DiscardMinorsForFood {
                player,
                source,
                choice,
            } => {
                let count =
                    self.commit_minor_food_discard(player, &source, choice, &step.event.operation)?;
                step.event.result = Some(LifecycleResult::MinorFoodDiscard {
                    source: source.source,
                    count,
                });
            }
            LifecycleEffect::DiscardMinorForBuildingMaterial {
                player,
                source,
                choice,
            } => {
                self.commit_minor_material_choice(
                    player,
                    source.clone(),
                    choice,
                    &step.event.operation,
                )?;
                step.event.result = Some(LifecycleResult::MinorDiscard {
                    source: source.source,
                    card: choice.card,
                });
            }
            LifecycleEffect::ExchangeMinorForOccupation {
                player,
                source,
                minor,
            } => {
                if source.card() != CardId::FranciscanMonk
                    || !self.ability_payment_active(player, &source)
                    || step.event.operation.parent_event_id != Some(source.trigger_event_id)
                    || step.event.operation.target != "occupation-hand-exchange"
                {
                    return Err(RuleError::InvalidDecision(
                        "occupation exchange lost its active ability".into(),
                    ));
                }
                self.state
                    .card_table
                    .exchange_minor_for_occupation(player, minor)
                    .map_err(card_actions::card_error)?;
                self.undo = None;
                step.event.result = Some(LifecycleResult::ExchangedHandOccupation {
                    source: source.source,
                });
            }
            LifecycleEffect::ArchiveHandCard {
                player,
                source,
                position,
            } => {
                if source.card() != CardId::VillageFool
                    || !self.ability_payment_active(player, &source)
                {
                    return Err(RuleError::InvalidDecision(
                        "hand archive lost its active ability".into(),
                    ));
                }
                self.state
                    .card_table
                    .archive_hand_card(player, position)
                    .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
                step.event.result = Some(LifecycleResult::ArchivedHandCard {
                    source: source.source,
                });
            }
            LifecycleEffect::DiscardBegging {
                player,
                source,
                amount,
            } => {
                let Some(ability_index) = source.key.ability_index() else {
                    return Err(RuleError::InvalidDecision(
                        "begging discard requires an ability".into(),
                    ));
                };
                let definition = cards::card(source.card())
                    .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
                let effect = definition
                    .abilities
                    .get(usize::from(ability_index))
                    .map(|a| &a.effect);
                if !self.ability_payment_active(player, &source)
                    || !self
                        .state
                        .card_table
                        .rule_cards(player)
                        .is_ok_and(|owned| owned.contains(&source.card()))
                    || !self
                        .state
                        .card_table
                        .activation(source.card())
                        .is_some_and(|activation| {
                            activation.event_id == source.activation_event_id()
                        })
                {
                    return Err(RuleError::InvalidDecision(
                        "begging discard is no longer valid".into(),
                    ));
                }
                let before = self.state.players[player].begging;
                step.event.result = Some(match effect {
                    Some(cards::AbilityEffect::DiscardBegging { maximum })
                        if amount > 0 && amount <= *maximum =>
                    {
                        self.retire_begging(player, amount)?;
                        LifecycleResult::BeggingDiscard {
                            source,
                            before,
                            after: self.state.players[player].begging,
                        }
                    }
                    Some(cards::AbilityEffect::DiscardFeedingBegging) if amount == 1 => {
                        self.retire_feeding_begging(player)?;
                        LifecycleResult::BeggingDiscard {
                            source,
                            before,
                            after: self.state.players[player].begging,
                        }
                    }
                    Some(cards::AbilityEffect::RepayBegging { food_cost }) if amount == 1 => {
                        let origin = self.repay_begging(player, *food_cost)?;
                        LifecycleResult::BeggingRepayment {
                            source,
                            origin,
                            food_paid: *food_cost,
                            before,
                            after: self.state.players[player].begging,
                        }
                    }
                    _ => {
                        return Err(RuleError::InvalidDecision(
                            "invalid begging retirement".into(),
                        ));
                    }
                });
            }
            LifecycleEffect::ReceiveMonasticBegging { source } => {
                let player = source.source.user();
                let played = self
                    .state
                    .card_table
                    .successful_plays()
                    .find(|played| {
                        played.card == CardId::MonasticVows
                            && played.owner == player
                            && played.event_id == source.activation_event_id()
                    })
                    .filter(|_| {
                        source.key_matches_source()
                            && self.timing_effect_in_flight(source.key)
                            && step.event.operation.parent_event_id == Some(source.trigger_event_id)
                    })
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("Monastic Vows lost its accepted pledge".into())
                    })?;
                self.receive_begging(player, BeggingOrigin::Other, 1)?;
                step.event.result = Some(LifecycleResult::BeggingReceipt {
                    source: played,
                    amount: 1,
                });
            }
            LifecycleEffect::ReceiveCollectorBegging { source } => {
                let placement = step.event.operation.parent_event_id;
                let valid = placement.is_some() && self.state.lifecycle_trace.iter().rev()
                    .take_while(|event| event.round == self.state.round).any(|event| {
                        Some(event.operation.event_id) == placement && event.boundary.is_none()
                            && matches!(event.result, Some(LifecycleResult::CardWorkerPlacement { source: placed, .. }) if placed == source)
                    });
                if source.card() != CardId::Collector || !valid {
                    return Err(RuleError::InvalidDecision(
                        "invalid Collector begging receipt".into(),
                    ));
                }
                self.receive_begging(source.user(), BeggingOrigin::Other, 1)?;
                step.event.result = Some(LifecycleResult::CollectorBeggingReceipt { source });
            }
            LifecycleEffect::ReceiveBegging { source, amount } => {
                if source.card != CardId::Borrower
                    || amount != crate::begging::BORROWER_INITIAL_BEGGING
                    || step.event.operation.parent_event_id != Some(source.event_id)
                    || !self
                        .state
                        .card_table
                        .successful_plays()
                        .any(|played| played == source)
                    || self.state.lifecycle_trace.iter().any(|event| {
                        event.boundary.is_none()
                            && matches!(event.result, Some(LifecycleResult::BeggingReceipt {
                                source: prior, ..
                            }) if prior == source)
                    })
                {
                    return Err(RuleError::InvalidDecision(
                        "invalid begging card receipt".into(),
                    ));
                }
                self.receive_begging(source.owner, BeggingOrigin::Borrower, amount)?;
                step.event.result = Some(LifecycleResult::BeggingReceipt { source, amount });
            }
            LifecycleEffect::ReceiveActionAdvance {
                player,
                bundle_id,
                source,
                cause,
            } => {
                self.state.players[player]
                    .inventory
                    .get(&Good::Stone)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(1)
                    .ok_or_else(|| RuleError::InvalidDecision("receipt count overflow".into()))?;
                add_goods(
                    &mut self.state.players[player].inventory,
                    &goods(&[(Good::Stone, 1)]),
                );
                self.receive_action_advance(player, source.clone(), cause)?;
                self.record_action_receipt(Some(cause), player, &goods(&[(Good::Stone, 1)]));
                step.event.result = Some(LifecycleResult::AbilityReceipt {
                    bundle_id,
                    source,
                    from: GoodsSource::GeneralStock,
                    goods: goods(&[(Good::Stone, 1)]),
                });
            }
            LifecycleEffect::SettleActionAdvance {
                player,
                source,
                pay_fee,
            } => {
                let goods = self.settle_action_advance(player, &source, pay_fee)?;
                step.event.result = Some(LifecycleResult::Payment { goods });
            }
            LifecycleEffect::BeginImmediateGrantedAction {
                player,
                activation_event_id,
                action,
                optional,
            } => {
                self.begin_immediate_granted_action(player, activation_event_id, action, optional)?;
                emit = false;
            }
            LifecycleEffect::CompleteTimingEffect { frame_id, key } => {
                self.complete_timing_effect(frame_id, key)?;
                emit = false;
            }
            LifecycleEffect::ReceiveSelfBeforePayment {
                source,
                bundle_id,
                goods,
            } => {
                self.validate_self_before_payment_receipt(&source, &goods)?;
                for (&good, &amount) in &goods {
                    self.state.players[source.player]
                        .inventory
                        .get(&good)
                        .copied()
                        .unwrap_or(0)
                        .checked_add(amount)
                        .ok_or_else(|| {
                            RuleError::InvalidDecision("receipt count overflow".into())
                        })?;
                }
                add_goods(&mut self.state.players[source.player].inventory, &goods);
                self.record_action_receipt(step.event.action_cause, source.player, &goods);
                step.event.result = Some(LifecycleResult::SelfBeforePaymentReceipt {
                    source,
                    bundle_id,
                    goods,
                });
            }
            LifecycleEffect::PayImmediateCardPlayer {
                source,
                recipient,
                mut goods,
            } => {
                self.validate_immediate_player_transfer(source, recipient)?;
                self.apply_village_school_discount(
                    source.owner,
                    Some(step.event.operation.event_id),
                    &mut goods,
                )?;
                let personal = self.personal_wood_payment(
                    source.owner,
                    Some(step.event.operation.event_id),
                    goods.clone(),
                )?;
                farm_actions::pay_inventory(
                    &mut self.state.players[source.owner].inventory,
                    &personal,
                )?;
                step.event.result = Some(LifecycleResult::Payment { goods });
            }
            LifecycleEffect::ReceiveImmediateCardPlayer {
                source,
                recipient,
                mut goods,
                bundle_id,
            } => {
                self.validate_immediate_player_transfer(source, recipient)?;
                self.apply_village_school_discount(
                    source.owner,
                    step.event.operation.parent_event_id,
                    &mut goods,
                )?;
                let paid = self.state.lifecycle_trace.iter().any(|event| {
                    event.boundary.is_none()
                        && Some(event.operation.event_id) == step.event.operation.parent_event_id
                        && matches!(&event.subject, Some(LifecycleSubject::ImmediateCardPlayerPayment {
                            source: paid_source, recipient: paid_recipient, ..
                        }) if paid_source == &source && *paid_recipient == recipient)
                        && matches!(&event.result, Some(LifecycleResult::Payment { goods: actual }) if actual == &goods)
                });
                if !paid {
                    return Err(RuleError::InvalidDecision(
                        "immediate transfer lost its payment".into(),
                    ));
                }
                for (&good, &amount) in &goods {
                    self.state.players[recipient]
                        .inventory
                        .get(&good)
                        .copied()
                        .unwrap_or(0)
                        .checked_add(amount)
                        .ok_or_else(|| {
                            RuleError::InvalidDecision("immediate transfer overflow".into())
                        })?;
                }
                add_goods(&mut self.state.players[recipient].inventory, &goods);
                self.record_action_receipt(step.event.action_cause, recipient, &goods);
                step.event.result = Some(LifecycleResult::ImmediateCardReceipt {
                    stored_food: None,
                    card: source.card,
                    activation_event_id: source.event_id,
                    from: GoodsSource::PlayerStock {
                        player: source.owner,
                    },
                    goods,
                    bundle_id,
                });
            }
            LifecycleEffect::CommitCropWithdrawals {
                cause,
                player,
                withdrawals,
            } => {
                self.commit_crop_withdrawals(
                    &cause,
                    player,
                    withdrawals,
                    &step.event.operation,
                    step.event.action_cause,
                )?;
                emit = false;
            }
            LifecycleEffect::WithdrawCrop {
                cause,
                player,
                withdrawals,
                goods,
            } => {
                step.event.result =
                    Some(self.withdraw_planted_crops(&cause, player, &withdrawals, &goods)?);
            }
            LifecycleEffect::ReceiveWithdrawnCrop {
                cause,
                player,
                withdrawals,
                goods,
            } => {
                self.receive_withdrawn_crops(
                    &cause,
                    player,
                    &withdrawals,
                    &goods,
                    &step.event.operation,
                )?;
                step.event.result = Some(LifecycleResult::CropWithdrawalReceipt {
                    cause,
                    player,
                    withdrawals,
                    goods,
                });
            }
            LifecycleEffect::BuildImmediateRemodel {
                source,
                choice,
                extension,
            } => {
                let result = self.build_immediate_remodel(source, choice)?;
                for queued in &mut self.state.lifecycle {
                    if queued.event.operation == extension
                        || queued.event.operation == step.event.operation
                    {
                        queued.event.result = Some(result.clone());
                    }
                }
                self.invalidate_housing(source.owner);
                if self.state.players[source.owner].housing_pending {
                    self.open_housing(
                        source.owner,
                        step.event.operation.clone(),
                        0,
                        step.event.action_cause,
                    );
                }
                step.event.result = Some(result);
            }
            LifecycleEffect::BuildRenovationRemodel {
                player,
                source,
                choice,
            } => {
                let result = self.build_renovation_remodel(player, &source, choice)?;
                for queued in &mut self.state.lifecycle {
                    if queued.event.operation == step.event.operation {
                        queued.event.result = Some(result.clone());
                    }
                }
                self.invalidate_housing(player);
                if self.state.players[player].housing_pending {
                    self.open_housing(
                        player,
                        step.event.operation.clone(),
                        0,
                        step.event.action_cause,
                    );
                }
                step.event.result = Some(result);
            }
            LifecycleEffect::PayImmediateAnimalPurchase { source, purchase } => {
                self.validate_immediate_animal_purchase(source, &purchase)?;
                farm_actions::pay_inventory(
                    &mut self.state.players[source.owner].inventory,
                    &purchase.payment,
                )?;
                step.event.result = Some(LifecycleResult::Payment {
                    goods: purchase.payment,
                });
            }
            LifecycleEffect::ReceiveImmediateCard {
                player,
                bundle_id,
                card,
                activation_event_id,
                goods,
            } => {
                if !matches!(card, CardId::Returnee | CardId::GoldWeigher)
                    && self
                        .state
                        .card_table
                        .activation_is_face_down(card, activation_event_id)
                {
                    return Err(RuleError::InvalidDecision(
                        "immediate receipt source is face down".into(),
                    ));
                }
                if card == CardId::BarteringHut {
                    self.validate_immediate_animal_receipt(
                        player,
                        activation_event_id,
                        &step.event.operation,
                        &goods,
                    )?;
                }
                let mut stored_food = None;
                let from = if card == CardId::Returnee {
                    self.take_returnee_grain(
                        player,
                        activation_event_id,
                        &step.event.operation,
                        &goods,
                    )?
                } else if card == CardId::GoldWeigher {
                    let payer = self
                        .state
                        .pending
                        .as_ref()
                        .filter(|pending| {
                            goods == crate::goods(&[(Good::Food, 1)])
                                && pending.card_payment_event_id
                                    == step.event.operation.parent_event_id
                                && pending.stage == Stage::CardPaymentAfter
                                && pending.card_play.as_ref().is_some_and(|play| {
                                    play.gold_weigher_sources().iter().any(|source| {
                                        source.user() == player
                                            && source.activation_event_id() == activation_event_id
                                    })
                                })
                        })
                        .map(|pending| pending.player)
                        .ok_or_else(|| {
                            RuleError::InvalidDecision(
                                "improvement fee has no settled payment".into(),
                            )
                        })?;
                    GoodsSource::PlayerStock { player: payer }
                } else if card == CardId::Spittoon {
                    let payer = self.spittoon_neighbor(player, activation_event_id)?;
                    if !matches!(&step.event.subject, Some(LifecycleSubject::ImmediateCardReceipt { from: GoodsSource::PlayerStock { player }, .. }) if *player == payer)
                    {
                        return Err(RuleError::InvalidDecision(
                            "Spittoon payment changed neighbor".into(),
                        ));
                    }
                    stored_food = self.take_spittoon_food(payer, &goods)?;
                    GoodsSource::PlayerStock { player: payer }
                } else if card == CardId::WildBreeding {
                    let Some(LifecycleSubject::ImmediateCardReceipt {
                        from: GoodsSource::ActionSpace { space },
                        ..
                    }) = &step.event.subject
                    else {
                        return Err(RuleError::InvalidDecision(
                            "wild animal requires its original board space".into(),
                        ));
                    };
                    let pile = self
                        .state
                        .spaces
                        .iter_mut()
                        .find(|candidate| &candidate.id == space)
                        .ok_or_else(|| {
                            RuleError::InvalidDecision("wild animal space disappeared".into())
                        })?;
                    crate::farm_actions::pay_inventory(&mut pile.accumulation, &goods)?;
                    GoodsSource::ActionSpace {
                        space: space.clone(),
                    }
                } else if card == CardId::FrankiPile {
                    let built = self
                        .state
                        .trace
                        .iter()
                        .rev()
                        .find(|entry| {
                            entry.stage == Stage::FarmBody
                                && entry.actor == player
                                && entry.operation.as_ref().is_some_and(|operation| {
                                    step.event.operation.parent_event_id == Some(operation.event_id)
                                })
                        })
                        .and_then(|entry| entry.farm.as_ref());
                    let supported = built.is_some_and(|fact| {
                        let crate::farm::FarmPlan::Build { rooms, .. } = &fact.plan else {
                            return false;
                        };
                        fact.result.as_ref().is_some_and(|built| {
                            rooms.iter().any(|&cell| {
                                built.before.franki_stone(cell).is_some_and(|source| {
                                    source.owner == player
                                        && source.activation_event_id == activation_event_id
                                }) && built.after.franki_stone(cell).is_none()
                            })
                        })
                    });
                    if !supported || goods != crate::goods(&[(Good::Stone, 1)]) {
                        return Err(RuleError::InvalidDecision(
                            "Franki Pile receipt lost its built room".into(),
                        ));
                    }
                    GoodsSource::CardStock {
                        card,
                        activation_event_id,
                    }
                } else if card == CardId::BakingPowder {
                    let Some(LifecycleSubject::ImmediateCardReceipt {
                        from:
                            GoodsSource::MajorImprovementMarker {
                                card: major,
                                source,
                            },
                        ..
                    }) = &step.event.subject
                    else {
                        return Err(RuleError::InvalidDecision(
                            "grain has no improvement marker".into(),
                        ));
                    };
                    if source.card != card
                        || source.owner != player
                        || source.activation_event_id != activation_event_id
                        || !CardId::MAJORS.contains(major)
                    {
                        return Err(RuleError::InvalidDecision(
                            "improvement marker source changed".into(),
                        ));
                    }
                    GoodsSource::MajorImprovementMarker {
                        card: *major,
                        source: *source,
                    }
                } else {
                    GoodsSource::GeneralStock
                };
                for (&good, &amount) in &goods {
                    self.state.players[player]
                        .inventory
                        .get(&good)
                        .copied()
                        .unwrap_or(0)
                        .checked_add(amount)
                        .ok_or_else(|| {
                            RuleError::InvalidDecision("receipt count overflow".into())
                        })?;
                }
                add_goods(&mut self.state.players[player].inventory, &goods);
                self.record_action_receipt(step.event.action_cause, player, &goods);
                if crate::animal_actions::has_animals(&goods) {
                    // The receive.after boundary stays ahead of housing. The
                    // parent card resumes only after the final layout settles.
                    self.open_housing(
                        player,
                        step.event.operation.clone(),
                        1,
                        step.event.action_cause,
                    );
                }
                step.event.result = Some(LifecycleResult::ImmediateCardReceipt {
                    stored_food,
                    bundle_id,
                    card,
                    activation_event_id,
                    from,
                    goods,
                });
            }
            LifecycleEffect::ReceiveDivertedActionSpaceGoods {
                player,
                actor,
                space,
                bundle_id,
                source,
                goods,
            } => {
                if !self.ability_payment_active(player, &source)
                    || !self
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.action_event_id == source.trigger_event_id)
                    || !self
                        .state
                        .card_table
                        .rule_cards(player)
                        .is_ok_and(|cards| cards.contains(&source.card()))
                    || !self
                        .state
                        .card_table
                        .activation(source.card())
                        .is_some_and(|activation| {
                            activation.event_id == source.activation_event_id()
                        })
                    || goods.is_empty()
                    || goods.values().any(|amount| *amount == 0)
                    || !goods.iter().all(|(&good, &amount)| {
                        self.action_space_diversion(player, good, amount)
                            == Some((actor, space.clone()))
                    })
                {
                    return Err(RuleError::InvalidDecision(
                        "stale action-space diversion".into(),
                    ));
                }
                for (&good, &amount) in &goods {
                    self.state.players[player]
                        .inventory
                        .get(&good)
                        .copied()
                        .unwrap_or(0)
                        .checked_add(amount)
                        .ok_or_else(|| {
                            RuleError::InvalidDecision("receipt count overflow".into())
                        })?;
                }
                let action = self
                    .state
                    .spaces
                    .iter_mut()
                    .find(|action| action.id == space)
                    .expect("validated source");
                crate::farm_actions::pay_inventory(&mut action.accumulation, &goods)?;
                let pending = self
                    .state
                    .pending
                    .as_mut()
                    .expect("validated pending action");
                let bundle = pending.bundles.iter_mut().find(|bundle| bundle.base && matches!(&bundle.from, GoodsSource::ActionSpace { space: source } if source == &space)).expect("validated bundle");
                crate::farm_actions::pay_inventory(&mut bundle.goods, &goods)?;
                add_goods(&mut self.state.players[player].inventory, &goods);
                self.record_action_receipt(step.event.action_cause, player, &goods);
                step.event.result = Some(LifecycleResult::AbilityReceipt {
                    bundle_id,
                    source,
                    from: GoodsSource::ActionSpace { space },
                    goods,
                });
            }
            LifecycleEffect::ReceiveActionSpaceGoods {
                claim,
                player,
                bundle_id,
                source,
                space,
                goods,
            } => {
                if !self.ability_payment_active(player, &source) {
                    return Err(RuleError::InvalidDecision(
                        "action-space receipt lost its original ability source".into(),
                    ));
                }
                let target = self
                    .state
                    .spaces
                    .iter()
                    .find(|candidate| candidate.id == space)
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("action-space receipt source disappeared".into())
                    })?;
                if let crate::action_spaces::ActionSpaceSource::Card { source } = target.source {
                    self.validate_owned_action_source(source)?;
                }
                if let Some(claim) = &claim {
                    self.validate_miner_receipt(&source, claim, &space, &goods)?;
                }
                for (&good, &amount) in &goods {
                    self.state.players[player]
                        .inventory
                        .get(&good)
                        .copied()
                        .unwrap_or(0)
                        .checked_add(amount)
                        .ok_or_else(|| {
                            RuleError::InvalidDecision("receipt count overflow".into())
                        })?;
                }
                let action = self
                    .state
                    .spaces
                    .iter_mut()
                    .find(|candidate| candidate.id == space)
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("action-space receipt source disappeared".into())
                    })?;
                crate::farm_actions::pay_inventory(&mut action.accumulation, &goods)?;
                add_goods(&mut self.state.players[player].inventory, &goods);
                step.event.result = Some(LifecycleResult::CardActionSpaceReceipt {
                    claim,
                    bundle_id,
                    source,
                    space,
                    goods,
                });
            }
            LifecycleEffect::TakeGroundPickaxeWood { player, space } => {
                let wood = self.take_pickaxe_wood(player, &space, step.event.action_cause)?;
                step.event.result = Some(LifecycleResult::GroundPickaxeWood { space, wood });
            }
            LifecycleEffect::PlaceAgrarianFood { source } => {
                if source.card() != CardId::Agrarian
                    || source.trigger_event_id != self.state.round_context.round_id
                    || !self.ability_payment_active(source.source.user(), &source)
                {
                    return Err(RuleError::InvalidDecision(
                        "Agrarian food marker lost its round source".into(),
                    ));
                }
                step.event.result = Some(LifecycleResult::AgrarianFoodPlaced { source });
            }
            LifecycleEffect::ReceiveAgrarianFood {
                player,
                placement,
                refund,
            } => {
                let result = self.receive_agrarian_food(player, placement, refund, &step.event)?;
                if let Some(after) = self.state.lifecycle.iter_mut().find(|queued| {
                    queued.event.operation == step.event.operation
                        && queued.event.boundary == Some(Boundary::After)
                }) {
                    after.event.result = Some(result.clone());
                }
                step.event.result = Some(result);
            }
            LifecycleEffect::TakeWoodWorkerFood {
                player,
                space,
                food,
            } => {
                self.take_next_visitor_food(player, &space, food, step.event.action_cause)?;
                step.event.result = Some(LifecycleResult::WoodWorkerFood { space, food });
            }
            LifecycleEffect::BuildUnicycleRoad { source, road } => {
                self.build_unicycle_road(&source, &road)?;
                step.event.result = Some(LifecycleResult::UnicycleRoadBuilt { source, road });
            }
            LifecycleEffect::MoveBadgerMarker { source, space } => {
                let owner = source.source.user();
                if source.card() != CardId::Badger
                    || !self.ability_payment_active(owner, &source)
                    || !self.badger_move_spaces(owner).contains(&space)
                {
                    return Err(RuleError::InvalidDecision(
                        "Badger marker cannot move to the chosen space".into(),
                    ));
                }
                step.event.result = Some(LifecycleResult::MoveBadgerMarker {
                    source: source.source.physical(),
                    space,
                });
            }
            LifecycleEffect::PlaceReservedVisitorFood { source, space } => {
                self.place_reserved_visitor_food(&source, &space)?;
                step.event.result = Some(LifecycleResult::ActionSpaceGoodsPlacement {
                    goods: goods(&[(Good::Food, 1)]),
                    space,
                });
            }
            LifecycleEffect::PlaceGoldenHelmetMarker { source, space } => {
                self.place_golden_helmet_marker(&source, &space)?;
                step.event.result = Some(LifecycleResult::GoldenHelmetMarker { source, space });
            }
            LifecycleEffect::WoodWorkerTrade {
                player,
                source,
                space,
            } => {
                self.buy_wood_worker_stock(player, &source, &space)?;
                step.event.result = Some(LifecycleResult::WoodWorkerTrade { space });
            }
            LifecycleEffect::ReceiveClaimedFood {
                player,
                bundle_id,
                source,
                goods,
            }
            | LifecycleEffect::ReceiveAbility {
                player,
                bundle_id,
                source,
                goods,
                ..
            } => {
                // A returned or passed card can lose its activation before an
                // already earned receipt; only this deactivated play is blocked.
                if !(source.key_matches_source()
                    || self.valid_auction_receipt(player, &source, &receipt_from, &goods))
                    || (matches!(source.source, RuleSource::Borrowed { .. })
                        && !self.state.card_table.rule_source_live(source.source))
                    || self
                        .state
                        .card_table
                        .activation_is_face_down(source.card(), source.activation_event_id())
                {
                    return Err(RuleError::InvalidDecision(
                        "ability receipt source is face down".into(),
                    ));
                }
                if source.card() == CardId::Pieceworker {
                    self.validate_pieceworker_receipt(player, &source, &step.event)?;
                }
                let valid_stock_receipt = match source.card() {
                    CardId::Workaholic => Some(
                        self.workaholic_materials(player, source.source).as_ref() == Some(&goods),
                    ),
                    CardId::SailboatConstructor => {
                        Some(self.sailboat_purchase_terms(player, &source).is_some_and(
                            |(cost, stack)| {
                                stack == goods
                                    && self
                                        .ability_purchase_payment_unconsumed(player, &source, &cost)
                            },
                        ))
                    }
                    CardId::GoodFriend => Some(
                        self.good_friend_materials(source.source, source.trigger_event_id)
                            .contains(&goods),
                    ),
                    _ => None,
                };
                if let Some(valid) = valid_stock_receipt {
                    if !valid
                        || receipt_from
                            != (GoodsSource::CardStock {
                                card: source.card(),
                                activation_event_id: source.activation_event_id(),
                            })
                    {
                        return Err(RuleError::InvalidDecision(
                            "stored material receipt lost its source or terms".into(),
                        ));
                    }
                    self.pay_card_materials(
                        player,
                        &cards::CardMaterialPayment {
                            source: source.source,
                            goods: goods.clone(),
                        },
                    )?;
                }
                if matches!(
                    source.card(),
                    CardId::AnimalBreeder | CardId::AnimalTrainer | CardId::AnimalBuyer
                ) {
                    let (cost, expected_goods) = if source.card() == CardId::AnimalBreeder {
                        self.animal_breeder_purchase_terms(player, &source)?
                    } else {
                        (
                            self.selected_animal_purchase_cost(player, &source, &goods)?,
                            goods.clone(),
                        )
                    };
                    if goods != expected_goods
                        || receipt_from != GoodsSource::GeneralStock
                        || step.event.boundary.is_some()
                        || step.event.actor != Some(player)
                        || step.event.operation.target != "goods-receive"
                        || step.event.operation.parent_event_id != Some(source.trigger_event_id)
                        || (source.card() != CardId::AnimalBreeder
                            && !self.state.lifecycle_trace.iter().any(|event| {
                                event.operation == step.event.operation
                                    && event.boundary == Some(Boundary::Before)
                                    && event.actor == Some(player)
                                    && event.subject == step.event.subject
                            }))
                        || !matches!(
                            &step.event.subject,
                            Some(LifecycleSubject::AbilityReceipt {
                                bundle_id: expected_bundle_id,
                                source: expected_source,
                                from: GoodsSource::GeneralStock,
                                goods: expected_goods,
                            }) if *expected_bundle_id == bundle_id
                                && expected_source == &source
                                && expected_goods == &goods
                        )
                        || !self.ability_purchase_payment_unconsumed(player, &source, &cost)
                    {
                        return Err(RuleError::InvalidDecision(
                            "animal purchase requires its unconsumed payment".into(),
                        ));
                    }
                }
                if let GoodsSource::MajorImprovementMarker {
                    card,
                    source: marker,
                } = receipt_from
                {
                    self.validate_chronicle_marker_receipt(player, &source, card, marker, &goods)?;
                }
                for (&good, &amount) in &goods {
                    self.state.players[player]
                        .inventory
                        .get(&good)
                        .copied()
                        .unwrap_or(0)
                        .checked_add(amount)
                        .ok_or_else(|| {
                            RuleError::InvalidDecision("receipt count overflow".into())
                        })?;
                }
                if source.card() == CardId::StageStar {
                    let payer = source.source.user();
                    if receipt_from != (GoodsSource::PlayerStock { player: payer })
                        || goods != crate::goods(&[(Good::Wood, 1)])
                        || !self.other_traveling_action_active(player, &source)
                    {
                        return Err(RuleError::InvalidDecision(
                            "Stage Star requires another player's Traveling Players action".into(),
                        ));
                    }
                    farm_actions::pay_inventory(&mut self.state.players[payer].inventory, &goods)?;
                }
                let from = if claimed_food {
                    if source.card() == CardId::FishHook
                        && (!self.ability_payment_active(player, &source)
                            || !self.fish_hook_action_valid(player, source.trigger_event_id))
                    {
                        return Err(RuleError::InvalidDecision(
                            "Fish Hook requires its adjacent family action".into(),
                        ));
                    }
                    if source.card() == CardId::NorthSeaFisherman
                        && !self.ability_payment_active(player, &source)
                    {
                        return Err(RuleError::InvalidDecision(
                            "Fishing stock requires its active round-space use".into(),
                        ));
                    }
                    let food = self
                        .fishing_claim_food(
                            player,
                            source.card(),
                            Some(source.activation_event_id()),
                        )
                        .ok_or_else(|| {
                            RuleError::InvalidDecision(
                                "Fishing claim is no longer available".into(),
                            )
                        })?;
                    if goods != crate::goods(&[(Good::Food, food)]) {
                        return Err(RuleError::InvalidDecision(
                            "Fishing claim amount changed".into(),
                        ));
                    }
                    let fishing = self
                        .state
                        .spaces
                        .iter_mut()
                        .find(|space| space.id == "fishing")
                        .expect("printed Fishing space");
                    farm_actions::pay_inventory(&mut fishing.accumulation, &goods)?;
                    GoodsSource::ActionSpace {
                        space: "fishing".into(),
                    }
                } else {
                    receipt_from
                };
                if source.card() == CardId::FlemishPatriot {
                    self.queue_flemish_food_placements(&source, &step.event.operation)?;
                }
                let placement = if source.card() == CardId::ShepherdsCrook {
                    let destinations = self
                        .state
                        .trace
                        .iter()
                        .find(|event| {
                            event.operation.as_ref().is_some_and(|operation| {
                                operation.event_id == source.trigger_event_id
                            }) && event.boundary == Some(Boundary::After)
                        })
                        .and_then(|event| event.farm.as_ref())
                        .and_then(|fact| fact.result.as_ref())
                        .and_then(|result| result.pasture_change.as_ref())
                        .map(|change| {
                            change
                                .newly_enclosed
                                .iter()
                                .filter(|pasture| pasture.cells.len() >= 4)
                                .map(|pasture| pasture.anchor())
                                .collect::<Vec<_>>()
                        })
                        .ok_or_else(|| {
                            RuleError::InvalidDecision(
                                "pasture receipt lost immutable fence evidence".into(),
                            )
                        })?;
                    Some(PastureReceiptPlacement {
                        animal: crate::farm::Animal::Sheep,
                        existing: self.state.players[player]
                            .inventory
                            .get(&Good::Sheep)
                            .copied()
                            .unwrap_or(0),
                        received: goods.get(&Good::Sheep).copied().unwrap_or(0),
                        destinations,
                        each: 2,
                    })
                } else {
                    None
                };
                let gift_sheep =
                    source.card() == CardId::GiftTable && goods.get(&Good::Sheep) == Some(&1);
                if gift_sheep {
                    let purchase = self
                        .state
                        .card_table
                        .successful_plays()
                        .find(|play| {
                            play.card == CardId::GiftTable
                                && play.owner == player
                                && play.event_id == source.activation_event_id()
                        })
                        .ok_or_else(|| {
                            RuleError::InvalidDecision("gift sheep purchase lost its source".into())
                        })?;
                    self.state.players[player].gift_sheep.push(purchase);
                } else {
                    add_goods(&mut self.state.players[player].inventory, &goods);
                }
                if source.card() == CardId::AnimalFeed {
                    self.state
                        .round_context
                        .terminal_animal_receipts
                        .insert(player, goods.clone());
                }
                self.record_action_receipt(step.event.action_cause, player, &goods);
                if !gift_sheep && crate::animal_actions::has_animals(&goods) {
                    // The receipt's after boundary remains ahead of this marker;
                    // timing completion stays behind it until housing settles.
                    self.open_housing(
                        player,
                        step.event.operation.clone(),
                        1,
                        step.event.action_cause,
                    );
                }
                if let Some(constraint) = placement {
                    let marker = self.state.lifecycle.iter_mut().find(|step| matches!(step.effect, LifecycleEffect::AwaitHousing { player: owner, .. } if owner == player)).expect("animal receipt opens housing");
                    if let LifecycleEffect::AwaitHousing { placement, .. } = &mut marker.effect {
                        *placement = Some(constraint);
                    }
                }
                step.event.result = Some(LifecycleResult::AbilityReceipt {
                    bundle_id,
                    source,
                    from,
                    goods,
                });
            }
            LifecycleEffect::OfferMarkedActionBake { player, marker } => {
                self.offer_marked_action_bake(
                    player,
                    marker,
                    step.event.operation.clone(),
                    step.event.action_cause,
                )?;
                emit = false;
            }
            LifecycleEffect::OfferPaidBake { source, cost } => {
                let player = source.source.user();
                let paid = self.state.lifecycle_trace.iter().rev().take_while(|e| e.round == self.state.round)
                    .any(|event| event.boundary.is_none()
                        && event.actor == Some(player)
                        && event.operation.parent_event_id == Some(source.trigger_event_id)
                        && matches!(&event.subject, Some(LifecycleSubject::AbilityPayment { source: actual, .. }) if *actual == source)
                        && matches!(&event.result, Some(LifecycleResult::Payment { goods }) if *goods == cost));
                if !paid || !self.ability_payment_active(player, &source) {
                    return Err(RuleError::InvalidDecision(
                        "baking requires its completed payment".into(),
                    ));
                }
                self.offer_oven_bake(
                    player,
                    source.card(),
                    step.event.operation.clone(),
                    step.event.action_cause,
                )?;
            }
            LifecycleEffect::CompleteBake { player } => self.complete_bake(player),
            LifecycleEffect::PayAnimal { player } => {
                farm_actions::pay_inventory(
                    &mut self.state.players[player].inventory,
                    &goods(&[(Good::Food, 1)]),
                )?;
                step.event.result = Some(LifecycleResult::Payment {
                    goods: goods(&[(Good::Food, 1)]),
                });
            }
            LifecycleEffect::CompleteAuction { auction } => {
                step.event.result = Some(self.complete_auction(auction, &step.event.operation)?);
            }
            LifecycleEffect::PayAuction {
                reservation_id,
                player,
                goods,
            } => {
                let revealed = self.state.lifecycle_trace.iter().any(|event| event.boundary.is_none() && matches!(&event.result, Some(LifecycleResult::Auction { reservation_id: id, winner, bids, .. }) if *id == reservation_id && *winner == player && goods == crate::goods(&[(Good::Food,bids[player])])));
                if !revealed {
                    return Err(RuleError::InvalidDecision(
                        "auction payment lost its revealed bids".into(),
                    ));
                }
                let food = goods.get(&Good::Food).copied().unwrap_or(0);
                self.pay_auction_from_personal_supply(
                    player,
                    reservation_id,
                    food,
                    &step.event.operation,
                    step.event.action_cause,
                )?;
                step.event.result = Some(LifecycleResult::Payment { goods });
            }
            LifecycleEffect::PayReservation {
                player,
                reservation_id,
                goods,
            } => {
                let pending = self.state.card_table.reservations().any(|reservation| {
                    reservation.id == reservation_id
                        && reservation.owner == player
                        && reservation.round == self.state.round
                        && reservation.status == crate::card_table::ReservationStatus::Pending
                });
                if !pending {
                    return Err(RuleError::InvalidDecision(
                        "reservation payment no longer has a pending receipt".into(),
                    ));
                }
                farm_actions::pay_inventory(&mut self.state.players[player].inventory, &goods)?;
                step.event.result = Some(LifecycleResult::Payment { goods });
            }
            LifecycleEffect::BuyMail {
                player,
                source,
                lot,
            } => {
                self.buy_mail(player, &source, &lot)?;
                step.event.result = Some(LifecycleResult::MailPurchase { lot });
            }
            LifecycleEffect::AdmitReservedAdult {
                player,
                reservation_id,
            } => {
                let food = self
                    .state
                    .card_table
                    .reservations()
                    .find_map(|reservation| {
                        if reservation.id != reservation_id
                            || reservation.owner != player
                            || reservation.round != self.state.round
                            || reservation.status != card_table::ReservationStatus::Pending
                        {
                            return None;
                        }
                        match reservation.resolution {
                            cards::ReservationResolution::AdmitAdult { food } => Some(food),
                            _ => None,
                        }
                    })
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("adult admission has no due reservation".into())
                    })?;
                let fee = goods(&[(Good::Food, food)]);
                if !self.state.lifecycle_trace.iter().rev().any(|event| {
                    event.operation.parent_event_id == step.event.operation.parent_event_id
                        && event.actor == Some(player)
                        && matches!(event.subject, Some(LifecycleSubject::ReservationPayment { reservation_id: id, .. }) if id == reservation_id)
                        && matches!(&event.result, Some(LifecycleResult::Payment { goods }) if *goods == fee)
                }) {
                    return Err(RuleError::InvalidDecision("adult admission requires its completed Food payment".into()));
                }
                self.state
                    .card_table
                    .complete_reservation(reservation_id, self.state.round)
                    .map_err(crate::card_actions::card_error)?
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("adult admission already resolved".into())
                    })?;
                let actor = &mut self.state.players[player];
                let worker = actor.workers.len();
                actor.workers.push(None);
                step.event.result = Some(LifecycleResult::ReservedAdultAdmission {
                    reservation_id,
                    worker,
                });
            }
            LifecycleEffect::PayActionPurchase {
                buyer,
                source,
                purchase,
            } => {
                self.pay_action_good_purchase(buyer, &source, &purchase)?;
                step.event.result = Some(LifecycleResult::PlayerTransfer {
                    recipient: purchase.seller,
                    goods: crate::goods(&[(Good::Food, 1)]),
                });
            }
            LifecycleEffect::TransferActionFoodFees { payer, contract } => {
                self.transfer_action_food_fees(payer, &contract)?;
                step.event.result = Some(LifecycleResult::ActionFoodTransfers {
                    payments: contract.payments,
                });
            }
            LifecycleEffect::PrepareActionSpaceFee { action_event_id } => {
                self.prepare_action_space_fee(action_event_id)?;
            }
            LifecycleEffect::TransferActionSpaceFee { payer, fee } => {
                self.transfer_action_space_fee(payer, &fee)?;
                step.event.result = Some(if fee.to_general_supply {
                    LifecycleResult::Payment { goods: fee.goods }
                } else {
                    LifecycleResult::PlayerTransfer {
                        recipient: fee.source.owner,
                        goods: fee.goods,
                    }
                });
            }
            LifecycleEffect::TransferSharedConversionFee {
                player,
                owner,
                source,
                conversion_event_id,
                goods,
            } => {
                if self.shared_conversion_source_owned(player, &source) != Some(owner)
                    || player == owner
                {
                    return Err(RuleError::InvalidDecision(
                        "shared conversion fee lost its source".into(),
                    ));
                }
                let rule = crate::shared_conversions::rule(source.card()).ok_or_else(|| {
                    RuleError::InvalidDecision("shared conversion rule lost".into())
                })?;
                if goods != rule.fee() || !self.state.lifecycle_trace.iter().any(|event| event.operation.event_id == conversion_event_id && event.boundary.is_none() && event.actor == Some(player) && matches!(&event.result, Some(LifecycleResult::AbilityConversion { source: prior, input, output, .. }) if prior == &source && input == &rule.input() && output == &rule.output())) {
                    return Err(RuleError::InvalidDecision("shared conversion fee requires its completed output".into()));
                }
                let mut payer = self.state.players[player].inventory.clone();
                let mut recipient = self.state.players[owner].inventory.clone();
                farm_actions::pay_inventory(&mut payer, &goods)?;
                crate::shared_conversions::checked_receive(&mut recipient, &goods)?;
                self.state.players[player].inventory = payer;
                self.state.players[owner].inventory = recipient;
                step.event.result = Some(LifecycleResult::PlayerTransfer {
                    recipient: owner,
                    goods,
                });
            }
            LifecycleEffect::BorrowOccupation {
                player,
                source,
                copied,
                expiry,
            } => {
                let lease = self.commit_jack_borrow(
                    player,
                    &source,
                    copied,
                    expiry,
                    step.event.operation.event_id,
                )?;
                step.event.result = Some(LifecycleResult::OccupationLease {
                    lease,
                    cost: goods(&[(Good::Food, 1)]),
                });
            }
            LifecycleEffect::DeactivateOccupation {
                player,
                bundle_id,
                source,
                card,
                activation,
                goods,
            } => {
                self.commit_snitch(
                    player,
                    &source,
                    card,
                    activation,
                    &goods,
                    &step.event.operation,
                )?;
                self.record_action_receipt(step.event.action_cause, player, &goods);
                if crate::animal_actions::has_animals(&goods)
                    || self.state.players[player].housing_pending
                {
                    self.open_housing(
                        player,
                        step.event.operation.clone(),
                        1,
                        step.event.action_cause,
                    );
                }
                step.event.result = Some(LifecycleResult::AbilityReceipt {
                    bundle_id,
                    source,
                    from: GoodsSource::GeneralStock,
                    goods,
                });
            }
            LifecycleEffect::ReceiveResourceStock {
                player,
                bundle_id,
                source,
                goods,
                position,
            } => {
                let from = self.commit_resource_stock(player, &source, position, &goods)?;
                if let Some(cause) = step.event.action_cause {
                    self.record_action_receipt(Some(cause), player, &goods);
                }
                step.event.result = Some(LifecycleResult::AbilityReceipt {
                    bundle_id,
                    source,
                    from,
                    goods,
                });
            }
            LifecycleEffect::OpenSettledAnimalReceiptPurchase { deferred } => {
                self.open_settled_animal_receipt_purchase(*deferred)?;
                emit = false;
            }
            LifecycleEffect::PayAnimalReceiptPurchase {
                buyer,
                source,
                purchase,
            } => {
                self.commit_animal_receipt_purchase(buyer, &source, &purchase)?;
                self.open_housing(
                    purchase.seller,
                    step.event.operation.clone(),
                    1,
                    step.event.action_cause,
                );
                step.event.result =
                    Some(LifecycleResult::AnimalReceiptPurchase { source, purchase });
            }
            LifecycleEffect::BuyActionGoods {
                player,
                source,
                cost,
                goods,
            } => {
                self.commit_pieceworker_purchase(player, &source, &cost, &goods)?;
                step.event.result = Some(LifecycleResult::Payment { goods: cost });
            }
            LifecycleEffect::ReturnPriceMarker {
                player,
                source,
                remaining,
            } => {
                self.validate_price_marker_return(player, &source, remaining)?;
                step.event.result = Some(LifecycleResult::PriceMarkerReturn {
                    source,
                    remaining_before: remaining,
                });
            }
            LifecycleEffect::SettleTurkeyBreeder { source } => {
                let player = source.source.user();
                if self.state.round != 14
                    || self.state.round_context.harvest_id != Some(source.trigger_event_id)
                    || source.card() != CardId::TurkeyBreeder
                    || !self.ability_payment_active(player, &source)
                {
                    return Err(RuleError::InvalidDecision(
                        "Turkey Breeder settlement requires the final harvest".into(),
                    ));
                }
                let inventory = &mut self.state.players[player].inventory;
                let wood = inventory.get(&Good::Wood).copied().unwrap_or(0).min(4);
                farm_actions::pay_inventory(inventory, &goods(&[(Good::Wood, wood)]))?;
                let begging = 4 - wood;
                self.receive_begging(player, BeggingOrigin::Other, begging)?;
                step.event.result = Some(LifecycleResult::TurkeyBreederSettlement {
                    source,
                    wood,
                    begging,
                });
            }
            LifecycleEffect::ResolveDisasterDues { source, payer } => {
                step.event.result = Some(self.resolve_disaster_dues(source, payer)?);
            }
            LifecycleEffect::PayAbility {
                player,
                source,
                goods,
            } => {
                if !self.ability_payment_active(player, &source) {
                    return Err(RuleError::InvalidDecision(
                        "ability payment no longer has an active effect".into(),
                    ));
                }
                if source.card() == CardId::MarriageCounselor
                    && (goods != crate::goods(&[(Good::Food, 1)])
                        || !self.marriage_counselor_eligible(player))
                {
                    return Err(RuleError::InvalidDecision(
                        "paid guest requires a qualifying household".into(),
                    ));
                }
                if source.card() == CardId::TrappistBeer
                    && (goods != crate::goods(&[(Good::Grain, 1)])
                        || self.state.phase != Phase::Harvest
                        || self.state.round_context.harvest_id != Some(source.trigger_event_id)
                        || self.harvest_phases_skipped(player, source.trigger_event_id)
                        || step.event.operation.parent_event_id != Some(source.trigger_event_id))
                {
                    return Err(RuleError::InvalidDecision(
                        "Trappist Beer requires its unused full-harvest start".into(),
                    ));
                }
                if source.card() == CardId::SpeculoosBakery
                    && (goods != crate::goods(&[(Good::Grain, 1)])
                        || self.state.phase != Phase::Work
                        || self.conversion_input_stock(player).get(&Good::Grain).copied().unwrap_or(0) == 0
                        || !self.state.lifecycle_trace.iter().any(|event| {
                            event.operation.event_id == source.trigger_event_id
                                && event.boundary == Some(Boundary::After)
                                && event.actor == Some(player)
                                && matches!(&event.result, Some(LifecycleResult::Baking {
                                    source: BakingSource::ActionSpace { .. } | BakingSource::MarkedActionSpace { .. },
                                    grain,
                                    ..
                                }) if *grain > 0)
                        }))
                {
                    return Err(RuleError::InvalidDecision(
                        "the guest requires a paid board baking opportunity".into(),
                    ));
                }
                if source.card() == CardId::MotherOfTwins
                    && (goods != crate::goods(&[(Good::Food, 3)])
                        || !self.can_have_twins(player)
                        || self.state.pending.as_ref().and_then(|p| p.family_event_id)
                            != Some(source.trigger_event_id)
                        || self
                            .state
                            .card_table
                            .activation(source.card())
                            .is_none_or(|a| a.event_id != source.activation_event_id())
                        || !self
                            .state
                            .card_table
                            .rule_cards(player)
                            .is_ok_and(|owned| owned.contains(&source.card())))
                {
                    return Err(RuleError::InvalidDecision(
                        "twins payment no longer has an eligible growth".into(),
                    ));
                }
                if matches!(
                    source.card(),
                    CardId::AnimalBreeder | CardId::AnimalTrainer | CardId::AnimalBuyer
                ) {
                    let cost = if source.card() == CardId::AnimalBreeder {
                        self.animal_breeder_purchase_terms(player, &source)?.0
                    } else {
                        let animals =
                            self.selected_purchase_animals(player, &source)
                                .ok_or_else(|| {
                                    RuleError::InvalidDecision(
                                        "animal trainer purchase lost its selected animals".into(),
                                    )
                                })?;
                        self.selected_animal_purchase_cost(player, &source, animals)?
                    };
                    if goods != cost
                        || step.event.boundary.is_some()
                        || step.event.actor != Some(player)
                        || step.event.operation.target != "goods-pay"
                        || step.event.operation.parent_event_id != Some(source.trigger_event_id)
                        || !matches!(
                            &step.event.subject,
                            Some(LifecycleSubject::AbilityPayment {
                                source: expected_source,
                                goods: expected_goods,
                            }) if expected_source == &source && expected_goods == &goods
                        )
                    {
                        return Err(RuleError::InvalidDecision(
                            "animal purchase payment differs from its selected price".into(),
                        ));
                    }
                }
                if source.card() == CardId::FertilityShrine
                    && !self
                        .housed_offspring(player, source.trigger_event_id)
                        .is_some_and(|born| {
                            goods.values().sum::<u32>() == 2
                                && goods
                                    .iter()
                                    .all(|(good, count)| born.get(good).is_some_and(|n| n >= count))
                                && self.can_grant_family_growth(
                                    player,
                                    cards::FamilyGrowthRoomRule::WithoutRoom,
                                    1,
                                    None,
                                )
                        })
                {
                    return Err(RuleError::InvalidDecision(
                        "Fertility Shrine requires two housed newborn animals".into(),
                    ));
                }
                if source.card() == CardId::SailboatConstructor
                    && self
                        .sailboat_purchase_terms(player, &source)
                        .is_none_or(|(price, _)| price != goods)
                {
                    return Err(RuleError::InvalidDecision(
                        "sailboat stack payment changed".into(),
                    ));
                }
                if source.card() == CardId::WetNurse
                    && !self.state.pending.as_ref().is_some_and(|pending| {
                        pending.player == player
                            && self.granted_family_growth_source_active(pending, source.card())
                            && pending.granted_action.as_ref().is_some_and(|action| {
                                action.supply_payment() == Some(&goods)
                                    && matches!(
                                        action.base_action(),
                                        cards::GrantedAction::FamilyGrowth {
                                            source: CardId::WetNurse,
                                            room_rule: cards::FamilyGrowthRoomRule::Ordinary,
                                            count,
                                        } if self.can_grant_family_growth(player, cards::FamilyGrowthRoomRule::Ordinary, *count, pending.action_cause())
                                    )
                            })
                    })
                {
                    return Err(RuleError::InvalidDecision(
                        "wet nurse payment lost its family growth".into(),
                    ));
                }
                if source.card() == CardId::HideFarmer {
                    let amount = goods.get(&Good::Food).copied().unwrap_or(0);
                    if amount == 0
                        || goods.len() != 1
                        || amount > self.state.players[player].farm.unused_cells().len() as u32
                        || self
                            .state
                            .card_table
                            .activation(source.card())
                            .is_none_or(|a| a.event_id != source.activation_event_id())
                        || !self
                            .state
                            .card_table
                            .rule_cards(player)
                            .expect("known owner")
                            .contains(&source.card())
                    {
                        return Err(RuleError::InvalidDecision(
                            "unused-land payment is no longer valid".into(),
                        ));
                    }
                }
                if source.card() == CardId::GardeningEnthusiast {
                    let valid = self.ability_payment_active(player, &source)
                        && source.key.ability_index().is_some_and(|index| {
                            cards::card(source.card()).is_ok_and(|definition| {
                                matches!(&definition.abilities[usize::from(index)].effect,
                                    cards::AbilityEffect::PayThenReceive { cost, gains }
                                        if cost == &goods && gains.is_empty())
                            })
                        })
                        && !self
                            .state
                            .card_animal_states
                            .iter()
                            .any(|holding| holding.source == source.source);
                    if !valid {
                        return Err(RuleError::InvalidDecision(
                            "crop loan already settled or terms changed".into(),
                        ));
                    }
                }
                let mut paid = goods.clone();
                self.apply_village_school_discount(
                    player,
                    Some(step.event.operation.event_id),
                    &mut paid,
                )?;
                let personal = self.personal_wood_payment(
                    player,
                    Some(step.event.operation.event_id),
                    paid.clone(),
                )?;
                if !self.action_food_ability_payment_available(player, &personal) {
                    return Err(RuleError::InsufficientGoods);
                }
                let oak = self.validate_oak_payment(player, &source, &goods)?;
                let stored_crop = self.validate_crop_storage_payment(player, &source, &goods)?;
                self.pay_with_fraudster_materials(player, &personal)?;
                if source.card() == CardId::FertilityShrine {
                    self.consume_terminal_animals(player, &personal);
                    self.open_housing(player, step.event.operation.clone(), 1, None);
                }
                if stored_crop || oak {
                    self.record_source_use(source.use_key(), None)?;
                }
                if source.card() == CardId::MarriageCounselor {
                    self.create_paid_guest(
                        source.source,
                        &step.event.operation,
                        step.event.action_cause,
                        worker_availability::GuestPlacementTiming::Ordinary,
                    )?;
                }
                if source.card() == CardId::GardeningEnthusiast {
                    self.state
                        .card_animal_states
                        .push(crate::card_animals::CardAnimalState {
                            source: source.source,
                            holding: crate::card_animals::CardAnimalHolding::CropLoanReturned {
                                crops: goods.clone(),
                            },
                        });
                }
                if source.card() == CardId::TrappistBeer {
                    self.skip_paid_harvest_phases(&source);
                }
                if source.card() == CardId::SpeculoosBakery {
                    self.create_paid_guest(
                        source.source,
                        &step.event.operation,
                        step.event.action_cause,
                        worker_availability::GuestPlacementTiming::CardGranted {
                            source: source.source,
                        },
                    )?;
                }
                if source.card() == CardId::MotherOfTwins {
                    self.state
                        .pending
                        .as_mut()
                        .expect("qualified growth")
                        .growth_amendment = Some(source);
                }
                step.event.result = Some(LifecycleResult::Payment { goods: paid });
            }
            LifecycleEffect::AwaitOccupationReplacement { .. }
            | LifecycleEffect::AwaitGovernorSelection { .. }
            | LifecycleEffect::AwaitAuction { .. }
            | LifecycleEffect::AwaitBakingMarker { .. }
            | LifecycleEffect::AwaitMarkedAction { .. }
            | LifecycleEffect::AwaitPrivateRoundOrder { .. }
            | LifecycleEffect::AwaitBorrowedPrivateRoundOrder { .. }
            | LifecycleEffect::AwaitFutureRoundOrder { .. }
            | LifecycleEffect::AwaitDelayedGuest { .. }
            | LifecycleEffect::AwaitGrainSale { .. }
            | LifecycleEffect::AwaitTableConversion { .. }
            | LifecycleEffect::AwaitFenceMarker { .. }
            | LifecycleEffect::AwaitBeggingLetter { .. }
            | LifecycleEffect::AwaitImmediateCardChoice { .. }
            | LifecycleEffect::AwaitNightWatchExchange { .. }
            | LifecycleEffect::AwaitMonasticGuest { .. }
            | LifecycleEffect::AwaitImmediateRemodel { .. }
            | LifecycleEffect::AwaitImmediateAnimalPurchase { .. }
            | LifecycleEffect::AwaitCropWithdrawal { .. }
            | LifecycleEffect::AwaitHousing { .. }
            | LifecycleEffect::AwaitBreeding { .. }
            | LifecycleEffect::AwaitBake { .. }
            | LifecycleEffect::AwaitTiming { .. } => {
                unreachable!()
            }
            LifecycleEffect::DrawFieldMessengerCell => {
                let player = step.event.actor.expect("Field Messenger draw actor");
                let activation = step
                    .event
                    .operation
                    .parent_event_id
                    .expect("Field Messenger activation");
                if !self
                    .state
                    .card_table
                    .physical_rule_source(player, CardId::FieldMessenger)
                    .is_some_and(|source| source.activation_event_id == activation)
                {
                    return Err(RuleError::InvalidDecision(
                        "Field Messenger lost its active card play".into(),
                    ));
                }
                let unused = self.state.players[player].farm.unused_cells();
                let index = self
                    .state
                    .card_random
                    .draw_indices(unused.len() as u32, 1)?[0];
                let cell = unused
                    .into_iter()
                    .nth(index as usize)
                    .expect("drawn farm cell");
                self.begin_immediate_granted_action(
                    player,
                    activation,
                    cards::GrantedAction::DevelopFarmCell { cell },
                    true,
                )?;
                self.undo = None;
                step.event.result = Some(LifecycleResult::FieldMessengerCell { cell });
            }
            LifecycleEffect::DealBeggingLetter { exchange, keep } => {
                step.event.result = Some(self.deal_begging_letter(exchange, keep)?);
            }
            LifecycleEffect::FlipWhiteBrazilian { source, cell } => {
                if self
                    .state
                    .card_table
                    .physical_rule_source(source.owner, CardId::WhiteBrazilian)
                    != Some(source)
                {
                    return Err(RuleError::InvalidDecision(
                        "White Brazilian lost its coin flip source".into(),
                    ));
                }
                let heads = self.state.card_random.draw_indices(2, 1)?[0] == 0;
                self.undo = None;
                if heads {
                    self.queue_card_receipts(
                        CardId::WhiteBrazilian,
                        source.activation_event_id,
                        step.event.operation.event_id,
                        vec![(source.owner, goods(&[(Good::Boar, 1)]))],
                        step.event.action_cause,
                    )?;
                }
                step.event.result = Some(LifecycleResult::WhiteBrazilianFlip {
                    source,
                    cell,
                    heads,
                });
            }
            LifecycleEffect::DrawSpielwieseOccupations {
                player,
                activation_event_id,
            } => {
                step.event.result = Some(self.resolve_spielwiese_draw(
                    player,
                    activation_event_id,
                    step.event.action_cause,
                )?);
            }
            LifecycleEffect::DrawGovernorOccupations {
                player,
                activation,
                cards,
            } => {
                step.event.result = Some(self.commit_governor_draw(
                    player,
                    activation,
                    cards,
                    &step.event.operation,
                    step.event.action_cause,
                )?);
            }
            LifecycleEffect::KeepGovernorOccupations {
                player,
                activation,
                draw_event_id,
                positions,
            } => {
                step.event.result = Some(self.commit_governor_keep(
                    player,
                    activation,
                    draw_event_id,
                    positions,
                )?);
            }
            LifecycleEffect::BeginOccupationReplacement { owner, source } => {
                step.event.result = Some(self.begin_occupation_replacement(
                    owner,
                    source,
                    &step.event.operation,
                )?);
            }
            LifecycleEffect::SelectOccupationReplacement {
                player,
                source,
                original,
                card,
            } => {
                step.event.result =
                    Some(self.commit_occupation_replacement(player, source, original, card)?);
            }
            LifecycleEffect::ApplyHousing { player, plan } => {
                step.event.result = Some(self.commit_housing(
                    player,
                    plan,
                    step.event.operation.parent_event_id,
                )?);
                self.queue_winter_room_discard(
                    player,
                    step.event.operation.event_id,
                    step.event.action_cause,
                )?;
            }
            LifecycleEffect::PayLivestockBreeding { player, paid } => {
                if paid.source.card() != CardId::LivestockKeeper
                    || paid.source.user() != player
                    || !self.state.card_table.rule_source_live(paid.source)
                    || !self.state.lifecycle.iter().any(|next| {
                        next.event.actor == Some(player)
                            && next.event.operation.parent_event_id == step.event.operation.parent_event_id
                            && matches!(next.effect, LifecycleEffect::Breed { animal, offspring: 2, .. } if animal == paid.animal)
                    })
                {
                    return Err(RuleError::InvalidDecision("Livestock Keeper requires its selected birth".into()));
                }
                let goods = goods(&[(Good::Food, 1)]);
                farm_actions::pay_inventory(&mut self.state.players[player].inventory, &goods)?;
                step.event.result = Some(LifecycleResult::Payment { goods });
            }
            LifecycleEffect::SettleOffspring {
                player,
                previous_stock,
            } => {
                let breeding = step.event.operation.parent_event_id.ok_or_else(|| {
                    RuleError::InvalidDecision("missing breeding operation".into())
                })?;
                let mut available = self.retained_offspring(player, breeding);
                available.retain(|species, count| {
                    *count = (*count).min(
                        self.state.players[player]
                            .inventory
                            .get(species)
                            .copied()
                            .unwrap_or(0)
                            .saturating_sub(previous_stock.get(species).copied().unwrap_or(0)),
                    );
                    *count > 0
                });
                step.event.result = Some(LifecycleResult::HousedOffspring { available });
            }
            LifecycleEffect::Breed {
                animal,
                parents,
                offspring,
            } => {
                step.event.result = Some(LifecycleResult::Breeding {
                    animal,
                    parents,
                    offspring,
                    grasshopper_source: step
                        .event
                        .actor
                        .and_then(|player| self.grasshopper_birth_source(player, animal)),
                });
            }
            LifecycleEffect::StoreNurseryBirth {
                source,
                animal,
                amount,
            } => {
                step.event.result = Some(self.store_nursery_birth(
                    source,
                    &step.event.operation,
                    animal,
                    amount,
                )?);
            }
            LifecycleEffect::ReceiveBirth {
                player,
                animal,
                amount,
                bundle_id,
            } => {
                add_goods(
                    &mut self.state.players[player].inventory,
                    &goods(&[(animal, amount)]),
                );
                self.state.players[player].housing_pending = true;
                step.event.result = Some(LifecycleResult::AnimalReceipt {
                    bundle_id,
                    goods: goods(&[(animal, amount)]),
                    from: GoodsSource::GeneralStock,
                    cause_event_id: step
                        .event
                        .operation
                        .parent_event_id
                        .expect("birth receive has parent"),
                });
                self.defer_birth_receipt_purchase(&step.event)?;
            }
            LifecycleEffect::DrawRandomOccupation {
                player,
                action_event_id,
                student_source,
                occupation_food_cost,
                cost,
                candidates,
            } => {
                step.event.result = Some(self.commit_random_occupation(
                    player,
                    student_source,
                    occupation_food_cost,
                    cost,
                    &candidates,
                    step.event.operation.event_id,
                    action_event_id,
                )?);
            }
            LifecycleEffect::RedrawOccupationHand { source } => {
                if source.card != CardId::Professor
                    || step.event.operation.parent_event_id != Some(source.activation_event_id)
                    || self
                        .state
                        .card_table
                        .physical_rule_source(source.owner, source.card)
                        != Some(source)
                {
                    return Err(RuleError::InvalidDecision(
                        "occupation redraw source changed".into(),
                    ));
                }
                let (discarded, drawn) = self
                    .state
                    .card_table
                    .redraw_occupation_hand(source.owner)
                    .map_err(card_actions::card_error)?;
                if drawn > 0 {
                    self.undo = None;
                }
                step.event.result = Some(LifecycleResult::OccupationHandRedraw {
                    player: source.owner,
                    discarded,
                    drawn,
                });
            }
            LifecycleEffect::RedrawMinorHand {
                player,
                card,
                activation_event_id,
                candidates,
            } => {
                step.event.result = Some(if card == CardId::Geode {
                    self.draw_geode_minors(
                        player,
                        activation_event_id,
                        &candidates,
                        step.event.action_cause,
                    )?
                } else {
                    self.commit_minor_redraw(player, card, activation_event_id, &candidates)?
                });
            }
            LifecycleEffect::None => {
                if step.event.operation.target == "final-scoring"
                    && step.event.boundary == Some(Boundary::Before)
                {
                    for player in &mut self.state.players {
                        player.farm.discard_temporary_grain(|_| true);
                    }
                    self.queue_overdue_vegetable_loans(&step.event.operation)?;
                }
            }
            LifecycleEffect::TransferVirtuousFence { source, change } => {
                use crate::virtuous_hero::VirtuousFenceChange;
                match change {
                    VirtuousFenceChange::Distribute => {
                        self.distribute_virtuous_fences(&source, &step.event.operation)?
                    }
                    VirtuousFenceChange::Reclaim { holder, good } => self.reclaim_virtuous_fence(
                        &source,
                        holder,
                        good,
                        &step.event.operation,
                        step.event.action_cause,
                    )?,
                }
                step.event.result = Some(LifecycleResult::VirtuousFenceTransfer { source, change });
            }
            LifecycleEffect::ChangeVegetableLoan { player, change } => {
                let food = self.change_vegetable_loan(player, change, &step.event.operation)?;
                step.event.result = Some(LifecycleResult::VegetableLoan { change, food });
            }
            LifecycleEffect::OfferMatchmakerRetirement { source } => {
                if source.card != CardId::Matchmaker
                    || source.round != self.state.round
                    || !self
                        .state
                        .card_table
                        .successful_plays()
                        .any(|play| play == source)
                {
                    return Err(RuleError::InvalidDecision(
                        "retirement lost its successful card play".into(),
                    ));
                }
                self.offer_matchmaker_retirement(source, &step.event.operation);
                emit = false;
            }
            LifecycleEffect::SendDiscovererWorker { traveler } => {
                if step.event.operation.parent_event_id != Some(traveler.source.event_id)
                    || step.event.actor != Some(traveler.source.owner)
                {
                    return Err(RuleError::InvalidDecision(
                        "family journey no longer matches its card play".into(),
                    ));
                }
                let return_round = self.send_discoverer_worker(&traveler)?;
                step.event.result = Some(LifecycleResult::DiscovererDeparture {
                    traveler,
                    return_round,
                });
            }
            LifecycleEffect::ReturnDiscovererWorker { source, worker } => {
                self.return_discoverer_worker(source, worker, &step.event.operation)?;
                step.event.result = Some(LifecycleResult::DiscovererArrival { source, worker });
            }
            LifecycleEffect::LodgeInJoyHouse { lodging } => {
                self.validate_joy_house_lodging(&lodging, &step.event)?;
                step.event.result = Some(LifecycleResult::JoyHouseLodging { lodging });
            }
            LifecycleEffect::UseJoyHouseLowerSpace { pair } => {
                self.enter_joy_house_lower_space(&pair, &step.event)?;
                step.event.result = Some(LifecycleResult::JoyHousePair { pair });
            }
            LifecycleEffect::RemovePlayingWorker { removed } => {
                self.remove_cypress_family(&removed, &step.event)?;
                step.event.result = Some(LifecycleResult::FamilyMemberRemoved { removed });
            }
            LifecycleEffect::ReturnPlayingWorker { returned } => {
                if step.event.operation.target != "worker-return"
                    || step.event.operation.parent_event_id != Some(returned.source.event_id)
                    || step.event.actor != Some(returned.source.owner)
                    || step.event.round != self.state.round
                {
                    return Err(RuleError::InvalidDecision(
                        "playing family return operation changed".into(),
                    ));
                }
                self.return_playing_worker(&returned)?;
                step.event.result = Some(LifecycleResult::PlayingWorkerReturn { returned });
            }
            LifecycleEffect::RevealDetectiveRound { source } => {
                step.event.result = Some(self.reveal_detective_round(source)?);
            }
            LifecycleEffect::SettleFraudsterMaterials { source } => {
                let (forfeited, begging) = self.settle_fraudster_materials(source)?;
                step.event.result = Some(LifecycleResult::FraudsterSettlement {
                    source,
                    forfeited,
                    begging,
                });
            }
            LifecycleEffect::PlaceStreetChansonnierPerson { source, worker } => {
                let space =
                    self.place_street_person(source.clone(), worker, &step.event.operation)?;
                step.event.result = Some(LifecycleResult::StreetChansonnierPlacement {
                    source: source.source,
                    worker,
                    space,
                });
            }
            LifecycleEffect::HideDetectiveRound => {
                step.event.result = self
                    .hide_detective_round()
                    .map(|space| LifecycleResult::HideRound { space });
            }
            LifecycleEffect::ReturnWorker { player, worker } => {
                if self
                    .state
                    .round_context
                    .backpacker
                    .as_ref()
                    .is_some_and(|stay| stay.source.user() == player && stay.worker == worker)
                {
                    self.refresh_lifecycle_state();
                    return Ok(());
                }
                let from = self.state.players[player]
                    .person_location_mut(worker)
                    .expect("queued person exists")
                    .take()
                    .expect("queued worker was placed");
                if worker == WorkerRef::ReedHut && !self.reed_hut_resident_active(player) {
                    self.state.players[player].reed_hut_resident = None;
                }
                step.event.result = Some(LifecycleResult::WorkerReturn {
                    worker,
                    from,
                    to: "home".into(),
                });
            }
            LifecycleEffect::TransferIrrigationSeeds { quote } => {
                step.event.result = Some(self.transfer_irrigation_seeds(&quote)?);
            }
            LifecycleEffect::SowIrrigation { quote } => {
                step.event.result = Some(self.sow_irrigation(&quote, &step.event.operation)?);
            }
            LifecycleEffect::DiscardWinterRoom { source } => {
                step.event.result = Some(self.discard_winter_room(source)?);
            }
            LifecycleEffect::HarvestOneField { source, crop } => {
                let player = source.source.user();
                if self.state.phase != Phase::ReturnHome
                    || source.card() != CardId::ArtistsGarden
                    || !self.ability_payment_active(player, &source)
                    || !self
                        .garden_harvest_crops(player)
                        .any(|candidate| candidate == crop)
                {
                    return Err(RuleError::InvalidDecision(
                        "garden harvest lost its selected crop".into(),
                    ));
                }
                let mut queue = VecDeque::new();
                self.queue_crop_harvest_sources(
                    &mut queue,
                    self.state.phase,
                    self.state.round,
                    &step.event.operation,
                    player,
                    vec![crop],
                )?;
                queue.append(&mut self.state.lifecycle);
                self.state.lifecycle = queue;
            }
            LifecycleEffect::HarvestCrop {
                player,
                source,
                receive_id,
            } => {
                step.event.result = Some(self.harvest_crop_receipt(
                    player,
                    player,
                    source,
                    Some(receive_id),
                    step.event.operation.event_id,
                )?);
            }
            LifecycleEffect::CashCropHarvest { player, source } => {
                let card = self.stored_good_source(player, CardId::CashCrop)
                    .filter(|card| matches!(source, CropStackRef::Card { card: CardId::CashCrop, activation_event_id, .. } if card.event_id == activation_event_id))
                    .ok_or_else(|| RuleError::InvalidDecision("Cash Crop lost its field activation".into()))?;
                let harvest = self.harvest_crop_receipt(
                    player,
                    player,
                    source,
                    None,
                    step.event.operation.event_id,
                )?;
                let LifecycleResult::CropHarvest { goods, .. } = &harvest else {
                    unreachable!("Cash Crop harvest returns actual crop evidence");
                };
                let points = self.operation("card-points", Some(step.event.operation.event_id))?;
                let mut queue = VecDeque::new();
                Self::queue_operation(
                    &mut queue,
                    step.phase,
                    step.event.round,
                    &points,
                    Some(player),
                    LifecycleEffect::AwardCardPoints {
                        source: card,
                        bonus_points: goods.values().copied().sum(),
                    },
                );
                queue.append(&mut self.state.lifecycle);
                self.state.lifecycle = queue;
                step.event.result = Some(harvest);
            }
            LifecycleEffect::HarvestFieldTransfer {
                player,
                source_player,
                source,
                receive_id,
            } => {
                if !self
                    .other_grain_fields(player)
                    .contains(&(source_player, source))
                {
                    return Err(RuleError::InvalidDecision(
                        "opponent grain field is no longer available".into(),
                    ));
                }
                step.event.result = Some(self.harvest_crop_receipt(
                    source_player,
                    player,
                    source,
                    Some(receive_id),
                    step.event.operation.event_id,
                )?);
            }
            LifecycleEffect::AwaitHarvestUse { .. }
            | LifecycleEffect::AwaitPartialHarvestConversion { .. } => unreachable!(),
            LifecycleEffect::ConvertHarvest {
                player,
                receipt,
                receive_id,
            } => {
                self.validate_harvest_activation(player, receipt.source)?;
                if self.state.round_context.harvest_holding.get(&player)
                    != Some(&goods(&[(Good::Vegetable, 1)]))
                {
                    return Err(RuleError::InvalidDecision(
                        "fresh vegetable receipt is unavailable".into(),
                    ));
                }
                let output = goods(&[(Good::Food, 4)]);
                self.state
                    .round_context
                    .harvest_holding
                    .insert(player, output.clone());
                self.set_harvest_receipt(
                    receive_id,
                    player,
                    receipt.source,
                    receipt.harvest_event_id,
                    &output,
                    GoodsSource::GeneralStock,
                );
                step.event.result = Some(LifecycleResult::HarvestConversion {
                    receipt,
                    source_card: CardId::LettucePatch,
                    input: goods(&[(Good::Vegetable, 1)]),
                    output,
                });
            }
            LifecycleEffect::BeginForcedBake {
                player,
                source,
                grain,
                receipt,
            } => {
                self.begin_forced_bake(player, source, grain, receipt, step.event.action_cause)?;
                emit = false;
            }
            LifecycleEffect::ConvertForcedGrain {
                player,
                amount,
                opportunity_id,
            } => {
                step.event.result = Some(self.commit_forced_grain_fallback(
                    player,
                    amount,
                    opportunity_id,
                    step.event.operation.clone(),
                )?);
            }
            LifecycleEffect::ServeHashWithFries { source } => {
                step.event.result = Some(self.serve_hash_with_fries(source, &step.event)?);
            }
            LifecycleEffect::HarvestTulipFood { player, cell } => {
                let owner = &mut self.state.players[player];
                if owner.farm.take_tulip_food(cell) {
                    let received = goods(&[(Good::Food, 1)]);
                    add_goods(&mut owner.inventory, &received);
                    step.event.result = Some(LifecycleResult::FarmFieldStockReceipt {
                        from: GoodsSource::FarmFieldStock { player, cell },
                        goods: received,
                    });
                }
            }
            LifecycleEffect::ReceiveHarvest { player } => {
                let received = self
                    .state
                    .round_context
                    .harvest_holding
                    .remove(&player)
                    .unwrap_or_default();
                add_goods(&mut self.state.players[player].inventory, &received);
                if let Some(LifecycleResult::FieldReceipt {
                    source_player,
                    source,
                    ..
                }) = &step.event.result
                    && *source_player == player
                {
                    self.queue_forced_baking_receipt(
                        player,
                        *source,
                        &received,
                        step.event.operation.clone(),
                        step.event.action_cause,
                    )?;
                }
            }
            LifecycleEffect::AwaitFeed { .. } => unreachable!(),
            LifecycleEffect::DiscardUnfedRam { source } => {
                self.state
                    .card_table
                    .discard_ram(source)
                    .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
                step.event.result = Some(LifecycleResult::RamDiscarded { source });
            }
            LifecycleEffect::PayFeed {
                player,
                food,
                potato_food,
            } => {
                if potato_food.is_some_and(|amount| amount.get() > self.potato_feeding_food(player))
                {
                    return Err(RuleError::InvalidDecision(
                        "food from vegetables is no longer available for feeding".into(),
                    ));
                }
                farm_actions::pay_inventory(
                    &mut self.state.players[player].inventory,
                    &goods(&[(Good::Food, food)]),
                )?;
            }
            LifecycleEffect::Feed {
                player,
                food,
                required,
                clay,
            } => {
                if let Some((source, person)) = clay
                    && !self.state.lifecycle_trace.iter().any(|event| {
                        event.boundary.is_none()
                            && event.operation.parent_event_id
                                == Some(step.event.operation.event_id)
                            && matches!(
                                event.result,
                                Some(LifecycleResult::HungerWallPayment {
                                    source: paid_source,
                                    player: paid_player,
                                    person: paid_person,
                                }) if paid_source == source
                                    && paid_player == player
                                    && paid_person == person
                            )
                    })
                {
                    return Err(RuleError::InvalidDecision(
                        "Hunger Wall feeding requires its completed clay payment".into(),
                    ));
                }
                let begging = cards::feeding_begging(
                    required,
                    food,
                    self.state.players[player]
                        .inventory
                        .get(&Good::Food)
                        .copied()
                        .unwrap_or(0),
                    &self.feeding_modifiers(player),
                );
                self.receive_begging(player, BeggingOrigin::Feeding, begging)?;
                self.state.players[player].newborns.clear();
                self.state.round_context.potato_feeding_food.remove(&player);
                step.event.result = Some(LifecycleResult::Feeding {
                    required,
                    paid: food,
                    begging,
                });
            }
            LifecycleEffect::ConvertRaw {
                player,
                good,
                amount,
            } => {
                let input = goods(&[(good, amount)]);
                let output = goods(&[(Good::Food, self.raw_conversion_food(player, good, amount))]);
                self.require_academy_conversion(player, &input, &output, &Inventory::new())?;
                self.quote_pieceworker_conversion(player, &input)?;
                self.record_pieceworker_conversion(player, &input, &output)?;
                farm_actions::pay_inventory(&mut self.conversion_input_stock(player), &input)?;
                let inventory = &mut self.state.players[player].inventory;
                farm_actions::pay_inventory(inventory, &input)?;
                if let Some(&food) = output.get(&Good::Food) {
                    let held = inventory.entry(Good::Food).or_default();
                    *held = held
                        .checked_add(food)
                        .ok_or_else(|| RuleError::InvalidDecision("food count overflow".into()))?;
                }
            }
            LifecycleEffect::ReceiveCardReservation { id, bundle_id } => {
                let reservation = self
                    .state
                    .card_table
                    .reservations()
                    .find(|reservation| reservation.id == id)
                    .cloned()
                    .ok_or_else(|| RuleError::InvalidDecision("missing card reservation".into()))?;
                let effect = self
                    .state
                    .card_table
                    .complete_reservation(id, self.state.round)
                    .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
                if let Some(cards::Effect::Receive { source, goods }) = effect {
                    for (&good, &amount) in &goods {
                        self.state.players[reservation.owner]
                            .inventory
                            .get(&good)
                            .copied()
                            .unwrap_or(0)
                            .checked_add(amount)
                            .ok_or_else(|| {
                                RuleError::InvalidDecision("receipt count overflow".into())
                            })?;
                    }
                    add_goods(&mut self.state.players[reservation.owner].inventory, &goods);
                    self.record_action_receipt(step.event.action_cause, reservation.owner, &goods);
                    if crate::animal_actions::has_animals(&goods) {
                        // Completing the durable reservation and crediting its
                        // goods happens once, before the housing continuation.
                        self.open_housing(
                            reservation.owner,
                            step.event.operation.clone(),
                            1,
                            step.event.action_cause,
                        );
                    }
                    step.event.result = Some(LifecycleResult::CardReceipt {
                        reservation_id: id,
                        bundle_id,
                        trigger_event_id: step
                            .event
                            .operation
                            .parent_event_id
                            .expect("receipt has trigger parent"),
                        source_card: source,
                        cause_event_id: reservation.cause_event_id,
                        from: GoodsSource::GeneralStock,
                        goods,
                    });
                }
            }
            LifecycleEffect::ConvertCardBatch { player, prepared } => {
                let result = self.resolve_conversion_batch(
                    player,
                    &prepared,
                    &step.event.operation,
                    step.event.action_cause,
                )?;
                if let Some(after) = self.state.lifecycle.iter_mut().find(|queued| {
                    queued.event.operation == step.event.operation
                        && queued.event.boundary == Some(Boundary::After)
                }) {
                    after.event.result = Some(result.clone());
                }
                step.event.result = Some(result);
            }
            LifecycleEffect::ConvertStoredCrop {
                player,
                source,
                quote,
            } => {
                self.commit_stored_crop_conversion(player, &source, &quote)?;
                let result = LifecycleResult::StoredCropConversion { source, quote };
                if let Some(after) = self.state.lifecycle.iter_mut().find(|queued| {
                    queued.event.operation == step.event.operation
                        && queued.event.boundary == Some(Boundary::After)
                }) {
                    after.event.result = Some(result.clone());
                }
                step.event.result = Some(result);
            }
            LifecycleEffect::ConvertCard {
                player,
                source,
                recipe_index,
                units,
                target,
                opportunity_id,
            } => {
                let card = source.card();
                let survivalist_food = self.survivalist_fishing_due(source, opportunity_id);
                let quote = self.commit_card_conversion(
                    player,
                    source,
                    recipe_index,
                    units,
                    target,
                    opportunity_id,
                )?;
                self.defer_conversion_output(
                    player,
                    card,
                    recipe_index,
                    &quote.deferred_output,
                    &step.event.operation,
                )?;
                if target == cards::Target::BreadBake {
                    self.record_baking_conversion(
                        step.event.operation.clone(),
                        card,
                        recipe_index,
                        quote.input.get(&Good::Grain).copied().unwrap_or(0),
                    );
                }
                let animal_input = crate::animal_actions::has_animals(&quote.input);
                let animal_output = crate::animal_actions::has_animals(&quote.output);
                if animal_input {
                    self.state.players[player].housing_pending = true;
                }
                if animal_input || animal_output {
                    // The convert.after boundary remains ahead of settlement.
                    // An existing housing marker is reused, so an animal made
                    // by one conversion can itself be converted before housing.
                    self.open_housing(
                        player,
                        step.event.operation.clone(),
                        1,
                        step.event.action_cause,
                    );
                }
                if survivalist_food {
                    self.queue_survivalist_fishing_food(
                        player,
                        &step.event.operation,
                        step.event.action_cause,
                    )?;
                }
                let result = LifecycleResult::CardConversion {
                    source,
                    deferred_output: quote.deferred_output,
                    bonus_points: quote.bonus_points,
                    source_card: card,
                    recipe_index,
                    opportunity_id,
                    input: quote.input,
                    output: quote.output,
                    transfer_target: GoodsSource::GeneralStock,
                };
                if let Some(after) = self.state.lifecycle.iter_mut().find(|queued| {
                    queued.event.operation == step.event.operation
                        && queued.event.boundary == Some(Boundary::After)
                }) {
                    after.event.result = Some(result.clone());
                }
                step.event.result = Some(result);
            }
            LifecycleEffect::CompleteGrainSale {
                seller,
                source,
                buyer,
            } => {
                step.event.result =
                    Some(self.commit_grain_sale(seller, source, buyer, &step.event.operation)?);
            }
            LifecycleEffect::ScheduleWine {
                player,
                source,
                due,
            } => {
                step.event.result =
                    Some(self.schedule_wine(player, due, &source, &step.event.operation)?);
            }
            LifecycleEffect::MatureWine {
                player,
                source,
                bonus_points,
            } => {
                let result =
                    self.mature_wine(player, source, bonus_points, &step.event.operation)?;
                if let Some(after) = self.state.lifecycle.iter_mut().find(|queued| {
                    queued.event.operation == step.event.operation
                        && queued.event.boundary == Some(Boundary::After)
                }) {
                    after.event.result = Some(result.clone());
                }
                step.event.result = Some(result);
            }
            LifecycleEffect::ConvertAbility {
                bonus_points,
                player,
                source,
                input,
                output,
            } => {
                self.require_permitted_conversion(player, &input, &output)?;
                if !source.key_matches_source()
                    || (matches!(source.source, RuleSource::Borrowed { .. })
                        && !self.state.card_table.rule_source_live(source.source))
                    || self
                        .state
                        .card_table
                        .activation_is_face_down(source.card(), source.activation_event_id())
                {
                    return Err(RuleError::InvalidDecision(
                        "conversion source is face down".into(),
                    ));
                }
                let zoo_trade = source.card() == CardId::HomeZoo;
                if crate::animal_actions::has_animals(&input)
                    && self.resolving_breeding()
                    && !zoo_trade
                {
                    if self.early_newborn_budget(player).is_none()
                        || output.get(&Good::Food).copied().unwrap_or(0) == 0
                    {
                        return Err(RuleError::InvalidDecision(
                            "animals are protected during breeding".into(),
                        ));
                    }
                    self.validate_early_newborn_conversion(player, &input)?;
                }
                if source.card() == CardId::Hunter {
                    self.validate_hunter_input(player, &source, &input)?;
                }
                if matches!(source.key, BoundaryKey::SharedConversion { .. }) {
                    let owner = self
                        .shared_conversion_source_owned(player, &source)
                        .ok_or_else(|| {
                            RuleError::InvalidDecision(
                                "shared conversion lost its active source".into(),
                            )
                        })?;
                    let quote = self
                        .shared_conversion_quote(player, owner, source.card())
                        .ok_or(RuleError::InsufficientGoods)?;
                    if quote.input != input || quote.output != output {
                        return Err(RuleError::InvalidDecision(
                            "shared conversion quote changed".into(),
                        ));
                    }
                }
                let meat_supplier = source.card() == CardId::MeatSupplier;
                if meat_supplier
                    && (!self.ability_payment_active(player, &source)
                        || bonus_points != 1
                        || !output.is_empty()
                        || !(input == goods(&[(Good::Boar, 1)])
                            || input == goods(&[(Good::Cattle, 1)])))
                {
                    return Err(RuleError::InvalidDecision(
                        "meat supply lost its active harvest trade".into(),
                    ));
                }
                let mut available = self.conversion_input_stock(player);
                crate::farm_actions::pay_inventory(&mut available, &input)?;
                let mut converted_inventory = self.state.players[player].inventory.clone();
                let (personal, materials) = self.split_fraudster_materials(player, &input);
                crate::farm_actions::pay_inventory(&mut converted_inventory, &personal)?;
                for (&good, &amount) in &output {
                    converted_inventory
                        .get(&good)
                        .copied()
                        .unwrap_or(0)
                        .checked_add(amount)
                        .ok_or_else(|| {
                            RuleError::InvalidDecision("conversion output overflow".into())
                        })?;
                }
                add_goods(&mut converted_inventory, &output);
                if let Some(payment) = &materials {
                    self.pay_card_materials(player, payment)?;
                }
                if zoo_trade {
                    self.remove_home_zoo_animal(player, &input)?;
                }
                self.state.players[player].inventory = converted_inventory;
                let animal_input = crate::animal_actions::has_animals(&input) && !zoo_trade;
                let animal_output = crate::animal_actions::has_animals(&output);
                if animal_input {
                    self.state.players[player].housing_pending = true;
                }
                if (animal_input || animal_output)
                    && !(source.card() == CardId::WitchOfHaarlem
                        && self.triggering_receipt_has_housing(player, source.trigger_event_id))
                {
                    self.open_housing(
                        player,
                        step.event.operation.clone(),
                        1,
                        step.event.action_cause,
                    );
                }
                if meat_supplier {
                    self.queue_rule_card_receipts(
                        source.source,
                        step.event.operation.event_id,
                        (0..PLAYER_COUNT)
                            .map(|recipient| (recipient, goods(&[(Good::Food, 1)])))
                            .collect(),
                        step.event.action_cause,
                    )?;
                }
                let result = LifecycleResult::AbilityConversion {
                    bonus_points,
                    source,
                    input,
                    output,
                    transfer_target: GoodsSource::GeneralStock,
                };
                if let Some(after) = self.state.lifecycle.iter_mut().find(|queued| {
                    queued.event.operation == step.event.operation
                        && queued.event.boundary == Some(Boundary::After)
                }) {
                    after.event.result = Some(result.clone());
                }
                step.event.result = Some(result);
            }
            LifecycleEffect::DistributeActionSpaceGoods {
                good,
                from,
                destinations,
                amount_each,
            } => {
                let destination_count = u32::try_from(destinations.len()).map_err(|_| {
                    RuleError::InvalidDecision(
                        "too many action-space distribution destinations".into(),
                    )
                })?;
                let removed = amount_each.checked_mul(destination_count).ok_or_else(|| {
                    RuleError::InvalidDecision("action-space goods count overflow".into())
                })?;
                let source = self
                    .state
                    .spaces
                    .iter_mut()
                    .find(|space| space.id == from)
                    .ok_or_else(|| {
                        RuleError::InvalidDecision(
                            "action-space distribution source is unavailable".into(),
                        )
                    })?;
                let available = source.accumulation.get(&good).copied().unwrap_or(0);
                if available < removed {
                    return Err(RuleError::InvalidDecision(
                        "action-space distribution source changed before resolution".into(),
                    ));
                }
                let remaining = available - removed;
                if remaining == 0 {
                    source.accumulation.remove(&good);
                } else {
                    source.accumulation.insert(good, remaining);
                }
                for destination in &destinations {
                    let space = self
                        .state
                        .spaces
                        .iter_mut()
                        .find(|space| space.id == *destination)
                        .ok_or_else(|| {
                            RuleError::InvalidDecision(
                                "action-space distribution destination is unavailable".into(),
                            )
                        })?;
                    let current = space.accumulation.get(&good).copied().unwrap_or(0);
                    space.accumulation.insert(
                        good,
                        current.checked_add(amount_each).ok_or_else(|| {
                            RuleError::InvalidDecision("action-space goods count overflow".into())
                        })?,
                    );
                }
                step.event.result = Some(LifecycleResult::ActionSpaceGoodsDistribution {
                    good,
                    from,
                    destinations,
                    amount_each,
                });
            }
            LifecycleEffect::PawnImprovement {
                player,
                source,
                card,
            } => {
                if source.card() != CardId::Pawnbroker
                    || !self.ability_payment_active(player, &source)
                    || !self.state.card_table.rule_source_live(source.source)
                    || !self
                        .pawnable_improvements(player)
                        .iter()
                        .any(|&(candidate, _)| candidate == card)
                {
                    return Err(RuleError::InvalidDecision(
                        "pawned improvement is no longer eligible".into(),
                    ));
                }
                self.state
                    .card_table
                    .pawn_improvement(player, card)
                    .map_err(crate::card_actions::card_error)?;
                step.event.result = Some(LifecycleResult::PawnImprovement { source, card });
            }
            LifecycleEffect::TradeAtMarketSquare {
                source,
                player,
                trade,
            } => {
                self.complete_market_square_trade(player, source, trade, &step.event.operation)?;
                step.event.result = Some(LifecycleResult::Payment {
                    goods: trade.payment(),
                });
            }
            LifecycleEffect::ExchangeReceivedGood {
                source,
                origin,
                exchange,
            } => {
                step.event.result = Some(self.return_alchemist_good(
                    source,
                    origin,
                    exchange,
                    &step.event.operation,
                    step.event.action_cause,
                )?);
            }
            LifecycleEffect::PlaceReturneeGrain {
                marker,
                action_event_id,
            } => {
                self.place_returnee_grain(&step.event.operation, marker.clone(), action_event_id)?;
                step.event.result = Some(LifecycleResult::ActionSpaceGoodsPlacement {
                    goods: goods(&[(Good::Grain, 1)]),
                    space: marker.space,
                });
            }
            LifecycleEffect::PlaceFlemishFood { source, space } => {
                if self.place_flemish_food(&source, &step.event.operation, &space)? {
                    step.event.result = Some(LifecycleResult::ActionSpaceGoodsPlacement {
                        goods: goods(&[(Good::Food, 1)]),
                        space,
                    });
                }
            }
            LifecycleEffect::PlaceGoodsOnActionSpace { goods, space } => {
                let target = self
                    .state
                    .spaces
                    .iter_mut()
                    .find(|candidate| candidate.id == space && candidate.implementation.usable())
                    .ok_or_else(|| {
                        RuleError::InvalidDecision(
                            "action-space placement target is unavailable".into(),
                        )
                    })?;
                for (&good, &amount) in &goods {
                    target
                        .accumulation
                        .get(&good)
                        .copied()
                        .unwrap_or(0)
                        .checked_add(amount)
                        .ok_or_else(|| {
                            RuleError::InvalidDecision("action-space goods count overflow".into())
                        })?;
                }
                add_goods(&mut target.accumulation, &goods);
                step.event.result =
                    Some(LifecycleResult::ActionSpaceGoodsPlacement { goods, space });
            }
            LifecycleEffect::EndRound => {
                if self.state.round == 14
                    && let Some(stay) = self.state.round_context.backpacker.take()
                {
                    step.event.result = Some(self.replay_backpacker(stay)?);
                }
                self.queue_agrarian_refunds(step.event.operation.event_id)?;
                self.expire_homo_ludens_space();
                for (index, player) in self.state.players.iter_mut().enumerate() {
                    let skipped = self.state.round_context.harvest_skips.iter().any(|fact| {
                        fact.player == index
                            && Some(fact.harvest_event_id) == self.state.round_context.harvest_id
                    });
                    if !is_harvest_round(self.state.round) || skipped {
                        player.newborns.clear();
                    }
                    if player.fruitcake_harvest == Some(self.state.round) {
                        player.fruitcake_harvest = None;
                    }
                    player
                        .guest_workers
                        .retain(|guest| guest.is_room_resident() || guest.round > self.state.round);
                }
            }
            LifecycleEffect::PrepareNextRound => {
                self.hide_detective_round();
                self.plan_next_round()?;
                emit = false;
            }
            LifecycleEffect::PassLinenWeaver => {
                if let Some((source, recipient)) = self
                    .state
                    .card_table
                    .pass_linen_weaver(self.state.round)
                    .map_err(|error| RuleError::InvalidDecision(error.to_string()))?
                {
                    step.event.result =
                        Some(LifecycleResult::LinenWeaverPassed { source, recipient });
                } else {
                    emit = false;
                }
            }
            LifecycleEffect::RevealRound => {
                // Revealing the shuffled card is an information/randomness
                // barrier. The preceding observation warns before this step.
                let id = self.round_order[usize::from(self.state.round) - 1].clone();
                if !self.state.spaces.iter().any(|space| space.id == id) {
                    self.undo = None;
                    let mut revealed = round_space(&id);
                    revealed.accumulation.clear();
                    self.state.spaces.push(revealed);
                }
                self.offer_towhead_growth();
                step.event.result = Some(LifecycleResult::Reveal { space: id });
            }
            LifecycleEffect::Replenish => {
                let mut added = BTreeMap::new();
                let water_house = self.state.card_table.effect_is_active(CardId::WaterHouse);
                let wild_boar_hunt = self.state.round.is_multiple_of(2)
                    && self.state.card_table.effect_is_active(CardId::WildBoarHunt);
                let future: BTreeSet<_> = self
                    .round_order
                    .iter()
                    .skip(usize::from(self.state.round))
                    .cloned()
                    .collect();
                for space in &mut self.state.spaces {
                    if future.contains(&space.id) {
                        continue;
                    }
                    let mut refill = space.refill.clone();
                    if water_house && space.id == "fishing" {
                        *refill.entry(Good::Food).or_default() += 1;
                    }
                    if wild_boar_hunt && space.id == "wild_boar" {
                        *refill.entry(Good::Boar).or_default() += 1;
                    }
                    if !refill.is_empty() {
                        add_goods(&mut space.accumulation, &refill);
                        added.insert(space.id.clone(), refill);
                    }
                }
                step.event.result = Some(LifecycleResult::Replenishment { added });
            }
            LifecycleEffect::StartWork => {
                if step.event.boundary == Some(Boundary::Start) {
                    self.capture_work_phase_start();
                }
                self.state.phase = Phase::Work;
                self.start_work_turn_order();
                if step.event.boundary == Some(Boundary::Before) {
                    step.event.actor = self.state.current_player;
                }
            }
            LifecycleEffect::Score => {
                self.state.card_animal_states.retain(|holding| {
                    !matches!(
                        holding.source.card(),
                        CardId::SparrenCastle | CardId::BielefeldCards | CardId::BakingPowder
                    )
                });
                self.optimize_final_housing();
                let outcome = self.calculate_outcome();
                self.state.outcome = Some(outcome.clone());
                step.event.result = Some(LifecycleResult::Scoring { outcome });
            }
        }
        if material_receipt {
            self.reduce_card_player_lifecycle_receipt(&step.event, previous_received.as_ref())?;
        }
        if step.event.operation.target == "goods-receive"
            && step.event.boundary == Some(Boundary::After)
            && self.state.card_table.effect_is_active(CardId::CardPlayer)
            && let Some(player) = step.event.actor
            && let Some(receipt) = step.event.receipt_fact()
            && !matches!(
                receipt.cause,
                cards::GoodsReceiptCause::Card {
                    card: CardId::CardPlayer
                }
            )
        {
            self.card_player_extra(
                player,
                &receipt.goods,
                step.event.action_cause,
                step.event.operation.event_id,
            )?;
        }
        if step.event.operation.target == "round" && step.event.boundary == Some(Boundary::End) {
            self.rotate_card_player()?;
        }
        if let Some(result) = &step.event.result {
            for next in &mut self.state.lifecycle {
                if next.event.operation.event_id == step.event.operation.event_id {
                    next.event.result = Some(result.clone());
                }
            }
        }
        if step.phase == Phase::Feeding && step.event.boundary.is_none() {
            self.update_potato_feeding_food(&step.event);
        }
        if emit {
            self.state.lifecycle_trace.push(step.event);
        }
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn start_work_turn_order(&mut self) {
        self.state.current_player = self.next_early_work_turn_player().or_else(|| {
            (0..PLAYER_COUNT)
                .map(|offset| (self.state.round_starting_player + offset) % PLAYER_COUNT)
                .find(|&p| self.has_work_turn_opportunity(p))
        });
        if self.state.current_player.is_none() {
            self.state.phase = Phase::WorkPhaseComplete;
        }
    }

    pub(crate) fn refresh_lifecycle_state(&mut self) {
        if let Some(next) = self.state.lifecycle.front() {
            if !matches!(next.effect, LifecycleEffect::StartWork) {
                self.state.phase = next.phase;
            }
            self.state.current_player = match next.effect {
                LifecycleEffect::AwaitCropWithdrawal { player, .. } => Some(player),
                LifecycleEffect::AwaitImmediateRemodel { source } => Some(source.owner),
                LifecycleEffect::AwaitMonasticGuest { ref source, .. } => {
                    Some(source.source.user())
                }
                LifecycleEffect::AwaitImmediateAnimalPurchase { source } => Some(source.owner),
                LifecycleEffect::AwaitLateSleep { source } => Some(source.user()),
                LifecycleEffect::AwaitPrivateRoundOrder { source } => Some(source.user()),
                LifecycleEffect::AwaitBorrowedPrivateRoundOrder { ref order, .. } => {
                    Some(order.expected.source.physical().owner)
                }
                LifecycleEffect::AwaitStoredGoodDeposit { source, .. } => Some(source.owner),
                LifecycleEffect::AwaitTableConversion { ref offer } => Some(offer.player),
                LifecycleEffect::AwaitAuction { ref auction } => {
                    auction.actor(self.state.round_starting_player)
                }
                LifecycleEffect::AwaitGrainSale { ref sale } => Some(sale.actor()),
                LifecycleEffect::AwaitBeggingLetter { ref exchange } => Some(exchange.actor()),
                LifecycleEffect::AwaitTiming { frame_id } => self.timing_player(frame_id),
                LifecycleEffect::AwaitBakingMarker {
                    source: crate::occupation_sources::PhysicalRuleSource { owner: player, .. },
                }
                | LifecycleEffect::AwaitMarkedAction { player, .. }
                | LifecycleEffect::AwaitFutureRoundOrder {
                    source: crate::action_spaces::CardActionSpaceRef { owner: player, .. },
                } => Some(player),
                LifecycleEffect::AwaitOccupationReplacement { player, .. }
                | LifecycleEffect::AwaitGovernorSelection { player, .. }
                | LifecycleEffect::AwaitFenceMarker { player, .. }
                | LifecycleEffect::AwaitDelayedGuest { player, .. }
                | LifecycleEffect::AwaitImmediateCardChoice { player, .. }
                | LifecycleEffect::AwaitNightWatchExchange { player, .. }
                | LifecycleEffect::AwaitHarvestUse { player, .. }
                | LifecycleEffect::AwaitPartialHarvestConversion { player }
                | LifecycleEffect::AwaitFeed { player }
                | LifecycleEffect::AwaitHousing { player, .. }
                | LifecycleEffect::AwaitBake { player } => Some(player),
                LifecycleEffect::AwaitBreeding { player, scope } => {
                    (!self.eligible_breeding(player, scope).is_empty()).then_some(player)
                }
                LifecycleEffect::ConvertRaw { player, .. }
                | LifecycleEffect::ConvertCard { player, .. }
                | LifecycleEffect::ConvertCardBatch { player, .. }
                | LifecycleEffect::ConvertAbility { player, .. }
                | LifecycleEffect::ConvertStoredCrop { player, .. } => Some(player),
                _ => next.event.actor.filter(|_| {
                    self.state.phase == Phase::Feeding || self.state.phase == Phase::Work
                }),
            };
        } else if let Some(pending) = &self.state.pending {
            self.state.current_player = Some(pending.player);
        } else if self.state.outcome.is_some() {
            self.state.phase = Phase::GameComplete;
            self.state.current_player = None;
        } else if self.active_work_movement_window().is_some() {
            self.resume_work_movements();
        } else if self.state.phase == Phase::WorkPhaseComplete {
            if self.has_ordinary_people() {
                self.state.phase = Phase::Work;
                self.start_work_turn_order();
            } else {
                self.state.current_player = None;
            }
        }
    }
    fn harvest_crop_receipt(
        &mut self,
        source_player: usize,
        recipient: usize,
        source: CropStackRef,
        receive_id: Option<u64>,
        cause_event_id: u64,
    ) -> Result<LifecycleResult, RuleError> {
        let good = self.crop_good(source_player, source)?;
        if receive_id.is_some() {
            self.state.players[recipient]
                .inventory
                .get(&good)
                .copied()
                .unwrap_or(0)
                .checked_add(1)
                .ok_or_else(|| RuleError::InvalidDecision("receipt count overflow".into()))?;
        }
        let before = self.state.players[source_player].farm.clone();
        let before_card_crops = self.state.players[source_player].card_crops.clone();
        let (harvested, from) =
            self.collect_crop_for_harvest(source_player, recipient, source, good)?;
        if let Some(receive_id) = receive_id {
            self.state
                .round_context
                .harvest_holding
                .insert(recipient, harvested.clone());
            self.set_harvest_receipt(
                receive_id,
                source_player,
                source,
                cause_event_id,
                &harvested,
                from.clone(),
            );
        }
        Ok(LifecycleResult::CropHarvest {
            source,
            source_player,
            from,
            before: Box::new(before),
            after: Box::new(self.state.players[source_player].farm.clone()),
            before_card_crops: Box::new(before_card_crops),
            after_card_crops: Box::new(self.state.players[source_player].card_crops.clone()),
            goods: harvested,
        })
    }
    fn collect_crop_for_harvest(
        &mut self,
        source_player: usize,
        recipient: usize,
        source: CropStackRef,
        good: Good,
    ) -> Result<(Inventory, GoodsSource), RuleError> {
        let preserve = source_player == recipient
            && good == Good::Vegetable
            && self
                .state
                .card_table
                .rule_cards(source_player)
                .expect("known player")
                .iter()
                .any(|&card| {
                    cards::card(card)
                        .expect("owned definition")
                        .modifiers
                        .contains(&cards::Modifier::PreserveHarvestedVegetables)
                });
        let harvested = if preserve {
            goods(&[(good, 1)])
        } else {
            match source {
                CropStackRef::Farm { stack, .. } => self.state.players[source_player]
                    .farm
                    .harvest_stack(stack)
                    .map_err(|e| RuleError::InvalidDecision(e.to_string()))?,
                CropStackRef::Card { .. } => self.state.players[source_player]
                    .card_crops
                    .harvest(source)
                    .map_err(RuleError::InvalidDecision)?,
            }
        };
        let from = if preserve {
            GoodsSource::GeneralStock
        } else {
            GoodsSource::CropField {
                player: source_player,
                source,
            }
        };
        Ok((harvested, from))
    }
    fn set_harvest_receipt(
        &mut self,
        receive_id: u64,
        player: usize,
        source: CropStackRef,
        cause_event_id: u64,
        goods: &Inventory,
        from: GoodsSource,
    ) {
        for next in &mut self.state.lifecycle {
            if next.event.operation.event_id == receive_id {
                next.event.result = Some(LifecycleResult::FieldReceipt {
                    from: from.clone(),
                    goods: goods.clone(),
                    source_player: player,
                    source,
                    cause_event_id,
                });
            }
        }
    }
    pub(crate) fn harvest_observation(&self) -> Option<HarvestObservation> {
        let LifecycleEffect::AwaitHarvestUse {
            player, receipt, ..
        } = self.state.lifecycle.front()?.effect
        else {
            return None;
        };
        Some(HarvestObservation {
            player,
            receipt,
            choices: vec![HarvestUse::KeepVegetable, HarvestUse::ConvertToFood4],
        })
    }
    pub(crate) fn choose_harvest(
        &mut self,
        player: usize,
        receipt: HarvestReceiptRef,
        choice: HarvestUse,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let current = self
            .harvest_observation()
            .ok_or_else(|| RuleError::InvalidDecision("no fresh harvest choice".into()))?;
        if player != current.player {
            return Err(RuleError::WrongPlayer {
                expected: current.player,
                actual: player,
            });
        }
        if receipt != current.receipt {
            return Err(RuleError::InvalidDecision("stale harvest receipt".into()));
        }
        self.validate_harvest_activation(player, receipt.source)?;
        if self.state.round_context.harvest_holding.get(&player)
            != Some(&goods(&[(Good::Vegetable, 1)]))
        {
            return Err(RuleError::InvalidDecision(
                "fresh vegetable receipt is unavailable".into(),
            ));
        }
        // A Lettuce choice is a child of the owner's already accepted extra phase.
        // A foreign confirmed decision still closes that earlier checkpoint.
        if !self.has_in_flight_extra_field_harvest(player)
            || self
                .undo
                .as_ref()
                .is_none_or(|checkpoint| checkpoint.actor != player)
        {
            self.begin_attempt(player);
        }
        let marker = self.state.lifecycle.pop_front().expect("harvest choice");
        let LifecycleEffect::AwaitHarvestUse { receive_id, .. } = marker.effect else {
            unreachable!()
        };
        if choice == HarvestUse::ConvertToFood4 {
            let convert = self.operation("goods-convert", Some(receipt.harvest_event_id))?;
            let mut steps = VecDeque::new();
            Self::queue_operation(
                &mut steps,
                Phase::Harvest,
                self.state.round,
                &convert,
                Some(player),
                LifecycleEffect::ConvertHarvest {
                    player,
                    receipt,
                    receive_id,
                },
            );
            for step in &mut steps {
                step.event.subject = Some(LifecycleSubject::CropStack {
                    source: receipt.source,
                });
            }
            steps.append(&mut self.state.lifecycle);
            self.state.lifecycle = steps;
        }
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn feeding_observation(&self) -> Option<FeedingObservation> {
        let LifecycleEffect::AwaitFeed { player } = self.state.lifecycle.front()?.effect else {
            return None;
        };
        Some(FeedingObservation {
            player,
            members: self.individual_feeding_requirements(player),
            card_requirements: self.card_feeding_requirements(player),
            clay_options: self.clay_feeding_options(player),
            required: self.feeding_required(player),
            available_food: self.state.players[player]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
        })
    }
    pub(crate) fn vacant_family_rooms(&self, player: usize) -> u32 {
        let actor = &self.state.players[player];
        (self.family_room_capacity_in_home(player)
            + u32::from(self.shelter_room_free(player))
            + u32::from(
                actor.backyard_residence.is_some()
                    || !self.backyard_growth_corners(player).is_empty(),
            ))
        .saturating_sub(actor.room_occupant_count() as u32)
    }
    fn vacant_rooms_for_growth(&self, player: usize) -> u32 {
        if self
            .state
            .card_table
            .played_in_round(player, CardId::WoodenButtons, self.state.round)
        {
            return 0;
        }
        self.vacant_family_rooms(player)
    }
    pub(crate) fn family_rooms_without_new_backyard(&self, player: usize) -> u32 {
        let actor = &self.state.players[player];
        (self.family_room_capacity_in_home(player) + u32::from(actor.backyard_residence.is_some()))
            .saturating_sub(actor.room_occupant_count() as u32)
    }
    pub(crate) fn family_room_capacity_in_home(&self, player: usize) -> u32 {
        let actor = &self.state.players[player];
        let extra: u32 = self
            .state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .iter()
            .flat_map(|&id| cards::card(id).expect("active card").modifiers)
            .filter_map(|modifier| match modifier {
                cards::Modifier::FamilyRoomCapacity {
                    materials,
                    additional,
                } if materials.contains(&actor.farm.material()) => Some(additional),
                _ => None,
            })
            .sum();
        actor.farm.family_room_count() as u32
            + self.carpenter_family_rooms(player)
            + extra
            + u32::from(self.grotto_room_is_ready(player))
    }
    pub(crate) fn carpenter_family_rooms(&self, player: usize) -> u32 {
        let count = self.state.players[player].farm.fenced_room_count();
        if count > 0
            && self
                .state
                .card_table
                .rule_source(player, CardId::MasterCarpenter)
                .is_some()
        {
            count as u32
        } else {
            0
        }
    }
    pub(crate) fn feeding_modifiers(&self, player: usize) -> Vec<cards::Modifier> {
        self.state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .iter()
            .flat_map(|&id| {
                cards::card(id)
                    .expect("owned cards have executable definitions")
                    .modifiers
            })
            .collect()
    }
    pub(crate) fn feeding_required(&self, player: usize) -> u32 {
        self.feeding_plan_required(player, None, u32::MAX)
    }
    pub(crate) fn feeding_plan_required(
        &self,
        player: usize,
        clay_worker: Option<WorkerRef>,
        food: u32,
    ) -> u32 {
        self.feeding_plan(player, clay_worker, food).0
    }
    fn feeding_plan(&self, player: usize, clay_worker: Option<WorkerRef>, food: u32) -> (u32, u32) {
        let (members, vegetable_food_used) = self.feeding_member_plan(player, clay_worker, food);
        let food = members.iter().map(|member| member.food).sum::<u32>()
            + self
                .card_feeding_requirements(player)
                .iter()
                .map(|requirement| requirement.food)
                .sum::<u32>();
        (food, vegetable_food_used)
    }
    pub(crate) fn card_feeding_requirements(&self, player: usize) -> Vec<CardFeedingRequirement> {
        self.state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .into_iter()
            .flat_map(|card| {
                let source = self
                    .state
                    .card_table
                    .rule_source(player, card)
                    .expect("active rule has a source");
                cards::card(card)
                    .expect("active rule executes")
                    .modifiers
                    .into_iter()
                    .filter_map(move |modifier| match modifier {
                        cards::Modifier::AdditionalFeedingFood { amount } => {
                            Some(CardFeedingRequirement {
                                source,
                                food: amount,
                            })
                        }
                        _ => None,
                    })
            })
            .collect()
    }
    pub(crate) fn choose_feed(&mut self, player: usize, food: u32) -> Result<(), RuleError> {
        self.choose_feed_plan(player, food, None)
    }
    pub(crate) fn choose_feed_plan(
        &mut self,
        player: usize,
        food: u32,
        clay: Option<(crate::action_spaces::CardActionSpaceRef, WorkerRef)>,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let feeding = self.feeding_observation().ok_or_else(|| {
            RuleError::InvalidDecision("family feeding is not awaiting a choice".into())
        })?;
        if player != feeding.player {
            return Err(RuleError::WrongPlayer {
                expected: feeding.player,
                actual: player,
            });
        }
        let clay_worker = clay.map(|(_, worker)| worker);
        let clay = clay
            .map(|(source, worker)| {
                self.validate_hunger_wall_payment(player, source, worker)?;
                self.worker_identity(player, worker)
                    .map(|person| (source, person))
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("Hunger Wall requires a current person".into())
                    })
            })
            .transpose()?;
        let (required, vegetable_food_used) = self.feeding_plan(player, clay_worker, food);
        let potato_food = std::num::NonZeroU32::new(vegetable_food_used);
        if food > required {
            return Err(RuleError::InvalidDecision(
                "feeding cannot exceed the required food".into(),
            ));
        }
        if food > feeding.available_food {
            return Err(RuleError::InsufficientGoods);
        }
        self.begin_attempt(player);
        let marker = self.state.lifecycle.pop_front().expect("feeding marker");
        let operation = self.operation("family-feed", Some(marker.event.operation.event_id))?;
        let mut steps = VecDeque::new();
        if let Some(source) = self.state.card_table.rule_source(player, CardId::Ram)
            && !self.source_used_in_round(source.use_key())
        {
            let discard =
                self.operation("improvement-discard", Some(marker.event.operation.event_id))?;
            Self::queue_operation(
                &mut steps,
                Phase::Feeding,
                self.state.round,
                &discard,
                Some(player),
                LifecycleEffect::DiscardUnfedRam {
                    source: source.physical(),
                },
            );
        }
        steps.push_back(LifecycleStep::new(
            Phase::Feeding,
            self.state.round,
            &operation,
            Some(Boundary::Before),
            Some(player),
            LifecycleEffect::None,
        ));
        if let Some((source, person)) = clay {
            let pay = self.operation("goods-pay", Some(operation.event_id))?;
            let mut clay_steps = VecDeque::new();
            Self::queue_operation(
                &mut clay_steps,
                Phase::Feeding,
                self.state.round,
                &pay,
                Some(player),
                LifecycleEffect::HungerWallPayment {
                    player,
                    source,
                    person,
                },
            );
            for step in &mut clay_steps {
                step.event.subject = Some(LifecycleSubject::CardStoragePayment {
                    source,
                    player,
                    goods: goods(&[(Good::Clay, 1)]),
                });
            }
            steps.append(&mut clay_steps);
        }
        if food > 0 {
            let pay = self.operation("goods-pay", Some(operation.event_id))?;
            Self::queue_operation(
                &mut steps,
                Phase::Feeding,
                self.state.round,
                &pay,
                Some(player),
                LifecycleEffect::PayFeed {
                    player,
                    food,
                    potato_food,
                },
            );
            for step in steps
                .iter_mut()
                .filter(|step| step.event.operation.event_id == pay.event_id)
            {
                step.event.result = Some(LifecycleResult::Payment {
                    goods: goods(&[(Good::Food, food)]),
                });
            }
        }
        steps.push_back(LifecycleStep::new(
            Phase::Feeding,
            self.state.round,
            &operation,
            None,
            Some(player),
            LifecycleEffect::Feed {
                player,
                food,
                required,
                clay,
            },
        ));
        steps.push_back(LifecycleStep::new(
            Phase::Feeding,
            self.state.round,
            &operation,
            Some(Boundary::After),
            Some(player),
            LifecycleEffect::None,
        ));
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        self.refresh_lifecycle_state();
        Ok(())
    }
    /// New terminal animals remain actual inventory, but cannot fund conversions.
    pub(crate) fn conversion_input_stock(&self, player: usize) -> Inventory {
        let mut available = self.state.players[player].inventory.clone();
        if let Some(newborns) = self.early_newborn_budget(player) {
            for good in [Good::Sheep, Good::Boar, Good::Cattle] {
                let count = newborns
                    .get(&good)
                    .copied()
                    .unwrap_or(0)
                    .min(available.get(&good).copied().unwrap_or(0));
                if count == 0 {
                    available.remove(&good);
                } else {
                    available.insert(good, count);
                }
            }
            return available;
        }
        if self.animal_feed_due(player) {
            for good in [Good::Sheep, Good::Boar, Good::Cattle] {
                available.remove(&good);
            }
        } else if let Some(protected) = self
            .state
            .round_context
            .terminal_animal_receipts
            .get(&player)
        {
            for (&good, &amount) in protected {
                let remaining = available
                    .get(&good)
                    .copied()
                    .unwrap_or(0)
                    .saturating_sub(amount);
                if remaining == 0 {
                    available.remove(&good);
                } else {
                    available.insert(good, remaining);
                }
            }
        }
        if self.grain_committed_to_sale(player) {
            let grain = available
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0)
                .saturating_sub(1);
            if grain == 0 {
                available.remove(&Good::Grain);
            } else {
                available.insert(Good::Grain, grain);
            }
        }
        self.fraudster_materials_stock(player, &available)
            .into_owned()
    }
    pub(crate) fn consume_terminal_animals(&mut self, player: usize, removed: &Inventory) {
        if let Some(protected) = self
            .state
            .round_context
            .terminal_animal_receipts
            .get_mut(&player)
        {
            // Fungible removal consumes the newly granted animal first.
            for (&good, &amount) in removed {
                if let Some(count) = protected.get_mut(&good) {
                    *count = count.saturating_sub(amount);
                }
            }
            protected.retain(|_, count| *count > 0);
        }
    }

    pub(crate) fn card_food_funding_player(&self) -> Option<usize> {
        match &self.state.lifecycle.front()?.effect {
            LifecycleEffect::CollectGrowthFood {
                player,
                payer,
                source,
                ..
            } if self.growth_food_fee_active(*player, *payer, source)
                && self.state.players[*payer]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0)
                    == 0 =>
            {
                Some(*payer)
            }
            LifecycleEffect::CollectTravelingFood { payer, source, .. }
                if self.traveling_food_fee_active(*payer, source)
                    && self.unreserved_action_food(*payer) == 0 =>
            {
                Some(*payer)
            }
            _ => None,
        }
    }

    pub(crate) fn raw_conversion_allowed(&self, player: usize) -> bool {
        if self.kitchen_table_required_bake_pending() {
            return false;
        }
        if let Some(LifecycleEffect::AwaitPartialHarvestConversion { player: owner }) =
            self.state.lifecycle.front().map(|step| &step.effect)
        {
            return *owner == player;
        }
        if let Some(payer) = self.card_food_funding_player() {
            return payer == player;
        }
        if let Some(offer) = self.table_conversion_observation() {
            return offer.player == player;
        }
        if let Some((sale, _)) = self.grain_sale() {
            return sale.responses < 4 && sale.actor() == player;
        }
        (self.state.lifecycle.is_empty()
            && self.state.current_player == Some(player)
            && self.barbecue_maximum(player, None).is_some()
            && self.state.pending.as_ref().is_some_and(|pending| {
                pending.player == player && pending.stage == Stage::ActionChoice
            }))
            || (self.state.lifecycle.is_empty()
                && self.state.current_player == Some(player)
                && self
                    .action_receipt_facts()
                    .is_some_and(|facts| facts.cause.player == player && facts.advance.is_some())
                && self.state.pending.as_ref().is_some_and(|pending| {
                    pending.player == player && pending.stage != Stage::Handoff
                }))
            || self
                .timing_observation()
                .is_some_and(|timing| timing.player == player)
            || self
                .baking_observation()
                .is_some_and(|b| b.player == player)
            || self
                .housing_observation()
                .is_some_and(|housing| housing.player == player)
            || (self.state.pending.is_none()
                && self.state.current_player == Some(player)
                && ((self.state.phase == Phase::Work && self.state.lifecycle.is_empty())
                    || self.feeding_observation().is_some()
                    || self.harvest_observation().is_some()))
    }
    pub(crate) fn vegetable_food_reduction(&self, player: usize) -> u32 {
        u32::from(
            self.state
                .card_table
                .successful_plays()
                .any(|play| play.owner == player && play.card == CardId::NoPotato),
        )
    }

    fn raw_conversion_food(&self, player: usize, good: Good, amount: u32) -> u32 {
        let rate = if good == Good::Vegetable {
            1_u32.saturating_sub(self.vegetable_food_reduction(player))
        } else {
            1
        };
        rate * amount
    }

    pub(crate) fn raw_conversion_candidates(&self, player: usize) -> Vec<Command> {
        if !self.raw_conversion_allowed(player) || self.forced_baking_remaining(player).is_some() {
            return vec![];
        }
        let inventory = self.conversion_input_stock(player);
        let food_headroom = u32::MAX - inventory.get(&Good::Food).copied().unwrap_or(0);
        [Good::Grain, Good::Vegetable]
            .into_iter()
            .filter(|&good| !self.sixth_sense_protects_good(player, good))
            .flat_map(|good| {
                let headroom = if self.raw_conversion_food(player, good, 1) == 0 {
                    u32::MAX
                } else {
                    food_headroom
                };
                let maximum = inventory.get(&good).copied().unwrap_or(0).min(headroom);
                (1..=maximum)
                    .filter(move |amount| {
                        self.quote_pieceworker_conversion(player, &goods(&[(good, *amount)]))
                            .is_ok()
                    })
                    .map(move |amount| Command::ConvertRaw {
                        player,
                        good,
                        amount,
                    })
            })
            .collect()
    }
    pub(crate) fn choose_raw_conversion(
        &mut self,
        player: usize,
        good: Good,
        amount: u32,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if self.forced_baking_remaining(player).is_some() {
            return Err(RuleError::InvalidDecision(
                "Baking Field allows only the received grain's bread conversions".into(),
            ));
        }
        if !self.raw_conversion_allowed(player) {
            return Err(RuleError::InvalidDecision(
                "raw conversion is available at the current player's work, feeding, housing, or baking decision"
                    .into(),
            ));
        }
        if !matches!(good, Good::Grain | Good::Vegetable) || amount == 0 {
            return Err(RuleError::InvalidDecision(
                "raw conversion requires a positive stock grain or vegetable quantity".into(),
            ));
        }
        if self
            .conversion_input_stock(player)
            .get(&good)
            .copied()
            .unwrap_or(0)
            < amount
        {
            return Err(RuleError::InsufficientGoods);
        }
        let food = self.raw_conversion_food(player, good, amount);
        self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            .checked_add(food)
            .ok_or_else(|| RuleError::InvalidDecision("food count overflow".into()))?;
        let input = goods(&[(good, amount)]);
        self.require_academy_conversion(
            player,
            &input,
            &goods(&[(Good::Food, amount)]),
            &Inventory::new(),
        )?;
        self.quote_pieceworker_conversion(player, &input)?;
        let action_cause = self.active_action_conversion_cause(player);
        self.begin_conversion_attempt(player);
        let parent = self
            .state
            .lifecycle
            .front()
            .map(|s| s.event.operation.event_id)
            .or(Some(self.state.round_context.work_id));
        let operation = self.operation("goods-convert", parent)?;
        let mut steps = VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::ConvertRaw {
                player,
                good,
                amount,
            },
        );
        for step in &mut steps {
            step.event.action_cause = action_cause;
            step.event.result = Some(LifecycleResult::Conversion {
                input: goods(&[(good, amount)]),
                output: goods(&[(Good::Food, food)]),
                transfer_target: GoodsSource::GeneralStock,
            });
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn choose_card_conversion(
        &mut self,
        player: usize,
        card: CardId,
        recipe_index: usize,
        units: u32,
    ) -> Result<(), RuleError> {
        let (_, target, opportunity_id) =
            self.card_conversion_quote(player, card, recipe_index, units)?;
        self.begin_conversion_attempt(player);
        let parent = if target == cards::Target::BreadBake {
            opportunity_id
        } else {
            self.state
                .lifecycle
                .front()
                .map(|step| step.event.operation.event_id)
                .or(Some(self.state.round_context.work_id))
        };
        let mut steps = self.card_conversion_steps(
            player,
            card,
            recipe_index,
            units,
            target,
            opportunity_id,
            parent,
        )?;
        let cause = self.active_action_conversion_cause(player);
        for step in &mut steps {
            step.event.action_cause = cause;
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        self.refresh_lifecycle_state();
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn card_conversion_steps(
        &mut self,
        player: usize,
        card: CardId,
        recipe_index: usize,
        units: u32,
        target: cards::Target,
        opportunity_id: Option<u64>,
        parent: Option<u64>,
    ) -> Result<VecDeque<LifecycleStep>, RuleError> {
        let action_cause = self.active_action_conversion_cause(player);
        let operation = self.operation("goods-convert", parent)?;
        let mut steps = VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::ConvertCard {
                source: self.conversion_source(player, card, recipe_index)?,
                player,
                recipe_index,
                units,
                target,
                opportunity_id,
            },
        );
        for step in &mut steps {
            step.event.action_cause = action_cause;
            step.event.subject = Some(LifecycleSubject::CardConversion {
                card,
                recipe_index,
                units,
                opportunity_id,
            });
        }
        Ok(steps)
    }
    pub(crate) fn lifecycle_observation(&self) -> Option<LifecycleObservation> {
        let next = self.state.lifecycle.front()?;
        let funding_choice = self.card_food_funding_player().is_some_and(|payer| {
            !self.raw_conversion_candidates(payer).is_empty()
                || self.has_conversion_draft_opportunity(payer)
        });
        Some(LifecycleObservation {
            operation: next.event.operation.clone(),
            boundary: next.event.boundary,
            actor: next.event.actor,
            subject: next.event.subject.clone(),
            requires_choice: self.late_sleep_observation().is_some()
                || matches!(
                    next.effect,
                    LifecycleEffect::AwaitStoredGoodDeposit { .. }
                        | LifecycleEffect::AwaitBakingMarker { .. }
                        | LifecycleEffect::AwaitMarkedAction { .. }
                        | LifecycleEffect::AwaitOccupationReplacement { .. }
                        | LifecycleEffect::AwaitGovernorSelection { .. }
                        | LifecycleEffect::AwaitAuction { .. }
                        | LifecycleEffect::AwaitPrivateRoundOrder { .. }
                        | LifecycleEffect::AwaitBorrowedPrivateRoundOrder { .. }
                        | LifecycleEffect::AwaitFutureRoundOrder { .. }
                        | LifecycleEffect::AwaitDelayedGuest { .. }
                        | LifecycleEffect::AwaitGrainSale { .. }
                        | LifecycleEffect::AwaitTableConversion { .. }
                        | LifecycleEffect::AwaitFenceMarker { .. }
                        | LifecycleEffect::AwaitBeggingLetter { .. }
                        | LifecycleEffect::AwaitImmediateCardChoice { .. }
                        | LifecycleEffect::AwaitNightWatchExchange { .. }
                        | LifecycleEffect::AwaitMonasticGuest { .. }
                        | LifecycleEffect::AwaitImmediateRemodel { .. }
                        | LifecycleEffect::AwaitImmediateAnimalPurchase { .. }
                        | LifecycleEffect::AwaitCropWithdrawal { .. }
                        | LifecycleEffect::AwaitHarvestUse { .. }
                        | LifecycleEffect::AwaitFeed { .. }
                        | LifecycleEffect::AwaitHousing { .. }
                        | LifecycleEffect::AwaitBake { .. }
                        | LifecycleEffect::AwaitTiming { .. }
                )
                || (matches!(next.effect, LifecycleEffect::AwaitBreeding { .. })
                    && self.breeding_observation().is_some())
                || matches!(next.effect, LifecycleEffect::AwaitPartialHarvestConversion { player }
                    if !self.raw_conversion_candidates(player).is_empty()
                        || !self.card_conversion_candidates(player).is_empty())
                || funding_choice,
            holding: next
                .event
                .actor
                .and_then(|player| self.state.round_context.harvest_holding.get(&player))
                .cloned()
                .unwrap_or_default(),
        })
    }
    pub(crate) fn undo_barrier_warning(&self) -> Option<String> {
        if matches!(
            self.state.lifecycle.front().map(|s| &s.effect),
            Some(
                LifecycleEffect::RevealFutureRounds { .. }
                    | LifecycleEffect::RevealNextRoundForOwner { .. }
            )
        ) || self.private_round_inspection_will_reveal()
        {
            Some(
                "The next advance reveals future round cards and closes the previous undo window."
                    .into(),
            )
        } else if matches!(
            self.state.lifecycle.front().map(|s| &s.effect),
            Some(LifecycleEffect::RevealRound)
        ) && !self
            .state
            .spaces
            .iter()
            .any(|space| space.id == self.round_order[usize::from(self.state.round) - 1])
        {
            Some("The next advance reveals a shuffled round card and closes the previous undo window.".into())
        } else if self.state.lifecycle.front().is_some_and(|step| {
            (step.event.operation.target == "occupation-private-draw"
                || step.event.operation.target == "card-random-draw"
                || matches!(
                    step.effect,
                    LifecycleEffect::SelectOccupationReplacement { card: None, .. }
                ))
                && step.event.boundary.is_none()
        }) {
            Some("The next advance draws randomly for a card effect and closes the previous undo window.".into())
        } else if self
            .delayed_guest_offer()
            .zip(self.undo.as_ref())
            .is_some_and(|((player, _), checkpoint)| player != checkpoint.actor)
        {
            Some("The next guest use decision closes the previous player's undo window.".into())
        } else if self.undo.as_ref().is_some_and(|checkpoint| {
            self.during_ability_sources()
                .iter()
                .any(|&(owner, _, _)| owner != checkpoint.actor)
        }) {
            Some("Another player's card claim closes the current undo window.".into())
        } else if (self.table_conversion_observation().is_some()
            || self.grain_sale().is_some()
            || self.timing_observation().is_some()
            || (self.state.pending.is_none()
                && ((self.state.phase == Phase::Work && self.state.lifecycle.is_empty())
                    || self.feeding_observation().is_some()
                    || self.harvest_observation().is_some()
                    || self.breeding_observation().is_some())))
            && self
                .undo
                .as_ref()
                .zip(self.state.current_player)
                .is_some_and(|(checkpoint, player)| checkpoint.actor != player)
        {
            Some("The next player's choice closes the previous player's undo window.".into())
        } else {
            None
        }
    }
    pub(crate) fn round_legal_actions(&self) -> Vec<Command> {
        if let Some(choices) = self.night_watch_choices() {
            return choices;
        }
        if let Some(choices) = self.monastic_guest_commands() {
            return choices;
        }
        if self.active_auction().is_some() {
            return self.auction_choices();
        }
        if let Some(choices) = self.stored_good_deposit_choices() {
            return choices;
        }
        if self.occupation_replacement_waiting().is_some() {
            return self.governor_position_commands(self.occupation_replacement_choices());
        }
        if let Some(choices) = self.governor_keep_choices() {
            return choices;
        }
        if self.person_pair_origin().is_some() {
            let mut actions = self.person_pair_placement_actions();
            actions.push(Command::Advance);
            return actions;
        }
        if self.table_conversion_observation().is_some() {
            return self.table_conversion_choices();
        }
        if let Some(player) = self.private_round_order_player() {
            return self.private_round_choices(player);
        }
        if let Some(choice) = self.future_round_order_observation() {
            return choice
                .orders
                .into_iter()
                .map(|order| Command::ChooseFutureRoundOrder {
                    player: choice.player,
                    order,
                })
                .collect();
        }
        if let Some((sale, _)) = self.grain_sale() {
            let player = sale.actor();
            let mut actions = self.grain_sale_choices();
            actions.extend(self.raw_conversion_candidates(player));
            actions.extend(self.card_conversion_candidates(player));
            return actions;
        }
        if let Some(payer) = self.card_food_funding_player() {
            let mut actions = self.raw_conversion_candidates(payer);
            actions.extend(self.card_conversion_candidates(payer));
            actions.push(Command::Advance);
            return actions;
        }
        if let Some(LifecycleEffect::AwaitPartialHarvestConversion { player }) =
            self.state.lifecycle.front().map(|step| &step.effect)
        {
            let mut actions = vec![Command::Advance];
            actions.extend(self.raw_conversion_candidates(*player));
            actions.extend(self.card_conversion_candidates(*player));
            return actions;
        }
        if let Some(harvest) = self.harvest_observation() {
            let mut actions: Vec<_> = harvest
                .choices
                .into_iter()
                .map(|choice| Command::ChooseHarvest {
                    player: harvest.player,
                    receipt: harvest.receipt,
                    choice,
                })
                .collect();
            actions.extend(self.raw_conversion_candidates(harvest.player));
            actions.extend(self.card_conversion_candidates(harvest.player));
            return actions;
        }
        if let Some(choice) = self.late_sleep_observation() {
            return [false, true]
                .into_iter()
                .map(|sleep| Command::ChooseLateSleep {
                    player: choice.player,
                    source: choice.source,
                    sleep,
                })
                .collect();
        }
        if let Some(choice) = self.baking_marker_observation() {
            return choice
                .spaces
                .into_iter()
                .map(|space| Command::ChooseBakingMarker {
                    player: choice.player,
                    source_card: choice.source_card,
                    space,
                })
                .collect();
        }
        if let Some(offer) = self.marked_action_observation() {
            return offer
                .choices
                .into_iter()
                .map(|choice| Command::ChooseMarkedAction {
                    player: offer.player,
                    choice,
                })
                .collect();
        }
        if let Some(choice) = self.fence_marker_choice_observation() {
            return choice
                .spaces
                .into_iter()
                .map(|space| Command::ChooseFenceMarker {
                    player: choice.player,
                    source_card: choice.source_card,
                    space,
                })
                .collect();
        }
        if let Some(choice) = self.crop_withdrawal_observation() {
            let mut actions = vec![];
            if choice.may_decline {
                actions.push(Command::ChooseCropWithdrawal {
                    player: choice.player,
                    source_card: choice.cause.card(),
                    source: None,
                    amount: 0,
                });
            }
            for stack in choice.stacks {
                for amount in if choice.may_decline {
                    1..=stack.maximum
                } else {
                    1..=1
                } {
                    actions.push(Command::ChooseCropWithdrawal {
                        player: choice.player,
                        source_card: choice.cause.card(),
                        source: Some(stack.source),
                        amount,
                    });
                }
            }
            return actions;
        }
        if let Some(choice) = self.immediate_remodel_observation() {
            return choice
                .choices
                .into_iter()
                .map(|option| Command::ChooseImmediateRemodel {
                    player: choice.source.owner,
                    source_card: choice.source.card,
                    choice: option,
                })
                .collect();
        }
        if let Some(choice) = self.immediate_animal_purchase_observation() {
            return choice
                .choices
                .into_iter()
                .map(|purchase| Command::ChooseImmediateAnimalPurchase {
                    player: choice.source.owner,
                    source_card: choice.source.card,
                    purchase,
                })
                .collect();
        }
        if let Some(choice) = self.immediate_card_choice_observation() {
            return choice
                .options
                .into_iter()
                .map(|option| Command::ChooseImmediateCardEffect {
                    player: choice.player,
                    source_card: choice.source_card,
                    option,
                })
                .collect();
        }
        if self.timing_observation().is_some() {
            return self.timing_choices();
        }
        if let Some(baking) = self.baking_observation() {
            return self.baking_choices(baking.player);
        }
        if let Some(housing) = self.housing_observation() {
            return self.housing_choices(housing.player);
        }
        if let Some(breeding) = self.breeding_observation() {
            return self.breeding_choices(breeding.player);
        }
        if let Some(feeding) = self.feeding_observation() {
            let mut actions: Vec<_> = (0..=feeding.required.min(feeding.available_food))
                .map(|food| Command::Feed {
                    player: feeding.player,
                    food,
                })
                .collect();
            actions.extend(self.clay_feeding_actions(feeding.player));
            actions.extend(self.raw_conversion_candidates(feeding.player));
            actions.extend(self.card_conversion_candidates(feeding.player));
            actions.extend(self.standalone_housing_candidates(feeding.player));
            return actions;
        }
        if !self.state.lifecycle.is_empty() || self.state.phase == Phase::WorkPhaseComplete {
            vec![Command::Advance]
        } else {
            vec![]
        }
    }
    pub(crate) fn recommend_round_action(&self, actions: Vec<Command>) -> Option<Command> {
        if let Some(harvest) = self.harvest_observation() {
            return Some(Command::ChooseHarvest {
                player: harvest.player,
                receipt: harvest.receipt,
                choice: HarvestUse::ConvertToFood4,
            });
        }
        if self.late_sleep_observation().is_some() {
            return actions
                .into_iter()
                .find(|c| matches!(c, Command::ChooseLateSleep { sleep: false, .. }));
        }
        if self.baking_marker_observation().is_some() || self.marked_action_observation().is_some()
        {
            return actions.into_iter().find(|action| {
                matches!(
                    action,
                    Command::ChooseBakingMarker { .. } | Command::ChooseMarkedAction { .. }
                )
            });
        }
        if self.fence_marker_choice_observation().is_some() {
            return actions
                .into_iter()
                .find(|action| matches!(action, Command::ChooseFenceMarker { .. }));
        }
        if self.private_round_order_waiting().is_some() {
            return actions
                .into_iter()
                .find(|action| matches!(action, Command::ReorderFutureRounds { .. }));
        }
        if self.future_round_order_observation().is_some() {
            return actions
                .into_iter()
                .find(|action| matches!(action, Command::ChooseFutureRoundOrder { .. }));
        }
        if self.crop_withdrawal_observation().is_some() {
            return actions
                .into_iter()
                .find(|action| matches!(action, Command::ChooseCropWithdrawal { .. }));
        }
        if self.immediate_remodel_observation().is_some() {
            return actions
                .into_iter()
                .find(|action| matches!(action, Command::ChooseImmediateRemodel { .. }));
        }
        if self.immediate_animal_purchase_observation().is_some() {
            return actions
                .into_iter()
                .find(|action| matches!(action, Command::ChooseImmediateAnimalPurchase { .. }));
        }
        if self.immediate_card_choice_observation().is_some() {
            return actions
                .into_iter()
                .find(|action| matches!(action, Command::ChooseImmediateCardEffect { .. }));
        }
        if self.timing_observation().is_some() {
            return actions.into_iter().find(|action| {
                matches!(
                    action,
                    Command::ChooseEffect { .. }
                        | Command::ChooseEffectOption { .. }
                        | Command::FinishTiming { .. }
                )
            });
        }
        if self.baking_observation().is_some() {
            return actions
                .iter()
                .find(|action| match action {
                    Command::BeginBake { .. } | Command::ConvertForcedGrain { .. } => true,
                    Command::ConvertCard {
                        card, recipe_index, ..
                    } => {
                        cards::card(*card)
                            .expect("candidate card has an executable definition")
                            .conversions[*recipe_index]
                            .trigger
                            .target
                            == cards::Target::BreadBake
                    }
                    _ => false,
                })
                .cloned()
                .or_else(|| {
                    actions
                        .into_iter()
                        .find(|action| matches!(action, Command::FinishBake { .. }))
                });
        }
        if self.housing_observation().is_some() {
            return self.recommend_housing_action(actions);
        }
        if let Some(feeding) = self.feeding_observation() {
            if feeding.available_food < feeding.required
                && let Some(convert) = self
                    .card_conversion_candidates(feeding.player)
                    .into_iter()
                    .chain(self.raw_conversion_candidates(feeding.player))
                    .next()
            {
                return Some(convert);
            }
            return Some(Command::Feed {
                player: feeding.player,
                food: feeding.required.min(feeding.available_food),
            });
        }
        actions.into_iter().next()
    }
    /// Rehouse every player's currently owned animals before final scoring.
    ///
    /// Housing choices during play are policy decisions about which animals to
    /// keep. Once play is over, moving those kept animals between legal pens is
    /// free and cannot affect a later decision. Compare the ordinary complete
    /// score for every no-release layout so interacting end-score rules are
    /// evaluated together. `legal_housing_plans` has a stable canonical order;
    /// retaining the first equal-scoring plan makes ties deterministic.
    fn optimize_final_housing(&mut self) {
        for player in 0..PLAYER_COUNT {
            let capacities = self.effective_animal_capacities(player);
            if capacities
                .iter()
                .any(|capacity| capacity.pen.is_farm_cell())
            {
                let inventory = self.state.players[player].inventory.clone();
                let farm = self.state.players[player].farm.clone();
                let scoring_fields: std::collections::BTreeSet<_> = farm
                    .empty_fields()
                    .into_iter()
                    .filter(|cell| {
                        farm.neighbors(*cell)
                            .any(|neighbor| matches!(farm.cell(neighbor), crate::farm::Cell::Room))
                    })
                    .collect();
                let best = crate::final_housing_search::best_final_housing(
                    &capacities,
                    &inventory,
                    |pen| u8::from(matches!(pen, crate::farm::AnimalPen::FarmCell { cell } if scoring_fields.contains(&cell))),
                    |placements| {
                        self.state.players[player].housing = placements.to_vec();
                        self.calculate_outcome().scores[player].total
                    },
                ).expect("a completed game must have a legal layout for every retained animal");
                self.state.players[player].housing = best;
                continue;
            }
            let candidates = crate::livestock::legal_housing_plans(
                &capacities,
                &self.state.players[player].inventory,
            )
            .into_iter()
            .filter(|plan| plan.released.values().all(|&amount| amount == 0))
            .collect::<Vec<_>>();

            assert!(
                !candidates.is_empty(),
                "a completed game must have a legal layout for every retained animal"
            );

            let mut best_score = i64::MIN;
            let mut best_placements = None;
            for plan in candidates {
                self.state.players[player].housing = plan.placements.clone();
                let score = self.calculate_outcome().scores[player].total;
                if score > best_score {
                    best_score = score;
                    best_placements = Some(plan.placements);
                }
            }
            self.state.players[player].housing =
                best_placements.expect("non-empty candidate set has a best layout");
        }
    }

    /// Only successful body payments reduce the unused-land category. The
    /// original farm geometry and ordinary non-card payments stay unchanged.
    fn paid_unused_cells(&self, player: usize) -> u32 {
        if !self
            .state
            .card_table
            .active_owned(player)
            .expect("known player")
            .contains(&CardId::HideFarmer)
        {
            return 0;
        }
        let activation = self
            .state
            .card_table
            .activation(CardId::HideFarmer)
            .expect("owned activation")
            .event_id;
        let scoring: std::collections::BTreeSet<_> = self
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| event.operation.target == "final-scoring")
            .map(|event| event.operation.event_id)
            .collect();
        let mut seen = std::collections::BTreeSet::new();
        self.state
            .lifecycle_trace
            .iter()
            .filter_map(|event| {
                if event.boundary.is_some()
                    || event.actor != Some(player)
                    || event.operation.target != "goods-pay"
                {
                    return None;
                }
                let (
                    Some(LifecycleSubject::AbilityPayment { source, .. }),
                    Some(LifecycleResult::Payment { goods }),
                ) = (&event.subject, &event.result)
                else {
                    return None;
                };
                if source.card() != CardId::HideFarmer
                    || source.activation_event_id() != activation
                    || !scoring.contains(&source.trigger_event_id)
                    || !seen.insert(event.operation.event_id)
                {
                    return None;
                }
                goods.get(&Good::Food).copied()
            })
            .sum()
    }

    fn archived_hand_points(&self, player: usize) -> i32 {
        let Some(source @ RuleSource::Physical { .. }) = self
            .state
            .card_table
            .rule_source(player, CardId::VillageFool)
        else {
            return 0;
        };
        let count = self
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| {
                event.boundary.is_none()
                    && matches!(event.result,
                Some(LifecycleResult::ArchivedHandCard { source: actual }) if actual == source)
            })
            .count();
        (count
            - [3, 5, 7, 9]
                .into_iter()
                .filter(|&ordinal| ordinal <= count)
                .count()) as i32
    }

    fn last_player_to_reach_five_family_members(&self) -> Option<usize> {
        let reaches_five = |fact: &FamilyGrowthFact| fact.before_count < 5 && fact.after_count == 5;
        let work_growth = self
            .state
            .trace
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, event)| {
                (event.stage == Stage::FamilyGrowBody
                    && event.family.as_ref().is_some_and(reaches_five))
                .then_some((index + 1, None, event.actor))
            });
        let lifecycle_growth = self
            .state
            .lifecycle_trace
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, event)| {
                if event.boundary.is_some() {
                    return None;
                }
                let player = event.actor?;
                let prior_work = match event.result.as_ref()? {
                    LifecycleResult::FamilyGrowth {
                        fact,
                        prior_work_trace_len,
                    } if reaches_five(fact) => *prior_work_trace_len,
                    LifecycleResult::ReservedAdultAdmission { worker: 4, .. } => {
                        // Round-start admissions precede that round's work-turn operations.
                        self.state
                            .trace
                            .iter()
                            .take_while(|entry| entry.work_turn.event_id < event.operation.event_id)
                            .count()
                    }
                    _ => return None,
                };
                Some((prior_work, Some(index), player))
            });
        work_growth
            .max(lifecycle_growth)
            .map(|(_, _, player)| player)
    }

    fn goods_harvested_in_final_round(&self) -> [u32; PLAYER_COUNT] {
        let mut counts = [0_u32; PLAYER_COUNT];
        if self.state.round != 14 || !self.state.card_table.effect_is_active(CardId::Harvester) {
            return counts;
        }
        let Some(final_harvest) = self.state.round_context.harvest_id else {
            return counts;
        };
        for event in self
            .state
            .lifecycle_trace
            .iter()
            .rev()
            .take_while(|event| event.round == 14)
        {
            if event.boundary.is_some() {
                continue;
            }
            let (player, goods) = match &event.result {
                Some(LifecycleResult::CropHarvest {
                    source_player,
                    goods,
                    ..
                }) => (*source_player, goods),
                Some(LifecycleResult::FarmFieldStockReceipt {
                    from: GoodsSource::FarmFieldStock { player, .. },
                    goods,
                }) => (*player, goods),
                _ => continue,
            };
            if self.full_harvest_ancestor(&event.operation) == Some(final_harvest) {
                for &amount in goods.values() {
                    counts[player] = counts[player].saturating_add(amount);
                }
            }
        }
        counts
    }

    pub(crate) fn mastermind_bonus_icon_plays(&self, player: usize) -> u32 {
        let Some(source) = self
            .state
            .card_table
            .physical_rule_source(player, CardId::Mastermind)
        else {
            return 0;
        };
        self.state
            .card_table
            .successful_plays()
            .skip_while(|play| play.event_id != source.activation_event_id)
            .skip(1)
            .filter(|play| {
                play.owner == player && crate::card_metadata::has_bonus_point_icon(play.card)
            })
            .count() as u32
    }

    pub(crate) fn calculate_outcome(&self) -> GameOutcome {
        let final_harvest_goods = self.goods_harvested_in_final_round();
        let final_work_has_ended = self.state.round == 14
            && self.state.lifecycle_trace.iter().any(|event| {
                event.round == 14
                    && event.operation.event_id == self.state.round_context.work_id
                    && event.boundary == Some(Boundary::End)
            });
        let owned_cards: Vec<Vec<_>> = (0..PLAYER_COUNT)
            .map(|player| {
                self.state
                    .card_table
                    .active_owned(player)
                    .expect("known player")
                    .iter()
                    .copied()
                    .collect()
            })
            .collect();
        let physical_cards: Vec<Vec<_>> = (0..PLAYER_COUNT)
            .map(|player| {
                self.state
                    .card_table
                    .owned(player)
                    .expect("known player")
                    .iter()
                    .copied()
                    .collect()
            })
            .collect();
        let played_cards: Vec<Vec<_>> = physical_cards
            .iter()
            .enumerate()
            .map(|(player, owned)| {
                let mut played = owned
                    .iter()
                    .map(|&card| {
                        let activation = self
                            .state
                            .card_table
                            .activation(card)
                            .expect("owned cards retain activation facts");
                        (card, activation.event_id)
                    })
                    .collect::<Vec<_>>();
                played.extend(
                    self.state
                        .card_table
                        .marked_occupation_plays(player)
                        .map(|play| (play.card, play.event_id)),
                );
                played.sort_by_key(|&(_, event_id)| event_id);
                played
            })
            .collect();
        let extra_animals = (0..PLAYER_COUNT)
            .map(|player| self.additional_scoring_animals(player))
            .collect::<Vec<_>>();
        let nursery = (0..PLAYER_COUNT)
            .map(|player| self.nursery_animals(player))
            .collect::<Vec<_>>();
        let counted_inventories: Vec<_> = (0..PLAYER_COUNT)
            .map(|player| {
                let mut inventory = self.inventory_with_taxidermist(player);
                add_goods(&mut inventory, &extra_animals[player]);
                if let Some(animals) = nursery[player] {
                    add_goods(&mut inventory, animals);
                }
                inventory
            })
            .collect();
        let score_inventories: Vec<_> = self
            .state
            .players
            .iter()
            .enumerate()
            .map(|(player, state)| {
                if nursery[player].is_some() || !extra_animals[player].is_empty() {
                    let mut inventory = state.inventory.clone();
                    add_goods(&mut inventory, &extra_animals[player]);
                    if let Some(animals) = nursery[player] {
                        add_goods(&mut inventory, animals);
                    }
                    std::borrow::Cow::Owned(inventory)
                } else {
                    std::borrow::Cow::Borrowed(&state.inventory)
                }
            })
            .collect();
        let score_players = self
            .state
            .players
            .iter()
            .enumerate()
            .map(|(player, state)| cards::ScorePlayerContext {
                hand_size: self
                    .state
                    .card_table
                    .hand(player)
                    .expect("known player")
                    .len(),
                family_members: state.family_count() as u32,
                external_crops: {
                    let mut goods = state.card_crops.goods();
                    add_goods(&mut goods, &self.stored_crop_goods(player));
                    goods
                },
                goods_harvested_in_round14: final_harvest_goods[player],
                mastermind_bonus_icon_plays: self.mastermind_bonus_icon_plays(player),
                worked_people_in_round14: if final_work_has_ended {
                    self.state.work_phase_facts.players[player].worked_people
                } else {
                    0
                },
                farm: &state.farm,
                inventory: &score_inventories[player],
                housing: &state.housing,
                owned_cards: &owned_cards[player],
                played_cards: &played_cards[player],
            })
            .collect::<Vec<_>>();
        let score_context = cards::ScoreContext {
            card_animal_states: &self.state.card_animal_states,
            players: &score_players,
        };
        let mut scores: Vec<_> = self
            .state
            .players
            .iter()
            .enumerate()
            .map(|(player_index, player)| {
                let mut score_stock = player.inventory.clone();
                add_goods(&mut score_stock, &player.card_crops.goods());
                add_goods(&mut score_stock, &self.stored_crop_goods(player_index));
                let mut farm = player.farm.score(&score_stock);
                farm.unused_cells +=
                    self.paid_unused_cells(player_index)
                        .min(farm.unused_cells.unsigned_abs()) as i32;
                let family = player.family_count() as i32 * 3;
                let begging = -(player.begging as i32) * 3;
                let animals =
                    crate::animal_actions::score_animals(&counted_inventories[player_index]);
                let evaluated = cards::evaluate_end_score(
                    &score_context,
                    player_index,
                    cards::BaseScore {
                        farm,
                        family,
                        begging,
                        animals,
                    },
                )
                .expect("owned cards have executable end-score rules");
                let storage_points = self
                    .stored_crop_observations()
                    .iter()
                    .filter(|stored| stored.owner == player_index)
                    .map(|stored| {
                        crate::crop_storage::stored_crop_bonus(stored.card, &stored.crops)
                    })
                    .sum::<i32>()
                    + self.stored_card_resource_points(player_index)
                    + self.brakel_hen_points(player_index)
                    + self.archived_hand_points(player_index);
                let earned_points =
                    i64::from(crate::action_spaces::earned_card_action_space_points(
                        &self.state.trace,
                        player_index,
                    )) + crate::earned_points::earned_card_points(
                        &self.state.trace,
                        &self.state.lifecycle_trace,
                        player_index,
                    );
                let convict_points =
                    if owned_cards[player_index].contains(&CardId::ConvictNumber24601) {
                        let played = self
                            .state
                            .card_table
                            .activation(CardId::ConvictNumber24601)
                            .expect("owned card activation");
                        2 * i64::from(15 - played.round)
                    } else {
                        0
                    };
                let pawned_points: i64 = physical_cards[player_index]
                    .iter()
                    .filter(|card| self.state.card_table.pawned_improvements().contains(card))
                    .map(|&card| {
                        i64::from(
                            cards::card(card)
                                .expect("owned card definition")
                                .printed_points,
                        )
                    })
                    .sum();
                PlayerScore {
                    player: player.id,
                    farm: evaluated.farm,
                    family: evaluated.family,
                    begging: evaluated.begging,
                    animals: evaluated.animals,
                    cards: i64::from(evaluated.cards) + earned_points + i64::from(storage_points)
                        - pawned_points
                        + convict_points,
                    total: i64::from(evaluated.total) + earned_points + i64::from(storage_points)
                        - pawned_points
                        + convict_points,
                }
            })
            .collect();
        if owned_cards
            .iter()
            .any(|cards| cards.contains(&CardId::DistantPrincess))
            && let Some(player) = self.last_player_to_reach_five_family_members()
        {
            let points = i64::from(cards::DISTANT_PRINCESS_POINTS);
            scores[player].cards += points;
            scores[player].total += points;
        }
        self.award_gold_medal(&mut scores, &counted_inventories, &owned_cards);
        let best = scores.iter().map(|s| s.total).max().expect("five players");
        let winners = scores
            .iter()
            .filter(|s| s.total == best)
            .map(|s| s.player)
            .collect();
        GameOutcome { scores, winners }
    }
}
pub(crate) fn is_harvest_round(round: u8) -> bool {
    matches!(round, 4 | 7 | 9 | 11 | 13 | 14)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::farm::{CellId, Crop, FarmPlan, Planting};
    fn run_until(game: &mut Game, prefix: &str, stop: impl Fn(&Game) -> bool) {
        for step in 0..400 {
            if stop(game) {
                return;
            }
            game.apply(&format!("{prefix}-{step}"), Command::Advance)
                .unwrap();
        }
        panic!("lifecycle did not reach the target");
    }
    fn work_end_fixture(round: u8, starting_player: usize) -> Game {
        let mut game = Game::new(7, starting_player).unwrap();
        game.state.round = round;
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        for player in &mut game.state.players {
            player.workers.fill(Some("forest".into()));
        }
        game
    }
    #[test]
    fn pi_backpacker_replays_after_replenishment_or_returns_with_one_begging() {
        for (space, succeeds) in [("forest", true), ("build_rooms_or_stables", false)] {
            let card = CardId::Backpacker;
            let mut game = work_end_fixture(2, 0);
            game.state.card_table =
                CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &Inventory::new(),
                    CostChoice::Resources,
                    Some(0),
                    2,
                )
                .unwrap();
            let id = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, id).unwrap();
            game.state.players[0].inventory.clear();
            game.state.players[0].workers[0] = Some(space.into());
            game.state
                .spaces
                .iter_mut()
                .find(|board| board.id == "forest")
                .unwrap()
                .accumulation
                .clear();
            run_until(&mut game, "backpacker-stay", |game| {
                game.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == card)
                })
            });
            let select = game
                .legal_actions()
                .into_iter()
                .find(|command| {
                    matches!(
                        command,
                        Command::ChooseEffectOption {
                            option: EffectOption::HoldBackpacker {
                                worker: WorkerRef::Family { index: 0 }
                            },
                            ..
                        }
                    )
                })
                .unwrap();
            game.apply("backpacker-select", select).unwrap();
            run_until(&mut game, "backpacker-replay", |game| {
                game.state.round == 3
                    && game.state.phase == Phase::Work
                    && game.state.pending.is_none()
                    && game.state.lifecycle.is_empty()
            });
            assert_eq!(
                game.state.players[0].workers[0].as_deref(),
                succeeds.then_some(space)
            );
            assert_eq!(
                game.state.players[0].inventory.get(&Good::Wood).copied(),
                succeeds.then_some(3)
            );
            assert_eq!(game.state.players[0].begging, u32::from(!succeeds));
            assert!(
                game.state
                    .trace
                    .iter()
                    .all(|event| event.stage != Stage::WorkerPlaceBody)
            );
        }
    }
    fn finish_next_round_start(game: &mut Game, prefix: &str) {
        for player in &mut game.state.players {
            player.workers.fill(None);
        }
        game.plan_next_round().unwrap();
        for index in 0..120 {
            if game.state.phase == Phase::Work && game.state.lifecycle.is_empty() {
                return;
            }
            let command = game.recommend().unwrap();
            game.apply(&format!("{prefix}-{}-{index}", game.state.round), command)
                .unwrap();
        }
        panic!("round start did not finish");
    }

    #[test]
    fn wa_materne_jam_reveals_one_minor_and_takes_its_printed_material_at_harvest_start() {
        let source = CardId::MaterneJam;
        let unimplemented_minor = CardId::try_from(115008).unwrap();
        let mut game = work_end_fixture(4, 0);
        game.state.card_table = CardTable::new([
            vec![
                source,
                unimplemented_minor,
                CardId::Woodcutter,
                CardId::CastIronOven,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory.clear();
        for card in [CardId::Woodcutter, source] {
            let fee = (card == CardId::Woodcutter).then_some(0);
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &Inventory::new(),
                    cards::CostChoice::Resources,
                    fee,
                    4,
                )
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, activation)
                .unwrap();
        }
        let choice = |game: &Game| {
            game.timing_observation()?
                .choices
                .into_iter()
                .find(|choice| choice.source_card == source)
        };
        run_until(&mut game, "wa-jam-open", |game| choice(game).is_some());
        let decision = choice(&game).unwrap();
        assert!(game.timing_observation_for(1).unwrap().choices.is_empty());
        let select = |good| Command::ChooseEffectOption {
            player: 0,
            key: decision.key,
            option: crate::rule_actions::EffectOption::DiscardMinorForBuildingMaterial {
                choice: crate::rule_actions::MinorMaterialChoice {
                    card: unimplemented_minor,
                    good,
                },
            },
        };
        assert!(game.legal_actions().contains(&select(Good::Wood)));
        assert!(game.legal_actions().contains(&select(Good::Reed)));
        assert!(!game.legal_actions().contains(&select(Good::Stone)));
        game.apply("wa-jam-select", select(Good::Reed)).unwrap();
        run_until(&mut game, "wa-jam-credit", |game| {
            game.state.players[0].inventory.contains_key(&Good::Reed)
        });
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Reed, 1)]));
        let hand = game.state.card_table.hand(0).unwrap();
        assert!(!hand.contains(&unimplemented_minor));
        assert!(hand.contains(&CardId::CastIronOven));
        assert!(game.visible_lifecycle_trace(1).iter().any(|event| matches!(
            event.result, Some(LifecycleResult::MinorDiscard {card, ..}) if card == unimplemented_minor
        )));
    }

    #[test]
    fn wa_marly_machine_counts_any_well_receipt_once_even_when_the_owner_is_the_only_one() {
        let mut game = work_end_fixture(1, 0);
        let machine = CardId::MarlyMachine;
        let fountain = CardId::LaGraceFountain;
        game.state.card_table =
            CardTable::new([vec![machine], vec![fountain], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory.clear();
        game.state.players[1].inventory = goods(&[(Good::Sheep, 1)]);
        let prepare = |game: &Game, player: usize, card, stock| {
            game.state.card_table.prepare_play_with_conditions_and_cost(
                player,
                card,
                &stock,
                cards::CostChoice::Resources,
                crate::card_table::CardPlayConditions {
                    occupation_food_cost: None,
                    farm: game.card_farm_facts_for_play(player, card),
                    owner_on_fishing: false,
                },
                Inventory::new(),
                game.state.round,
            )
        };
        let owned_well = prepare(
            &game,
            0,
            CardId::Well,
            goods(&[(Good::Wood, 1), (Good::Stone, 3)]),
        )
        .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(owned_well, activation)
            .unwrap();
        let machine_cost = goods(&[(Good::Wood, 1), (Good::Food, 1)]);
        assert!(prepare(&game, 0, machine, machine_cost.clone()).is_err());
        let foreign_fountain = prepare(&game, 1, fountain, goods(&[(Good::Stone, 2)])).unwrap();
        let activation = game.allocate_id().unwrap();
        let farm = game.card_farm_facts_for_play(1, fountain);
        game.state
            .card_table
            .commit_play_with_farm(
                foreign_fountain,
                activation,
                farm,
                cards::CardPlayTiming::Ordinary,
            )
            .unwrap();
        let prepared = prepare(&game, 0, machine, machine_cost).unwrap();
        let activation = game.allocate_id().unwrap();
        let farm = game.card_farm_facts_for_play(0, machine);
        game.state
            .card_table
            .commit_play_with_farm(prepared, activation, farm, cards::CardPlayTiming::Ordinary)
            .unwrap();

        finish_next_round_start(&mut game, "wa-marly");
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
        assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&1));
        finish_next_round_start(&mut game, "wa-marly");
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&4));
        assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&1));
    }

    #[test]
    fn fr_coffee_break_cancels_future_food_only_for_its_own_successful_occupation() {
        let card = CardId::CoffeeBreak;
        let mut game = work_end_fixture(1, 0);
        game.state.card_table = CardTable::new([
            vec![card, CardId::Tutor],
            vec![CardId::Woodcutter],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        let commit = |game: &mut Game, player, source, stock, fee, round| {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    player,
                    source,
                    &stock,
                    cards::CostChoice::Resources,
                    fee,
                    round,
                )
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, activation)
                .unwrap();
        };
        game.state.players[0].inventory.clear();
        commit(&mut game, 0, card, goods(&[(Good::Clay, 1)]), None, 1);
        commit(
            &mut game,
            1,
            CardId::Woodcutter,
            Inventory::new(),
            Some(0),
            1,
        );
        assert_eq!(
            game.state
                .card_table
                .reservations()
                .filter(|r| r.status == card_table::ReservationStatus::Pending)
                .count(),
            5
        );
        finish_next_round_start(&mut game, "coffee-break-first-food");
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
        commit(&mut game, 0, CardId::Tutor, Inventory::new(), Some(0), 2);
        assert_eq!(
            game.state
                .card_table
                .reservations()
                .filter(|r| r.status == card_table::ReservationStatus::Cancelled)
                .count(),
            4
        );
        finish_next_round_start(&mut game, "coffee-break-cancelled");
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    }

    #[test]
    fn fr_brickyard_stores_only_at_zero_personal_clay_and_withdraws_the_full_stock() {
        let card = CardId::Brickyard;
        let mut game = work_end_fixture(1, 0);
        let played = [CardId::Tutor, CardId::Woodcutter, card];
        game.state.card_table =
            CardTable::new([played.to_vec(), vec![], vec![], vec![], vec![]]).unwrap();
        for current in played {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    current,
                    &Inventory::new(),
                    cards::CostChoice::Resources,
                    (current != card).then_some(0),
                    1,
                )
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, activation)
                .unwrap();
        }
        let source = game.stored_good_source(0, card).unwrap();
        game.state.players[0].inventory.insert(Good::Clay, 1);
        finish_next_round_start(&mut game, "brickyard-has-clay");
        assert_eq!(game.stored_good_remaining(source, Good::Clay), 0);
        game.state.players[0].inventory.remove(&Good::Clay);
        for count in 1..=4 {
            finish_next_round_start(&mut game, "brickyard-zero-clay");
            assert_eq!(game.stored_good_remaining(source, Good::Clay), count);
            assert_eq!(game.state.players[0].inventory.get(&Good::Clay), None);
            let key =
                game.during_ability_sources()
                    .into_iter()
                    .find_map(|(player, candidate, key)| {
                        (player == 0 && candidate == card).then_some(key)
                    });
            assert_eq!(key.is_some(), count == 4);
            if let Some(key) = key {
                game.apply(
                    "brickyard-withdraw",
                    Command::ChooseEffect { player: 0, key },
                )
                .unwrap();
                run_until(&mut game, "brickyard-withdrawal-receive", |g| {
                    g.state.players[0].inventory.get(&Good::Clay) == Some(&4)
                });
            }
        }
        assert_eq!(game.stored_good_remaining(source, Good::Clay), 0);
    }

    #[test]
    fn fr_baguette_pays_wood_for_a_real_bake_at_the_start_of_feeding() {
        let card = CardId::Baguette;
        let oven = CardId::Fireplace2;
        let mut game = work_end_fixture(4, 0);
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        for (source, stock) in [(card, Inventory::new()), (oven, goods(&[(Good::Clay, 2)]))] {
            let prepared = game
                .state
                .card_table
                .prepare_play(0, source, &stock, cards::CostChoice::Resources, None, 4)
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, activation)
                .unwrap();
        }
        game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Grain, 1)]);
        run_until(&mut game, "baguette-feeding-start", |g| {
            g.timing_observation().is_some()
        });
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "harvest-feeding");
        assert_eq!(timing.boundary, Boundary::Start);
        let choice = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap();
        game.apply(
            "baguette-pay",
            Command::ChooseEffect {
                player: 0,
                key: choice.key,
            },
        )
        .unwrap();
        run_until(&mut game, "baguette-bake-offer", |g| {
            g.baking_observation().is_some()
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
        let bake = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(command,
            Command::BeginBake { player: 0, card, units: 1, .. } if *card == oven)
            })
            .unwrap();
        game.apply("baguette-bake", bake).unwrap();
        run_until(&mut game, "baguette-bread", |g| {
            g.state.players[0].inventory.get(&Good::Food) == Some(&2)
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), None);
    }

    #[test]
    fn fr_artists_garden_harvests_only_the_chosen_field_outside_harvest() {
        let card = CardId::ArtistsGarden;
        let mut game = work_end_fixture(1, 0);
        let occupations = [CardId::Tutor, CardId::Woodcutter, CardId::BerryPicker];
        game.state.card_table = CardTable::new([
            occupations.into_iter().chain([card]).collect(),
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for current in occupations.into_iter().chain([card]) {
            let farm = game.card_farm_facts_for_play(0, current);
            let prepared = game
                .state
                .card_table
                .prepare_play_with_conditions_and_cost(
                    0,
                    current,
                    &Inventory::new(),
                    cards::CostChoice::Resources,
                    crate::card_table::CardPlayConditions {
                        occupation_food_cost: (current != card).then_some(0),
                        farm,
                        owner_on_fishing: false,
                    },
                    Inventory::new(),
                    1,
                )
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play_with_farm(prepared, activation, farm, cards::CardPlayTiming::Ordinary)
                .unwrap();
        }
        let cells = [CellId::new(0, 1).unwrap(), CellId::new(1, 1).unwrap()];
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                cells: cells.to_vec(),
                source: PlowSource::Ordinary,
            })
            .unwrap()
            .0
            .plan(FarmPlan::Sow {
                plantings: vec![
                    Planting {
                        site: cells[0].into(),
                        crop: Crop::Grain,
                    },
                    Planting {
                        site: cells[1].into(),
                        crop: Crop::Vegetable,
                    },
                ],
            })
            .unwrap()
            .0;
        run_until(&mut game, "garden-return-home", |g| {
            g.timing_observation().is_some()
        });
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "return-home-phase");
        let choice = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap();
        let crops: Vec<_> = game.garden_harvest_crops(0).collect();
        assert_eq!(crops.len(), 2);
        let root = timing.operation.event_id;
        game.apply(
            "garden-harvest",
            Command::ChooseEffectOption {
                player: 0,
                key: choice.key,
                option: crate::rule_actions::EffectOption::HarvestOneField { crop: crops[1] },
            },
        )
        .unwrap();
        run_until(&mut game, "garden-receipt", |g| {
            g.state.players[0].inventory.contains_key(&Good::Vegetable)
        });
        assert_eq!(
            game.state.players[0].farm.field_stacks(cells[1])[0].count,
            1
        );
        assert_eq!(
            game.state.players[0].farm.field_stacks(cells[0])[0].count,
            3
        );
        assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 1);
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .any(|e| e.operation.parent_event_id == Some(root)
                    && e.operation.target == "harvest-one-field")
        );
    }

    #[test]
    fn fr_absinthe_moves_each_reserved_food_to_the_next_visitor_at_work_start() {
        let mut game = work_end_fixture(1, 1);
        let card = CardId::Absinthe;
        let cards = [CardId::BerryPicker, CardId::Woodcutter, CardId::Tutor, card];
        game.state.card_table =
            CardTable::new([cards.to_vec(), vec![], vec![], vec![], vec![]]).unwrap();
        for source in cards {
            let farm = game.card_farm_facts_for_play(0, source);
            let prepared = game
                .state
                .card_table
                .prepare_play_with_conditions_and_cost(
                    0,
                    source,
                    &Inventory::new(),
                    cards::CostChoice::Resources,
                    crate::card_table::CardPlayConditions {
                        occupation_food_cost: (source != card).then_some(0),
                        farm,
                        owner_on_fishing: false,
                    },
                    Inventory::new(),
                    1,
                )
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play_with_farm(prepared, activation, farm, cards::CardPlayTiming::Ordinary)
                .unwrap();
        }
        assert_eq!(
            game.state
                .card_table
                .reservations()
                .map(|r| r.round)
                .collect::<Vec<_>>(),
            [2, 3, 4, 5, 6]
        );
        for actor in &mut game.state.players {
            actor.workers.fill(None);
        }
        game.plan_next_round().unwrap();
        run_until(&mut game, "absinthe-work-start", |game| {
            game.timing_observation().is_some()
        });
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "work-phase");
        assert_eq!(timing.boundary, Boundary::Start);
        let choice = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap();
        let space = "day_laborer";
        let food_before = game.state.players[1]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        game.apply(
            "absinthe-place",
            Command::ChooseEffectOption {
                player: 0,
                key: choice.key,
                option: crate::rule_actions::EffectOption::ActionSpace {
                    space: space.into(),
                },
            },
        )
        .unwrap();
        run_until(&mut game, "absinthe-resume", |game| {
            game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.next_visitor_food.get(space), Some(&1));
        assert_eq!(game.state.current_player, Some(1));
        game.apply(
            "absinthe-visitor",
            Command::Place {
                player: 1,
                worker: 0,
                space: space.into(),
            },
        )
        .unwrap();
        run_until(&mut game, "absinthe-receive", |game| {
            game.state.pending.is_none()
        });
        assert_eq!(
            game.state.players[1].inventory.get(&Good::Food),
            Some(&(food_before + 3))
        );
        assert_eq!(game.state.next_visitor_food.get(space), None);
    }

    #[test]
    fn wa_marly_machine_receives_food_when_pulley_well_actually_pays() {
        let mut game = work_end_fixture(1, 0);
        let machine = CardId::MarlyMachine;
        let pulley = CardId::PulleyWell;
        game.state.card_table =
            CardTable::new([vec![machine], vec![pulley], vec![], vec![], vec![]]).unwrap();
        for (player, card, stock) in [
            (1, pulley, goods(&[(Good::Stone, 2), (Good::Wood, 1)])),
            (0, machine, goods(&[(Good::Wood, 1), (Good::Food, 1)])),
        ] {
            game.state.players[player].inventory.clear();
            let farm = game.card_farm_facts_for_play(player, card);
            let prepared = game
                .state
                .card_table
                .prepare_play_with_conditions_and_cost(
                    player,
                    card,
                    &stock,
                    cards::CostChoice::Resources,
                    crate::card_table::CardPlayConditions {
                        occupation_food_cost: None,
                        farm,
                        owner_on_fishing: false,
                    },
                    Inventory::new(),
                    game.state.round,
                )
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play_with_farm(prepared, activation, farm, cards::CardPlayTiming::Ordinary)
                .unwrap();
        }
        finish_next_round_start(&mut game, "marly-pulley-even");
        assert_eq!(game.state.round, 2);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
        assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&1));
        finish_next_round_start(&mut game, "marly-pulley-odd");
        assert_eq!(game.state.round, 3);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
        assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&1));
    }

    #[test]
    fn wa_market_fountain_schedules_once_at_the_next_work_start_and_pays_in_later_rounds() {
        let source = CardId::MarketFountain;
        let mut game = work_end_fixture(1, 0);
        game.state.card_table =
            CardTable::new([vec![source], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory.clear();
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                source,
                &goods(&[(Good::Stone, 3)]),
                cards::CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
        assert_eq!(game.state.card_table.reservations().count(), 0);

        finish_next_round_start(&mut game, "wa-market");
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
        let due = |game: &Game| {
            game.state
                .card_table
                .reservations()
                .filter(|r| r.source == source)
                .map(|r| r.round)
                .collect::<Vec<_>>()
        };
        assert_eq!(due(&game), [3, 4, 5, 6, 7, 8]);
        finish_next_round_start(&mut game, "wa-market");
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
        assert_eq!(due(&game), [3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn bi_protest_singer_keeps_unused_cells_open_and_does_not_breed_their_animals() {
        use crate::farm::{Animal, AnimalPen, AnimalPlacement};

        let card = CardId::ProtestSinger;
        let mut game = harvest_card_fixture(card);
        let farm = &game.state.players[0].farm;
        let unused = farm.unused_cells();
        let pens: Vec<_> = unused
            .iter()
            .copied()
            .take(2)
            .map(|cell| AnimalPen::NonbreedingFarmCell { cell })
            .collect();
        let actor = &mut game.state.players[0];
        actor.inventory = goods(&[(Good::Sheep, 2)]);
        actor.housing = pens
            .iter()
            .map(|&pen| AnimalPlacement {
                pen,
                animal: Animal::Sheep,
                count: 1,
            })
            .collect();
        assert_eq!(actor.farm.unused_cells(), unused);
        run_until(&mut game, "protest-feeding", |game| {
            game.feeding_observation().is_some()
        });
        let breeding = game.operation("harvest-breeding", None).unwrap();
        game.state.lifecycle = VecDeque::from([LifecycleStep::new(
            Phase::Harvest,
            4,
            &breeding,
            None,
            Some(0),
            LifecycleEffect::AwaitBreeding {
                player: 0,
                scope: BreedingScope::Normal,
            },
        )]);
        game.refresh_lifecycle_state();
        assert!(game.breeding_observation().is_none());

        let actor = &game.state.players[0];
        let capacities = cards::animal_capacities(&actor.farm, &[card, CardId::Cowboy]).unwrap();
        let census = goods(&[(Good::Sheep, 15)]);
        let plan = crate::livestock::recommend_housing(&capacities, &census).unwrap();
        assert!(plan.released.is_empty());
        let cowboy = plan
            .placements
            .iter()
            .find(|placement| matches!(placement.pen, AnimalPen::CowboyCell { .. }))
            .unwrap()
            .clone();
        assert_eq!(cowboy.count, 2);
        game.state.players[0].housing = vec![cowboy];
        assert_eq!(game.breeding_observation().unwrap().eligible, [Good::Sheep]);
    }

    #[test]
    fn bi_survivalist_routes_only_one_food_per_feeding_opportunity_across_all_materials() {
        let card = CardId::Survivalist;
        let mut game = harvest_card_fixture(card);
        game.state.players[0].inventory =
            goods(&[(Good::Wood, 2), (Good::Clay, 1), (Good::Reed, 1)]);
        let feeding = |game: &Game| {
            game.feeding_observation()
                .is_some_and(|feeding| feeding.player == 0)
        };
        run_until(&mut game, "survivalist-feed", feeding);
        let pile = |game: &Game| {
            game.state
                .spaces
                .iter()
                .find(|space| space.id == "fishing")
                .unwrap()
                .accumulation
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
        };
        let before = pile(&game);
        let pair = [0, 1]
            .into_iter()
            .map(|recipe_index| crate::CardConversionSelection {
                card,
                recipe_index,
                units: 1,
            })
            .collect();
        game.apply(
            "survivalist-pair",
            Command::ConvertCardBatch {
                player: 0,
                selections: pair,
            },
        )
        .unwrap();
        run_until(&mut game, "survivalist-pair-done", feeding);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 3);
        assert_eq!(pile(&game), before + 1);
        let recipe = |recipe_index| Command::ConvertCard {
            player: 0,
            card,
            recipe_index,
            units: 1,
        };
        assert!(game.apply("survivalist-reuse-wood", recipe(0)).is_err());
        game.apply("survivalist-reed", recipe(2)).unwrap();
        run_until(&mut game, "survivalist-reed-done", feeding);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 5);
        assert_eq!(pile(&game), before + 1);

        game.state.round = 7;
        let next = game.operation("harvest-feeding", None).unwrap();
        game.state.lifecycle = VecDeque::from([LifecycleStep::new(
            Phase::Feeding,
            7,
            &next,
            None,
            Some(0),
            LifecycleEffect::AwaitFeed { player: 0 },
        )]);
        game.refresh_lifecycle_state();
        game.apply("survivalist-next-wood", recipe(0)).unwrap();
        run_until(&mut game, "survivalist-next-done", feeding);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 6);
        assert_eq!(pile(&game), before + 2);
    }

    #[test]
    fn bi_apple_man_buys_a_workerless_ordinary_stable_action_during_return_home() {
        let card = CardId::AppleMan;
        let mut game = harvest_card_fixture(card);
        game.state.players[0].inventory = goods(&[(Good::Vegetable, 1), (Good::Wood, 4)]);
        run_until(&mut game, "apple-man-offer", |game| {
            game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == card)
            })
        });
        assert_eq!(
            game.timing_observation().unwrap().operation.target,
            "return-home-phase"
        );
        let action = game.legal_actions().into_iter().find(|command| matches!(command,
            Command::ChooseEffectOption { player: 0, option: EffectOption::GrantAction { action }, .. }
                if *action.base_action() == cards::GrantedAction::BuildStablesAtOrdinaryCost
        )).unwrap();
        game.apply("apple-man-pay", action).unwrap();
        let two_stables =
            |game: &Game| {
                game.legal_actions().into_iter().find(|command| matches!(command,
            Command::ChooseFarm { player: 0, plan: FarmPlan::Build { rooms, stables }, .. }
                if rooms.is_empty() && stables.len() == 2
        ))
            };
        run_until(&mut game, "apple-man-stables", |game| {
            two_stables(game).is_some()
        });
        let plan = two_stables(&game).unwrap();
        game.apply("apple-man-build", plan).unwrap();
        run_until(&mut game, "apple-man-harvest", |game| {
            game.state.phase == Phase::Harvest && game.state.pending.is_none()
        });
        assert_eq!(game.state.players[0].farm.stables().len(), 2);
        assert!(game.state.players[0].inventory.is_empty());
        assert!(game.state.players[0].workers.iter().all(Option::is_none));
    }

    #[test]
    fn bi_linen_weaver_rotates_one_physical_occupation_and_restores_its_original_discount() {
        let card = CardId::LinenWeaver;
        let mut game = Game::new(7, 0).unwrap();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
        let quote = |game: &Game, player, improvement| {
            game.state
                .card_table
                .plan_play(
                    player,
                    improvement,
                    CostChoice::Resources,
                    None,
                    game.state.round,
                )
                .unwrap()
                .quote()
                .pay
                .clone()
        };
        for holder in [0, 1, 2, 3, 4, 0] {
            if game.state.card_table.linen_weaver_holder() != Some(holder) {
                game.plan_next_round().unwrap();
                game.refresh_lifecycle_state();
                let prefix = format!("linen-round-{}", game.state.round);
                run_until(&mut game, &prefix, |game| {
                    game.state.phase == Phase::Work && game.state.lifecycle.is_empty()
                });
            }
            assert_eq!(game.state.card_table.linen_weaver_holder(), Some(holder));
            assert_eq!(
                game.state.card_table.activation(card).unwrap().event_id,
                activation
            );
            assert_eq!(game.state.card_table.occupation_count(holder).unwrap(), 1);
            assert_eq!(
                game.state
                    .card_table
                    .occupation_count((holder + 1) % PLAYER_COUNT)
                    .unwrap(),
                0
            );
            assert_eq!(
                quote(&game, holder, CardId::Well),
                goods(&[(Good::Stone, if holder == 0 { 2 } else { 3 })])
            );
            assert_eq!(
                quote(&game, (holder + 1) % PLAYER_COUNT, CardId::Well),
                goods(&[(Good::Stone, 3), (Good::Wood, 1)])
            );
            if holder == 0 {
                assert_eq!(
                    quote(&game, 0, CardId::Pottery),
                    goods(&[(Good::Clay, 1), (Good::Stone, 1)])
                );
                assert_eq!(
                    quote(&game, 0, CardId::BasketmakersWorkshop),
                    goods(&[(Good::Reed, 1), (Good::Stone, 1)])
                );
            }
            let saved = serde_json::to_value(&game.state.card_table).unwrap();
            let restored: CardTable = serde_json::from_value(saved).unwrap();
            assert_eq!(restored, game.state.card_table);
        }
        assert_eq!(game.state.card_table.successful_plays().count(), 1);
    }

    #[test]
    fn z_earned_cube_cutter_field_body_is_optional_atomic_once_and_retry_safe() {
        let mut game = harvest_card_fixture(CardId::CubeCutter);
        game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Food, 2)]);
        run_until(&mut game, "cube-window", |game| {
            game.timing_observation().is_some_and(|window| {
                window
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::CubeCutter)
            })
        });
        let key = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::CubeCutter)
            .unwrap()
            .key;
        let before = game.state.clone();
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let command = Command::ChooseEffect { player: 0, key };
        let receipt = game.apply("cube-selected", command.clone()).unwrap();
        assert_eq!(
            game.apply("cube-selected", command.clone()).unwrap(),
            receipt
        );
        assert_eq!(restored.apply("cube-selected", command).unwrap(), receipt);
        run_until(&mut game, "cube-body", |game| {
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0,
            ) == 1
        });
        run_until(&mut restored, "cube-body", |game| {
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0,
            ) == 1
        });
        assert_eq!(game, restored);
        assert_eq!(game.state.players[0].inventory[&Good::Wood], 1);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
        assert_eq!(game.calculate_outcome().scores[0].cards, 1);
        assert!(
            game.apply("cube-repeat", Command::ChooseEffect { player: 0, key })
                .is_err()
        );
        game.apply("cube-undo", Command::Undo { player: 0 })
            .unwrap();
        assert_eq!(game.state, before);
        assert_eq!(
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0
            ),
            0
        );
    }

    #[test]
    fn z_earned_cube_cutter_excludes_manure_field_only_harvest() {
        let mut game = harvest_card_fixture(CardId::CubeCutter);
        game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Food, 2)]);
        let field = game
            .operation("harvest-field", Some(game.state.round_context.work_id))
            .unwrap();
        let event = LifecycleStep::new(
            Phase::Work,
            4,
            &field,
            Some(Boundary::During),
            None,
            LifecycleEffect::None,
        )
        .event;
        game.enter_timing(crate::rule_actions::TimingContext::from_lifecycle(&event).unwrap())
            .unwrap();
        assert!(game.timing_observation().is_none());
        assert_eq!(
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0
            ),
            0
        );
    }

    fn harvest_card_fixture(card: CardId) -> Game {
        let mut game = work_end_fixture(4, 0);
        for player in &mut game.state.players {
            player.inventory.clear();
        }
        game.state.card_table =
            crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                .unwrap();
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                cards::CostChoice::Resources,
                Some(0),
                4,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
        game
    }

    #[test]
    fn wa_beer_table_pays_with_harvested_grain_and_feeds_only_the_other_players() {
        let card = CardId::BeerTable;
        let mut game = work_end_fixture(4, 0);
        game.state.card_table =
            crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                .unwrap();
        let stock = goods(&[(Good::Wood, 2)]);
        let conditions = crate::card_table::CardPlayConditions {
            occupation_food_cost: None,
            farm: cards::FarmFacts {
                planted_grain: 1,
                ..Default::default()
            },
            owner_on_fishing: false,
        };
        assert!(
            game.state
                .card_table
                .prepare_play_with_conditions(
                    0,
                    card,
                    &stock,
                    cards::CostChoice::Resources,
                    conditions,
                    4,
                )
                .is_err()
        );
        let prepared = game
            .state
            .card_table
            .prepare_play(0, card, &stock, cards::CostChoice::Resources, None, 4)
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
        let cell = crate::farm::CellId::new(2, 0).unwrap();
        let actor = &mut game.state.players[0];
        actor.inventory.remove(&Good::Grain);
        actor.farm = actor
            .farm
            .plan(crate::farm::FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![cell],
            })
            .unwrap()
            .0
            .plan(crate::farm::FarmPlan::Sow {
                plantings: vec![crate::farm::Planting {
                    site: cell.into(),
                    crop: crate::farm::Crop::Grain,
                }],
            })
            .unwrap()
            .0;
        let food_before: [u32; PLAYER_COUNT] = std::array::from_fn(|player| {
            game.state.players[player]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
        });
        run_until(&mut game, "beer-table-offer", |game| {
            game.timing_observation().is_some_and(|window| {
                window
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == card)
            })
        });
        let window = game.timing_observation().unwrap();
        assert_eq!(window.boundary, Boundary::End);
        assert_eq!(window.operation.target, "harvest-field");
        assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
        let key = window
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap()
            .key;
        let option = crate::rule_actions::EffectOption::PayThenReceive {
            cost: goods(&[(Good::Grain, 1)]),
            goods: Inventory::new(),
        };
        game.apply(
            "beer-table-pay",
            Command::ChooseEffectOption {
                player: 0,
                key,
                option,
            },
        )
        .unwrap();
        run_until(&mut game, "beer-table-complete", |game| {
            game.calculate_outcome().scores[0].cards == 2
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), None);
        for (player, food) in food_before.into_iter().enumerate() {
            assert_eq!(
                game.state.players[player]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0),
                food + u32::from(player != 0)
            );
        }
    }

    #[test]
    fn seed_scatterer_reuses_the_single_harvested_grain_on_its_card_field() {
        let card = CardId::SeedScatterer;
        for grain_fields in [1, 2] {
            let mut game = harvest_card_fixture(card);
            let cells = [CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()];
            let cells = &cells[..grain_fields];
            let (farm, _) = game.state.players[0]
                .farm
                .plan(FarmPlan::Plow {
                    source: PlowSource::Ordinary,
                    cells: cells.to_vec(),
                })
                .unwrap();
            game.state.players[0].farm = farm
                .plan(FarmPlan::Sow {
                    plantings: cells
                        .iter()
                        .map(|&cell| Planting {
                            site: cell.into(),
                            crop: Crop::Grain,
                        })
                        .collect(),
                })
                .unwrap()
                .0;
            let old_fields = game.calculate_outcome().scores[0].farm.fields;
            game.plan_round_finish().unwrap();
            run_until(&mut game, "seed-scatterer-harvest", |g| {
                g.timing_observation().is_some() || g.feeding_observation().is_some()
            });
            if grain_fields == 2 {
                assert!(game.feeding_observation().is_some());
                continue;
            }
            assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
            let timing = game.timing_observation().unwrap();
            let choice = timing
                .choices
                .iter()
                .find(|choice| choice.source_card == card)
                .unwrap();
            game.apply(
                "seed-scatterer-grant",
                Command::ChooseEffect {
                    player: 0,
                    key: choice.key,
                },
            )
            .unwrap();
            let site = crate::SowSite::Card { card, slot: 0 };
            let candidate = |game: &Game| {
                game.legal_actions().into_iter().find(|command| {
                    matches!(command,
                        Command::ChooseFarm { plan: FarmPlan::Sow { plantings }, .. }
                            if plantings == &[Planting { site, crop: Crop::Grain }]
                    )
                })
            };
            run_until(&mut game, "seed-scatterer-plan", |g| candidate(g).is_some());
            let sow = candidate(&game).unwrap();
            game.apply("seed-scatterer-sow", sow).unwrap();
            run_until(&mut game, "seed-scatterer-complete", |g| {
                g.feeding_observation().is_some()
            });
            assert_eq!(game.state.players[0].card_crops.goods()[&Good::Grain], 3);
            assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
            assert_eq!(game.calculate_outcome().scores[0].farm.fields, old_fields);
        }
    }

    #[test]
    fn crop_rotator_resows_cash_crop_after_its_final_points_harvest() {
        let cash = CardId::CashCrop;
        let rotator = CardId::CropRotator;
        let active = [CardId::Academic, rotator, cash];
        let mut game = work_end_fixture(4, 0);
        game.state.card_table =
            crate::card_table::CardTable::new([active.to_vec(), vec![], vec![], vec![], vec![]])
                .unwrap();
        for card in active {
            let plan = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &Inventory::new(),
                    cards::CostChoice::Resources,
                    Some(0),
                    4,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(plan, event).unwrap();
        }
        let field = SowSite::Card {
            card: cash,
            slot: 0,
        };
        let source = game.state.card_table.rule_source(0, cash).unwrap();
        let crops = &mut game.state.players[0].card_crops;
        let stack = crops.sow(source, 0, Crop::Grain, 0).unwrap();
        crops.harvest(stack).unwrap();
        crops.harvest(stack).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Vegetable, 1)]);

        run_until(&mut game, "rotate-cash-harvest", |game| {
            game.timing_observation().is_some()
        });
        let window = game.timing_observation().unwrap();
        let [choice] = window.choices.as_slice() else {
            panic!("expected a single rotation choice");
        };
        assert_eq!(choice.source_card, rotator);
        assert_eq!(
            choice.effect,
            crate::rule_actions::TimingEffect::GrantAction {
                action: cards::GrantedAction::RotateCrops {
                    sites: vec![(field, Crop::Vegetable)]
                },
            }
        );
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Vegetable, 1)])
        );
        assert_eq!(
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0
            ),
            1
        );
        game.apply(
            "rotate-cash-accept",
            Command::ChooseEffect {
                player: 0,
                key: choice.key,
            },
        )
        .unwrap();
        let planting = Planting {
            site: field,
            crop: Crop::Vegetable,
        };
        let command = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(command, Command::ChooseFarm { plan: FarmPlan::Sow { plantings }, .. }
                if plantings.as_slice() == std::slice::from_ref(&planting))
            })
            .expect("the same field accepts the opposite crop");
        game.apply("rotate-cash-sow", command).unwrap();
        run_until(&mut game, "rotate-cash-sown", |game| {
            game.state.players[0].card_crops.goods() == goods(&[(Good::Vegetable, 2)])
        });
    }

    #[test]
    fn nl_knight_caps_only_its_final_field_receipt_surplus() {
        use crate::rule_actions::TimingEffect;

        let card = CardId::Knight;
        let mut game = harvest_card_fixture(card);
        game.state.round = 14;
        let (farm, _) = game.state.players[0]
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![CellId::new(2, 0).unwrap()],
                stables: vec![],
            })
            .unwrap();
        let renovation = FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::NextMaterial,
        };
        let (farm, _) = farm.plan(renovation.clone()).unwrap();
        let (farm, _) = farm.plan(renovation).unwrap();
        let cells = [CellId::new(0, 1).unwrap(), CellId::new(1, 1).unwrap()];
        let mut edges = BTreeSet::new();
        for edge in cells.into_iter().flat_map(CellId::edges) {
            if !edges.insert(edge) {
                edges.remove(&edge);
            }
        }
        let (farm, _) = farm
            .plan(FarmPlan::Fence {
                edges: edges.into_iter().collect(),
            })
            .unwrap();
        game.state.players[0].farm = farm;
        for (cattle, food, bonus_points) in [(1, 3, 0), (4, 7, 5)] {
            let mut branch = game.clone();
            let inventory = goods(&[(Good::Cattle, cattle), (Good::Food, 9)]);
            branch.state.players[0].housing = crate::livestock::recommend_housing(
                &branch.effective_animal_capacities(0),
                &inventory,
            )
            .unwrap()
            .placements;
            branch.state.players[0].inventory = inventory;
            run_until(&mut branch, "knight-field", |game| {
                game.timing_observation().is_some()
            });
            let timing = branch.timing_observation().unwrap();
            assert_eq!(timing.operation.target, "harvest-field");
            assert_eq!(timing.choices[0].source_card, card);
            assert_eq!(
                timing.choices[0].effect,
                TimingEffect::ReceiveAndAwardPoints {
                    goods: goods(&[(Good::Food, food)]),
                    bonus_points,
                }
            );
            branch
                .apply(
                    "collect-knight",
                    Command::ChooseEffect {
                        player: 0,
                        key: timing.choices[0].key,
                    },
                )
                .unwrap();
            run_until(&mut branch, "knight-feeding", |game| {
                game.feeding_observation().is_some()
            });
            assert_eq!(branch.state.players[0].inventory[&Good::Food], 9 + food);
            assert_eq!(
                branch.calculate_outcome().scores[0].cards,
                i64::from(bonus_points)
            );
        }
    }

    #[test]
    fn nl_brewer_offers_one_real_grain_exchange_after_non_harvest_rounds() {
        use crate::rule_actions::TimingEffect;

        let card = CardId::Brewer;
        let mut game = harvest_card_fixture(card);
        game.state.round = 6;
        game.state.players[0].inventory = goods(&[(Good::Grain, 2)]);
        run_until(&mut game, "brewer-window", |game| {
            game.timing_observation().is_some()
        });
        let window = game.timing_observation().unwrap();
        assert_eq!(window.operation.target, "round");
        assert_eq!(window.boundary, Boundary::End);
        assert_eq!(window.choices.len(), 2);
        for choice in window.choices {
            assert_eq!(choice.source_card, card);
            let TimingEffect::Convert {
                bonus_points,
                input,
                output,
            } = choice.effect
            else {
                panic!("expected an exchange");
            };
            assert_eq!(input, goods(&[(Good::Grain, 1)]));
            let mut branch = game.clone();
            branch
                .apply(
                    "brew",
                    Command::ChooseEffect {
                        player: 0,
                        key: choice.key,
                    },
                )
                .unwrap();
            run_until(&mut branch, "brewed", |game| {
                game.state.timing_frames.is_empty()
            });
            let food = branch.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0);
            assert_eq!(branch.state.players[0].inventory[&Good::Grain], 1);
            assert_eq!(output.get(&Good::Food).copied().unwrap_or(0), food);
            assert_eq!(food, if bonus_points > 0 { 0 } else { 3 });
            assert_eq!(
                branch.calculate_outcome().scores[0].cards,
                i64::from(bonus_points)
            );
            assert!(branch.timing_observation().is_none());
            assert!(
                !branch
                    .state
                    .lifecycle_trace
                    .iter()
                    .any(|event| event.operation.target == "bread-bake")
            );
        }
    }

    #[test]
    fn cash_crop_sows_either_crop_and_exchanges_only_field_phase_harvests() {
        let cash = CardId::CashCrop;
        let mut game = work_end_fixture(4, 0);
        let active = [CardId::Academic, CardId::Spices, cash];
        game.state.card_table = crate::card_table::CardTable::new([
            active.into_iter().chain([CardId::MadonnaStatue]).collect(),
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in active {
            let plan = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &Inventory::new(),
                    cards::CostChoice::Resources,
                    Some(0),
                    4,
                )
                .unwrap();
            let id = game.allocate_id().unwrap();
            game.state.card_table.commit_play(plan, id).unwrap();
        }
        let site = SowSite::Card {
            card: cash,
            slot: 0,
        };
        let earned = |game: &Game| {
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0,
            )
        };
        assert!(
            game.sow_candidates(0, None)
                .iter()
                .any(|candidate| candidate.site == site
                    && candidate.crops == [Crop::Grain, Crop::Vegetable])
        );
        for crop in [Crop::Grain, Crop::Vegetable] {
            let mut game = game.clone();
            let plan = FarmPlan::Sow {
                plantings: vec![Planting { site, crop }],
            };
            let (_, cost, result) = game
                .plan_farm_with_crops(0, &game.state.players[0].farm, &plan, None)
                .unwrap();
            assert_eq!(cost, goods(&[(crop.good(), 1)]));
            game.state.players[0].inventory.clear();
            game.state.players[0].card_crops = result.unwrap().card_crops;
            let source = game.harvest_sources(0)[0];
            if crop == Crop::Grain {
                let mut outside = game.clone();
                outside.state.players[1].inventory.clear();
                let feeding = outside.operation("harvest-feeding", None).unwrap();
                let harvest = outside
                    .operation("crop-harvest", Some(feeding.event_id))
                    .unwrap();
                let receive = outside
                    .operation("goods-receive", Some(harvest.event_id))
                    .unwrap();
                Game::queue_operation(
                    &mut outside.state.lifecycle,
                    Phase::Feeding,
                    4,
                    &harvest,
                    Some(1),
                    LifecycleEffect::HarvestFieldTransfer {
                        player: 1,
                        source_player: 0,
                        source,
                        receive_id: receive.event_id,
                    },
                );
                Game::queue_operation(
                    &mut outside.state.lifecycle,
                    Phase::Feeding,
                    4,
                    &receive,
                    Some(1),
                    LifecycleEffect::ReceiveHarvest { player: 1 },
                );
                run_until(&mut outside, "cash-outside", |game| {
                    game.state.lifecycle.is_empty()
                });
                assert_eq!(outside.state.players[1].inventory[&Good::Grain], 1);
                assert_eq!(earned(&outside), 0);
            }
            run_until(&mut game, "cash-field", |game| earned(game) == 1);
            assert!(game.state.players[0].inventory.is_empty());
            assert_eq!(
                game.state.players[0].card_crops.goods(),
                goods(&[(crop.good(), crop.initial_count() - 1)])
            );
            assert!(game.state.lifecycle_trace.iter().any(|event| event.boundary.is_none()
                && matches!(&event.result, Some(LifecycleResult::CropHarvest { source: harvested, goods: actual, .. }) if *harvested == source && *actual == goods(&[(crop.good(), 1)]))));
            let statue = game
                .state
                .card_table
                .prepare_play(
                    0,
                    CardId::MadonnaStatue,
                    &Inventory::new(),
                    cards::CostChoice::ReturnImprovements {
                        cards: vec![cash, CardId::Spices],
                    },
                    None,
                    4,
                )
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(statue, activation)
                .unwrap();
            assert!(!game.state.card_table.effect_is_active(cash));
            assert_eq!(earned(&game), 1);
        }
    }

    #[test]
    fn gamma_reed_nursery_harvest_and_final_exchange_keep_personal_stock_scoring_separate() {
        let card = CardId::ReedNursery;
        let workshop = CardId::BasketmakersWorkshop;
        let mut game = work_end_fixture(14, 0);
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        let building_cost = goods(&[(Good::Reed, 20), (Good::Stone, 20), (Good::Wood, 20)]);
        for owned in [card, workshop] {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    owned,
                    &building_cost,
                    cards::CostChoice::Resources,
                    None,
                    14,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, event).unwrap();
        }
        let field = CellId::try_from(2).unwrap();
        let farm = Farm::new()
            .plan(FarmPlan::Plow {
                cells: vec![field],
                source: crate::PlowSource::Ordinary,
            })
            .unwrap()
            .0;
        let mut farm = game
            .plan_farm_with_crops(
                0,
                &farm,
                &FarmPlan::Sow {
                    plantings: vec![Planting {
                        site: field.into(),
                        crop: Crop::Reed,
                    }],
                },
                None,
            )
            .unwrap()
            .0;
        let stack = farm.field_stacks(field)[0].id;
        farm.add_to_crop_stack(stack, 2).unwrap();
        game.state.players[0].farm = farm;
        for player in &mut game.state.players {
            player.inventory = goods(&[(Good::Food, 6)]);
        }
        game.state.players[0].inventory.insert(Good::Reed, 1);
        game.plan_round_finish().unwrap();
        for step in 0..200 {
            if game.timing_observation().is_some() {
                break;
            }
            let command = game
                .feeding_observation()
                .map_or(Command::Advance, |feeding| Command::Feed {
                    player: feeding.player,
                    food: feeding.required,
                });
            game.apply(&format!("reed-harvest-{step}"), command)
                .unwrap();
        }
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "final-scoring");
        assert_eq!(timing.boundary, Boundary::Start);
        let exchange = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap();
        assert_eq!(game.state.players[0].inventory[&Good::Reed], 2);
        assert_eq!(game.state.players[0].farm.field_stacks(field)[0].count, 4);
        assert!(game.state.lifecycle_trace.iter().any(|event| matches!(&event.result,
            Some(LifecycleResult::CropHarvest { source_player: 0, goods, .. }) if goods == &crate::goods(&[(Good::Reed, 1)]))));
        let choosing = game.clone();
        let score = |game: &Game| {
            game.outcome()
                .unwrap()
                .scores
                .iter()
                .find(|score| score.player == 0)
                .unwrap()
                .cards
        };
        for (from_supply, from_fields) in [(0, 4), (1, 3)] {
            let mut result = choosing.clone();
            let command = Command::ChooseEffectOption {
                player: 0,
                key: exchange.key,
                option: EffectOption::ExchangeNurseryReed {
                    payment: ReedNurseryPayment {
                        from_supply,
                        from_fields,
                    },
                },
            };
            assert!(result.legal_actions().contains(&command));
            result.apply("exchange-reed", command).unwrap();
            run_until(&mut result, "score-nursery", |game| {
                game.outcome().is_some()
            });
            let owner = &result.state.players[0];
            assert_eq!(owner.inventory[&Good::Reed], 2 - u32::from(from_supply));
            assert_eq!(
                owner.farm.crops().get(&Good::Reed).copied().unwrap_or(0),
                4 - u32::from(from_fields)
            );
            assert_eq!(
                score(&result),
                i64::from(cards::score(workshop, &owner.inventory).unwrap()) + 2
            );
        }
        game.apply("decline-exchange", Command::FinishTiming { player: 0 })
            .unwrap();
        run_until(&mut game, "score-no-nursery", |game| {
            game.outcome().is_some()
        });
        assert_eq!(
            score(&game),
            i64::from(cards::score(workshop, &game.state.players[0].inventory).unwrap())
        );
    }

    #[test]
    fn gamma_festival_hall_converts_fresh_grain_once_at_the_end_of_the_field_phase() {
        let mut game = work_end_fixture(4, 0);
        let card = CardId::FestivalHall;
        let cells = [CellId::new(3, 0).unwrap(), CellId::new(4, 0).unwrap()];
        let fields = Farm::new()
            .plan(FarmPlan::Plow {
                cells: cells.to_vec(),
                source: crate::PlowSource::Ordinary,
            })
            .unwrap()
            .0;
        game.state.players[0].farm = fields
            .plan(FarmPlan::Sow {
                plantings: cells
                    .map(|cell| Planting {
                        site: cell.into(),
                        crop: Crop::Grain,
                    })
                    .to_vec(),
            })
            .unwrap()
            .0;
        let costs = goods(&[(Good::Wood, 1), (Good::Clay, 1)]);
        game.state.players[0].inventory.clear();
        game.state.card_table =
            crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                .unwrap();
        let conditions = game.card_play_conditions(0, None);
        let facts = conditions.farm;
        let plan = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &costs,
                cards::CostChoice::Resources,
                conditions,
                4,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play_with_farm(plan, event, facts, cards::CardPlayTiming::Ordinary)
            .unwrap();
        run_until(&mut game, "festival-window", |game| {
            game.timing_observation().is_some()
        });
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "harvest-field");
        assert_eq!(timing.boundary, Boundary::End);
        let key = timing
            .choices
            .iter()
            .find(|c| c.source_card == card)
            .unwrap()
            .key;
        let choose = |goods| Command::ChooseEffectOption {
            player: 0,
            key,
            option: crate::rule_actions::EffectOption::ConversionOutput { goods },
        };
        assert!(
            game.apply(
                "invalid-bonus",
                choose(goods(&[(Good::Stone, 2), (Good::Food, 2)]))
            )
            .is_err()
        );
        game.apply(
            "festival-convert",
            choose(goods(&[(Good::Stone, 1), (Good::Food, 2)])),
        )
        .unwrap();
        crate::e_crop_tests::drive(&mut game, |g| g.feeding_observation().is_some());
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Grain, 1), (Good::Stone, 1), (Good::Food, 2)])
        );
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .any(|event| event.operation.target == "goods-convert" && event.boundary.is_none())
        );
    }

    #[test]
    fn delta_tapestry_weaver_places_only_one_supply_food_per_field_phase() {
        for sheep in [2, 3] {
            let mut game = harvest_card_fixture(CardId::TapestryWeaver);
            game.state.players[0].inventory = goods(&[(Good::Sheep, sheep)]);
            let points = game.calculate_outcome().scores[0].cards;
            for step in 0..400 {
                if game.feeding_observation().is_some() {
                    break;
                }
                let actions = game.legal_actions();
                let command = actions
                    .iter()
                    .find(|action| {
                        matches!(
                            action,
                            Command::ChooseEffectOption {
                                option: crate::rule_actions::EffectOption::PlaceRoomMarker { .. },
                                ..
                            }
                        )
                    })
                    .or_else(|| {
                        actions
                            .iter()
                            .find(|action| matches!(action, Command::FinishTiming { .. }))
                    })
                    .cloned()
                    .unwrap_or(Command::Advance);
                game.apply(&format!("weaver-{step}"), command).unwrap();
            }
            assert!(game.feeding_observation().is_some());
            let actor = &game.state.players[0];
            assert_eq!(actor.farm.room_markers().len(), usize::from(sheep == 3));
            assert!(!actor.inventory.contains_key(&Good::Food));
            assert_eq!(
                game.calculate_outcome().scores[0].cards,
                points + i64::from(sheep == 3)
            );
        }
    }

    #[test]
    fn edible_roots_rewards_empty_fields_on_actual_harvest_receipts() {
        let mut game = work_end_fixture(4, 0);
        game.state.players[0].inventory.clear();
        let [paired, vegetable, empty] = [2, 3, 4].map(|id| CellId::try_from(id).unwrap());
        let (farm, _) = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![paired, vegetable, empty],
            })
            .unwrap();
        let (mut farm, _) = farm
            .plan(FarmPlan::SowWithScarecrow {
                plantings: vec![
                    Planting {
                        site: paired.into(),
                        crop: Crop::Grain,
                    },
                    Planting {
                        site: vegetable.into(),
                        crop: Crop::Vegetable,
                    },
                ],
                cell: paired,
                smallholder: false,
            })
            .unwrap();
        for stack in farm.field_stacks(paired).to_vec() {
            farm.withdraw_crop_stack(stack.id, stack.count - 1).unwrap();
        }
        game.state.players[0].farm = farm;
        let owned = [
            CardId::Forester,
            CardId::Woodcutter,
            CardId::Patron,
            CardId::LettucePatch,
            CardId::EdibleRoots,
        ];
        game.state.card_table =
            crate::card_table::CardTable::new([owned.to_vec(), vec![], vec![], vec![], vec![]])
                .unwrap();
        for card in owned {
            let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
            let prepared = game
                .state
                .card_table
                .prepare_play_with_conditions(
                    0,
                    card,
                    &Inventory::new(),
                    cards::CostChoice::Resources,
                    game.card_play_conditions(0, fee),
                    4,
                )
                .unwrap_or_else(|error| panic!("activate {card:?}: {error}"));
            let event_id = game.allocate_id().unwrap();
            let farm = game.card_farm_facts(0);
            game.state
                .card_table
                .commit_play_with_farm(prepared, event_id, farm, cards::CardPlayTiming::Ordinary)
                .unwrap();
        }
        for (card, crop) in [
            (CardId::Forester, Crop::Wood),
            (CardId::LettucePatch, Crop::Vegetable),
        ] {
            let source = game.state.card_table.rule_source(0, card).unwrap();
            let crops = &mut game.state.players[0].card_crops;
            let planted = crops.sow(source, 0, crop, 0).unwrap();
            crops.withdraw(planted, crop.initial_count() - 1).unwrap();
        }

        for step in 0..400 {
            if game.feeding_observation().is_some() {
                break;
            }
            let command = if let Some(harvest) = game.harvest_observation() {
                Command::ChooseHarvest {
                    player: harvest.player,
                    receipt: harvest.receipt,
                    choice: HarvestUse::ConvertToFood4,
                }
            } else {
                game.recommend().expect("harvest continues")
            };
            game.apply(&format!("edible-roots-harvest-{step}"), command)
                .unwrap();
        }

        assert!(game.feeding_observation().is_some());
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[
                (Good::Grain, 2),
                (Good::Vegetable, 1),
                (Good::Wood, 1),
                (Good::Food, 6)
            ]),
        );
        assert!(game.state.players[0].farm.field_stacks(paired).is_empty());
        assert_eq!(
            game.state.players[0].farm.field_stacks(vegetable)[0].count,
            1
        );
    }

    #[test]
    fn beta_animal_buyer_pays_the_species_prices_before_feeding_and_houses_both_animals() {
        let mut game = harvest_card_fixture(CardId::AnimalBuyer);
        game.state.players[0].inventory = goods(&[(Good::Food, 5)]);
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![CellId::new(4, 2).unwrap()],
            })
            .unwrap()
            .0;
        run_until(&mut game, "buyer-field-end", |game| {
            game.timing_observation().is_some()
        });
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.boundary, Boundary::End);
        assert_eq!(timing.operation.target, "harvest-field");
        let key = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::AnimalBuyer)
            .unwrap()
            .key;
        let buy = |animals| Command::ChooseEffectOption {
            player: 0,
            key,
            option: crate::rule_actions::EffectOption::BuyAnimals { animals },
        };
        let allowed = game.legal_actions();
        assert!(allowed.contains(&buy(goods(&[(Good::Sheep, 2)]))));
        assert!(allowed.contains(&buy(goods(&[(Good::Cattle, 1)]))));
        assert!(!allowed.contains(&buy(goods(&[(Good::Boar, 2)]))));
        assert!(
            game.apply("three-animals", buy(goods(&[(Good::Sheep, 3)])))
                .is_err()
        );
        game.apply("buy-pair", buy(goods(&[(Good::Sheep, 1), (Good::Boar, 1)])))
            .unwrap();
        crate::e_crop_tests::drive(&mut game, |g| g.feeding_observation().is_some());
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Sheep, 1), (Good::Boar, 1)])
        );
    }

    #[test]
    fn alpha_hoarder_stores_one_resource_per_harvest_and_scores_distinct_types() {
        let mut game = harvest_card_fixture(CardId::Hoarder);
        game.state.players[0].inventory = goods(&[
            (Good::Wood, 2),
            (Good::Clay, 1),
            (Good::Reed, 1),
            (Good::Stone, 1),
            (Good::Food, 1),
        ]);
        for (round, good, points) in [
            (4, Good::Wood, 1),
            (7, Good::Wood, 1),
            (9, Good::Reed, 2),
            (11, Good::Clay, 3),
            (13, Good::Stone, 5),
        ] {
            game.state.round = round;
            let harvest = game
                .operation("harvest", Some(game.state.round_context.round_id))
                .unwrap();
            game.state.round_context.harvest_id = Some(harvest.event_id);
            Game::queue_boundary(
                &mut game.state.lifecycle,
                Phase::Harvest,
                round,
                &harvest,
                Boundary::End,
            );
            game.apply(&format!("hoarder-end-{round}"), Command::Advance)
                .unwrap();

            let timing = game.timing_observation().unwrap();
            assert_eq!(timing.operation, harvest);
            assert_eq!(timing.boundary, Boundary::End);
            assert_eq!(timing.choices.len(), 1);
            let choice = &timing.choices[0];
            assert_eq!(choice.source_card, CardId::Hoarder);
            let TimingEffect::StorePersonalBuildingResource { resources } = &choice.effect else {
                panic!("expected building resources to store");
            };
            assert!(resources.contains(&good));
            assert!(!resources.contains(&Good::Food));
            let deposit = Command::ChooseEffectOption {
                player: 0,
                key: choice.key,
                option: EffectOption::StorePersonalBuildingResource { good },
            };
            let before = game.state.players[0].inventory[&good];
            game.apply(&format!("hoarder-select-{round}"), deposit.clone())
                .unwrap();
            let prefix = format!("hoarder-store-{round}");
            run_until(&mut game, &prefix, |g| g.state.lifecycle.is_empty());
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&good)
                    .copied()
                    .unwrap_or(0),
                before - 1
            );
            assert!(
                game.apply(&format!("hoarder-again-{round}"), deposit)
                    .is_err()
            );
            assert_eq!(game.calculate_outcome().scores[0].cards, points);
        }
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
        let storage = game.stored_card_goods_observations();
        assert_eq!(storage.len(), 1);
        assert_eq!(storage[0].source.card, CardId::Hoarder);
        assert_eq!(
            storage[0].goods,
            goods(&[
                (Good::Wood, 2),
                (Good::Reed, 1),
                (Good::Clay, 1),
                (Good::Stone, 1),
            ])
        );
    }

    fn cube_cutter_owned_fixture(cards: &[CardId], inventory: Inventory) -> Game {
        let mut game = work_end_fixture(4, 0);
        for player in &mut game.state.players {
            player.inventory.clear();
        }
        game.state.card_table =
            crate::card_table::CardTable::new([cards.to_vec(), vec![], vec![], vec![], vec![]])
                .unwrap();
        for &card in cards {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &goods(&[
                        (Good::Wood, 10),
                        (Good::Clay, 10),
                        (Good::Reed, 10),
                        (Good::Stone, 10),
                        (Good::Food, 10),
                    ]),
                    cards::CostChoice::Resources,
                    Some(0),
                    4,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, event).unwrap();
        }
        game.state.players[0].inventory = inventory;
        game
    }

    fn cube_cutter_crop_fixture(source: CardId, inventory: Inventory) -> Game {
        let mut game = cube_cutter_owned_fixture(&[CardId::CubeCutter, source], inventory);
        let activation = game.state.card_table.activation(source).unwrap().event_id;
        game.state.players[0]
            .card_crops
            .sow(
                RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        card: source,
                        owner: 0,
                        activation_event_id: activation,
                    },
                },
                0,
                Crop::Wood,
                0,
            )
            .unwrap();
        game
    }

    fn cube_cutter_reach_field_choice(game: &mut Game, prefix: &str) {
        for step in 0..400 {
            if game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::CubeCutter)
            }) {
                return;
            }
            assert!(
                game.feeding_observation().is_none(),
                "Cube Cutter must remain usable after harvesting its input, before feeding"
            );
            let command = game
                .legal_actions()
                .into_iter()
                .find(|command| matches!(command, Command::FinishTiming { .. }))
                .unwrap_or(Command::Advance);
            game.apply(&format!("{prefix}-{step}"), command).unwrap();
        }
        panic!("Cube Cutter did not offer a field-phase choice");
    }

    #[test]
    fn z_earned_cube_cutter_uses_harvested_forester_and_copse_wood_with_retry_and_undo() {
        for source in [CardId::Forester, CardId::Copse] {
            let mut game = cube_cutter_crop_fixture(source, goods(&[(Good::Food, 1)]));
            cube_cutter_reach_field_choice(&mut game, "cube-harvested-wood");
            assert_eq!(game.state.players[0].inventory[&Good::Wood], 1);
            let timing = game.timing_observation().unwrap();
            let field = timing.operation.clone();
            assert_eq!(field.target, "harvest-field");
            assert_eq!(field.parent_event_id, game.state.round_context.harvest_id);
            let key = timing
                .choices
                .iter()
                .find(|choice| choice.source_card == CardId::CubeCutter)
                .unwrap()
                .key;
            let before = game.state.clone();
            let mut restored: Game =
                serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
            let command = Command::ChooseEffect { player: 0, key };
            let receipt = game.apply("cube-late-selected", command.clone()).unwrap();
            assert_eq!(
                game.apply("cube-late-selected", command.clone()).unwrap(),
                receipt
            );
            assert_eq!(
                restored.apply("cube-late-selected", command).unwrap(),
                receipt
            );
            for state in [&mut game, &mut restored] {
                run_until(state, "cube-late-body", |game| {
                    crate::earned_points::earned_card_points(
                        &game.state.trace,
                        &game.state.lifecycle_trace,
                        0,
                    ) == 1
                });
            }
            assert_eq!(game, restored);
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&Good::Wood)
                    .copied()
                    .unwrap_or(0),
                0
            );
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0),
                0
            );
            assert!(game.state.lifecycle_trace.iter().any(|event| matches!(
                &event.result,
                Some(LifecycleResult::AbilityConversion { source, bonus_points: 1, .. })
                    if source.card() == CardId::CubeCutter && source.trigger_event_id == field.event_id
            )));
            game.apply("cube-late-undo", Command::Undo { player: 0 })
                .unwrap();
            assert_eq!(game.state, before);
            assert_eq!(
                crate::earned_points::earned_card_points(
                    &game.state.trace,
                    &game.state.lifecycle_trace,
                    0,
                ),
                0
            );
        }
    }

    #[test]
    fn z_earned_cube_cutter_can_fund_food_from_the_current_grain_harvest() {
        let mut game = harvest_card_fixture(CardId::CubeCutter);
        game.state.players[0].farm = crop_farm(Crop::Grain);
        game.state.players[0].inventory = goods(&[(Good::Wood, 1)]);
        let conversion = Command::ConvertRaw {
            player: 0,
            good: Good::Grain,
            amount: 1,
        };
        for step in 0..400 {
            if game.legal_actions().contains(&conversion) {
                break;
            }
            assert!(
                game.feeding_observation().is_none(),
                "the harvested grain must be convertible before the field phase closes"
            );
            let command = game
                .legal_actions()
                .into_iter()
                .find(|command| matches!(command, Command::FinishTiming { .. }))
                .unwrap_or(Command::Advance);
            game.apply(&format!("cube-harvested-grain-{step}"), command)
                .unwrap();
        }
        assert!(game.legal_actions().contains(&conversion));
        let timing = game
            .timing_observation()
            .expect("field-phase funding decision");
        assert_eq!(timing.operation.target, "harvest-field");
        assert_eq!(timing.boundary, Boundary::During);
        assert_eq!(
            timing.operation.parent_event_id,
            game.state.round_context.harvest_id
        );
        game.apply("cube-grain-to-food", conversion).unwrap();
        cube_cutter_reach_field_choice(&mut game, "cube-grain-food");
        let timing = game.timing_observation().unwrap();
        let key = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::CubeCutter)
            .unwrap()
            .key;
        game.apply(
            "cube-grain-food-selected",
            Command::ChooseEffect { player: 0, key },
        )
        .unwrap();
        run_until(&mut game, "cube-grain-food-body", |game| {
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0,
            ) == 1
        });
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Wood)
                .copied()
                .unwrap_or(0),
            0
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            0
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0),
            0
        );
    }

    #[test]
    fn z_earned_cube_cutter_early_use_cannot_repeat_after_the_crop_harvest() {
        let mut game =
            cube_cutter_crop_fixture(CardId::Forester, goods(&[(Good::Wood, 2), (Good::Food, 2)]));
        cube_cutter_reach_field_choice(&mut game, "cube-early-choice");
        assert_eq!(game.state.players[0].inventory[&Good::Wood], 2);
        let key = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::CubeCutter)
            .unwrap()
            .key;
        game.apply(
            "cube-early-selected",
            Command::ChooseEffect { player: 0, key },
        )
        .unwrap();
        for step in 0..400 {
            if game.feeding_observation().is_some() {
                break;
            }
            assert!(
                game.timing_observation().is_none_or(|timing| {
                    timing
                        .choices
                        .iter()
                        .all(|choice| choice.source_card != CardId::CubeCutter)
                }),
                "the same full harvest cannot offer a second Cube Cutter use"
            );
            let command = game
                .legal_actions()
                .into_iter()
                .find(|command| matches!(command, Command::FinishTiming { .. }))
                .unwrap_or(Command::Advance);
            game.apply(&format!("cube-after-early-{step}"), command)
                .unwrap();
        }
        assert!(game.feeding_observation().is_some());
        assert_eq!(
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0,
            ),
            1
        );
        assert_eq!(game.state.players[0].inventory[&Good::Wood], 2);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
    }

    #[test]
    fn z_earned_cube_cutter_late_choice_does_not_repeat_other_field_income() {
        let mut game = cube_cutter_owned_fixture(
            &[CardId::CubeCutter, CardId::Forester, CardId::MilkingStool],
            goods(&[(Good::Cattle, 3)]),
        );
        let activation = game
            .state
            .card_table
            .activation(CardId::Forester)
            .unwrap()
            .event_id;
        game.state.players[0]
            .card_crops
            .sow(
                RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        card: CardId::Forester,
                        owner: 0,
                        activation_event_id: activation,
                    },
                },
                0,
                Crop::Wood,
                0,
            )
            .unwrap();
        for step in 0..400 {
            if game.feeding_observation().is_some() {
                break;
            }
            let command = game
                .timing_observation()
                .and_then(|timing| {
                    timing
                        .choices
                        .iter()
                        .find(|choice| choice.source_card == CardId::CubeCutter)
                        .or_else(|| {
                            timing
                                .choices
                                .iter()
                                .find(|choice| choice.source_card == CardId::MilkingStool)
                        })
                        .map(|choice| Command::ChooseEffect {
                            player: timing.player,
                            key: choice.key,
                        })
                })
                .or_else(|| {
                    game.legal_actions()
                        .into_iter()
                        .find(|command| matches!(command, Command::FinishTiming { .. }))
                })
                .unwrap_or(Command::Advance);
            game.apply(&format!("cube-single-milk-{step}"), command)
                .unwrap();
        }
        assert!(game.feeding_observation().is_some());
        assert_eq!(
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0,
            ),
            1
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            1
        );
        assert_eq!(game.state.lifecycle_trace.iter().filter(|event| {
            event.boundary.is_none() && matches!(&event.result,
                Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::MilkingStool)
        }).count(), 1);
    }

    #[test]
    fn z_earned_cube_cutter_cannot_be_funded_by_after_field_water_mill() {
        let mut game = cube_cutter_owned_fixture(
            &[CardId::CubeCutter, CardId::WaterMill],
            goods(&[(Good::Wood, 1), (Good::Grain, 1)]),
        );
        let mut used_water = false;
        for step in 0..400 {
            if game.feeding_observation().is_some() {
                break;
            }
            if used_water {
                assert!(
                    game.timing_observation().is_none_or(|timing| {
                        timing
                            .choices
                            .iter()
                            .all(|choice| choice.source_card != CardId::CubeCutter)
                    }),
                    "Water Mill resolves after the field phase, outside Cube Cutter's opportunity"
                );
            }
            let water = game.timing_observation().and_then(|timing| {
                timing
                    .choices
                    .iter()
                    .find(|choice| choice.source_card == CardId::WaterMill)
                    .map(|choice| Command::ChooseEffect {
                        player: timing.player,
                        key: choice.key,
                    })
            });
            if water.is_some() {
                used_water = true;
            }
            let command = water
                .or_else(|| {
                    game.legal_actions()
                        .into_iter()
                        .find(|command| matches!(command, Command::FinishTiming { .. }))
                })
                .unwrap_or(Command::Advance);
            game.apply(&format!("cube-no-water-funding-{step}"), command)
                .unwrap();
        }
        assert!(used_water);
        assert!(game.feeding_observation().is_some());
        assert_eq!(game.state.players[0].inventory[&Good::Wood], 1);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 3);
        assert_eq!(
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0,
            ),
            0
        );
    }
    fn crop_farm(crop: Crop) -> Farm {
        let cell = CellId::new(4, 2).unwrap();
        let (farm, _) = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![cell],
            })
            .unwrap();
        farm.plan(FarmPlan::Sow {
            plantings: vec![Planting {
                site: cell.into(),
                crop,
            }],
        })
        .unwrap()
        .0
    }
    fn manure_fixture(cards: &[CardId]) -> Game {
        let mut game = work_end_fixture(1, 0);
        for player in &mut game.state.players {
            player.inventory.clear();
        }
        game.state.card_table =
            crate::card_table::CardTable::new([cards.to_vec(), vec![], vec![], vec![], vec![]])
                .unwrap();
        let stock = goods(&[(Good::Reed, 1)]);
        for &card in cards {
            let prepared = game
                .state
                .card_table
                .prepare_play_with_conditions(
                    0,
                    card,
                    &stock,
                    cards::CostChoice::Resources,
                    crate::card_table::CardPlayConditions {
                        occupation_food_cost: (cards::metadata(card).kind
                            == cards::CardKind::Occupation)
                            .then_some(0),
                        farm: cards::FarmFacts {
                            total_animals: 2,
                            ..Default::default()
                        },
                        owner_on_fishing: false,
                    },
                    1,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play_with_farm(
                    prepared,
                    event,
                    cards::FarmFacts {
                        total_animals: 2,
                        ..Default::default()
                    },
                    cards::CardPlayTiming::Ordinary,
                )
                .unwrap();
        }
        game
    }
    fn manure_choice(game: &mut Game) -> Command {
        run_until(game, "manure-window", |g| {
            g.timing_observation()
                .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::Manure))
        });
        let timing = game.timing_observation().unwrap();
        let choice = timing
            .choices
            .iter()
            .find(|c| c.source_card == CardId::Manure)
            .unwrap();
        assert_eq!(choice.effect, TimingEffect::ExtraFieldHarvest);
        Command::ChooseEffect {
            player: timing.player,
            key: choice.key,
        }
    }
    fn finish_manure_round(game: &mut Game) {
        for step in 0..150 {
            if game.state.round == 2 {
                return;
            }
            let command = game
                .legal_actions()
                .into_iter()
                .find(|c| matches!(c, Command::FinishTiming { .. }))
                .unwrap_or(Command::Advance);
            game.apply(&format!("manure-finish-{step}"), command)
                .unwrap();
        }
        panic!("extra field harvest did not complete");
    }
    #[test]
    fn i_manure_all_owner_fields_source_receipts_save_retry_and_undo() {
        let mut game = manure_fixture(&[CardId::Manure, CardId::ReedNursery]);
        let vegetable = CellId::new(3, 2).unwrap();
        let reed = CellId::new(3, 1).unwrap();
        let (farm, _) = crop_farm(Crop::Grain)
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![vegetable, reed],
            })
            .unwrap();
        game.state.players[0].farm = farm
            .plan(FarmPlan::Sow {
                plantings: vec![
                    Planting {
                        site: vegetable.into(),
                        crop: Crop::Vegetable,
                    },
                    Planting {
                        site: reed.into(),
                        crop: Crop::Reed,
                    },
                ],
            })
            .unwrap()
            .0;
        game.state.players[1].farm = crop_farm(Crop::Grain);
        let opponent = game.state.players[1].clone();
        let command = manure_choice(&mut game);
        let checkpoint = game.state.clone();
        let transition = game.apply("manure-choose", command.clone()).unwrap();
        let encoded = serde_json::to_string(&game).unwrap();
        let mut restored: Game = serde_json::from_str(&encoded).unwrap();
        assert_eq!(
            restored.apply("manure-choose", command.clone()).unwrap(),
            transition
        );
        assert_eq!(serde_json::to_string(&restored).unwrap(), encoded);
        finish_manure_round(&mut restored);
        assert_eq!(
            restored.state.players[0].farm.crops(),
            goods(&[(Good::Grain, 2), (Good::Vegetable, 1), (Good::Reed, 3)])
        );
        assert_eq!(
            restored.state.players[0].inventory,
            goods(&[(Good::Grain, 1), (Good::Vegetable, 1)])
        );
        assert_eq!(restored.state.players[1].farm, opponent.farm);
        assert_eq!(restored.state.players[1].inventory, opponent.inventory);
        assert!(
            restored
                .state
                .lifecycle_trace
                .iter()
                .any(|event| event.operation.target == "harvest-field"
                    && event.boundary == Some(Boundary::End)
                    && event.actor == Some(0))
        );
        assert!(!restored.state.lifecycle_trace.iter().any(|event| matches!(
            event.operation.target.as_str(),
            "harvest" | "harvest-feeding" | "harvest-breeding"
        ) || event.operation.target
            == "harvest-field"
            && matches!(event.boundary, Some(Boundary::Start | Boundary::During))));
        assert!(restored.apply("manure-again", command).is_err());
        // Undo is tested before progression closes the round's attempt.
        run_until(&mut game, "manure-one-receipt", |g| {
            g.state.players[0].inventory.get(&Good::Grain) == Some(&1)
        });
        game.apply("manure-undo", Command::Undo { player: 0 })
            .unwrap();
        assert_eq!(game.state, checkpoint);
    }
    #[test]
    fn i_manure_gardener_and_lettuce_share_normal_crop_resolution() {
        let mut game = manure_fixture(&[
            CardId::Gardener,
            CardId::Woodcutter,
            CardId::Patron,
            CardId::LettucePatch,
            CardId::Manure,
        ]);
        game.state.players[0].farm = crop_farm(Crop::Vegetable);
        let activation = game
            .state
            .card_table
            .activation(CardId::LettucePatch)
            .unwrap()
            .event_id;
        game.state.players[0]
            .card_crops
            .sow(
                crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        card: CardId::LettucePatch,
                        owner: 0,
                        activation_event_id: activation,
                    },
                },
                0,
                crate::farm::Crop::Vegetable,
                0,
            )
            .unwrap();
        let command = manure_choice(&mut game);
        let phase_checkpoint = game.state.clone();
        game.apply("manure-gardener-choose", command).unwrap();
        run_until(&mut game, "manure-lettuce", |g| {
            g.harvest_observation().is_some()
        });
        let mut conversion_branch = game.clone();
        conversion_branch
            .apply(
                "manure-lettuce-raw-conversion",
                Command::ConvertRaw {
                    player: 0,
                    good: Good::Vegetable,
                    amount: 1,
                },
            )
            .unwrap();
        run_until(&mut conversion_branch, "manure-conversion-complete", |g| {
            g.state.players[0].inventory.get(&Good::Food) == Some(&1)
        });
        conversion_branch
            .apply(
                "manure-lettuce-conversion-undo",
                Command::Undo { player: 0 },
            )
            .unwrap();
        assert!(
            conversion_branch.state == phase_checkpoint,
            "own raw conversion at Lettuce must preserve the whole Manure phase checkpoint"
        );
        let harvest = game.harvest_observation().unwrap();
        game.apply(
            "manure-lettuce-food",
            Command::ChooseHarvest {
                player: 0,
                receipt: harvest.receipt,
                choice: HarvestUse::ConvertToFood4,
            },
        )
        .unwrap();
        run_until(&mut game, "manure-lettuce-received", |game| {
            game.state.players[0].inventory.get(&Good::Food) == Some(&4)
        });
        let completed = game.clone();
        game.apply("manure-lettuce-undo-phase", Command::Undo { player: 0 })
            .unwrap();
        assert!(
            game.state == phase_checkpoint,
            "Lettuce child must preserve the whole Manure decision checkpoint"
        );
        game = completed;
        finish_manure_round(&mut game);
        assert_eq!(game.state.players[0].farm.crops()[&Good::Vegetable], 2);
        assert_eq!(
            game.state.players[0].card_crops.stacks()[&CardId::LettucePatch][&0].count,
            2
        );
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Vegetable, 1), (Good::Food, 4)])
        );
        assert!(game.state.lifecycle_trace.iter().any(|event| matches!(
            event.result,
            Some(LifecycleResult::CropHarvest {
                from: GoodsSource::GeneralStock,
                ..
            })
        )));
    }
    #[test]
    fn i_manure_corn_storehouse_owner_end_reseeds_and_preserves_phase_undo() {
        for corn_owner in [0, 1] {
            let mut game = work_end_fixture(1, 0);
            for player in &mut game.state.players {
                player.inventory.clear();
            }
            let mut hands: [Vec<CardId>; PLAYER_COUNT] = Default::default();
            hands[0].push(CardId::Manure);
            hands[corn_owner].push(CardId::CornStorehouse);
            game.state.card_table = crate::card_table::CardTable::new(hands).unwrap();
            let available = goods(&[(Good::Wood, 2), (Good::Reed, 2)]);
            for (player, card) in [(0, CardId::Manure), (corn_owner, CardId::CornStorehouse)] {
                let cost = if card == CardId::CornStorehouse {
                    cards::CostChoice::ResourceAlternative {
                        goods: available.clone(),
                    }
                } else {
                    cards::CostChoice::Resources
                };
                let prepared = game
                    .state
                    .card_table
                    .prepare_play_with_conditions(
                        player,
                        card,
                        &available,
                        cost,
                        crate::card_table::CardPlayConditions {
                            occupation_food_cost: None,
                            farm: cards::FarmFacts {
                                total_animals: 2,
                                ..Default::default()
                            },
                            owner_on_fishing: false,
                        },
                        1,
                    )
                    .unwrap();
                let event = game.allocate_id().unwrap();
                game.state
                    .card_table
                    .commit_play_with_farm(
                        prepared,
                        event,
                        cards::FarmFacts {
                            total_animals: 2,
                            ..Default::default()
                        },
                        cards::CardPlayTiming::Ordinary,
                    )
                    .unwrap();
            }
            for player in [0, 1] {
                game.state.players[player].farm = crop_farm(Crop::Grain);
                game.state.players[player].farm.harvest_fields();
                game.state.players[player].farm.harvest_fields();
            }
            let opponent = game.state.players[1].clone();
            let command = manure_choice(&mut game);
            let checkpoint = game.state.clone();
            game.apply("manure-corn-phase", command).unwrap();
            if corn_owner == 0 {
                run_until(&mut game, "manure-corn-window", |game| {
                    game.timing_observation().is_some_and(|timing| {
                        timing
                            .choices
                            .iter()
                            .any(|choice| choice.source_card == CardId::CornStorehouse)
                    })
                });
                let timing = game.timing_observation().unwrap();
                assert_eq!(timing.player, 0);
                let key = timing
                    .choices
                    .iter()
                    .find(|choice| choice.source_card == CardId::CornStorehouse)
                    .unwrap()
                    .key;
                game.apply(
                    "manure-corn-sow-choice",
                    Command::ChooseEffect { player: 0, key },
                )
                .unwrap();
                run_until(&mut game, "manure-corn-sow-ready", |game| {
                    game.legal_actions().iter().any(|command| {
                        matches!(
                            command,
                            Command::ChooseFarm {
                                plan: FarmPlan::Sow { .. },
                                ..
                            }
                        )
                    })
                });
                let sow = game.legal_actions().into_iter().find(|command| matches!(command,
                    Command::ChooseFarm { plan: FarmPlan::Sow { plantings }, .. } if plantings.len() == 1)).unwrap();
                game.apply("manure-corn-sow", sow).unwrap();
                run_until(&mut game, "manure-corn-sown", |game| {
                    game.state.players[0].farm.crops().get(&Good::Grain) == Some(&2)
                });
                assert_eq!(
                    game.state.players[0]
                        .inventory
                        .get(&Good::Grain)
                        .copied()
                        .unwrap_or(0),
                    0
                );
                assert_eq!(game.state.players[1].farm, opponent.farm);
                assert_eq!(game.state.players[1].inventory, opponent.inventory);
                game.apply("manure-corn-undo-phase", Command::Undo { player: 0 })
                    .unwrap();
                assert!(
                    game.state == checkpoint,
                    "same-owner Corn Storehouse sowing belongs to the ongoing Manure phase"
                );
            } else {
                finish_manure_round(&mut game);
                assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
                assert!(game.state.players[0].farm.crops().is_empty());
                assert_eq!(game.state.players[1].farm, opponent.farm);
                assert_eq!(game.state.players[1].inventory, opponent.inventory);
                assert!(
                    !game
                        .state
                        .lifecycle_trace
                        .iter()
                        .any(|event| event.operation.target == "farm-sow")
                );
            }
        }
    }
    #[test]
    fn i_manure_decline_empty_fields_and_source_recheck() {
        let mut game = manure_fixture(&[CardId::Manure]);
        let command = manure_choice(&mut game);
        let mut declined = game.clone();
        let player = declined.timing_observation().unwrap().player;
        declined
            .apply("manure-decline", Command::FinishTiming { player })
            .unwrap();
        finish_manure_round(&mut declined);
        assert!(
            !declined
                .state
                .lifecycle_trace
                .iter()
                .any(|e| e.operation.target == "harvest-field")
        );
        let mut empty = game.clone();
        empty.apply("manure-empty", command.clone()).unwrap();
        finish_manure_round(&mut empty);
        assert!(
            empty
                .state
                .lifecycle_trace
                .iter()
                .any(|e| e.operation.target == "harvest-field"
                    && e.boundary == Some(Boundary::End)
                    && e.actor == Some(0))
        );
        assert!(empty.state.players[0].inventory.is_empty());
        game.state.card_table =
            crate::card_table::CardTable::new([vec![], vec![], vec![], vec![], vec![]]).unwrap();
        let before = serde_json::to_string(&game).unwrap();
        assert!(game.apply("manure-stale-source", command).is_err());
        assert_eq!(serde_json::to_string(&game).unwrap(), before);
    }
    #[test]
    fn i_harvest_gardener_preserves_vegetables_but_harvests_grain() {
        let card = CardId::try_from(101226).unwrap();
        let mut game = harvest_card_fixture(card);
        let cell = CellId::new(3, 2).unwrap();
        let (farm, _) = crop_farm(Crop::Vegetable)
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![cell],
            })
            .unwrap();
        game.state.players[0].farm = farm
            .plan(FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                }],
            })
            .unwrap()
            .0;
        game.state.players[1].farm = crop_farm(Crop::Grain);
        run_until(&mut game, "gardener", |g| g.feeding_observation().is_some());
        assert_eq!(game.state.players[0].farm.crops()[&Good::Vegetable], 2);
        assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 1);
        assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 2);
        assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
        assert_eq!(game.state.players[1].farm.crops()[&Good::Grain], 2);
        assert_eq!(game.state.players[1].inventory[&Good::Grain], 1);
    }
    #[test]
    fn delta_free_range_chickens_scores_only_food_remaining_in_card_stock() {
        let card = CardId::FreeRangeChickens;
        let mut game = Game::new(0, 0).unwrap();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        let grain_farm = crop_farm(Crop::Grain);
        game.state.players[0].farm = grain_farm.clone();
        let conditions = game.card_play_conditions(0, None);
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &goods(&[(Good::Wood, 1), (Good::Food, 1)]),
                CostChoice::Resources,
                conditions,
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play_with_farm(
                prepared,
                activation,
                conditions.farm,
                cards::CardPlayTiming::Ordinary,
            )
            .unwrap();
        game.state.players[0].inventory.clear();

        let source = game.stored_good_source(0, card).unwrap();
        for round in 2..=9 {
            game.state.round = round;
            game.state.phase = Phase::RoundStart;
            game.state.players[0].farm = if round == 4 {
                Farm::new()
            } else {
                grain_farm.clone()
            };
            let operation = game.operation("round", None).unwrap();
            game.state.round_context.round_id = operation.event_id;
            Game::queue_boundary(
                &mut game.state.lifecycle,
                Phase::RoundStart,
                round,
                &operation,
                Boundary::Start,
            );
            game.apply(&format!("chickens-round-{round}"), Command::Advance)
                .unwrap();

            let timing = game.timing_observation();
            assert_eq!(timing.is_some(), round != 4);
            if let Some(timing) = timing {
                let [choice] = timing.choices.as_slice() else {
                    panic!("expected one supply deposit");
                };
                assert_eq!(choice.source_card, card);
                game.apply(
                    &format!("chickens-deposit-{round}"),
                    Command::ChooseEffect {
                        player: 0,
                        key: choice.key,
                    },
                )
                .unwrap();
                run_until(&mut game, &format!("chickens-store-{round}"), |g| {
                    g.state.lifecycle.is_empty()
                });
            }
            let stock = u32::from(round - 1) - u32::from(round >= 4);
            assert_eq!(game.stored_good_remaining(source, Good::Food), stock);
            assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
            assert_eq!(
                game.calculate_outcome().scores[0].cards,
                i64::from((stock / 3).min(2))
            );
        }

        assert_eq!(game.auction_available_food(0), 7);
        game.apply(
            "chickens-withdraw",
            Command::UseStoredGood {
                player: 0,
                source,
                action: crate::stored_goods::StoredGoodAction::Withdraw { amount: 2 },
            },
        )
        .unwrap();
        run_until(&mut game, "chickens-receive", |g| {
            g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].inventory[&Good::Food], 2);
        assert_eq!(game.stored_good_remaining(source, Good::Food), 5);
        assert_eq!(game.calculate_outcome().scores[0].cards, 1);
    }

    #[test]
    fn delta_farm_school_counts_its_own_harvest_and_grants_a_paid_occupation() {
        fn planted(crops: &[Crop]) -> Farm {
            let cells: Vec<_> = (0..crops.len())
                .map(|i| CellId::new(2 + i as u8, 0).unwrap())
                .collect();
            let (farm, _) = Farm::new()
                .plan(FarmPlan::Plow {
                    cells: cells.clone(),
                    source: crate::PlowSource::Ordinary,
                })
                .unwrap();
            farm.plan(FarmPlan::Sow {
                plantings: cells
                    .into_iter()
                    .zip(crops.iter().copied())
                    .map(|(cell, crop)| Planting {
                        site: cell.into(),
                        crop,
                    })
                    .collect(),
            })
            .unwrap()
            .0
        }

        let card = CardId::FarmSchool;
        let occupation = CardId::Fieldsman;
        let owned = [
            CardId::Woodcutter,
            CardId::ClayMixer,
            card,
            CardId::GrainMarket,
        ];
        for (crops, qualifies) in [
            (&[Crop::Grain][..], false),
            (&[Crop::Grain, Crop::Vegetable][..], true),
        ] {
            let mut game = work_end_fixture(4, 0);
            game.state.card_table = crate::card_table::CardTable::new([
                owned.into_iter().chain([occupation]).collect(),
                vec![],
                vec![],
                vec![],
                vec![],
            ])
            .unwrap();
            game.state.players[0].farm = planted(&[Crop::Grain; 3]);
            for played in owned {
                let fee =
                    (cards::metadata(played).kind == cards::CardKind::Occupation).then_some(0);
                let conditions = game.card_play_conditions(0, fee);
                let prepared = game
                    .state
                    .card_table
                    .prepare_play_with_conditions(
                        0,
                        played,
                        &goods(&[(Good::Wood, 1), (Good::Reed, 1)]),
                        cards::CostChoice::Resources,
                        conditions,
                        4,
                    )
                    .unwrap();
                let event = game.allocate_id().unwrap();
                game.state
                    .card_table
                    .commit_play_with_farm(
                        prepared,
                        event,
                        conditions.farm,
                        cards::CardPlayTiming::Ordinary,
                    )
                    .unwrap();
            }
            game.state.players[0].farm = planted(crops);
            game.state.players[0].inventory = goods(&[(Good::Food, 2), (Good::Grain, 2)]);
            game.state.players[1].farm = planted(&[Crop::Grain, Crop::Vegetable]);

            run_until(&mut game, "farm-school-field", |g| {
                g.timing_observation().is_some() || g.feeding_observation().is_some()
            });
            let timing = game.timing_observation().unwrap();
            assert_eq!(timing.operation.target, "harvest-field");
            assert_eq!(timing.boundary, Boundary::End);
            assert!(
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::GrainMarket)
            );
            let school = timing
                .choices
                .iter()
                .find(|choice| choice.source_card == card);
            assert_eq!(school.is_some(), qualifies);
            let Some(school) = school else {
                continue;
            };
            assert_eq!(
                school.effect,
                TimingEffect::GrantAction {
                    action: cards::GrantedAction::PlayCard {
                        occupation_food_cost: 2,
                        allow_occupation: true,
                        allow_minor: false,
                    },
                }
            );

            game.apply(
                "farm-school-grant",
                Command::ChooseEffect {
                    player: 0,
                    key: school.key,
                },
            )
            .unwrap();
            let play = Command::ChooseCard {
                player: 0,
                card: occupation,
                cost: CostChoice::Resources,
            };
            assert!(game.legal_actions().contains(&play));
            game.apply("farm-school-play", play).unwrap();
            run_until(&mut game, "farm-school-commit", |game| {
                game.state
                    .card_table
                    .owned(0)
                    .unwrap()
                    .contains(&occupation)
            });
            assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
            assert_eq!(game.state.players[0].inventory[&Good::Grain], 3);
            assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 1);
        }
    }

    #[test]
    fn i_harvest_helper_offers_only_remaining_opponent_grain_fields() {
        let card = CardId::try_from(101223).unwrap();
        let mut game = harvest_card_fixture(card);
        game.state.players[0].farm = crop_farm(Crop::Grain);
        game.state.players[1].farm = crop_farm(Crop::Grain);
        game.state.players[2].farm = crop_farm(Crop::Vegetable);
        run_until(&mut game, "helper", |g| {
            g.timing_observation()
                .is_some_and(|t| t.choices.iter().any(|c| c.source_card == card))
        });
        assert_eq!(game.state.players[1].farm.crops()[&Good::Grain], 2);
        assert_eq!(
            game.timing_observation().unwrap().operation.target,
            "harvest-feeding"
        );
    }
    #[test]
    fn i_harvest_helper_undo_starts_at_feeding_with_any_prior_checkpoint_owner() {
        for previous in [None, Some(0), Some(4)] {
            let mut game = harvest_card_fixture(CardId::HarvestHelper);
            game.state.players[1].farm = crop_farm(Crop::Grain);
            if let Some(actor) = previous {
                game.begin_attempt(actor);
            }
            run_until(&mut game, "helper-boundary", |g| {
                g.timing_observation().is_some_and(|t| {
                    t.choices
                        .iter()
                        .any(|c| c.source_card == CardId::HarvestHelper)
                })
            });
            let before = game.state.clone();
            let command = game
                .legal_actions()
                .into_iter()
                .find(|c| {
                    matches!(
                        c,
                        Command::ChooseEffectOption {
                            option: EffectOption::HarvestOtherGrainField { .. },
                            ..
                        }
                    )
                })
                .unwrap();
            game.apply("helper-fresh-attempt", command).unwrap();
            run_until(&mut game, "helper-payout", |g| {
                g.state.players[1].inventory.get(&Good::Food) == Some(&2)
            });
            game.apply("helper-boundary-undo", Command::Undo { player: 0 })
                .unwrap();
            assert_eq!(
                game.state, before,
                "previous checkpoint owner: {previous:?}"
            );
        }
    }

    #[test]
    fn i_harvest_helper_transfer_save_retry_undo_and_existing_raw_conversion() {
        let mut game = harvest_card_fixture(CardId::HarvestHelper);
        game.state.players[0].farm = crop_farm(Crop::Grain);
        game.state.players[1].farm = crop_farm(Crop::Grain);
        game.state.players[2].farm = crop_farm(Crop::Vegetable);
        run_until(&mut game, "helper-choice", |g| {
            g.timing_observation().is_some_and(|t| {
                t.choices
                    .iter()
                    .any(|c| c.source_card == CardId::HarvestHelper)
            })
        });
        let timing = game.timing_observation().unwrap();
        let choice = timing
            .choices
            .iter()
            .find(|c| c.source_card == CardId::HarvestHelper)
            .unwrap();
        let TimingEffect::HarvestOtherGrainField { fields } = &choice.effect else {
            panic!("field options")
        };
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].0, 1);
        let (source_player, source) = fields[0];
        let command = Command::ChooseEffectOption {
            player: 0,
            key: choice.key,
            option: EffectOption::HarvestOtherGrainField {
                player: source_player,
                source,
            },
        };
        let own_source = game.harvest_sources(0)[0];
        let before = serde_json::to_string(&game).unwrap();
        assert!(
            game.apply(
                "helper-own-reject",
                Command::ChooseEffectOption {
                    player: 0,
                    key: choice.key,
                    option: EffectOption::HarvestOtherGrainField {
                        player: 0,
                        source: own_source
                    }
                }
            )
            .is_err()
        );
        assert_eq!(serde_json::to_string(&game).unwrap(), before);
        let before_state = game.state.clone();
        let raw_record = serde_json::json!({
            "type": "choose_effect_option", "player": 0,
            "effect": { "kind": "ability", "source_card": "101223", "ability_index": 0 },
            "option": match &command { Command::ChooseEffectOption { option, .. } => serde_json::to_value(option).unwrap(), _ => unreachable!() },
        });
        assert!(serde_json::from_value::<RecordDecision>(raw_record).is_err());
        let public = serde_json::to_string(&game.record_decision(&command).unwrap()).unwrap();
        assert!(
            !public.contains("stack"),
            "public field selection contains runtime IDs: {public}"
        );
        let transition = game.apply("helper-choose", command.clone()).unwrap();
        let encoded = serde_json::to_string(&game).unwrap();
        let mut restored: Game = serde_json::from_str(&encoded).unwrap();
        assert_eq!(
            restored.apply("helper-choose", command.clone()).unwrap(),
            transition
        );
        assert_eq!(serde_json::to_string(&restored).unwrap(), encoded);
        run_until(&mut restored, "helper-receipts", |g| {
            g.state.players[1].inventory.get(&Good::Food) == Some(&2)
        });
        assert_eq!(restored.state.players[0].inventory[&Good::Grain], 2);
        assert_eq!(restored.state.players[1].inventory[&Good::Grain], 1);
        assert_eq!(restored.state.players[1].farm.crops()[&Good::Grain], 1);
        assert!(restored.apply("helper-repeat-reject", command).is_err());
        assert!(restored.state.lifecycle_trace.iter().any(|e| e.actor == Some(0) && matches!(e.result,
            Some(LifecycleResult::FieldReceipt { from: GoodsSource::CropField { player: 1, source: actual }, .. }) if actual == source)));
        let completed = restored.clone();
        restored
            .apply("helper-undo", Command::Undo { player: 0 })
            .unwrap();
        assert_eq!(restored.state, before_state);
        let mut restored = completed;
        for index in 0..30 {
            if restored.feeding_observation().is_some() {
                break;
            }
            let command = restored
                .legal_actions()
                .into_iter()
                .find(|c| matches!(c, Command::FinishTiming { .. }))
                .unwrap_or(Command::Advance);
            restored
                .apply(&format!("helper-feed-{index}"), command)
                .unwrap();
        }
        assert!(restored.feeding_observation().is_some());
        assert!(restored.legal_actions().contains(&Command::ConvertRaw {
            player: 0,
            good: Good::Grain,
            amount: 2
        }));
        restored
            .apply(
                "helper-raw",
                Command::ConvertRaw {
                    player: 0,
                    good: Good::Grain,
                    amount: 2,
                },
            )
            .unwrap();
        run_until(&mut restored, "helper-raw-body", |g| {
            !g.state.players[0].inventory.contains_key(&Good::Grain)
        });
        assert_eq!(restored.state.players[0].inventory.get(&Good::Grain), None);
        assert_eq!(restored.state.players[0].inventory[&Good::Food], 2);
    }
    #[test]
    fn i_harvest_helper_empty_vegetable_stock_and_stale_targets_do_not_apply() {
        let mut game = harvest_card_fixture(CardId::HarvestHelper);
        game.state.players[0].farm = crop_farm(Crop::Grain);
        game.state.players[1].farm = crop_farm(Crop::Vegetable);
        game.state.players[2].inventory = goods(&[(Good::Grain, 5)]);
        run_until(&mut game, "no-helper", |g| {
            g.feeding_observation().is_some()
        });
        assert_eq!(game.state.players[2].inventory[&Good::Grain], 5);
        assert!(!game.state.lifecycle_trace.iter().any(|e| matches!(&e.result,
            Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::HarvestHelper)));
        let mut game = harvest_card_fixture(CardId::HarvestHelper);
        game.state.players[1].farm = crop_farm(Crop::Grain);
        run_until(&mut game, "stale-helper", |g| {
            g.timing_observation().is_some_and(|t| {
                t.choices
                    .iter()
                    .any(|c| c.source_card == CardId::HarvestHelper)
            })
        });
        let key = game.timing_observation().unwrap().choices[0].key;
        let source = game.harvest_sources(1)[0];
        let CropStackRef::Farm { stack, .. } = source else {
            panic!("farm grain")
        };
        game.state.players[1].farm.harvest_stack(stack).unwrap();
        game.state.players[1].farm.harvest_stack(stack).unwrap();
        let before = serde_json::to_string(&game).unwrap();
        assert!(
            game.apply(
                "helper-stale",
                Command::ChooseEffectOption {
                    player: 0,
                    key,
                    option: EffectOption::HarvestOtherGrainField { player: 1, source }
                }
            )
            .is_err()
        );
        assert_eq!(serde_json::to_string(&game).unwrap(), before);
    }
    #[test]
    fn i_harvest_gardener_card_fields_and_lettuce_conversion_preserve_stacks() {
        for lettuce in [false, true] {
            let card = if lettuce {
                CardId::LettucePatch
            } else {
                CardId::Beanfield
            };
            let mut game = work_end_fixture(4, 0);
            for player in &mut game.state.players {
                player.inventory.clear();
            }
            game.state.card_table = crate::card_table::CardTable::new([
                vec![CardId::Gardener, CardId::Woodcutter, CardId::Patron, card],
                vec![],
                vec![],
                vec![],
                vec![],
            ])
            .unwrap();
            for card in [CardId::Gardener, CardId::Woodcutter, CardId::Patron, card] {
                let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
                let prepared = game
                    .state
                    .card_table
                    .prepare_play(
                        0,
                        card,
                        &game.state.players[0].inventory,
                        cards::CostChoice::Resources,
                        fee,
                        4,
                    )
                    .unwrap();
                let event = game.allocate_id().unwrap();
                game.state.card_table.commit_play(prepared, event).unwrap();
            }
            let activation = game.state.card_table.activation(card).unwrap().event_id;
            game.state.players[0]
                .card_crops
                .sow(
                    RuleSource::Physical {
                        source: crate::occupation_sources::PhysicalRuleSource {
                            card,
                            owner: 0,
                            activation_event_id: activation,
                        },
                    },
                    0,
                    Crop::Vegetable,
                    0,
                )
                .unwrap();
            if lettuce {
                run_until(&mut game, "gardener-lettuce", |g| {
                    g.harvest_observation().is_some()
                });
                let harvest = game.harvest_observation().unwrap();
                game.apply(
                    "gardener-lettuce-four",
                    Command::ChooseHarvest {
                        player: 0,
                        receipt: harvest.receipt,
                        choice: HarvestUse::ConvertToFood4,
                    },
                )
                .unwrap();
            }
            run_until(&mut game, "gardener-card-feed", |g| {
                g.feeding_observation().is_some()
            });
            assert_eq!(
                game.state.players[0].card_crops.stacks()[&card][&0].count,
                2
            );
            assert_eq!(
                game.state.players[0].inventory
                    [&if lettuce { Good::Food } else { Good::Vegetable }],
                if lettuce { 4 } else { 1 }
            );
            assert!(game.state.lifecycle_trace.iter().any(|e| matches!(&e.result,
                Some(LifecycleResult::CropHarvest { from: GoodsSource::GeneralStock, before_card_crops, after_card_crops, .. }) if before_card_crops == after_card_crops)));
        }
    }
    fn layabout_fixture(extra: &[CardId]) -> Game {
        let mut game = work_end_fixture(4, 0);
        for p in &mut game.state.players {
            p.inventory = goods(&[
                (Good::Wood, 20),
                (Good::Clay, 20),
                (Good::Reed, 20),
                (Good::Stone, 20),
                (Good::Grain, 20),
            ]);
        }
        let mut cards = vec![CardId::Layabout];
        cards.extend(extra);
        game.state.card_table =
            crate::card_table::CardTable::new([cards.clone(), vec![], vec![], vec![], vec![]])
                .unwrap();
        for card in cards {
            let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
            let choice = if card == CardId::PicnicOnGrass {
                cards::CostChoice::ResourceAlternative {
                    goods: goods(&[(Good::Grain, 2)]),
                }
            } else {
                cards::CostChoice::Resources
            };
            let ready = game
                .state
                .card_table
                .prepare_play(0, card, &game.state.players[0].inventory, choice, fee, 4)
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(ready, event).unwrap();
        }
        for p in &mut game.state.players {
            p.inventory.clear();
        }
        let cell = CellId::new(4, 2).unwrap();
        let (farm, _) = Farm::new()
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell],
            })
            .unwrap();
        game.state.players[0].farm = farm
            .plan(FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                }],
            })
            .unwrap()
            .0;
        game
    }
    #[test]
    fn military_leader_sits_out_the_last_two_rounds_and_harvests() {
        let card = CardId::MilitaryLeader;
        let mut game = work_end_fixture(12, 0);
        game.state.card_table = crate::card_table::CardTable::new([
            vec![card, CardId::HiredHelpers],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        let stock = goods(&[(Good::Food, 1)]);
        let prepare = |table: &crate::card_table::CardTable, card, round| {
            table.prepare_play(
                0,
                card,
                &stock,
                cards::CostChoice::Resources,
                (card == CardId::MilitaryLeader).then_some(0),
                round,
            )
        };
        assert!(prepare(&game.state.card_table, card, 13).is_err());
        for source in [card, CardId::HiredHelpers] {
            let plan = prepare(&game.state.card_table, source, 12).unwrap();
            let activation = game.allocate_id().unwrap();
            game.state.card_table.commit_play(plan, activation).unwrap();
        }
        game.state.players[0].inventory = stock;
        game.state.players[0].workers.fill(None);
        assert!(
            game.person_availability(0, WorkerRef::Family { index: 0 })
                .unwrap()
                .is_available()
        );
        for round in [13, 14] {
            game.state.round = round;
            assert!(
                matches!(game.person_availability(0, WorkerRef::Family { index: 0 }).unwrap(),
                crate::worker_availability::WorkerAvailability::CardRestricted { source } if source.card == card)
            );
            assert!(!game.guest_turn_deadline_open(0));
            game.plan_round_finish().unwrap();
            let harvest = game.state.round_context.harvest_id.unwrap();
            assert!(game.state.round_context.harvest_skips.iter().any(|fact| {
                fact.player == 0 && fact.source_card == card && fact.harvest_event_id == harvest
            }));
            assert!(!game.state.lifecycle.iter().any(|step| matches!(
                step.effect,
                LifecycleEffect::HarvestCrop { player: 0, .. }
                    | LifecycleEffect::AwaitFeed { player: 0 }
                    | LifecycleEffect::AwaitBreeding { player: 0, .. }
            )));
        }
        assert_eq!(game.calculate_outcome().scores[0].cards, 13);
        assert_eq!(cards::card(card).unwrap().printed_points, 0);
    }

    #[test]
    fn fl_trappist_beer_uses_major_opportunity_and_skips_only_its_three_harvest_phases() {
        let card = CardId::TrappistBeer;
        let mut game = Game::new(7, 0).unwrap();
        game.state.card_table =
            crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                .unwrap();
        assert!(
            game.card_choices_for_card_at(0, "starting_player", card)
                .is_empty()
        );
        assert!(
            !game
                .card_choices_for_card_at(0, "major_or_minor", card)
                .is_empty()
        );
        assert!(
            !game
                .granted_card_choices(
                    0,
                    &cards::GrantedAction::PlayMajorImprovement { major_food_cost: 0 }
                )
                .is_empty()
        );
        game.state.round = 4;
        let ready = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                None,
                4,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(ready, activation)
            .unwrap();
        game.state.players[0].inventory.insert(Good::Grain, 1);

        let cell = CellId::new(4, 2).unwrap();
        let farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell],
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
        game.state.players[0].farm = farm.clone();
        game.state.players[1].farm = farm;
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        game.plan_round_finish().unwrap();
        run_until(&mut game, "trappist-start", |g| {
            g.timing_observation().is_some()
        });
        let offer = game.timing_observation().unwrap().choices[0].clone();
        assert_eq!(offer.source_card, card);
        game.apply(
            "trappist-skip",
            Command::ChooseEffect {
                player: 0,
                key: offer.key,
            },
        )
        .unwrap();
        let harvest_id = game.state.round_context.harvest_id.unwrap();
        run_until(&mut game, "trappist-accepted", |g| {
            g.harvest_phases_skipped(0, harvest_id)
        });
        assert!(!game.state.lifecycle.iter().any(|step| matches!(
            step.effect,
            LifecycleEffect::HarvestCrop { player: 0, .. }
                | LifecycleEffect::AwaitFeed { player: 0 }
                | LifecycleEffect::AwaitBreeding { player: 0, .. }
        )));
        run_until(&mut game, "trappist-feeding", |g| {
            g.feeding_observation().is_some()
        });
        assert_eq!(game.feeding_observation().unwrap().player, 1);
        assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 3);
        assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
        assert_eq!(game.state.players[1].farm.crops()[&Good::Grain], 2);
        assert_eq!(game.state.players[1].inventory[&Good::Grain], 1);
    }

    #[test]
    fn i_layabout_freezes_only_the_next_full_harvest_and_skips_own_operations() {
        let mut game = layabout_fixture(&[CardId::PipeSmoker, CardId::PicnicOnGrass]);
        let activation = game
            .state
            .card_table
            .activation(CardId::Layabout)
            .unwrap()
            .event_id;
        game.state.round = 3;
        game.plan_round_finish().unwrap();
        assert_eq!(
            game.source_uses(AbilityUseKey::Physical {
                activation_event_id: activation
            }),
            0
        );
        assert!(game.state.round_context.harvest_skips.is_empty());
        game.state.round = 4;
        game.plan_round_finish().unwrap();
        assert_eq!(
            game.source_uses(AbilityUseKey::Physical {
                activation_event_id: activation
            }),
            1
        );
        let harvest = game.state.round_context.harvest_id.unwrap();
        assert_eq!(
            game.state.round_context.harvest_skips,
            vec![HarvestSkipFact {
                player: 0,
                source_card: CardId::Layabout,
                activation_event_id: activation,
                harvest_event_id: harvest
            }]
        );
        assert!(!game.state.lifecycle.iter().any(|step| matches!(
            step.effect,
            LifecycleEffect::HarvestCrop { player: 0, .. }
                | LifecycleEffect::AwaitFeed { player: 0 }
                | LifecycleEffect::AwaitBreeding { player: 0, .. }
        )));
        run_until(&mut game, "lay-full-start", |g| {
            g.feeding_observation().is_some()
        });
        assert_eq!(game.feeding_observation().unwrap().player, 1);
        assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 3);
        assert!(game.state.players[0].inventory.is_empty());
        let saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        assert_eq!(saved, game);
        let partial = OperationRef {
            event_id: game.allocate_id().unwrap(),
            parent_event_id: Some(game.state.round_context.round_id),
            target: "harvest-field".into(),
        };
        assert!(game.harvest_participates(0, &partial));
        assert_eq!(
            game.source_uses(AbilityUseKey::Physical {
                activation_event_id: activation
            }),
            1
        );
        game.state.round = 7;
        game.plan_round_finish().unwrap();
        assert!(
            game.state
                .lifecycle
                .iter()
                .any(|step| matches!(step.effect, LifecycleEffect::HarvestCrop { player: 0, .. }))
        );
        assert!(
            game.state
                .lifecycle
                .iter()
                .any(|step| matches!(step.effect, LifecycleEffect::AwaitFeed { player: 0 }))
        );
        assert!(game.state.lifecycle.iter().any(|step| matches!(
            step.effect,
            LifecycleEffect::AwaitBreeding { player: 0, .. }
        )));
        assert_eq!(
            game.source_uses(AbilityUseKey::Physical {
                activation_event_id: activation
            }),
            1
        );
    }
    #[test]
    fn i_layabout_keeps_shared_water_for_other_users_and_blocks_own_use() {
        let mut game = layabout_fixture(&[CardId::WaterMill]);
        game.state.players[0].inventory = goods(&[(Good::Grain, 1)]);
        game.state.players[1].inventory = goods(&[(Good::Grain, 1)]);
        game.plan_round_finish().unwrap();
        run_until(&mut game, "lay-water", |g| g.timing_observation().is_some());
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.player, 1);
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::WaterMill)
        );
        assert!(
            !game
                .state
                .card_table
                .owned(1)
                .unwrap()
                .contains(&CardId::WaterMill)
        );
        let key = timing.choices[0].key;
        assert_eq!(
            key,
            BoundaryKey::SharedConversion {
                instance_id: game
                    .state
                    .card_table
                    .activation(CardId::WaterMill)
                    .unwrap()
                    .event_id,
                player: 1
            }
        );
        game.apply("lay-other-water", Command::ChooseEffect { player: 1, key })
            .unwrap();
        run_until(&mut game, "lay-water-settle", |g| {
            g.feeding_observation().is_some()
        });
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Grain, 1), (Good::Food, 1)])
        );
        assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 2)]));
        assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 3);
        assert_eq!(game.feeding_observation().unwrap().player, 1);
    }

    #[test]
    fn i_layabout_still_receives_slaughterman_and_slaughterhouse_food() {
        let mut game = layabout_fixture(&[
            CardId::PipeSmoker,
            CardId::Slaughterman,
            CardId::Slaughterhouse,
        ]);
        game.state.players[1].inventory = goods(&[(Good::Clay, 4)]);
        let ready = game
            .state
            .card_table
            .prepare_play(
                1,
                CardId::CookingHearth4,
                &game.state.players[1].inventory,
                cards::CostChoice::Resources,
                None,
                4,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(ready, event).unwrap();
        game.state.players[1].inventory = goods(&[(Good::Sheep, 2)]);
        game.plan_round_finish().unwrap();
        run_until(&mut game, "lay-slaughter-feed", |g| {
            g.feeding_observation().is_some()
        });
        assert_eq!(game.feeding_observation().unwrap().player, 1);
        game.apply(
            "lay-other-cook",
            Command::ConvertCard {
                player: 1,
                card: CardId::CookingHearth4,
                recipe_index: 1,
                units: 2,
            },
        )
        .unwrap();
        run_until(&mut game, "lay-slaughter-window", |g| {
            g.timing_observation().is_some()
        });
        for (i, card) in [CardId::Slaughterman, CardId::Slaughterhouse]
            .into_iter()
            .enumerate()
        {
            let timing = game.timing_observation().unwrap();
            assert_eq!(timing.player, 0);
            assert_eq!(timing.operation.target, "goods-convert");
            let key = timing
                .choices
                .iter()
                .find(|c| c.source_card == card)
                .unwrap()
                .key;
            game.apply(
                &format!("lay-slaughter-{i}"),
                Command::ChooseEffect { player: 0, key },
            )
            .unwrap();
            run_until(&mut game, &format!("lay-slaughter-receive-{i}"), |g| {
                if i == 0 {
                    g.timing_observation().is_some()
                } else {
                    g.state.players[0].inventory.get(&Good::Food) == Some(&2)
                }
            });
        }
        assert_eq!(game.state.players[0].inventory[&Good::Food], 2);
    }

    #[test]
    fn i_layabout_focused_foreign_slaughter_receipt_blocks_own_harvest_conversions() {
        let mut game = layabout_fixture(&[
            CardId::Slaughterman,
            CardId::Potter,
            CardId::HandMill,
            CardId::PotteryMaker,
        ]);
        game.state.players[0].inventory =
            goods(&[(Good::Clay, 2), (Good::Grain, 2), (Good::Vegetable, 1)]);
        game.state.players[1].inventory = goods(&[(Good::Clay, 4)]);
        let ready = game
            .state
            .card_table
            .prepare_play(
                1,
                CardId::CookingHearth4,
                &game.state.players[1].inventory,
                cards::CostChoice::Resources,
                None,
                4,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(ready, activation)
            .unwrap();
        game.state.players[1].inventory = goods(&[(Good::Sheep, 2)]);
        game.plan_round_finish().unwrap();
        run_until(&mut game, "lay-conversion-feed", |game| {
            game.feeding_observation().is_some()
        });
        assert_eq!(game.feeding_observation().unwrap().player, 1);
        game.apply(
            "lay-conversion-other-cook",
            Command::ConvertCard {
                player: 1,
                card: CardId::CookingHearth4,
                recipe_index: 1,
                units: 2,
            },
        )
        .unwrap();
        run_until(&mut game, "lay-conversion-slaughter", |game| {
            game.timing_observation().is_some()
        });
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.player, 0);
        assert_eq!(timing.operation.target, "goods-convert");
        let key = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::Slaughterman)
            .unwrap()
            .key;

        let game_conversion = Command::ConvertCard {
            player: 0,
            card: CardId::PotteryMaker,
            recipe_index: 0,
            units: 1,
        };
        assert!(game.legal_actions().contains(&game_conversion));
        game.clone()
            .apply("lay-game-conversion", game_conversion)
            .unwrap();
        game.clone()
            .apply(
                "lay-game-batch",
                Command::ConvertCardBatch {
                    player: 0,
                    selections: vec![CardConversionSelection {
                        card: CardId::PotteryMaker,
                        recipe_index: 0,
                        units: 1,
                    }],
                },
            )
            .unwrap();

        let mut forbidden = Vec::new();
        for (card, target) in [
            (CardId::Potter, cards::Target::Harvest),
            (CardId::HandMill, cards::Target::HarvestFeeding),
        ] {
            assert_eq!(
                cards::card(card).unwrap().conversions[0].trigger.target,
                target
            );
            for command in [
                Command::ConvertCard {
                    player: 0,
                    card,
                    recipe_index: 0,
                    units: 1,
                },
                Command::ConvertCardBatch {
                    player: 0,
                    selections: vec![CardConversionSelection {
                        card,
                        recipe_index: 0,
                        units: 1,
                    }],
                },
            ] {
                let offered = game.legal_actions().contains(&command);
                let mut attempted = game.clone();
                let accepted = attempted
                    .apply("lay-forbidden-conversion", command.clone())
                    .is_ok();
                if offered || accepted {
                    forbidden.push(format!(
                        "{target:?} {command:?}: offered={offered}, accepted={accepted}"
                    ));
                } else {
                    assert!(
                        attempted == game,
                        "rejected skipped-harvest conversion is atomic"
                    );
                }
            }
        }
        game.apply(
            "lay-conversion-slaughter-receipt",
            Command::ChooseEffect { player: 0, key },
        )
        .unwrap();
        run_until(&mut game, "lay-conversion-slaughter-food", |game| {
            game.state.players[0].inventory.get(&Good::Food) == Some(&1)
        });
        assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
        assert!(
            forbidden.is_empty(),
            "Layabout forbids own harvest recipes during a permitted foreign receipt: {forbidden:?}"
        );
    }

    #[test]
    fn i_layabout_focused_foreign_water_and_harvest_helper_respect_actual_user() {
        for helper_owner in [0, 1] {
            let mut game = work_end_fixture(4, 0);
            let mut hands: [Vec<CardId>; PLAYER_COUNT] = std::array::from_fn(|_| vec![]);
            hands[0].push(CardId::Layabout);
            hands[1].push(CardId::WaterMill);
            hands[helper_owner].push(CardId::HarvestHelper);
            game.state.card_table = crate::card_table::CardTable::new(hands.clone()).unwrap();
            for (player, hand) in hands.iter().enumerate() {
                game.state.players[player].inventory = goods(&[
                    (Good::Wood, 20),
                    (Good::Clay, 20),
                    (Good::Reed, 20),
                    (Good::Stone, 20),
                ]);
                for &card in hand {
                    let fee =
                        (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
                    let ready = game
                        .state
                        .card_table
                        .prepare_play(
                            player,
                            card,
                            &game.state.players[player].inventory,
                            cards::CostChoice::Resources,
                            fee,
                            4,
                        )
                        .unwrap();
                    let activation = game.allocate_id().unwrap();
                    game.state
                        .card_table
                        .commit_play(ready, activation)
                        .unwrap();
                }
                game.state.players[player].inventory.clear();
            }
            game.state.players[0].inventory = goods(&[(Good::Grain, 1)]);
            game.state.players[1].inventory = goods(&[(Good::Grain, 1)]);
            game.state.players[0].farm = crop_farm(Crop::Grain);
            game.state.players[2].farm = crop_farm(Crop::Grain);
            let activation = game
                .state
                .card_table
                .activation(CardId::Layabout)
                .unwrap()
                .event_id;
            game.plan_round_finish().unwrap();
            run_until(&mut game, "lay-foreign-water", |game| {
                game.timing_observation().is_some()
            });
            assert!(
                game.state
                    .card_table
                    .owned(1)
                    .unwrap()
                    .contains(&CardId::WaterMill)
            );
            for step in 0..100 {
                if let Some(timing) = game.timing_observation() {
                    assert!(timing.choices.iter().filter(|choice| choice.source_card == CardId::WaterMill)
                        .all(|choice| matches!(choice.key, BoundaryKey::SharedConversion { player, .. } if player != 0)),
                        "the skipped owner cannot use another player's Water Mill");
                    if timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::HarvestHelper)
                    {
                        break;
                    }
                    game.apply(
                        &format!("lay-water-decline-{step}"),
                        Command::FinishTiming {
                            player: timing.player,
                        },
                    )
                    .unwrap();
                } else if game.feeding_observation().is_some() {
                    break;
                } else {
                    game.apply(&format!("lay-foreign-boundary-{step}"), Command::Advance)
                        .unwrap();
                }
            }
            assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 3);
            assert_eq!(
                game.source_uses(AbilityUseKey::Physical {
                    activation_event_id: activation
                }),
                1
            );
            if helper_owner == 0 {
                assert!(
                    game.timing_observation().is_none(),
                    "the skipped owner's Harvest Helper is absent"
                );
                assert_eq!(game.feeding_observation().unwrap().player, 1);
                assert_eq!(game.state.players[0].inventory, goods(&[(Good::Grain, 1)]));
            } else {
                let timing = game.timing_observation().unwrap();
                assert_eq!(timing.player, 1);
                let choice = timing
                    .choices
                    .iter()
                    .find(|choice| choice.source_card == CardId::HarvestHelper)
                    .unwrap();
                let TimingEffect::HarvestOtherGrainField { fields } = &choice.effect else {
                    panic!("foreign grain fields");
                };
                let (_, source) = fields
                    .iter()
                    .find(|(player, _)| *player == 0)
                    .copied()
                    .unwrap();
                let grain = game.state.players[1]
                    .inventory
                    .get(&Good::Grain)
                    .copied()
                    .unwrap_or(0);
                game.apply(
                    "lay-foreign-helper",
                    Command::ChooseEffectOption {
                        player: 1,
                        key: choice.key,
                        option: EffectOption::HarvestOtherGrainField { player: 0, source },
                    },
                )
                .unwrap();
                run_until(&mut game, "lay-foreign-helper-food", |game| {
                    game.state.players[0].inventory.get(&Good::Food) == Some(&2)
                });
                assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 2);
                assert_eq!(
                    game.state.players[0].inventory,
                    goods(&[(Good::Grain, 1), (Good::Food, 2)])
                );
                assert_eq!(game.state.players[1].inventory[&Good::Grain], grain + 1);
                assert_eq!(
                    game.source_uses(AbilityUseKey::Physical {
                        activation_event_id: activation
                    }),
                    1
                );
            }
        }
    }

    #[test]
    fn raw_conversion_candidates_include_every_owned_amount() {
        let mut game = Game::new(7, 0).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Grain, 3), (Good::Vegetable, 2)]);
        let candidates = game.raw_conversion_candidates(0);
        for (good, maximum) in [(Good::Grain, 3), (Good::Vegetable, 2)] {
            let amounts: Vec<_> = candidates
                .iter()
                .filter_map(|command| match command {
                    Command::ConvertRaw {
                        good: candidate,
                        amount,
                        ..
                    } if *candidate == good => Some(*amount),
                    _ => None,
                })
                .collect();
            assert_eq!(amounts, (1..=maximum).collect::<Vec<_>>());
        }
    }
    #[test]
    fn every_return_targets_one_worker_and_keeps_original_location() {
        let mut game = work_end_fixture(1, 2);
        run_until(&mut game, "return", |g| {
            g.state.round == 2 && g.state.phase == Phase::Work
        });
        let returns: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|e| e.operation.target == "worker-return" && e.boundary.is_none())
            .collect();
        assert_eq!(returns.len(), 10);
        for (index, event) in returns.iter().enumerate() {
            assert_eq!(event.actor, Some((2 + index / 2) % 5));
            assert_eq!(
                event.subject,
                Some(LifecycleSubject::Worker {
                    worker: WorkerRef::Family { index: index % 2 },
                    from: "forest".into(),
                    to: "home".into()
                })
            );
            assert_eq!(
                event.result,
                Some(LifecycleResult::WorkerReturn {
                    worker: WorkerRef::Family { index: index % 2 },
                    from: "forest".into(),
                    to: "home".into()
                })
            );
        }
    }
    #[test]
    fn harvest_removes_and_receives_one_stack_at_a_time_without_action_take() {
        let mut game = work_end_fixture(4, 0);
        let cells = vec![CellId::new(4, 2).unwrap(), CellId::new(3, 2).unwrap()];
        let (farm, _) = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: cells.clone(),
            })
            .unwrap();
        let (farm, _) = farm
            .plan(FarmPlan::Sow {
                plantings: cells
                    .iter()
                    .map(|&cell| Planting {
                        site: (cell).into(),
                        crop: Crop::Grain,
                    })
                    .collect(),
            })
            .unwrap();
        game.state.players[0].farm = farm;
        run_until(&mut game, "first-harvest", |g| {
            g.state
                .lifecycle_trace
                .iter()
                .any(|e| e.operation.target == "crop-harvest" && e.boundary.is_none())
        });
        assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 5);
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), None);
        assert_eq!(
            game.lifecycle_observation().unwrap().holding,
            goods(&[(Good::Grain, 1)])
        );
        let first = game.state.lifecycle_trace.last().unwrap().clone();
        let Some(LifecycleResult::CropHarvest {
            source,
            before,
            after,
            goods: harvested,
            ..
        }) = &first.result
        else {
            panic!("expected crop evidence")
        };
        assert_eq!(harvested, &goods(&[(Good::Grain, 1)]));
        assert_eq!(before.crops()[&Good::Grain], 6);
        assert_eq!(after.crops()[&Good::Grain], 5);
        run_until(&mut game, "receipt", |g| {
            g.state.players[0].inventory.get(&Good::Grain) == Some(&1)
        });
        assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 5);
        let receive = game.state.lifecycle_trace.last().unwrap();
        assert_eq!(receive.operation.target, "goods-receive");
        assert_eq!(
            receive.result,
            Some(LifecycleResult::FieldReceipt {
                from: GoodsSource::CropField {
                    player: 0,
                    source: *source
                },
                goods: goods(&[(Good::Grain, 1)]),
                source_player: 0,
                source: *source,
                cause_event_id: first.operation.event_id
            })
        );
        run_until(&mut game, "remaining-harvest", |g| {
            g.feeding_observation().is_some()
        });
        assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 4);
        assert_eq!(game.state.players[0].inventory[&Good::Grain], 2);
        assert_eq!(
            game.state
                .lifecycle_trace
                .iter()
                .filter(|e| e.operation.target == "crop-harvest" && e.boundary.is_none())
                .count(),
            2
        );
        assert!(
            !game
                .state
                .lifecycle_trace
                .iter()
                .any(|e| e.operation.target == "goods-take")
        );
        assert_eq!(game.feeding_observation().unwrap().player, 0);
    }
    #[test]
    fn round_start_phase_before_uses_live_room_facts() {
        let mut game = work_end_fixture(1, 0);
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::SmallFarmer],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::SmallFarmer,
                &game.state.players[0].inventory,
                cards::CostChoice::Resources,
                Some(0),
                game.state.round,
            )
            .unwrap();
        let event_id = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, event_id)
            .unwrap();
        let wood_before = game.state.players[0]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0);

        run_until(&mut game, "round-start-before", |game| {
            game.timing_observation().is_some()
        });
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "round-start-phase");
        assert_eq!(timing.boundary, Boundary::Before);
        assert_eq!(timing.choices[0].source_card, CardId::SmallFarmer);
        game.apply(
            "choose-small-farmer",
            Command::ChooseEffect {
                player: 0,
                key: timing.choices[0].key,
            },
        )
        .unwrap();
        run_until(&mut game, "receive-small-farmer", |game| {
            game.state.players[0]
                .inventory
                .get(&Good::Wood)
                .copied()
                .unwrap_or(0)
                > wood_before
        });
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Wood).copied(),
            Some(wood_before + 1)
        );
    }
    #[test]
    fn round_parent_boundaries_precede_round_start_phase_boundaries() {
        let mut game = work_end_fixture(1, 0);
        game.plan_next_round().unwrap();
        let boundaries = game
            .state
            .lifecycle
            .iter()
            .filter_map(|step| {
                step.event
                    .boundary
                    .map(|boundary| (step.event.operation.target.as_str(), boundary))
            })
            .take(4)
            .collect::<Vec<_>>();
        assert_eq!(
            boundaries,
            vec![
                ("round", Boundary::Before),
                ("round", Boundary::Start),
                ("round-start-phase", Boundary::Before),
                ("round-start-phase", Boundary::Start),
            ]
        );
    }
    #[test]
    fn alpha_open_gate_returns_a_housed_sheep_and_keeps_its_earned_point() {
        use crate::farm::{Animal, AnimalPen, AnimalPlacement};

        let mut game = work_end_fixture(4, 0);
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::OpenGate, CardId::Spices, CardId::MadonnaStatue],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [CardId::OpenGate, CardId::Spices] {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &goods(&[(Good::Stone, 1)]),
                    cards::CostChoice::Resources,
                    None,
                    4,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, event).unwrap();
        }
        game.state.players[0].inventory.insert(Good::Sheep, 1);
        game.state.players[0].housing = vec![AnimalPlacement {
            pen: AnimalPen::House {},
            animal: Animal::Sheep,
            count: 1,
        }];

        run_until(&mut game, "open-gate-offer", |game| {
            game.timing_observation().is_some()
        });
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "harvest-feeding");
        assert_eq!(timing.boundary, Boundary::Start);
        let choice = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::OpenGate)
            .unwrap();
        let payment = Command::ChooseEffectOption {
            player: 0,
            key: choice.key,
            option: EffectOption::PayThenReceive {
                cost: goods(&[(Good::Sheep, 1)]),
                goods: Inventory::new(),
            },
        };
        assert!(game.legal_actions().contains(&payment));
        game.apply("open-gate-pay", payment).unwrap();
        run_until(&mut game, "open-gate-housing", |game| {
            game.housing_observation().is_some()
        });
        let housing = game.housing_observation().unwrap();
        assert!(housing.owned.is_empty());
        assert!(housing.recommended.released.is_empty());
        game.apply(
            "open-gate-settle-housing",
            Command::ChooseHousing {
                player: 0,
                plan: housing.recommended,
            },
        )
        .unwrap();
        run_until(&mut game, "open-gate-feed", |game| {
            game.feeding_observation().is_some()
        });
        assert!(game.state.players[0].housing.is_empty());
        assert!(!game.state.players[0].inventory.contains_key(&Good::Sheep));
        assert_eq!(game.calculate_outcome().scores[0].cards, 2);

        let return_gate = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::MadonnaStatue,
                &Inventory::new(),
                cards::CostChoice::ReturnImprovements {
                    cards: vec![CardId::OpenGate, CardId::Spices],
                },
                None,
                5,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(return_gate, event)
            .unwrap();
        assert_eq!(game.calculate_outcome().scores[0].cards, 3);
    }

    #[test]
    fn feeding_during_receipt_resolves_before_that_players_payment() {
        let mut game = work_end_fixture(4, 0);
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::PicnicOnGrass],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Vegetable, 1)]);
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::PicnicOnGrass,
                &game.state.players[0].inventory,
                cards::CostChoice::ResourceAlternative {
                    goods: goods(&[(Good::Vegetable, 1)]),
                },
                None,
                game.state.round,
            )
            .unwrap();
        let event_id = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, event_id)
            .unwrap();
        game.state.players[0].inventory.clear();

        run_until(&mut game, "feeding-during", |game| {
            game.timing_observation().is_some()
        });
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "harvest-feeding");
        assert_eq!(timing.boundary, Boundary::During);
        assert_eq!(timing.player, 0);
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::PicnicOnGrass);

        game.apply(
            "choose-picnic",
            Command::ChooseEffect {
                player: 0,
                key: timing.choices[0].key,
            },
        )
        .unwrap();
        run_until(&mut game, "picnic-receipt", |game| {
            game.feeding_observation()
                .is_some_and(|feeding| feeding.player == 0 && feeding.available_food == 1)
        });
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Food).copied(),
            Some(1)
        );

        game.apply("feed-with-picnic", Command::Feed { player: 0, food: 1 })
            .unwrap();
        run_until(&mut game, "after-picnic-payment", |game| {
            game.feeding_observation()
                .is_some_and(|feeding| feeding.player == 1)
        });
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Food).copied(),
            None
        );
    }
    #[test]
    fn regular_harvest_field_during_lists_and_resolves_each_livestock_card() {
        fn activate(game: &mut Game, card: CardId) {
            let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    cards::CostChoice::Resources,
                    fee,
                    game.state.round,
                )
                .unwrap();
            let event_id = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, event_id)
                .unwrap();
        }

        let mut game = work_end_fixture(4, 0);
        game.state.card_table = crate::card_table::CardTable::new([
            vec![
                CardId::Woodcutter,
                CardId::Patron,
                CardId::MilkingHand,
                CardId::MilkingStool,
                CardId::Loom,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory =
            goods(&[(Good::Wood, 3), (Good::Cattle, 5), (Good::Sheep, 7)]);
        for card in [
            CardId::Woodcutter,
            CardId::Patron,
            CardId::MilkingHand,
            CardId::MilkingStool,
            CardId::Loom,
        ] {
            activate(&mut game, card);
        }

        run_until(&mut game, "harvest-field-during", |game| {
            game.timing_observation().is_some()
        });
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "harvest-field");
        assert_eq!(timing.boundary, Boundary::During);
        assert_eq!(timing.player, 0);
        assert_eq!(
            timing
                .choices
                .iter()
                .map(|choice| choice.source_card)
                .collect::<Vec<_>>(),
            vec![CardId::MilkingStool, CardId::Loom, CardId::MilkingHand]
        );
        assert!(timing.choices.iter().all(|choice| {
            choice.execution == crate::abilities::Execution::Mandatory
                && choice.effect
                    == (TimingEffect::Receive {
                        goods: goods(&[(Good::Food, 3)]),
                    })
        }));
        assert!(
            !game
                .legal_actions()
                .iter()
                .any(|command| matches!(command, Command::FinishTiming { player: 0 }))
        );

        let resumed: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        assert_eq!(
            resumed, game,
            "an open harvest timing window survives a save"
        );

        for (index, source_card) in [CardId::Loom, CardId::MilkingHand, CardId::MilkingStool]
            .into_iter()
            .enumerate()
        {
            let choice = game
                .timing_observation()
                .unwrap()
                .choices
                .iter()
                .find(|choice| choice.source_card == source_card)
                .unwrap()
                .key;
            game.apply(
                &format!("choose-harvest-card-{index}"),
                Command::ChooseEffect {
                    player: 0,
                    key: choice,
                },
            )
            .unwrap();
            run_until(&mut game, "resolve-harvest-card", |game| {
                game.state.players[0]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0)
                    == (index as u32 + 1) * 3
                    && (index == 2 || game.timing_observation().is_some())
            });
        }
        run_until(&mut game, "complete-harvest-timing", |game| {
            game.timing_observation().is_none()
                && game.lifecycle_observation().is_some_and(|next| {
                    next.operation.target == "harvest-field" && next.boundary == Some(Boundary::End)
                })
        });
        assert_eq!(game.state.players[0].inventory[&Good::Food], 9);

        let record = game.record();
        let references = record
            .commands
            .iter()
            .filter_map(|entry| match entry.command {
                RecordDecision::ChooseEffect {
                    effect:
                        EffectReference::Ability {
                            source_card,
                            ability_index: 0,
                        },
                    ..
                } => Some(source_card),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            references,
            vec![CardId::Loom, CardId::MilkingHand, CardId::MilkingStool]
        );
        let roundtrip: GameRecord =
            serde_json::from_str(&serde_json::to_string(&record).unwrap()).unwrap();
        assert_eq!(roundtrip, record);
    }
    #[test]
    fn feeding_order_stably_moves_slaughter_card_owners_to_the_end() {
        let mut game = work_end_fixture(4, 3);
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[1].push(CardId::Slaughterman);
        hands[4].push(CardId::Slaughterhouse);
        game.state.card_table = crate::card_table::CardTable::new(hands).unwrap();
        let prepared = game
            .state
            .card_table
            .prepare_play(
                1,
                CardId::Slaughterman,
                &game.state.players[1].inventory,
                cards::CostChoice::Resources,
                Some(0),
                4,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
        game.state.players[4]
            .inventory
            .extend([(Good::Clay, 2), (Good::Stone, 2)]);
        let prepared = game
            .state
            .card_table
            .prepare_play(
                4,
                CardId::Slaughterhouse,
                &game.state.players[4].inventory,
                cards::CostChoice::Resources,
                None,
                4,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();

        assert_eq!(game.feeding_order(), vec![3, 0, 2, 4, 1]);
        game.plan_round_finish().unwrap();
        let queued = game
            .state
            .lifecycle
            .iter()
            .filter_map(|step| match step.effect {
                LifecycleEffect::AwaitFeed { player } => Some(player),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(queued, vec![3, 0, 2, 4, 1]);
    }
    #[test]
    fn cook_feeding_requirement_keeps_two_mature_members_at_two_food() {
        for (workers, newborns, required) in [
            (2, 0, 4),
            (3, 0, 5),
            (4, 0, 6),
            (5, 0, 7),
            (3, 1, 5),
            (4, 1, 6),
            (5, 2, 7),
            (2, 1, 3),
        ] {
            let mut game = work_end_fixture(4, 0);
            game.state.players[0].workers = vec![Some("forest".into()); workers];
            game.state.players[0].newborns = ((workers - newborns)..workers).collect();
            give_played_card(&mut game, 0, CardId::Cook);
            assert_eq!(
                game.feeding_required(0),
                required,
                "{workers} workers, {newborns} newborns"
            );
            game.state.players[1].workers = vec![Some("forest".into()); 4];
            assert_eq!(game.feeding_required(1), 8, "another player has no Cook");
        }
    }

    #[test]
    fn fl_brakel_hens_grow_only_a_live_stock_and_score_while_it_is_retained() {
        use crate::stored_goods::StoredGoodAction;

        let mut game = work_end_fixture(4, 0);
        let card = CardId::Brakelhuhner;
        game.state.card_table =
            crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
        let play = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                cards::CostChoice::Resources,
                None,
                4,
            )
            .unwrap();
        assert_eq!(play.quote().pay, goods(&[(Good::Food, 2)]));
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(play, event).unwrap();
        game.state.players[0].inventory.clear();
        let source = game.stored_good_source(0, card).unwrap();
        let balance = |game: &Game| game.stored_good_remaining(source, Good::Food);
        let start_harvest = |game: &mut Game, round| {
            game.state.round = round;
            game.state.phase = Phase::Harvest;
            let operation = game.operation("harvest", None).unwrap();
            game.state.round_context.harvest_id = Some(operation.event_id);
            game.enter_timing(crate::rule_actions::TimingContext::round_start(
                operation, round,
            ))
            .unwrap();
        };
        let finish_steps = |game: &mut Game, prefix: &str| {
            for step in 0..20 {
                if game.state.lifecycle.is_empty() {
                    return;
                }
                let command = game.recommend().expect("card ledger operations continue");
                game.apply(&format!("{prefix}-{step}"), command).unwrap();
            }
            panic!("card ledger did not settle");
        };
        assert_eq!(balance(&game), 2);
        for (round, expected) in [(4, 3), (7, 4)] {
            start_harvest(&mut game, round);
            let choice = game
                .timing_observation()
                .unwrap()
                .choices
                .into_iter()
                .find(|choice| choice.source_card == card)
                .unwrap();
            game.apply(
                &format!("brakel-grow-{round}"),
                Command::ChooseEffect {
                    player: 0,
                    key: choice.key,
                },
            )
            .unwrap();
            finish_steps(&mut game, &format!("brakel-grow-body-{round}"));
            assert_eq!(balance(&game), expected);
            assert_eq!(
                game.calculate_outcome().scores[0].cards,
                if expected == 4 { 2 } else { 0 }
            );
        }
        assert!(game.state.players[0].inventory.is_empty());
        game.apply(
            "brakel-withdraw",
            Command::UseStoredGood {
                player: 0,
                source,
                action: StoredGoodAction::Withdraw { amount: 3 },
            },
        )
        .unwrap();
        finish_steps(&mut game, "brakel-withdraw-body");
        assert_eq!(game.state.players[0].inventory[&Good::Food], 3);
        assert_eq!(balance(&game), 1);
        assert_eq!(game.calculate_outcome().scores[0].cards, 0);
        start_harvest(&mut game, 9);
        assert!(game.timing_observation().is_none());
    }

    #[test]
    fn fl_bird_trap_adds_food_and_harvests_one_live_field_in_a_full_harvest() {
        let mut game = work_end_fixture(4, 0);
        let card = CardId::BirdTrap;
        game.state.card_table =
            crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                .unwrap();
        let [grain, vegetable] = [2, 3].map(|x| CellId::new(x, 0).unwrap());
        let (farm, _) = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![grain, vegetable],
            })
            .unwrap();
        game.state.players[0].farm = farm
            .plan(FarmPlan::Sow {
                plantings: vec![
                    Planting {
                        site: grain.into(),
                        crop: Crop::Grain,
                    },
                    Planting {
                        site: vegetable.into(),
                        crop: Crop::Vegetable,
                    },
                ],
            })
            .unwrap()
            .0;
        game.state.players[0].inventory = goods(&[(Good::Wood, 2)]);
        let play = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &game.state.players[0].inventory,
                cards::CostChoice::Resources,
                game.card_play_conditions(0, None),
                4,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        let facts = game.card_farm_facts_for_play(0, card);
        game.state
            .card_table
            .commit_play_with_farm(play, event, facts, cards::CardPlayTiming::Ordinary)
            .unwrap();
        game.state.players[0].inventory.clear();
        run_until(&mut game, "bird-trap-food-window", |game| {
            game.timing_observation().is_some_and(|window| {
                window
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == card)
            })
        });
        let food_window = game.timing_observation().unwrap();
        assert_eq!(food_window.boundary, Boundary::Start);
        let food_key = food_window
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap()
            .key;
        game.apply(
            "bird-trap-food",
            Command::ChooseEffect {
                player: 0,
                key: food_key,
            },
        )
        .unwrap();
        for step in 0..100 {
            if game.timing_observation().is_some_and(|window| {
                window.choices.iter().any(|choice| {
                    choice.source_card == card
                        && matches!(
                            choice.effect,
                            crate::rule_actions::TimingEffect::HarvestOwnField { .. }
                        )
                })
            }) {
                break;
            }
            let command = game.recommend().expect("field harvest continues");
            game.apply(&format!("bird-trap-field-{step}"), command)
                .unwrap();
        }
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Food, 1), (Good::Grain, 1), (Good::Vegetable, 1)])
        );
        let window = game.timing_observation().unwrap();
        let choice = window
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap();
        let crate::rule_actions::TimingEffect::HarvestOwnField { fields } = &choice.effect else {
            unreachable!()
        };
        assert_eq!(fields.len(), 2);
        let field = fields
            .iter()
            .copied()
            .find(|&field| game.crop_good(0, field) == Ok(Good::Vegetable))
            .unwrap();
        let command = Command::ChooseEffectOption {
            player: 0,
            key: choice.key,
            option: crate::rule_actions::EffectOption::HarvestOwnField { source: field },
        };
        assert_eq!(
            game.record_decision(&command)
                .unwrap()
                .unwrap()
                .resolve(&game)
                .unwrap(),
            command
        );
        game.apply("bird-trap-extra", command).unwrap();
        run_until(&mut game, "bird-trap-goods", |game| {
            game.state.players[0].inventory[&Good::Vegetable] == 2
        });
        assert!(
            game.state.players[0]
                .farm
                .field_stacks(vegetable)
                .is_empty()
        );
        assert_eq!(game.state.players[0].farm.field_stacks(grain)[0].count, 2);
    }

    #[test]
    fn fl_meat_supplier_trades_real_cattle_for_one_point_and_food_for_every_player() {
        let mut game = work_end_fixture(4, 0);
        let card = CardId::MeatSupplier;
        game.state.card_table = crate::card_table::CardTable::new([
            vec![card, CardId::Vegetarian],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory.insert(Good::Cattle, 1);
        game.state.players[0].inventory.insert(Good::Sheep, 1);
        for id in [card, CardId::Vegetarian] {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    id,
                    &game.state.players[0].inventory,
                    cards::CostChoice::Resources,
                    Some(0),
                    4,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, event).unwrap();
        }
        let prior_food: [u32; PLAYER_COUNT] = std::array::from_fn(|player| {
            game.state.players[player]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
        });
        run_until(&mut game, "meat-supplier-start", |game| {
            game.timing_observation().is_some_and(|window| {
                window
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == card)
            })
        });
        let window = game.timing_observation().unwrap();
        assert_eq!(
            (&*window.operation.target, window.boundary),
            ("harvest", Boundary::Start)
        );
        let choice = window
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap();
        let cost = goods(&[(Good::Cattle, 1)]);
        assert_eq!(
            choice.effect,
            crate::rule_actions::TimingEffect::PayForPointsWithGoods {
                costs: vec![cost.clone()],
                points: 1,
                other_receipt: Inventory::new(),
            }
        );
        let command = Command::ChooseEffectOption {
            player: 0,
            key: choice.key,
            option: crate::rule_actions::EffectOption::PayThenReceive {
                cost,
                goods: Inventory::new(),
            },
        };
        game.apply("meat-supplier-pay", command).unwrap();
        run_until(&mut game, "meat-supplier-food", |game| {
            game.state.players[PLAYER_COUNT - 1]
                .inventory
                .get(&Good::Food)
                == Some(&(prior_food[PLAYER_COUNT - 1] + 1))
        });
        for (player, prior) in prior_food.into_iter().enumerate() {
            assert_eq!(game.state.players[player].inventory[&Good::Food], prior + 1);
        }
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 1);
        assert!(!game.state.players[0].inventory.contains_key(&Good::Cattle));
        assert_eq!(game.calculate_outcome().scores[0].cards, 1);
    }

    #[test]
    fn fl_fry_cook_adjusts_two_adult_rations_without_changing_newborns() {
        let mut game = work_end_fixture(4, 0);
        give_played_card(&mut game, 0, CardId::FryCook);
        for (adults, newborns, required) in [(2, 0, 2), (3, 1, 6), (4, 1, 9), (5, 0, 11)] {
            game.state.players[0].workers = vec![Some("forest".into()); adults + newborns];
            game.state.players[0].newborns = (adults..adults + newborns).collect();
            assert_eq!(game.feeding_required(0), required);
            let members = game.individual_feeding_requirements(0);
            assert_eq!(
                members[..2]
                    .iter()
                    .map(|member| member.food)
                    .collect::<Vec<_>>(),
                vec![1, 1]
            );
            assert!(members[2..adults].iter().all(|member| member.food == 3));
            assert!(members[adults..].iter().all(|member| member.food == 1));
        }
        assert_eq!(game.feeding_required(1), 4);
    }

    #[test]
    fn fl_fry_cook_allows_individual_clay_and_vegetable_feeding_substitutions() {
        let mut game = work_end_fixture(4, 0);
        game.state.phase = Phase::Feeding;
        game.state.players[0].workers = vec![Some("forest".into()); 3];
        game.state.players[0].inventory =
            goods(&[(Good::Clay, 4), (Good::Grain, 1), (Good::Food, 4)]);
        game.state.players[0].fruitcake_harvest = Some(4);
        game.state.card_table = crate::card_table::CardTable::new(std::array::from_fn(|player| {
            if player == 0 {
                vec![
                    CardId::FryCook,
                    CardId::PotatoEater,
                    CardId::Fruitcake,
                    CardId::HungerWall,
                ]
            } else {
                vec![]
            }
        }))
        .unwrap();
        for id in [
            CardId::FryCook,
            CardId::PotatoEater,
            CardId::Fruitcake,
            CardId::HungerWall,
        ] {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    id,
                    &game.state.players[0].inventory,
                    cards::CostChoice::Resources,
                    (cards::metadata(id).kind == crate::card_metadata::CardKind::Occupation)
                        .then_some(0),
                    4,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, event).unwrap();
        }
        assert_eq!(game.clay_feeding_options(0).len(), 3);
        for index in 0..3 {
            assert_eq!(
                game.feeding_plan(0, Some(WorkerRef::Family { index }), 0),
                (0, 0)
            );
        }
        game.state.players[0].fruitcake_harvest = None;
        game.state.round_context.potato_feeding_food.insert(0, 1);
        assert_eq!(game.feeding_plan(0, None, 3), (3, 1));
    }

    #[test]
    fn cook_newborn_feeding_and_slaughterman_order_use_the_same_requirement() {
        let mut game = work_end_fixture(4, 0);
        game.state.players[0].workers = vec![Some("forest".into()); 5];
        game.state.players[0].newborns = BTreeSet::from([3, 4]);
        game.state.players[0].inventory = goods(&[(Good::Food, 6)]);
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[0] = vec![CardId::Cook, CardId::Slaughterman];
        game.state.card_table = crate::card_table::CardTable::new(hands).unwrap();
        for card in [CardId::Cook, CardId::Slaughterman] {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    cards::CostChoice::Resources,
                    Some(0),
                    4,
                )
                .unwrap();
            let event_id = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, event_id)
                .unwrap();
        }
        assert_eq!(game.feeding_order(), vec![1, 2, 3, 4, 0]);
        for player in [1, 2, 3, 4] {
            run_until(&mut game, &format!("cook-to-other-feed-{player}"), |g| {
                g.feeding_observation()
                    .is_some_and(|feeding| feeding.player == player)
            });
            game.apply(
                &format!("cook-other-feed-{player}"),
                Command::Feed { player, food: 0 },
            )
            .unwrap();
        }
        run_until(&mut game, "cook-last-feed", |g| {
            g.feeding_observation()
                .is_some_and(|feeding| feeding.player == 0)
        });
        assert_eq!(
            game.feeding_observation().unwrap(),
            FeedingObservation {
                player: 0,
                required: 7,
                available_food: 6,
                members: game.individual_feeding_requirements(0),
                card_requirements: vec![],
                clay_options: vec![],
            }
        );
        assert!(
            game.legal_actions()
                .contains(&Command::Feed { player: 0, food: 6 })
        );
        game.apply("cook-newborn-feed", Command::Feed { player: 0, food: 6 })
            .unwrap();
        run_until(&mut game, "cook-newborn-fed", |g| {
            g.state.lifecycle_trace.iter().any(|event| {
                event.actor == Some(0)
                    && event.result
                        == Some(LifecycleResult::Feeding {
                            paid: 6,
                            required: 7,
                            begging: 1,
                        })
            })
        });
        assert_eq!(game.state.players[0].begging, 1);
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            0
        );
    }

    #[test]
    fn cook_feeding_modifier_depends_on_current_ownership() {
        let mut game = work_end_fixture(4, 0);
        game.state.players[0].workers = vec![Some("forest".into()); 4];
        give_played_card(&mut game, 0, CardId::Cook);
        assert_eq!(game.feeding_required(0), 6);
        // Replacing the owned-card fixture must remove the discount immediately.
        give_played_card(&mut game, 1, CardId::Cook);
        assert_eq!(game.feeding_required(0), 8);
        game.state.players[1].workers = vec![Some("forest".into()); 4];
        assert_eq!(game.feeding_required(1), 6);
    }

    #[test]
    fn crown_prince_uses_four_scheduled_spaces_and_leaves_the_family_on_the_last() {
        let mut game = harvest_card_fixture(CardId::CrownPrince);
        game.state.round = 13;
        for player in &mut game.state.players {
            player.workers.fill(None);
        }
        let stone_round = game
            .round_order
            .iter()
            .position(|space| space == "stone_2")
            .unwrap();
        game.round_order.swap(10, stone_round);
        for id in &game.round_order[..13] {
            if !game.state.spaces.iter().any(|space| space.id == *id) {
                game.state.spaces.push(round_space(id));
            }
        }
        let quarry = game
            .state
            .spaces
            .iter_mut()
            .find(|space| space.id == "stone_2")
            .unwrap();
        quarry.accumulation = goods(&[(Good::Stone, 1)]);
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Renovate {
                route: farm::RenovationRoute::default(),
            })
            .unwrap()
            .0;
        game.state.players[0].inventory = goods(&[(Good::Reed, 1)]);
        game.plan_next_round().unwrap();
        run_until(&mut game, "crown-work-start", |g| {
            g.timing_observation().is_some()
        });
        let window = game.timing_observation().unwrap();
        assert_eq!(
            (window.round, window.player, window.boundary),
            (14, 0, Boundary::Start)
        );
        assert_eq!(window.operation.target, "work-phase");
        let key = window.choices[0].key;
        let action = |space: &str| Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::CrownPrinceAction {
                choice: CrownPrinceChoice {
                    worker: 0,
                    space: space.to_owned(),
                },
            },
        };
        let finish = Command::FinishTiming { player: 0 };
        assert!(game.legal_actions().contains(&finish));
        assert!(
            !game
                .legal_actions()
                .contains(&action("renovate_then_fences"))
        );

        for space in [
            "family_growth_without_room",
            "stone_2",
            "plow_and_sow",
            "renovate_then_fences",
        ] {
            let command = action(space);
            assert!(game.legal_actions().contains(&command), "{space}");
            game.apply(&format!("crown-{space}"), command).unwrap();
            for step in 0..80 {
                if game.state.pending.is_none()
                    && (game.timing_observation().is_some() || game.state.lifecycle.is_empty())
                {
                    break;
                }
                let legal = game.legal_actions();
                let command = legal
                    .iter()
                    .find(|command| {
                        matches!(
                            command,
                            Command::ChooseFarm {
                                plan: FarmPlan::Plow { .. } | FarmPlan::Renovate { .. },
                                ..
                            }
                        )
                    })
                    .cloned()
                    .unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance));
                game.apply(&format!("crown-{space}-{step}"), command)
                    .unwrap();
            }
            assert!(game.state.pending.is_none());
            assert!(!game.legal_actions().contains(&finish));
        }
        assert_eq!(
            game.state.players[0].farm.material(),
            farm::HouseMaterial::Stone
        );
        assert!(!game.state.players[0].farm.fields().is_empty());
        assert_eq!(
            game.state.players[0].workers,
            [
                Some("renovate_then_fences".into()),
                None,
                Some("renovate_then_fences".into()),
            ]
        );
        for space in ["family_growth_without_room", "stone_2", "plow_and_sow"] {
            assert!(game.space_occupants(space).is_empty());
        }
        let actions: Vec<_> = game
            .state
            .trace
            .iter()
            .filter(|entry| entry.actor == 0 && entry.stage == Stage::ActionUseAfter)
            .collect();
        assert_eq!(actions.len(), 4);
        assert!(
            actions
                .iter()
                .all(|entry| entry.work_turn == actions[0].work_turn)
        );
        assert!(!game.has_work_turn_opportunity(0));
        assert_eq!(game.state.current_player, Some(1));
        assert!(
            game.legal_actions()
                .iter()
                .any(|command| matches!(command, Command::Place { player: 1, .. }))
        );
    }

    #[test]
    fn potato_eater_discounts_only_people_fed_with_food_from_fresh_vegetable_conversions() {
        let mut game = harvest_card_fixture(CardId::PotatoEater);
        game.state.players[0].inventory = goods(&[(Good::Vegetable, 3)]);
        game.state.phase = Phase::Work;
        game.state.current_player = Some(0);
        game.apply(
            "work-vegetable",
            Command::ConvertRaw {
                player: 0,
                good: Good::Vegetable,
                amount: 1,
            },
        )
        .unwrap();
        run_until(&mut game, "finish-work-conversion", |g| {
            g.state.lifecycle.is_empty()
        });
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, "potato-feeding", |g| {
            g.feeding_observation().is_some()
        });
        assert_eq!(game.feeding_observation().unwrap().required, 4);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 1);

        game.apply(
            "feeding-vegetables",
            Command::ConvertRaw {
                player: 0,
                good: Good::Vegetable,
                amount: 2,
            },
        )
        .unwrap();
        run_until(&mut game, "finish-feeding-conversion", |g| {
            g.feeding_observation().is_some()
        });
        let feeding = game.feeding_observation().unwrap();
        assert_eq!((feeding.required, feeding.available_food), (2, 3));
        assert_eq!(
            feeding
                .members
                .iter()
                .map(|member| member.food)
                .collect::<Vec<_>>(),
            [1, 1]
        );

        let mut partial = game.clone();
        partial
            .apply("only-one-person", Command::Feed { player: 0, food: 1 })
            .unwrap();
        run_until(&mut partial, "underfed", |g| {
            g.feeding_observation().is_some_and(|f| f.player == 1)
        });
        assert_eq!(partial.state.players[0].begging, 2);

        game.apply("feed-both", Command::Feed { player: 0, food: 2 })
            .unwrap();
        run_until(&mut game, "both-fed", |g| {
            g.feeding_observation().is_some_and(|f| f.player == 1)
        });
        assert_eq!(game.state.players[0].begging, 0);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
        assert_eq!(game.potato_feeding_food(0), 0);
    }
    #[test]
    fn feeding_counts_newborn_once_and_allows_explicit_begging() {
        let mut game = work_end_fixture(4, 3);
        game.state.players[3]
            .workers
            .push(Some("family_growth_then_minor".into()));
        game.state.players[3].newborns.insert(2);
        game.state.players[3].inventory = goods(&[(Good::Food, 2)]);
        run_until(&mut game, "to-feed", |g| g.feeding_observation().is_some());
        assert_eq!(
            game.feeding_observation(),
            Some(FeedingObservation {
                player: 3,
                required: 5,
                available_food: 2,
                members: game.individual_feeding_requirements(3),
                card_requirements: vec![],
                clay_options: vec![],
            })
        );
        assert_eq!(game.state.players[3].newborns, BTreeSet::from([2]));
        let before = game.clone();
        assert!(matches!(
            game.apply("wrong", Command::Feed { player: 4, food: 1 }),
            Err(RuleError::WrongPlayer { .. })
        ));
        assert!(matches!(
            game.apply("too-much", Command::Feed { player: 3, food: 6 }),
            Err(RuleError::InvalidDecision(_))
        ));
        assert!(matches!(
            game.apply("not-owned", Command::Feed { player: 3, food: 3 }),
            Err(RuleError::InsufficientGoods)
        ));
        assert_eq!(game, before);
        game.apply("feed", Command::Feed { player: 3, food: 1 })
            .unwrap();
        run_until(&mut game, "fed", |g| {
            g.feeding_observation().is_some_and(|f| f.player == 4)
        });
        assert_eq!(game.state.players[3].inventory[&Good::Food], 1);
        assert_eq!(game.state.players[3].begging, 4);
        let count = game.record().commands.len();
        game.apply("undo-feed", Command::Undo { player: 3 })
            .unwrap();
        assert_eq!(game.state.players[3].inventory[&Good::Food], 2);
        assert_eq!(game.state.players[3].begging, 0);
        assert!(game.record().commands.len() < count);
        assert!(game.record().commands.iter().all(|c| c.id != "feed"));
        assert_eq!(game.feeding_observation().unwrap().player, 3);
    }
    #[test]
    fn feeding_and_conversion_serde_resume_every_step_and_other_choice_is_barrier() {
        let mut game = work_end_fixture(4, 0);
        game.state.players[0].inventory = goods(&[(Good::Grain, 2)]);
        run_until(&mut game, "to-feed", |g| g.feeding_observation().is_some());
        game.apply(
            "raw",
            Command::ConvertRaw {
                player: 0,
                good: Good::Grain,
                amount: 2,
            },
        )
        .unwrap();
        for step in 0..3 {
            let mut restored: Game =
                serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
            let id = format!("convert-{step}");
            assert_eq!(
                game.apply(&id, Command::Advance).unwrap(),
                restored.apply(&id, Command::Advance).unwrap()
            );
            assert_eq!(game, restored);
        }
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 2)]));
        let conversion: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|e| matches!(e.result, Some(LifecycleResult::Conversion { .. })))
            .collect();
        assert_eq!(conversion.len(), 3);
        assert!(
            conversion
                .iter()
                .all(|e| e.operation.target == "goods-convert")
        );
        game.apply("feed", Command::Feed { player: 0, food: 2 })
            .unwrap();
        for step in 0..20 {
            if game.feeding_observation().is_some() {
                break;
            }
            let mut restored: Game =
                serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
            let id = format!("feed-step-{step}");
            assert_eq!(
                game.apply(&id, Command::Advance).unwrap(),
                restored.apply(&id, Command::Advance).unwrap()
            );
            assert_eq!(game, restored);
        }
        assert_eq!(game.feeding_observation().unwrap().player, 1);
        game.apply("other", Command::Feed { player: 1, food: 0 })
            .unwrap();
        assert_eq!(
            game.apply("old-undo", Command::Undo { player: 0 }),
            Err(RuleError::UndoUnavailable)
        );
        game.apply("other-undo", Command::Undo { player: 1 })
            .unwrap();
        assert_eq!(
            game.apply("still-old-undo", Command::Undo { player: 0 }),
            Err(RuleError::UndoUnavailable)
        );
    }
    #[test]
    fn ordinary_family_growth_checks_round_space_room_limit_and_newborn_availability() {
        let mut game = Game::new(0, 0).unwrap();
        let (farm, _) = game.state.players[0]
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![CellId::new(2, 0).unwrap()],
                stables: vec![],
            })
            .unwrap();
        game.state.players[0].farm = farm;
        assert!(!game.can_grow_family(0, "p5_occupation_or_family_growth"));
        game.state.round = 5;
        assert!(game.can_grow_family(0, "p5_occupation_or_family_growth"));
        game.apply(
            "grow",
            Command::Place {
                player: 0,
                worker: 0,
                space: "p5_occupation_or_family_growth".into(),
            },
        )
        .unwrap();
        run_until(&mut game, "growth-choice", |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        game.apply("select-growth", Command::ChooseFamilyGrowth { player: 0 })
            .unwrap();
        run_until(&mut game, "growing", |g| g.state.pending.is_none());
        let actor = &game.state.players[0];
        assert_eq!(actor.workers.len(), 3);
        assert!(actor.newborns.contains(&2));
        assert!(actor.workers[2].is_some());
        assert!(!game.can_grow_family(0, "p5_occupation_or_family_growth"));
        assert!(game.can_grow_family(0, "family_growth_without_room"));
        let growth = game
            .state
            .trace
            .iter()
            .find(|e| e.stage == Stage::FamilyGrowBody)
            .unwrap();
        assert_eq!(growth.operation.as_ref().unwrap().target, "family-growth");
        assert_eq!(
            growth.family,
            Some(FamilyGrowthFact {
                reed_hut_admission: None,
                before_count: 2,
                after_count: 3,
                newborn_workers: vec![2],
                origin: FamilyGrowthOrigin::ActionSpace,
                requires_room: true
            })
        );
        game.state.current_player = Some(0);
        assert!(matches!(
            game.apply(
                "newborn",
                Command::Place {
                    player: 0,
                    worker: 2,
                    space: "fishing".into()
                }
            ),
            Err(RuleError::WorkerAlreadyPlaced(2))
        ));
        game.state.players[0].workers.extend([None, None]);
        assert!(!game.can_grow_family(0, "family_growth_without_room"));
    }

    #[test]
    fn k_reed_hut_scholar_and_foreign_educator_cannot_borrow_a_family_actor() {
        for scholar in [true, false] {
            for family_count in [3, 4] {
                let source = if scholar {
                    CardId::Scholar
                } else {
                    CardId::Educator
                };
                let mut game = Game::new(7, usize::from(!scholar)).unwrap();
                game.state.card_table = crate::card_table::CardTable::new([
                    vec![CardId::ReedHut, source, CardId::Lover],
                    vec![CardId::Cook],
                    vec![],
                    vec![],
                    vec![],
                ])
                .unwrap();
                game.state.players[0].inventory =
                    goods(&[(Good::Wood, 1), (Good::Reed, 4), (Good::Food, 20)]);
                for card in [CardId::ReedHut, source] {
                    let prepared = game
                        .state
                        .card_table
                        .prepare_play_with_conditions(
                            0,
                            card,
                            &game.state.players[0].inventory,
                            cards::CostChoice::Resources,
                            game.card_play_conditions(0, Some(0)),
                            1,
                        )
                        .unwrap();
                    let activation = game.allocate_id().unwrap();
                    game.state
                        .card_table
                        .commit_play(prepared, activation)
                        .unwrap();
                }
                let resident = ReedHutResident {
                    activation_event_id: game
                        .state
                        .card_table
                        .activation(CardId::ReedHut)
                        .unwrap()
                        .event_id,
                    space: None,
                };
                game.state.players[0].reed_hut_resident = Some(resident.clone());
                game.state.players[0].workers.resize(family_count, None);
                if scholar {
                    game.state.players[0].farm = game.state.players[0]
                        .farm
                        .plan(FarmPlan::Renovate {
                            route: crate::farm::RenovationRoute::DirectToStone,
                        })
                        .unwrap()
                        .0;
                    game.state.round = 2;
                    game.state.phase = Phase::RoundStart;
                    let round = game.operation("round", None).unwrap();
                    game.state.lifecycle.push_back(LifecycleStep::new(
                        Phase::RoundStart,
                        2,
                        &round,
                        Some(Boundary::Start),
                        None,
                        LifecycleEffect::None,
                    ));
                } else {
                    game.apply(
                        "reed-hut-foreign-place",
                        Command::Place {
                            player: 1,
                            worker: 0,
                            space: "occupation".into(),
                        },
                    )
                    .unwrap();
                    run_until(&mut game, "reed-hut-foreign-card", |g| {
                        g.state.lifecycle.is_empty()
                            && g.state
                                .pending
                                .as_ref()
                                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
                    });
                    game.apply(
                        "reed-hut-foreign-cook",
                        Command::ChooseCard {
                            player: 1,
                            card: CardId::Cook,
                            cost: cards::CostChoice::Resources,
                        },
                    )
                    .unwrap();
                }
                run_until(&mut game, "reed-hut-grant", |g| {
                    g.timing_observation().is_some_and(|timing| {
                        timing
                            .choices
                            .iter()
                            .any(|choice| choice.source_card == source)
                    })
                });
                let timing = game.timing_observation().unwrap();
                let key = timing
                    .choices
                    .iter()
                    .find(|choice| choice.source_card == source)
                    .unwrap()
                    .key;
                game.apply(
                    "reed-hut-accept-card",
                    Command::ChooseEffect { player: 0, key },
                )
                .unwrap();
                run_until(&mut game, "reed-hut-lover-choice", |g| {
                    g.state.lifecycle.is_empty()
                        && g.state
                            .pending
                            .as_ref()
                            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
                });
                game.apply(
                    "reed-hut-play-lover",
                    Command::ChooseCard {
                        player: 0,
                        card: CardId::Lover,
                        cost: cards::CostChoice::Resources,
                    },
                )
                .unwrap();
                crate::e_crop_tests::drive(&mut game, |g| {
                    g.state.pending.is_none() && g.state.lifecycle.is_empty()
                });
                assert!(
                    game.state
                        .card_table
                        .owned(0)
                        .unwrap()
                        .contains(&CardId::Lover)
                );
                assert_eq!(
                    game.state.players[0].workers.len(),
                    4,
                    "scholar={scholar}, family={family_count}"
                );
                assert_eq!(game.state.players[0].reed_hut_resident, Some(resident));
                let growth: Vec<_> = game
                    .state
                    .trace
                    .iter()
                    .filter_map(|event| {
                        (event.stage == Stage::FamilyGrowBody)
                            .then_some(event.family.as_ref())
                            .flatten()
                    })
                    .collect();
                assert_eq!(growth.len(), usize::from(family_count == 3));
                assert!(growth.iter().all(|fact| fact.reed_hut_admission.is_none()));
                if !scholar {
                    assert!(
                        game.state
                            .card_table
                            .owned(1)
                            .unwrap()
                            .contains(&CardId::Cook)
                    );
                    assert_eq!(game.state.current_player, Some(2));
                }
            }
        }
    }

    #[test]
    fn tied_final_scores_share_victory() {
        let game = Game::new(0, 0).unwrap();
        let outcome = game.calculate_outcome();
        assert_eq!(outcome.winners, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn madonna_statue_removes_returned_house_bonus_without_reverting_the_house() {
        let mut game = Game::new(0, 0).unwrap();
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[0] = vec![
            CardId::HalfTimberedHouse,
            CardId::Spices,
            CardId::MadonnaStatue,
        ];
        game.state.card_table = crate::card_table::CardTable::new(hands).unwrap();
        let stock = goods(&[
            (Good::Wood, 10),
            (Good::Clay, 10),
            (Good::Reed, 10),
            (Good::Stone, 10),
        ]);
        for (index, card) in [CardId::HalfTimberedHouse, CardId::Spices]
            .into_iter()
            .enumerate()
        {
            let prepared = game
                .state
                .card_table
                .prepare_play(0, card, &stock, CostChoice::Resources, None, 1)
                .unwrap();
            game.state
                .card_table
                .commit_play(prepared, index as u64 + 1)
                .unwrap();
        }
        for _ in 0..2 {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial,
                })
                .unwrap()
                .0;
        }
        let farm = game.state.players[0].farm.clone();
        assert_eq!(game.calculate_outcome().scores[0].cards, 2);
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::MadonnaStatue,
                &Inventory::new(),
                CostChoice::ReturnImprovements {
                    cards: vec![CardId::HalfTimberedHouse, CardId::Spices],
                },
                None,
                2,
            )
            .unwrap();
        game.state.card_table.commit_play(prepared, 3).unwrap();
        assert_eq!(game.state.players[0].farm, farm);
        let outcome = game.calculate_outcome();
        assert_eq!(
            outcome.scores[0].cards, 2,
            "only Madonna Statue's printed points remain"
        );
        assert_eq!(outcome.scores[0].farm.rooms, 4);
    }

    #[test]
    fn game_outcome_uses_contextual_end_score_modifiers() {
        let mut game = Game::new(0, 0).unwrap();
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[0].push(CardId::YeomanFarmer);
        let mut table = crate::card_table::CardTable::new(hands).unwrap();
        let prepared = table
            .prepare_play(
                0,
                CardId::YeomanFarmer,
                &game.state.players[0].inventory,
                cards::CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        table.commit_play(prepared, 1).unwrap();
        game.state.card_table = table;

        let outcome = game.calculate_outcome();
        let modified = &outcome.scores[0];
        let ordinary = &outcome.scores[1];
        assert_eq!(modified.farm.fields, 0);
        assert_eq!(modified.farm.pastures, 0);
        assert_eq!(modified.farm.grain, 0);
        assert_eq!(modified.farm.vegetables, 0);
        assert_eq!(modified.farm.unused_cells, -13);
        assert_eq!(modified.animals, 0);
        assert_eq!(modified.total, -7);
        assert_eq!(ordinary.total, -14);
        assert_eq!(outcome.winners, vec![0]);
    }

    fn two_pasture_housing_fixture(stable_cells: &[CellId]) -> (Farm, CellId, CellId) {
        use std::collections::BTreeSet;

        let first = CellId::new(2, 0).unwrap();
        let second = CellId::new(3, 0).unwrap();
        let mut edges = BTreeSet::new();
        for cell in [first, second] {
            for edge in cell.edges() {
                if !edges.insert(edge) {
                    edges.remove(&edge);
                }
            }
        }
        let shared = first
            .edges()
            .into_iter()
            .find(|edge| second.edges().contains(edge))
            .expect("adjacent cells share one edge");
        edges.insert(shared);
        let (farm, _) = Farm::new()
            .plan(FarmPlan::Fence {
                edges: edges.into_iter().collect(),
            })
            .unwrap();
        let (farm, _) = farm
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: stable_cells.to_vec(),
            })
            .unwrap();
        (farm, first, second)
    }

    fn give_played_card(game: &mut Game, player: usize, card: CardId) {
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[player].push(card);
        let mut table = crate::card_table::CardTable::new(hands).unwrap();
        let prepared = table
            .prepare_play(
                player,
                card,
                &game.state.players[player].inventory,
                cards::CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        table.commit_play(prepared, 1).unwrap();
        game.state.card_table = table;
    }

    #[test]
    fn final_housing_maximizes_the_complete_player_score_without_releasing_animals() {
        use crate::farm::{Animal, AnimalPen, AnimalPlacement};

        let mut game = Game::new(0, 0).unwrap();
        let (farm, ordinary, stable) = two_pasture_housing_fixture(&[CellId::new(3, 0).unwrap()]);
        game.state.players[0].farm = farm;
        game.state.players[0].inventory.insert(Good::Sheep, 1);
        game.state.players[0].housing = vec![AnimalPlacement {
            pen: AnimalPen::Pasture { anchor: ordinary },
            animal: Animal::Sheep,
            count: 1,
        }];
        give_played_card(&mut game, 0, CardId::OrganicFarmer);

        let before = game.calculate_outcome().scores[0].total;
        game.optimize_final_housing();
        let after = game.calculate_outcome().scores[0].total;

        assert_eq!(after, before + 1);
        assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
        assert_eq!(game.state.players[0].housing.len(), 1);
        assert_eq!(
            game.state.players[0].housing[0].pen,
            AnimalPen::Pasture { anchor: stable }
        );
    }

    #[test]
    fn final_farm_cell_housing_matches_exhaustive_game_score() {
        let mut game = Game::new(7, 0).unwrap();
        let cards = [
            CardId::Woodcutter,
            CardId::Corral,
            CardId::CowBell,
            CardId::Sheepdog,
        ];
        game.state.card_table =
            CardTable::new([cards.to_vec(), vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 10), (Good::Clay, 10)]);
        for card in cards {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    cards::CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, activation)
                .unwrap();
        }
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: [2_u8, 3, 6, 7]
                    .into_iter()
                    .map(|id| CellId::try_from(id).unwrap())
                    .collect(),
            })
            .unwrap()
            .0;
        game.state.players[0].inventory = goods(&[(Good::Sheep, 1), (Good::Cattle, 1)]);
        let capacities = game.effective_animal_capacities(0);
        let plans =
            crate::livestock::legal_housing_plans(&capacities, &game.state.players[0].inventory);
        let expected = plans
            .into_iter()
            .filter(|plan| plan.released.is_empty())
            .map(|plan| {
                game.state.players[0].housing = plan.placements;
                game.calculate_outcome().scores[0].total
            })
            .max()
            .unwrap();
        game.optimize_final_housing();
        assert_eq!(game.calculate_outcome().scores[0].total, expected);
        assert!(
            crate::livestock::validate_animal_layout(&capacities, &game.state.players[0].housing)
                .is_ok()
        );
    }

    #[test]
    fn final_housing_score_ties_use_a_deterministic_canonical_layout() {
        use crate::farm::{Animal, AnimalPen, AnimalPlacement};

        let mut game = Game::new(0, 0).unwrap();
        let first = CellId::new(2, 0).unwrap();
        let second = CellId::new(3, 0).unwrap();
        let (farm, _, _) = two_pasture_housing_fixture(&[first, second]);
        game.state.players[0].farm = farm;
        game.state.players[0].inventory.insert(Good::Sheep, 1);
        game.state.players[0].housing = vec![AnimalPlacement {
            pen: AnimalPen::Pasture { anchor: second },
            animal: Animal::Sheep,
            count: 1,
        }];
        give_played_card(&mut game, 0, CardId::OrganicFarmer);
        let canonical = crate::livestock::legal_housing_plans(
            &game.effective_animal_capacities(0),
            &game.state.players[0].inventory,
        )
        .into_iter()
        .find(|plan| plan.released.is_empty())
        .unwrap()
        .placements;
        let mut same_state = game.clone();

        game.optimize_final_housing();
        same_state.optimize_final_housing();

        assert_eq!(
            game.state.players[0].housing,
            same_state.state.players[0].housing
        );
        assert_eq!(game.state.players[0].housing, canonical);
    }

    #[test]
    fn keeper_stablemaster_final_housing_and_score_keep_the_global_contract() {
        use crate::farm::{Animal, AnimalPen, FarmPlan};
        let mut game = Game::new(0, 0).unwrap();
        let cells = [CellId::new(3, 2).unwrap(), CellId::new(4, 2).unwrap()];
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: cells.to_vec(),
            })
            .unwrap()
            .0;
        game.state.players[0].inventory = goods(&[(Good::Sheep, 6)]);
        let owned = [
            CardId::try_from(101208).unwrap(),
            CardId::ShepherdsPipe,
            CardId::OrganicFarmer,
        ];
        game.state.card_table =
            crate::card_table::CardTable::new([owned.to_vec(), vec![], vec![], vec![], vec![]])
                .unwrap();
        for card in owned {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    cards::CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
            let id = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, id).unwrap();
        }
        game.optimize_final_housing();
        let capacities = game.effective_animal_capacities(0);
        assert!(
            crate::livestock::validate_animal_layout(&capacities, &game.state.players[0].housing)
                .is_ok()
        );
        assert_eq!(
            game.state.players[0]
                .housing
                .iter()
                .filter(|p| matches!(p.pen, AnimalPen::UnfencedStable { .. }) && p.count == 3)
                .count(),
            1
        );
        let score = game.calculate_outcome().scores[0].clone();
        assert_eq!(
            score.cards, 0,
            "unfenced stables are not Organic Farmer pastures"
        );
        assert_eq!(score.animals, 1);
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 6);
        // Three different animals in a capacity-six pasture leave three shared
        // places; without the trough they leave only one.
        for (trough, bonus) in [(false, 0), (true, 1)] {
            let mut mixed = Game::new(0, 0).unwrap();
            let cell = cells[1];
            mixed.state.players[0].farm = Farm::new()
                .plan(FarmPlan::Build {
                    rooms: vec![],
                    stables: vec![cell],
                })
                .unwrap()
                .0
                .plan(FarmPlan::Fence {
                    edges: cell.edges().into(),
                })
                .unwrap()
                .0;
            mixed.state.players[0].inventory = goods(&[
                (Good::Wood, 2),
                (Good::Sheep, 1),
                (Good::Boar, 1),
                (Good::Cattle, 1),
            ]);
            let mut owned = vec![CardId::try_from(101216).unwrap(), CardId::OrganicFarmer];
            if trough {
                owned.push(CardId::DrinkingTrough);
            }
            mixed.state.card_table =
                crate::card_table::CardTable::new([owned.clone(), vec![], vec![], vec![], vec![]])
                    .unwrap();
            for card in owned {
                let prepared = mixed
                    .state
                    .card_table
                    .prepare_play(
                        0,
                        card,
                        &mixed.state.players[0].inventory,
                        cards::CostChoice::Resources,
                        Some(0),
                        1,
                    )
                    .unwrap();
                let id = mixed.allocate_id().unwrap();
                mixed.state.card_table.commit_play(prepared, id).unwrap();
            }
            mixed.state.players[0].housing = [Animal::Sheep, Animal::Boar, Animal::Cattle]
                .into_iter()
                .map(|animal| crate::farm::AnimalPlacement {
                    pen: AnimalPen::Pasture { anchor: cell },
                    animal,
                    count: 1,
                })
                .collect();
            assert_eq!(
                mixed.calculate_outcome().scores[0].cards,
                i64::from(bonus) + i64::from(trough)
            );
            mixed.optimize_final_housing();
            assert!(
                crate::livestock::validate_animal_layout(
                    &mixed.effective_animal_capacities(0),
                    &mixed.state.players[0].housing
                )
                .is_ok()
            );
            assert_eq!(mixed.state.players[0].inventory[&Good::Cattle], 1);
        }
    }

    #[test]
    fn yard_trough_final_housing_scores_card_capacity_without_pasture_score() {
        use crate::farm::{Animal, AnimalPen, AnimalPlacement};
        let mut game = Game::new(0, 0).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 4), (Good::Sheep, 1)]);
        game.state.players[0].housing = vec![AnimalPlacement {
            pen: AnimalPen::House {},
            animal: Animal::Sheep,
            count: 1,
        }];
        let owned = [
            CardId::OrganicFarmer,
            CardId::AnimalYard,
            CardId::DrinkingTrough,
        ];
        game.state.card_table =
            crate::card_table::CardTable::new([owned.to_vec(), vec![], vec![], vec![], vec![]])
                .unwrap();
        for card in owned {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    cards::CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
            let id = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, id).unwrap();
        }
        let before = game.calculate_outcome().scores[0].clone();
        game.optimize_final_housing();
        let after = game.calculate_outcome().scores[0].clone();
        assert_eq!(after.cards, before.cards);
        assert_eq!(after.farm.pastures, -1);
        assert_eq!(after.farm.unused_cells, -13);
        assert_eq!(
            game.state.players[0].housing[0].pen,
            AnimalPen::Card {
                card: CardId::AnimalYard,
            }
        );
    }

    #[test]
    fn sheep_final_housing_and_organic_farmer_use_pipe_capacity() {
        use crate::farm::{Animal, AnimalPen};
        let mut game = Game::new(0, 0).unwrap();
        let cell = crate::farm::CellId::new(4, 2).unwrap();
        game.state.players[0].farm = crate::farm::Farm::new()
            .plan(crate::farm::FarmPlan::Fence {
                edges: cell.edges().into_iter().collect(),
            })
            .unwrap()
            .0;
        game.state.players[0].inventory.insert(Good::Sheep, 1);
        game.state.players[0].housing = vec![crate::farm::AnimalPlacement {
            pen: AnimalPen::House {},
            animal: Animal::Sheep,
            count: 1,
        }];
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::ShepherdsPipe, CardId::OrganicFarmer],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for (index, card) in [CardId::ShepherdsPipe, CardId::OrganicFarmer]
            .into_iter()
            .enumerate()
        {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    cards::CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
            game.state
                .card_table
                .commit_play(prepared, index as u64 + 1)
                .unwrap();
        }
        assert_eq!(game.calculate_outcome().scores[0].cards, 0);
        game.optimize_final_housing();
        assert_eq!(game.calculate_outcome().scores[0].cards, 1);
        assert_eq!(
            game.state.players[0].housing[0].pen,
            AnimalPen::Pasture { anchor: cell }
        );
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 1);

        let mut boar = game.clone();
        boar.state.players[0].inventory.remove(&Good::Sheep);
        boar.state.players[0].inventory.insert(Good::Boar, 1);
        boar.state.players[0].housing[0].animal = Animal::Boar;
        assert_eq!(boar.calculate_outcome().scores[0].cards, 0);

        let mut without_pipe = game.clone();
        without_pipe.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::OrganicFarmer],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        give_played_card(&mut without_pipe, 0, CardId::OrganicFarmer);
        assert_eq!(without_pipe.calculate_outcome().scores[0].cards, 0);
    }
    #[test]
    fn harvest_breeding_during_is_queued_once_per_player_before_its_breeding_decision() {
        let mut game = work_end_fixture(4, 3);
        game.plan_round_finish().unwrap();
        let breeding_steps = game
            .state
            .lifecycle
            .iter()
            .enumerate()
            .filter(|(_, step)| step.event.operation.target == "harvest-breeding")
            .collect::<Vec<_>>();
        let during = breeding_steps
            .iter()
            .filter_map(|(index, step)| {
                (step.event.boundary == Some(Boundary::During))
                    .then_some((*index, step.event.actor))
            })
            .collect::<Vec<_>>();
        assert_eq!(
            during.iter().map(|(_, actor)| *actor).collect::<Vec<_>>(),
            vec![Some(3), Some(4), Some(0), Some(1), Some(2)]
        );
        for (index, actor) in during {
            let next = game.state.lifecycle.get(index + 1).unwrap();
            assert_eq!(next.event.boundary, None);
            assert_eq!(next.event.actor, actor);
            assert!(matches!(
                next.effect,
                LifecycleEffect::AwaitBreeding { player, .. } if Some(player) == actor
            ));
        }
    }

    #[test]
    fn grafter_resolves_once_through_the_real_harvest_breeding_timing_window() {
        let mut game = work_end_fixture(4, 0);
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Grafter],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory =
            goods(&[(Good::Food, 10), (Good::Grain, 2), (Good::Vegetable, 2)]);
        for player in game.state.players.iter_mut().skip(1) {
            player.inventory = goods(&[(Good::Food, 10)]);
        }
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::Grafter,
                &game.state.players[0].inventory,
                cards::CostChoice::Resources,
                Some(0),
                game.state.round,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
        game.plan_round_finish().unwrap();
        for step in 0..200 {
            if game.timing_observation().is_some_and(|timing| {
                timing.operation.target == "harvest-breeding" && timing.boundary == Boundary::During
            }) {
                break;
            }
            if let Some(feeding) = game.feeding_observation() {
                game.apply(
                    &format!("feed-before-grafter-{step}"),
                    Command::Feed {
                        player: feeding.player,
                        food: feeding.required,
                    },
                )
                .unwrap();
            } else {
                game.apply(&format!("advance-to-grafter-{step}"), Command::Advance)
                    .unwrap();
            }
        }
        let timing = game.timing_observation().expect("Grafter timing window");
        assert_eq!(timing.player, 0);
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::Grafter);
        assert_eq!(
            timing.choices[0].effect,
            TimingEffect::Receive {
                goods: goods(&[(Good::Grain, 1), (Good::Vegetable, 1)]),
            }
        );
        let choice = timing.choices[0].key;
        game.apply(
            "choose-grafter",
            Command::ChooseEffect {
                player: 0,
                key: choice,
            },
        )
        .unwrap();
        run_until(&mut game, "receive-grafter", |game| {
            game.state.lifecycle_trace.iter().any(|event| {
                matches!(
                    event.result,
                    Some(LifecycleResult::AbilityReceipt {
                        ref source,
                        goods: ref receipt_goods,
                        ..
                    }) if source.card() == CardId::Grafter && receipt_goods == &goods(&[(Good::Grain, 1), (Good::Vegetable, 1)])
                )
            })
        });
        assert_eq!(game.state.players[0].inventory[&Good::Grain], 3);
        assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 3);
        assert_eq!(
            game.state
                .lifecycle_trace
                .iter()
                .filter(|event| {
                    matches!(
                        event.result,
                        Some(LifecycleResult::AbilityReceipt {
                            ref source,
                            ..
                        }) if source.card() == CardId::Grafter
                    )
                })
                .count(),
            1
        );
    }
}
