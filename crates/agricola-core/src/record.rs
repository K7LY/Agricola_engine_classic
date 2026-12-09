//! Public game records contain only surviving player or bot decisions.
//!
//! Runtime event IDs, automatic Advance commands, Undo history, and command
//! replay state stay in the administrative game history. Replaying a record
//! drives automatic stages with the ordinary engine and stops at every actual
//! decision, including one-option and explicit finish decisions.

use super::*;

const MAX_AUTOMATIC_ADVANCES_PER_GAP: usize = 100_000;

/// An anytime decision's public location, without runtime IDs or private identities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayProgress {
    pub round: u8,
    pub work_events: usize,
    pub lifecycle_events: usize,
    pub pending_stage: Option<Stage>,
    pub queued_steps: usize,
}

impl Game {
    pub(crate) fn replay_progress(&self) -> ReplayProgress {
        ReplayProgress {
            round: self.state.round,
            work_events: self.state.trace.len(),
            lifecycle_events: self.state.lifecycle_trace.len(),
            pending_stage: self.state.pending.as_ref().map(|pending| pending.stage),
            queued_steps: self.state.lifecycle.len(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhysicalCardReference {
    pub card: CardId,
    pub owner: usize,
    pub round: u8,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum OccupationFeeReference {
    Physical {
        source: PhysicalCardReference,
    },
    Borrowed {
        jack: PhysicalCardReference,
        copied: PhysicalCardReference,
    },
}

pub type RecordCostChoice = cards::CostChoiceWithSource<OccupationFeeReference>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CropSelection {
    pub site: SowSite,
    /// Zero-based position among the site's live crops.
    pub crop_ordinal: u8,
}

impl CropSelection {
    fn capture(game: &Game, player: usize, source: CropStackRef) -> Result<Self, RuleError> {
        check_player(player)?;
        let site = game
            .crop_site(player, source)
            .ok_or_else(|| invalid_record("crop cultivation site is unavailable"))?;
        let crop_ordinal = game
            .harvest_sources(player)
            .into_iter()
            .filter(|&current| game.crop_site(player, current) == Some(site))
            .position(|current| current == source)
            .and_then(|position| u8::try_from(position).ok())
            .ok_or_else(|| invalid_record("crop selection is unavailable"))?;
        Ok(Self { site, crop_ordinal })
    }

    fn resolve(self, game: &Game, player: usize) -> Result<CropStackRef, RuleError> {
        check_player(player)?;
        game.harvest_sources(player)
            .into_iter()
            .filter(|&source| game.crop_site(player, source) == Some(self.site))
            .nth(usize::from(self.crop_ordinal))
            .ok_or_else(|| invalid_record("crop selection is unavailable"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StoredCropConversionChoice {
    Raw {},
    Equipment {
        equipment: CardId,
        recipe_index: usize,
    },
}

impl From<&StoredCropConversionMethod> for StoredCropConversionChoice {
    fn from(method: &StoredCropConversionMethod) -> Self {
        match method {
            StoredCropConversionMethod::Raw => Self::Raw {},
            StoredCropConversionMethod::Equipment {
                equipment_source,
                recipe_index,
                ..
            } => Self::Equipment {
                equipment: equipment_source.card(),
                recipe_index: *recipe_index,
            },
        }
    }
}

/// A stable reference to one effect in the current timing candidate set.
/// Runtime card-instance, reservation, and boundary-window IDs never cross the
/// public-record boundary.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EffectReference {
    SharedConversion {
        source_card: CardId,
    },
    Ability {
        source_card: CardId,
        ability_index: u16,
    },
    HandAbility {
        source_card: CardId,
        ability_index: u16,
    },
    ScheduledReceive {
        source_card: CardId,
        source_schedule_ordinal: u32,
        target_round: u8,
    },
}

/// A policy decision that survived on the final branch of play.
///
/// Automatic Advance and Undo have no variants here. Continue represents one
/// deliberate Advance past an optional opportunity. Explicitly declining
/// or finishing an opportunity remains a decision even when it is the only
/// legal choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum RecordDecision {
    ChooseLateSleep {
        player: usize,
        source_card: CardId,
        sleep: bool,
    },
    ChooseBakingMarker {
        player: usize,
        source_card: CardId,
        space: String,
    },
    ChooseMarkedAction {
        player: usize,
        choice: crate::marked_baking::MarkedActionChoice,
    },
    GrowAdultFamily {
        player: usize,
        source_card: CardId,
        #[serde(skip_serializing_if = "Option::is_none")]
        backyard_corner: Option<crate::farm::CellId>,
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
        source_card: CardId,
        good: Good,
        amount: u32,
    },
    UseStoredGood {
        player: usize,
        source_card: CardId,
        action: crate::stored_goods::StoredGoodAction,
        progress: ReplayProgress,
    },
    VegetableSellerLoan {
        player: usize,
        action: crate::vegetable_loans::VegetableLoanAction,
        progress: ReplayProgress,
    },
    SkipOysterTurn {
        player: usize,
    },
    SkipWorkTurn {
        player: usize,
        source_card: CardId,
        good: Good,
    },
    ChooseTableConversion {
        player: usize,
        source_card: CardId,
        accept: bool,
    },
    BidAuction {
        player: usize,
        source_card: CardId,
        source_schedule_ordinal: u32,
        target_round: u8,
        food: u32,
    },
    OfferGrain {
        player: usize,
        source_card: CardId,
        buy: bool,
    },
    SelectGrainBuyer {
        player: usize,
        source_card: CardId,
        buyer: Option<usize>,
    },

    Continue {
        player: usize,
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
    PlacePersonOnCard {
        player: usize,
        worker: WorkerRef,
        card: CardId,
    },
    PlaceBetweenRounds {
        player: usize,
        worker: WorkerRef,
        first: String,
        second: String,
    },
    Place {
        player: usize,
        worker: usize,
        space: String,
    },
    PayPitchforkReed {
        player: usize,
        piles: std::collections::BTreeMap<String, u32>,
    },
    ChooseFamilyGrowthDestination {
        player: usize,
        destination: crate::FamilyGrowthDestination,
    },
    PlaceReedHut {
        player: usize,
        space: String,
    },
    MoveFamily {
        player: usize,
        worker: usize,
        source: CardId,
        space: String,
    },
    MovePerson {
        player: usize,
        worker: crate::WorkerRef,
        source: CardId,
        space: String,
    },
    FinishWorkMovements {
        player: usize,
    },
    DeclineCoffeePriority {
        player: usize,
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
    ChooseFarm {
        player: usize,
        plan: farm::FarmPlan,
        room_costs: Vec<cards::RoomCostChoice>,
        wood_substitution: Option<cards::WoodReplacement>,
        wood_carver: Option<wood_carver::FarmDiscount>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        decline_hedge_keeper: bool,
        renovation_cost: Option<cards::HouseCostPlan>,
        construction_payment: Option<crate::construction_payments::ConstructionPaymentReference>,
    },
    ChooseHarvest {
        player: usize,
        source_card: CardId,
        choice: HarvestUse,
    },
    FeedWithClay {
        player: usize,
        source_owner: usize,
        source_card: CardId,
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
        cost: RecordCostChoice,
    },
    ChooseImprovementReplacement {
        player: usize,
        opportunity_index: usize,
    },
    ChooseGovernor {
        player: usize,
        choice: governor::GovernorChoiceWithCost<RecordCostChoice>,
    },
    ChooseCard {
        player: usize,
        card: CardId,
        cost: RecordCostChoice,
    },
    InspectFutureRounds {
        player: usize,
        source_card: CardId,
        progress: ReplayProgress,
    },
    ReorderFutureRounds {
        player: usize,
        source_card: CardId,
        positions: Vec<u8>,
        progress: ReplayProgress,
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
        purchase: crate::immediate_animal_purchase::ImmediateAnimalPurchase,
    },
    ChooseImmediateRemodel {
        player: usize,
        source_card: CardId,
        choice: crate::remodeling::RemodelChoice,
    },
    ChooseCropWithdrawal {
        player: usize,
        source_card: CardId,
        site: Option<SowSite>,
        stack_index: Option<usize>,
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
        selections: Vec<crate::CardConversionSelection>,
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
        selections: Vec<crate::CardConversionSelection>,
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
        choice: crate::CardActionSpaceChoice,
    },
    ChooseFamilyGrowth {
        player: usize,
    },
    ChooseEffect {
        player: usize,
        effect: EffectReference,
    },
    ChooseEffectOption {
        player: usize,
        effect: EffectReference,
        option: EffectOption,
    },
    ChooseOccupationGrantCardFood {
        player: usize,
        effect: EffectReference,
        source: OccupationFeeReference,
        amount: std::num::NonZeroU32,
    },
    ChooseCropBonus {
        player: usize,
        effect: EffectReference,
        crops: Vec<CropSelection>,
    },
    ChooseHarvestOwnField {
        player: usize,
        effect: EffectReference,
        crop: CropSelection,
    },
    ChooseHarvestOtherGrainField {
        player: usize,
        effect: EffectReference,
        source_player: usize,
        site: SowSite,
        /// Zero-based position among the site's live grain crops.
        crop_ordinal: u8,
    },
    ChooseStoredCropConversion {
        player: usize,
        effect: EffectReference,
        method: StoredCropConversionChoice,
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
}
impl<'de> Deserialize<'de> for RecordDecision {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
        enum Input {
            ChooseLateSleep {
                player: usize,
                source_card: CardId,
                sleep: bool,
            },
            ChooseBakingMarker {
                player: usize,
                source_card: CardId,
                space: String,
            },
            ChooseMarkedAction {
                player: usize,
                choice: crate::marked_baking::MarkedActionChoice,
            },
            GrowAdultFamily {
                player: usize,
                source_card: CardId,
                #[serde(default)]
                backyard_corner: Option<crate::farm::CellId>,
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
                source_card: CardId,
                good: Good,
                amount: u32,
            },
            UseStoredGood {
                player: usize,
                source_card: CardId,
                action: crate::stored_goods::StoredGoodAction,
                progress: ReplayProgress,
            },
            VegetableSellerLoan {
                player: usize,
                action: crate::vegetable_loans::VegetableLoanAction,
                progress: ReplayProgress,
            },
            SkipOysterTurn {
                player: usize,
            },
            SkipWorkTurn {
                player: usize,
                source_card: CardId,
                good: Good,
            },
            ChooseTableConversion {
                player: usize,
                source_card: CardId,
                accept: bool,
            },
            BidAuction {
                player: usize,
                source_card: CardId,
                source_schedule_ordinal: u32,
                target_round: u8,
                food: u32,
            },
            OfferGrain {
                player: usize,
                source_card: CardId,
                buy: bool,
            },
            SelectGrainBuyer {
                player: usize,
                source_card: CardId,
                buyer: Option<usize>,
            },

            Continue {
                player: usize,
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
            PlacePersonOnCard {
                player: usize,
                worker: WorkerRef,
                card: CardId,
            },
            PlaceBetweenRounds {
                player: usize,
                worker: WorkerRef,
                first: String,
                second: String,
            },
            Place {
                player: usize,
                worker: usize,
                space: String,
            },
            PayPitchforkReed {
                player: usize,
                piles: std::collections::BTreeMap<String, u32>,
            },
            ChooseFamilyGrowthDestination {
                player: usize,
                destination: crate::FamilyGrowthDestination,
            },
            PlaceReedHut {
                player: usize,
                space: String,
            },
            MoveFamily {
                player: usize,
                worker: usize,
                source: CardId,
                space: String,
            },
            MovePerson {
                player: usize,
                worker: crate::WorkerRef,
                source: CardId,
                space: String,
            },
            FinishWorkMovements {
                player: usize,
            },
            DeclineCoffeePriority {
                player: usize,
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
                construction_payment:
                    Option<crate::construction_payments::ConstructionPaymentReference>,
            },
            ChooseHarvest {
                player: usize,
                source_card: CardId,
                choice: HarvestUse,
            },
            FeedWithClay {
                player: usize,
                source_owner: usize,
                source_card: CardId,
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
                cost: RecordCostChoice,
            },
            ChooseImprovementReplacement {
                player: usize,
                opportunity_index: usize,
            },
            ChooseGovernor {
                player: usize,
                choice: governor::GovernorChoiceWithCost<RecordCostChoice>,
            },
            ChooseCard {
                player: usize,
                card: CardId,
                cost: RecordCostChoice,
            },
            InspectFutureRounds {
                player: usize,
                source_card: CardId,
                progress: ReplayProgress,
            },
            ReorderFutureRounds {
                player: usize,
                source_card: CardId,
                positions: Vec<u8>,
                progress: ReplayProgress,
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
                purchase: crate::immediate_animal_purchase::ImmediateAnimalPurchase,
            },
            ChooseImmediateRemodel {
                player: usize,
                source_card: CardId,
                choice: crate::remodeling::RemodelChoice,
            },
            ChooseCropWithdrawal {
                player: usize,
                source_card: CardId,
                site: Option<SowSite>,
                stack_index: Option<usize>,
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
                selections: Vec<crate::CardConversionSelection>,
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
                selections: Vec<crate::CardConversionSelection>,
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
                choice: crate::CardActionSpaceChoice,
            },
            ChooseFamilyGrowth {
                player: usize,
            },
            ChooseEffect {
                player: usize,
                effect: EffectReference,
            },
            ChooseEffectOption {
                player: usize,
                effect: EffectReference,
                option: EffectOption,
            },
            ChooseOccupationGrantCardFood {
                player: usize,
                effect: EffectReference,
                source: OccupationFeeReference,
                amount: std::num::NonZeroU32,
            },
            ChooseCropBonus {
                player: usize,
                effect: EffectReference,
                crops: Vec<CropSelection>,
            },
            ChooseHarvestOwnField {
                player: usize,
                effect: EffectReference,
                crop: CropSelection,
            },
            ChooseHarvestOtherGrainField {
                player: usize,
                effect: EffectReference,
                source_player: usize,
                site: SowSite,
                crop_ordinal: u8,
            },
            ChooseStoredCropConversion {
                player: usize,
                effect: EffectReference,
                method: StoredCropConversionChoice,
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
        }
        Ok(match Input::deserialize(deserializer)? {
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
            Input::ChooseLateSleep {
                player,
                source_card,
                sleep,
            } => Self::ChooseLateSleep {
                player,
                source_card,
                sleep,
            },
            Input::GrowAdultFamily {
                player,
                source_card,
                backyard_corner,
                field_shelter,
            } => Self::GrowAdultFamily {
                player,
                source_card,
                backyard_corner,
                field_shelter,
            },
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
                source_card,
                good,
                amount,
            } => Self::ReturnPersonalGood {
                player,
                source_card,
                good,
                amount,
            },
            Input::VegetableSellerLoan {
                player,
                action,
                progress,
            } => Self::VegetableSellerLoan {
                player,
                action,
                progress,
            },
            Input::UseStoredGood {
                player,
                source_card,
                action,
                progress,
            } => Self::UseStoredGood {
                player,
                source_card,
                action,
                progress,
            },
            Input::SkipOysterTurn { player } => Self::SkipOysterTurn { player },
            Input::SkipWorkTurn {
                player,
                source_card,
                good,
            } => Self::SkipWorkTurn {
                player,
                source_card,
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
                source_card,
                accept,
            } => Self::ChooseTableConversion {
                player,
                source_card,
                accept,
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
            Input::BidAuction {
                player,
                source_card,
                source_schedule_ordinal,
                target_round,
                food,
            } => Self::BidAuction {
                player,
                source_card,
                source_schedule_ordinal,
                target_round,
                food,
            },
            Input::OfferGrain {
                player,
                source_card,
                buy,
            } => Self::OfferGrain {
                player,
                source_card,
                buy,
            },
            Input::SelectGrainBuyer {
                player,
                source_card,
                buyer,
            } => Self::SelectGrainBuyer {
                player,
                source_card,
                buyer,
            },
            Input::Continue { player } => Self::Continue { player },
            Input::PayPitchforkReed { player, piles } => Self::PayPitchforkReed { player, piles },
            Input::ChooseFamilyGrowthDestination {
                player,
                destination,
            } => Self::ChooseFamilyGrowthDestination {
                player,
                destination,
            },
            Input::PlaceReedHut { player, space } => Self::PlaceReedHut { player, space },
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
            Input::PlaceGuest {
                player,
                guest,
                space,
            } => Self::PlaceGuest {
                player,
                guest,
                space,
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
            Input::Place {
                player,
                worker,
                space,
            } => Self::Place {
                player,
                worker,
                space,
            },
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
                source_card,
                choice,
            } => Self::ChooseHarvest {
                player,
                source_card,
                choice,
            },
            Input::Feed { player, food } => Self::Feed { player, food },
            Input::FeedWithClay {
                player,
                source_owner,
                source_card,
                worker,
                food,
            } => Self::FeedWithClay {
                player,
                source_owner,
                source_card,
                worker,
                food,
            },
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
                progress,
            } => Self::InspectFutureRounds {
                player,
                source_card,
                progress,
            },
            Input::ReorderFutureRounds {
                player,
                source_card,
                positions,
                progress,
            } => Self::ReorderFutureRounds {
                player,
                source_card,
                positions,
                progress,
            },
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
                site,
                stack_index,
                amount,
            } => Self::ChooseCropWithdrawal {
                player,
                source_card,
                site,
                stack_index,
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
            Input::ChooseEffect { player, effect } => Self::ChooseEffect { player, effect },
            Input::ChooseEffectOption {
                option: EffectOption::PlaceCrops { .. },
                ..
            } => {
                return Err(serde::de::Error::custom(
                    "public crop bonus selection requires cultivation sites",
                ));
            }
            Input::ChooseEffectOption {
                option:
                    EffectOption::HarvestOtherGrainField { .. } | EffectOption::HarvestOwnField { .. },
                ..
            } => {
                return Err(serde::de::Error::custom(
                    "public field selection requires a cultivation site",
                ));
            }
            Input::ChooseEffectOption {
                option: EffectOption::ConvertStoredCrop { .. },
                ..
            } => {
                return Err(serde::de::Error::custom(
                    "public stored-crop conversion requires a semantic method",
                ));
            }
            Input::ChooseEffectOption {
                option: EffectOption::OccupationGrantCardFood { .. },
                ..
            } => {
                return Err(serde::de::Error::custom(
                    "public occupation payment requires a semantic source",
                ));
            }
            Input::ChooseEffectOption {
                player,
                effect,
                option,
            } => Self::ChooseEffectOption {
                player,
                effect,
                option,
            },
            Input::ChooseOccupationGrantCardFood {
                player,
                effect,
                source,
                amount,
            } => Self::ChooseOccupationGrantCardFood {
                player,
                effect,
                source,
                amount,
            },
            Input::ChooseCropBonus {
                player,
                effect,
                crops,
            } => Self::ChooseCropBonus {
                player,
                effect,
                crops,
            },
            Input::ChooseHarvestOwnField {
                player,
                effect,
                crop,
            } => Self::ChooseHarvestOwnField {
                player,
                effect,
                crop,
            },
            Input::ChooseHarvestOtherGrainField {
                player,
                effect,
                source_player,
                site,
                crop_ordinal,
            } => Self::ChooseHarvestOtherGrainField {
                player,
                effect,
                source_player,
                site,
                crop_ordinal,
            },
            Input::ChooseStoredCropConversion {
                player,
                effect,
                method,
            } => Self::ChooseStoredCropConversion {
                player,
                effect,
                method,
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
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordedDecision {
    /// Provenance retained from the original accepted command. Replay does not
    /// use it as an idempotency key or to derive event IDs.
    pub id: String,
    pub command: RecordDecision,
    /// Provenance only. Replay uses a forward-only internal execution source.
    pub source: CommandSource,
}

/// Setup plus the surviving decisions needed to reproduce play.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameRecord {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules_revision: Option<String>,
    pub seed: u64,
    pub decks: Vec<Deck>,
    pub starting_player: usize,
    pub commands: Vec<RecordedDecision>,
}

/// Read-only result of public-record replay.
///
/// It intentionally exposes observation, validation, and stable re-export, but
/// no mutable Game API and therefore no Undo or command resend state.
#[derive(Debug, Clone)]
pub struct ReplayResult {
    game: Game,
    record: GameRecord,
}

impl ReplayResult {
    pub fn observe(&self, viewer: usize) -> Result<Observation, RuleError> {
        self.game.observe_bot(viewer)
    }

    pub fn record(&self) -> GameRecord {
        self.record.clone()
    }

    pub fn validate(&self) -> Result<(), RuleError> {
        self.game.validate()
    }

    #[cfg(test)]
    pub(crate) fn game(&self) -> &Game {
        &self.game
    }
}

fn invalid_record(message: impl Into<String>) -> RuleError {
    RuleError::InvalidRecord(message.into())
}

fn physical_card_reference(
    game: &Game,
    source: crate::occupation_sources::PhysicalRuleSource,
) -> Result<PhysicalCardReference, RuleError> {
    let played = game
        .state
        .card_table
        .successful_plays()
        .find(|played| {
            played.card == source.card
                && played.owner == source.owner
                && played.event_id == source.activation_event_id
        })
        .ok_or_else(|| invalid_record("physical source has no successful play"))?;
    Ok(PhysicalCardReference {
        card: source.card,
        owner: source.owner,
        round: played.round,
    })
}
fn record_occupation_source(
    game: &Game,
    source: crate::occupation_sources::RuleSource,
) -> Result<OccupationFeeReference, RuleError> {
    Ok(match source {
        crate::occupation_sources::RuleSource::Physical { source } => {
            OccupationFeeReference::Physical {
                source: physical_card_reference(game, source)?,
            }
        }
        crate::occupation_sources::RuleSource::Borrowed { source } => {
            OccupationFeeReference::Borrowed {
                jack: physical_card_reference(game, source.jack)?,
                copied: physical_card_reference(game, source.copied)?,
            }
        }
    })
}
fn record_cost_choice(game: &Game, cost: &CostChoice) -> Result<RecordCostChoice, RuleError> {
    cost.clone()
        .try_map_source(&mut |source| record_occupation_source(game, source))
}

fn one_matching_key(
    candidates: impl IntoIterator<Item = (EffectReference, BoundaryKey)>,
    expected: &EffectReference,
) -> Result<BoundaryKey, RuleError> {
    let mut matches = candidates
        .into_iter()
        .filter_map(|(reference, key)| (&reference == expected).then_some(key));
    let Some(key) = matches.next() else {
        return Err(invalid_record(
            "effect reference is not currently available",
        ));
    };
    if matches.next().is_some() {
        return Err(invalid_record("effect reference is ambiguous"));
    }
    Ok(key)
}

impl Game {
    fn resolve_occupation_source(
        &self,
        reference: OccupationFeeReference,
    ) -> Result<crate::occupation_sources::RuleSource, RuleError> {
        let card = match reference {
            OccupationFeeReference::Physical { source } => source.card,
            OccupationFeeReference::Borrowed { copied, .. } => copied.card,
        };
        if !matches!(card, CardId::TeacherOfNations | CardId::Investor)
            && !crate::headmaster::is_occupation_food_source(card)
        {
            return Err(invalid_record("unsupported occupation payment source"));
        }
        let mut sources = (0..PLAYER_COUNT)
            .filter_map(|user| self.state.card_table.rule_source(user, card))
            .filter(|source| self.state.card_table.rule_source_live(*source))
            .filter(|source| {
                card != CardId::TeacherOfNations
                    || self
                        .state
                        .card_table
                        .validate_occupation_fee_discount(&CostChoice::OccupationFeeDiscount {
                            source: *source,
                        })
                        .is_ok()
            })
            .filter(|source| match (reference, *source) {
                (
                    OccupationFeeReference::Physical { source: expected },
                    crate::occupation_sources::RuleSource::Physical { source },
                ) => physical_card_reference(self, source).is_ok_and(|actual| actual == expected),
                (
                    OccupationFeeReference::Borrowed { jack, copied },
                    crate::occupation_sources::RuleSource::Borrowed { source },
                ) => {
                    physical_card_reference(self, source.jack).is_ok_and(|actual| actual == jack)
                        && physical_card_reference(self, source.copied)
                            .is_ok_and(|actual| actual == copied)
                }
                _ => false,
            });
        let source = sources
            .next()
            .ok_or_else(|| invalid_record("occupation fee source is unavailable"))?;
        if sources.next().is_some() {
            return Err(invalid_record("occupation fee source is ambiguous"));
        }
        Ok(source)
    }
    fn resolve_cost_choice(&self, cost: &RecordCostChoice) -> Result<CostChoice, RuleError> {
        cost.clone()
            .try_map_source(&mut |reference| self.resolve_occupation_source(reference))
    }

    fn effect_reference(
        &self,
        player: usize,
        key: BoundaryKey,
    ) -> Result<EffectReference, RuleError> {
        if let Some((_, source_card, key)) = self
            .during_ability_sources()
            .into_iter()
            .chain(self.action_advance_settlement_source())
            .chain(self.monastic_guest_effect_source())
            .find(|(_, _, candidate)| *candidate == key)
        {
            return Ok(EffectReference::Ability {
                source_card,
                ability_index: key
                    .ability_index()
                    .ok_or_else(|| invalid_record("ongoing effect is not an ability"))?,
            });
        }
        let timing = self
            .timing_observation()
            .ok_or_else(|| invalid_record("effect decision is outside a timing window"))?;
        // Private hand keys are visible only to the player making this decision.
        // Reject a foreign command before looking up the guessed card identity.
        if matches!(key, BoundaryKey::HandAbility { .. }) && timing.player != player {
            return Err(invalid_record(
                "hand effect decision does not belong to this player",
            ));
        }
        let choice = timing
            .choices
            .iter()
            .find(|choice| choice.key == key)
            .ok_or_else(|| invalid_record("effect key is not an available candidate"))?;
        Ok(match key {
            BoundaryKey::SharedConversion { .. } => EffectReference::SharedConversion {
                source_card: choice.source_card,
            },
            BoundaryKey::Ability { ability_index, .. }
            | BoundaryKey::BorrowedAbility { ability_index, .. } => EffectReference::Ability {
                source_card: choice.source_card,
                ability_index,
            },
            BoundaryKey::HandAbility {
                card,
                ability_index,
            } => EffectReference::HandAbility {
                source_card: card,
                ability_index,
            },
            BoundaryKey::Reservation { id } => {
                let reservation = self
                    .state
                    .card_table
                    .reservations()
                    .find(|reservation| reservation.id == id)
                    .ok_or_else(|| invalid_record("reservation candidate no longer exists"))?;
                EffectReference::ScheduledReceive {
                    source_card: reservation.source,
                    source_schedule_ordinal: reservation.source_schedule_ordinal,
                    target_round: reservation.round,
                }
            }
        })
    }

    fn resolve_effect_reference(
        &self,
        player: usize,
        expected: &EffectReference,
    ) -> Result<BoundaryKey, RuleError> {
        let during = self
            .during_ability_sources()
            .into_iter()
            .chain(self.action_advance_settlement_source())
            .chain(self.monastic_guest_effect_source())
            .filter_map(|(owner, source_card, key)| {
                let ability_index = key.ability_index()?;
                (owner == player).then_some((
                    EffectReference::Ability {
                        source_card,
                        ability_index,
                    },
                    key,
                ))
            });
        if let Ok(key) = one_matching_key(during, expected) {
            return Ok(key);
        }
        let timing = self
            .timing_observation()
            .ok_or_else(|| invalid_record("effect decision is outside a timing window"))?;
        if timing.player != player {
            return Err(invalid_record(format!(
                "effect decision belongs to player {}, not {player}",
                timing.player
            )));
        }
        let candidates = timing
            .choices
            .iter()
            .map(|choice| {
                self.effect_reference(player, choice.key)
                    .map(|r| (r, choice.key))
            })
            .collect::<Result<Vec<_>, _>>()?;
        one_matching_key(candidates, expected)
    }

    /// Converts a live command into its runtime-ID-free public decision form.
    pub fn record_decision(&self, command: &Command) -> Result<Option<RecordDecision>, RuleError> {
        Ok(Some(match command {
            Command::ChooseBakingMarker {
                player,
                source_card,
                space,
            } => RecordDecision::ChooseBakingMarker {
                player: *player,
                source_card: *source_card,
                space: space.clone(),
            },
            Command::ChooseMarkedAction { player, choice } => RecordDecision::ChooseMarkedAction {
                player: *player,
                choice: *choice,
            },
            Command::GrowAdultFamily {
                player,
                source,
                backyard_corner,
                field_shelter,
            } => RecordDecision::GrowAdultFamily {
                player: *player,
                source_card: source.card(),
                backyard_corner: *backyard_corner,
                field_shelter: *field_shelter,
            },
            Command::ActivateTemporaryGuest {
                player,
                card,
                animal,
            } => RecordDecision::ActivateTemporaryGuest {
                player: *player,
                card: *card,
                animal: *animal,
            },
            Command::CommitTemporaryGuest { player, card } => {
                RecordDecision::CommitTemporaryGuest {
                    player: *player,
                    card: *card,
                }
            }
            Command::PassOptionalGuestTurn { player } => {
                RecordDecision::PassOptionalGuestTurn { player: *player }
            }
            Command::ChooseLateSleep {
                player,
                source,
                sleep,
            } => RecordDecision::ChooseLateSleep {
                player: *player,
                source_card: source.card(),
                sleep: *sleep,
            },
            Command::ReturnChoirBoyResource {
                player,
                good,
                amount,
            } => RecordDecision::ReturnChoirBoyResource {
                player: *player,
                good: *good,
                amount: *amount,
            },
            Command::ReturnPersonalGood {
                player,
                source,
                good,
                amount,
            } => RecordDecision::ReturnPersonalGood {
                player: *player,
                source_card: source.card(),
                good: *good,
                amount: *amount,
            },
            Command::VegetableSellerLoan { player, action } => {
                RecordDecision::VegetableSellerLoan {
                    player: *player,
                    action: *action,
                    progress: self.replay_progress(),
                }
            }
            Command::UseStoredGood {
                player,
                source,
                action,
            } => RecordDecision::UseStoredGood {
                player: *player,
                source_card: source.card,
                action: *action,
                progress: self.replay_progress(),
            },
            Command::SkipOysterTurn { player } => {
                RecordDecision::SkipOysterTurn { player: *player }
            }
            Command::SkipWorkTurn {
                player,
                source,
                good,
            } => RecordDecision::SkipWorkTurn {
                player: *player,
                source_card: source.card(),
                good: *good,
            },
            Command::PlacePersonOnCard {
                player,
                worker,
                card,
            } => RecordDecision::PlacePersonOnCard {
                player: *player,
                worker: *worker,
                card: *card,
            },
            Command::PayPitchforkReed { player, piles } => RecordDecision::PayPitchforkReed {
                player: *player,
                piles: piles.clone(),
            },
            Command::ChooseFamilyGrowthDestination {
                player,
                destination,
            } => RecordDecision::ChooseFamilyGrowthDestination {
                player: *player,
                destination: *destination,
            },
            Command::PlaceReedHut { player, space } => RecordDecision::PlaceReedHut {
                player: *player,
                space: space.clone(),
            },
            Command::MoveFamily {
                player,
                worker,
                source,
                space,
            } => RecordDecision::MoveFamily {
                player: *player,
                worker: *worker,
                source: *source,
                space: space.clone(),
            },
            Command::MovePerson {
                player,
                worker,
                source,
                space,
            } => RecordDecision::MovePerson {
                player: *player,
                worker: *worker,
                source: *source,
                space: space.clone(),
            },
            Command::FinishWorkMovements { player } => {
                RecordDecision::FinishWorkMovements { player: *player }
            }
            Command::DeclineCoffeePriority { player } => {
                RecordDecision::DeclineCoffeePriority { player: *player }
            }
            Command::PlaceGuest {
                player,
                guest,
                space,
            } => RecordDecision::PlaceGuest {
                player: *player,
                guest: *guest,
                space: space.clone(),
            },
            Command::ChooseDelayedGuest {
                player,
                guest,
                use_guest,
            } => RecordDecision::ChooseDelayedGuest {
                player: *player,
                guest: *guest,
                use_guest: *use_guest,
            },
            Command::PlaceBetweenRounds {
                player,
                worker,
                first,
                second,
            } => RecordDecision::PlaceBetweenRounds {
                player: *player,
                worker: *worker,
                first: first.clone(),
                second: second.clone(),
            },
            Command::Place {
                player,
                worker,
                space,
            } => RecordDecision::Place {
                player: *player,
                worker: *worker,
                space: space.clone(),
            },
            Command::Advance => match self.optional_continuation_player() {
                Some(player) => RecordDecision::Continue { player },
                None => return Ok(None),
            },
            Command::Undo { .. } => return Ok(None),
            Command::ChooseFarm {
                decline_hedge_keeper,
                construction_payment,
                wood_substitution,
                wood_carver,
                renovation_cost,
                player,
                plan,
                room_costs,
            } => RecordDecision::ChooseFarm {
                decline_hedge_keeper: *decline_hedge_keeper,
                construction_payment: construction_payment.map(Into::into),
                wood_substitution: *wood_substitution,
                wood_carver: *wood_carver,
                renovation_cost: *renovation_cost,
                player: *player,
                plan: plan.clone(),
                room_costs: room_costs.clone(),
            },
            Command::ChooseHarvest {
                player,
                receipt,
                choice,
            } => RecordDecision::ChooseHarvest {
                player: *player,
                source_card: match receipt.source {
                    CropStackRef::Card { card, .. } => card,
                    _ => return Err(invalid_record("harvest choice must name a card source")),
                },
                choice: *choice,
            },
            Command::Feed { player, food } => RecordDecision::Feed {
                player: *player,
                food: *food,
            },
            Command::FeedWithClay {
                player,
                source,
                worker,
                food,
            } => RecordDecision::FeedWithClay {
                player: *player,
                source_owner: source.owner,
                source_card: source.card,
                worker: *worker,
                food: *food,
            },
            Command::ConvertRaw {
                player,
                good,
                amount,
            } => RecordDecision::ConvertRaw {
                player: *player,
                good: *good,
                amount: *amount,
            },
            Command::ChooseFenceMarker {
                player,
                source_card,
                space,
            } => RecordDecision::ChooseFenceMarker {
                player: *player,
                source_card: *source_card,
                space: space.clone(),
            },
            Command::UseSchoolhouse { player } => {
                RecordDecision::UseSchoolhouse { player: *player }
            }
            Command::ChooseRandomOccupation { player, cost } => {
                RecordDecision::ChooseRandomOccupation {
                    player: *player,
                    cost: record_cost_choice(self, cost)?,
                }
            }
            Command::ChooseImprovementReplacement {
                player,
                opportunity_index,
            } => RecordDecision::ChooseImprovementReplacement {
                player: *player,
                opportunity_index: *opportunity_index,
            },
            Command::ChooseGovernor { player, choice } => RecordDecision::ChooseGovernor {
                player: *player,
                choice: choice
                    .clone()
                    .try_map_cost(|cost| record_cost_choice(self, &cost))?,
            },
            Command::ChooseCard { player, card, cost } => {
                if let Some((owner, _, pair)) = self.governor_grant() {
                    let position = pair
                        .iter()
                        .position(|kept| kept == card)
                        .filter(|_| owner == *player)
                        .ok_or_else(|| {
                            invalid_record("occupation is outside Governor's kept pair")
                        })?;
                    RecordDecision::ChooseGovernor {
                        player: *player,
                        choice: governor::GovernorChoiceWithCost::Play {
                            position: position as u8,
                            cost: record_cost_choice(self, cost)?,
                        },
                    }
                } else {
                    RecordDecision::ChooseCard {
                        player: *player,
                        card: *card,
                        cost: record_cost_choice(self, cost)?,
                    }
                }
            }
            Command::InspectFutureRounds {
                player,
                source_card,
            } => RecordDecision::InspectFutureRounds {
                player: *player,
                source_card: *source_card,
                progress: self.replay_progress(),
            },
            Command::ReorderFutureRounds { player, order } => RecordDecision::ReorderFutureRounds {
                player: *player,
                source_card: order.expected.source.card(),
                positions: order.positions.clone(),
                progress: self.replay_progress(),
            },
            Command::ChooseFutureRoundOrder { player, order } => {
                RecordDecision::ChooseFutureRoundOrder {
                    player: *player,
                    order: *order,
                }
            }
            Command::ChooseImmediateCardEffect {
                player,
                source_card,
                option,
            } => RecordDecision::ChooseImmediateCardEffect {
                player: *player,
                source_card: *source_card,
                option: option.clone(),
            },
            Command::ChooseImmediateAnimalPurchase {
                player,
                source_card,
                purchase,
            } => RecordDecision::ChooseImmediateAnimalPurchase {
                player: *player,
                source_card: *source_card,
                purchase: purchase.clone(),
            },
            Command::ChooseImmediateRemodel {
                player,
                source_card,
                choice,
            } => RecordDecision::ChooseImmediateRemodel {
                player: *player,
                source_card: *source_card,
                choice: *choice,
            },
            Command::ChooseCropWithdrawal {
                player,
                source_card,
                source,
                amount,
            } => {
                let site = source
                    .map(|source| {
                        self.crop_site(*player, source)
                            .ok_or_else(|| invalid_record("crop withdrawal site is unavailable"))
                    })
                    .transpose()?;
                let stack_index = source
                    .map(|source| {
                        self.crop_withdrawal_observation()
                            .and_then(|choice| {
                                choice
                                    .stacks
                                    .iter()
                                    .position(|stack| stack.source == source)
                            })
                            .ok_or_else(|| invalid_record("crop withdrawal source is unavailable"))
                    })
                    .transpose()?;
                RecordDecision::ChooseCropWithdrawal {
                    player: *player,
                    source_card: *source_card,
                    site,
                    stack_index,
                    amount: *amount,
                }
            }
            Command::ConvertCard {
                player,
                card,
                recipe_index,
                units,
            } => RecordDecision::ConvertCard {
                player: *player,
                card: *card,
                recipe_index: *recipe_index,
                units: *units,
            },
            Command::ConvertCardBatch { player, selections } => RecordDecision::ConvertCardBatch {
                player: *player,
                selections: selections.clone(),
            },
            Command::ChooseAnimal { player, choice } => RecordDecision::ChooseAnimal {
                player: *player,
                choice: *choice,
            },
            Command::ChooseHousing { player, plan } => RecordDecision::ChooseHousing {
                player: *player,
                plan: plan.clone(),
            },
            Command::BeginBake {
                player,
                card,
                recipe_index,
                units,
            } => RecordDecision::BeginBake {
                player: *player,
                card: *card,
                recipe_index: *recipe_index,
                units: *units,
            },
            Command::BeginBakeBatch { player, selections } => RecordDecision::BeginBakeBatch {
                player: *player,
                selections: selections.clone(),
            },
            Command::FinishBake { player } => RecordDecision::FinishBake { player: *player },
            Command::ConvertForcedGrain { player, amount } => RecordDecision::ConvertForcedGrain {
                player: *player,
                amount: *amount,
            },
            Command::FinishAction { player } => RecordDecision::FinishAction { player: *player },
            Command::ChooseCardActionSpace { player, choice } => {
                RecordDecision::ChooseCardActionSpace {
                    player: *player,
                    choice: *choice,
                }
            }
            Command::ChooseTravelingPlayers { player } => {
                RecordDecision::ChooseTravelingPlayers { player: *player }
            }
            Command::ChooseFamilyGrowth { player } => {
                RecordDecision::ChooseFamilyGrowth { player: *player }
            }
            Command::ChooseTableConversion {
                player,
                offer,
                accept,
            } => RecordDecision::ChooseTableConversion {
                player: *player,
                source_card: offer.source.card,
                accept: *accept,
            },
            Command::BidAuction {
                player,
                auction,
                food,
            } => {
                let r = self
                    .state
                    .card_table
                    .reservations()
                    .find(|r| r.id == auction.reservation_id)
                    .ok_or_else(|| invalid_record("auction lot no longer exists"))?;
                RecordDecision::BidAuction {
                    player: *player,
                    source_card: r.source,
                    source_schedule_ordinal: r.source_schedule_ordinal,
                    target_round: r.round,
                    food: *food,
                }
            }
            Command::OfferGrain { player, sale, buy } => RecordDecision::OfferGrain {
                player: *player,
                source_card: sale.source_card,
                buy: *buy,
            },
            Command::SelectGrainBuyer {
                player,
                sale,
                buyer,
            } => RecordDecision::SelectGrainBuyer {
                player: *player,
                source_card: sale.source_card,
                buyer: *buyer,
            },
            Command::ChooseEffect { player, key } => RecordDecision::ChooseEffect {
                player: *player,
                effect: self.effect_reference(*player, *key)?,
            },
            Command::ChooseEffectOption {
                player,
                key,
                option: EffectOption::PlaceCrops { stacks },
            } => RecordDecision::ChooseCropBonus {
                player: *player,
                effect: self.effect_reference(*player, *key)?,
                crops: stacks
                    .iter()
                    .map(|&source| CropSelection::capture(self, *player, source))
                    .collect::<Result<_, _>>()?,
            },
            Command::ChooseEffectOption {
                player,
                key,
                option: EffectOption::HarvestOwnField { source },
            } => RecordDecision::ChooseHarvestOwnField {
                player: *player,
                effect: self.effect_reference(*player, *key)?,
                crop: CropSelection::capture(self, *player, *source)?,
            },
            Command::ChooseEffectOption {
                player,
                key,
                option:
                    EffectOption::HarvestOtherGrainField {
                        player: source_player,
                        source,
                    },
            } => {
                let site = self
                    .crop_site(*source_player, *source)
                    .ok_or_else(|| invalid_record("crop cultivation site is unavailable"))?;
                let crop_ordinal = self
                    .other_grain_fields(*player)
                    .into_iter()
                    .filter(|&(owner, current)| {
                        owner == *source_player && self.crop_site(owner, current) == Some(site)
                    })
                    .position(|(_, current)| current == *source)
                    .and_then(|position| u8::try_from(position).ok())
                    .ok_or_else(|| invalid_record("opponent grain crop is unavailable"))?;
                RecordDecision::ChooseHarvestOtherGrainField {
                    player: *player,
                    effect: self.effect_reference(*player, *key)?,
                    source_player: *source_player,
                    site,
                    crop_ordinal,
                }
            }
            Command::ChooseEffectOption {
                player,
                key,
                option: EffectOption::ConvertStoredCrop { method },
            } => RecordDecision::ChooseStoredCropConversion {
                player: *player,
                effect: self.effect_reference(*player, *key)?,
                method: StoredCropConversionChoice::from(method),
            },
            Command::ChooseEffectOption {
                player,
                key,
                option: EffectOption::OccupationGrantCardFood { payment },
            } => RecordDecision::ChooseOccupationGrantCardFood {
                player: *player,
                effect: self.effect_reference(*player, *key)?,
                source: record_occupation_source(self, payment.source)?,
                amount: payment.amount,
            },
            Command::ChooseEffectOption {
                player,
                key,
                option,
            } => RecordDecision::ChooseEffectOption {
                player: *player,
                effect: self.effect_reference(*player, *key)?,
                option: option.clone(),
            },
            Command::FinishTiming { player } => RecordDecision::FinishTiming { player: *player },
            Command::ChooseEarlyBreeding { player, offspring } => {
                RecordDecision::ChooseEarlyBreeding {
                    player: *player,
                    offspring: offspring.clone(),
                }
            }
            Command::ChooseBreeding {
                player,
                offspring,
                placements,
            } => RecordDecision::ChooseBreeding {
                player: *player,
                offspring: offspring.clone(),
                placements: placements.clone(),
            },
        }))
    }
}

impl RecordDecision {
    /// Resolves semantic references against the candidates in the live state.
    pub fn resolve(&self, game: &Game) -> Result<Command, RuleError> {
        Ok(match self {
            Self::ChooseBakingMarker {
                player,
                source_card,
                space,
            } => Command::ChooseBakingMarker {
                player: *player,
                source_card: *source_card,
                space: space.clone(),
            },
            Self::ChooseMarkedAction { player, choice } => Command::ChooseMarkedAction {
                player: *player,
                choice: *choice,
            },
            Self::ChooseLateSleep {
                player,
                source_card,
                sleep,
            } => Command::ChooseLateSleep {
                player: *player,
                sleep: *sleep,
                source: game
                    .state
                    .card_table
                    .rule_source(*player, *source_card)
                    .ok_or_else(|| invalid_record("late sleep source unavailable"))?,
            },
            Self::GrowAdultFamily {
                player,
                source_card,
                backyard_corner,
                field_shelter,
            } => Command::GrowAdultFamily {
                player: *player,
                backyard_corner: *backyard_corner,
                field_shelter: *field_shelter,
                source: game
                    .state
                    .card_table
                    .rule_source(*player, *source_card)
                    .ok_or_else(|| invalid_record("adult growth source is unavailable"))?,
            },
            Self::ActivateTemporaryGuest {
                player,
                card,
                animal,
            } => Command::ActivateTemporaryGuest {
                player: *player,
                card: *card,
                animal: *animal,
            },
            Self::CommitTemporaryGuest { player, card } => Command::CommitTemporaryGuest {
                player: *player,
                card: *card,
            },
            Self::PassOptionalGuestTurn { player } => {
                Command::PassOptionalGuestTurn { player: *player }
            }
            Self::ReturnChoirBoyResource {
                player,
                good,
                amount,
            } => Command::ReturnChoirBoyResource {
                player: *player,
                good: *good,
                amount: *amount,
            },
            Self::ReturnPersonalGood {
                player,
                source_card,
                good,
                amount,
            } => Command::ReturnPersonalGood {
                player: *player,
                source: game
                    .state
                    .card_table
                    .rule_source(*player, *source_card)
                    .ok_or_else(|| invalid_record("personal return source is unavailable"))?,
                good: *good,
                amount: *amount,
            },
            Self::VegetableSellerLoan {
                player,
                action,
                progress,
            } => {
                let command = Command::VegetableSellerLoan {
                    player: *player,
                    action: *action,
                };
                if game.replay_progress() != *progress
                    || !game.vegetable_loan_choices(*player).contains(&command)
                {
                    return Err(invalid_record("vegetable loan choice is unavailable"));
                }
                command
            }
            Self::UseStoredGood {
                player,
                source_card,
                action,
                progress,
            } => {
                if game.replay_progress() != *progress {
                    return Err(invalid_record("stored-good progress changed"));
                }
                game.legal_actions_for(*player)?
                    .into_iter()
                    .find(|command| {
                        matches!(command, Command::UseStoredGood { source, action: candidate, .. }
                            if source.card == *source_card && candidate == action)
                    })
                    .ok_or_else(|| invalid_record("stored-good action is unavailable"))?
            }
            Self::SkipOysterTurn { player } => Command::SkipOysterTurn { player: *player },
            Self::SkipWorkTurn {
                player,
                source_card,
                good,
            } => game
                .skip_work_turn_choices(*player)
                .into_iter()
                .find(|command| {
                    matches!(command, Command::SkipWorkTurn { source, good: choice, .. }
                        if source.card() == *source_card && choice == good)
                })
                .ok_or_else(|| invalid_record("work-turn skip is unavailable"))?,
            Self::PlacePersonOnCard {
                player,
                worker,
                card,
            } => Command::PlacePersonOnCard {
                player: *player,
                worker: *worker,
                card: *card,
            },
            Self::Continue { player } => {
                check_player(*player)?;
                if game.optional_continuation_player() != Some(*player) {
                    return Err(invalid_record(
                        "continue does not belong to this optional opportunity",
                    ));
                }
                Command::Advance
            }
            Self::PayPitchforkReed { player, piles } => Command::PayPitchforkReed {
                player: *player,
                piles: piles.clone(),
            },
            Self::ChooseFamilyGrowthDestination {
                player,
                destination,
            } => Command::ChooseFamilyGrowthDestination {
                player: *player,
                destination: *destination,
            },
            Self::PlaceReedHut { player, space } => Command::PlaceReedHut {
                player: *player,
                space: space.clone(),
            },
            Self::MoveFamily {
                player,
                worker,
                source,
                space,
            } => Command::MoveFamily {
                player: *player,
                worker: *worker,
                source: *source,
                space: space.clone(),
            },
            Self::MovePerson {
                player,
                worker,
                source,
                space,
            } => Command::MovePerson {
                player: *player,
                worker: *worker,
                source: *source,
                space: space.clone(),
            },
            Self::FinishWorkMovements { player } => {
                Command::FinishWorkMovements { player: *player }
            }
            Self::DeclineCoffeePriority { player } => {
                Command::DeclineCoffeePriority { player: *player }
            }
            Self::PlaceGuest {
                player,
                guest,
                space,
            } => Command::PlaceGuest {
                player: *player,
                guest: *guest,
                space: space.clone(),
            },
            Self::ChooseDelayedGuest {
                player,
                guest,
                use_guest,
            } => Command::ChooseDelayedGuest {
                player: *player,
                guest: *guest,
                use_guest: *use_guest,
            },
            Self::PlaceBetweenRounds {
                player,
                worker,
                first,
                second,
            } => Command::PlaceBetweenRounds {
                player: *player,
                worker: *worker,
                first: first.clone(),
                second: second.clone(),
            },
            Self::Place {
                player,
                worker,
                space,
            } => Command::Place {
                player: *player,
                worker: *worker,
                space: space.clone(),
            },
            Self::ChooseFarm {
                decline_hedge_keeper,
                construction_payment,
                wood_substitution,
                wood_carver,
                renovation_cost,
                player,
                plan,
                room_costs,
            } => Command::ChooseFarm {
                decline_hedge_keeper: *decline_hedge_keeper,
                construction_payment: construction_payment
                    .map(|reference| reference.resolve(game, *player))
                    .transpose()?,
                wood_substitution: *wood_substitution,
                wood_carver: *wood_carver,
                renovation_cost: *renovation_cost,
                player: *player,
                plan: plan.clone(),
                room_costs: room_costs.clone(),
            },
            Self::ChooseHarvest {
                player,
                source_card,
                choice,
            } => {
                let pending = game
                    .harvest_observation()
                    .ok_or_else(|| invalid_record("no pending card harvest"))?;
                if pending.player != *player
                    || !matches!(pending.receipt.source, CropStackRef::Card { card, .. } if card == *source_card)
                {
                    return Err(invalid_record("card harvest belongs to another source"));
                }
                Command::ChooseHarvest {
                    player: *player,
                    receipt: pending.receipt,
                    choice: *choice,
                }
            }
            Self::Feed { player, food } => Command::Feed {
                player: *player,
                food: *food,
            },
            Self::FeedWithClay {
                player,
                source_owner,
                source_card,
                worker,
                food,
            } => game
                .legal_actions()
                .into_iter()
                .find(|command| {
                    matches!(command,
                        Command::FeedWithClay {
                            player: actor,
                            source,
                            worker: person,
                            food: payment,
                        } if actor == player && source.owner == *source_owner
                            && source.card == *source_card && person == worker && payment == food
                    )
                })
                .ok_or_else(|| invalid_record("clay feeding source or person is unavailable"))?,
            Self::ConvertRaw {
                player,
                good,
                amount,
            } => Command::ConvertRaw {
                player: *player,
                good: *good,
                amount: *amount,
            },
            Self::ChooseFenceMarker {
                player,
                source_card,
                space,
            } => Command::ChooseFenceMarker {
                player: *player,
                source_card: *source_card,
                space: space.clone(),
            },
            Self::UseSchoolhouse { player } => Command::UseSchoolhouse { player: *player },
            Self::ChooseRandomOccupation { player, cost } => Command::ChooseRandomOccupation {
                player: *player,
                cost: game.resolve_cost_choice(cost)?,
            },
            Self::ChooseImprovementReplacement {
                player,
                opportunity_index,
            } => Command::ChooseImprovementReplacement {
                player: *player,
                opportunity_index: *opportunity_index,
            },
            Self::ChooseGovernor { player, choice } => Command::ChooseGovernor {
                player: *player,
                choice: choice
                    .clone()
                    .try_map_cost(|cost| game.resolve_cost_choice(&cost))?,
            },
            Self::ChooseCard { player, card, cost } => Command::ChooseCard {
                player: *player,
                card: *card,
                cost: game.resolve_cost_choice(cost)?,
            },
            Self::InspectFutureRounds {
                player,
                source_card,
                progress,
            } => {
                if game.replay_progress() != *progress {
                    return Err(invalid_record("private inspection progress changed"));
                }
                Command::InspectFutureRounds {
                    player: *player,
                    source_card: *source_card,
                }
            }
            Self::ReorderFutureRounds {
                player,
                source_card,
                positions,
                progress,
            } => {
                if game.replay_progress() != *progress {
                    return Err(invalid_record("private reorder progress changed"));
                }
                let expected = game
                    .private_round_observation(*player)
                    .filter(|quote| quote.source.card() == *source_card)
                    .ok_or_else(|| invalid_record("private future round source is unavailable"))?;
                Command::ReorderFutureRounds {
                    player: *player,
                    order: future_rounds::PrivateRoundOrder {
                        expected,
                        positions: positions.clone(),
                    },
                }
            }
            Self::ChooseFutureRoundOrder { player, order } => Command::ChooseFutureRoundOrder {
                player: *player,
                order: *order,
            },
            Self::ChooseImmediateCardEffect {
                player,
                source_card,
                option,
            } => Command::ChooseImmediateCardEffect {
                player: *player,
                source_card: *source_card,
                option: option.clone(),
            },
            Self::ChooseImmediateAnimalPurchase {
                player,
                source_card,
                purchase,
            } => Command::ChooseImmediateAnimalPurchase {
                player: *player,
                source_card: *source_card,
                purchase: purchase.clone(),
            },
            Self::ChooseImmediateRemodel {
                player,
                source_card,
                choice,
            } => Command::ChooseImmediateRemodel {
                player: *player,
                source_card: *source_card,
                choice: *choice,
            },
            Self::ChooseCropWithdrawal {
                player,
                source_card,
                site,
                stack_index,
                amount,
            } => {
                let choice = game
                    .crop_withdrawal_observation()
                    .filter(|choice| {
                        choice.player == *player && choice.cause.card() == *source_card
                    })
                    .ok_or_else(|| invalid_record("crop withdrawal opportunity changed"))?;
                let source = match (site, stack_index) {
                    (None, None) => None,
                    (Some(site), Some(index)) => {
                        let source = choice
                            .stacks
                            .get(*index)
                            .ok_or_else(|| invalid_record("crop withdrawal stack is unavailable"))?
                            .source;
                        if game
                            .crop_site(*player, source)
                            .ok_or_else(|| invalid_record("crop withdrawal site is unavailable"))?
                            != *site
                        {
                            return Err(invalid_record("crop withdrawal site changed"));
                        }
                        Some(source)
                    }
                    _ => return Err(invalid_record("crop withdrawal reference is incomplete")),
                };
                Command::ChooseCropWithdrawal {
                    player: *player,
                    source_card: *source_card,
                    source,
                    amount: *amount,
                }
            }
            Self::ConvertCard {
                player,
                card,
                recipe_index,
                units,
            } => Command::ConvertCard {
                player: *player,
                card: *card,
                recipe_index: *recipe_index,
                units: *units,
            },
            Self::ConvertCardBatch { player, selections } => Command::ConvertCardBatch {
                player: *player,
                selections: selections.clone(),
            },
            Self::ChooseAnimal { player, choice } => Command::ChooseAnimal {
                player: *player,
                choice: *choice,
            },
            Self::ChooseHousing { player, plan } => Command::ChooseHousing {
                player: *player,
                plan: plan.clone(),
            },
            Self::BeginBake {
                player,
                card,
                recipe_index,
                units,
            } => Command::BeginBake {
                player: *player,
                card: *card,
                recipe_index: *recipe_index,
                units: *units,
            },
            Self::BeginBakeBatch { player, selections } => Command::BeginBakeBatch {
                player: *player,
                selections: selections.clone(),
            },
            Self::FinishBake { player } => Command::FinishBake { player: *player },
            Self::ConvertForcedGrain { player, amount } => Command::ConvertForcedGrain {
                player: *player,
                amount: *amount,
            },
            Self::FinishAction { player } => Command::FinishAction { player: *player },
            Self::ChooseCardActionSpace { player, choice } => Command::ChooseCardActionSpace {
                player: *player,
                choice: *choice,
            },
            Self::ChooseTravelingPlayers { player } => {
                Command::ChooseTravelingPlayers { player: *player }
            }
            Self::ChooseFamilyGrowth { player } => Command::ChooseFamilyGrowth { player: *player },
            Self::ChooseTableConversion {
                player,
                source_card,
                accept,
            } => Command::ChooseTableConversion {
                player: *player,
                offer: game.resolve_table_conversion(*source_card)?,
                accept: *accept,
            },
            Self::BidAuction {
                player,
                source_card,
                source_schedule_ordinal,
                target_round,
                food,
            } => {
                let auction = game
                    .active_auction()
                    .ok_or_else(|| invalid_record("auction is not awaiting bids"))?;
                let r = game
                    .state
                    .card_table
                    .reservations()
                    .find(|r| {
                        r.id == auction.reservation_id
                            && r.source == *source_card
                            && r.source_schedule_ordinal == *source_schedule_ordinal
                            && r.round == *target_round
                    })
                    .ok_or_else(|| invalid_record("auction record references a different lot"))?;
                Command::BidAuction {
                    player: *player,
                    auction: crate::auctions::AuctionRef {
                        reservation_id: r.id,
                    },
                    food: *food,
                }
            }
            Self::OfferGrain {
                player,
                source_card,
                buy,
            } => Command::OfferGrain {
                player: *player,
                sale: game.resolve_grain_sale(*source_card)?,
                buy: *buy,
            },
            Self::SelectGrainBuyer {
                player,
                source_card,
                buyer,
            } => Command::SelectGrainBuyer {
                player: *player,
                sale: game.resolve_grain_sale(*source_card)?,
                buyer: *buyer,
            },
            Self::ChooseEffect { player, effect } => Command::ChooseEffect {
                player: *player,
                key: game.resolve_effect_reference(*player, effect)?,
            },
            Self::ChooseCropBonus {
                player,
                effect,
                crops,
            } => Command::ChooseEffectOption {
                player: *player,
                key: game.resolve_effect_reference(*player, effect)?,
                option: EffectOption::PlaceCrops {
                    stacks: crops
                        .iter()
                        .map(|crop| crop.resolve(game, *player))
                        .collect::<Result<_, _>>()?,
                },
            },
            Self::ChooseHarvestOwnField {
                player,
                effect,
                crop,
            } => Command::ChooseEffectOption {
                player: *player,
                key: game.resolve_effect_reference(*player, effect)?,
                option: EffectOption::HarvestOwnField {
                    source: crop.resolve(game, *player)?,
                },
            },
            Self::ChooseHarvestOtherGrainField {
                player,
                effect,
                source_player,
                site,
                crop_ordinal,
            } => {
                let (_, source) = game
                    .other_grain_fields(*player)
                    .into_iter()
                    .filter(|&(owner, source)| {
                        owner == *source_player && game.crop_site(owner, source) == Some(*site)
                    })
                    .nth(usize::from(*crop_ordinal))
                    .ok_or_else(|| invalid_record("opponent grain crop is unavailable"))?;
                Command::ChooseEffectOption {
                    player: *player,
                    key: game.resolve_effect_reference(*player, effect)?,
                    option: EffectOption::HarvestOtherGrainField {
                        player: *source_player,
                        source,
                    },
                }
            }
            Self::ChooseEffectOption {
                option:
                    EffectOption::PlaceCrops { .. }
                    | EffectOption::HarvestOtherGrainField { .. }
                    | EffectOption::HarvestOwnField { .. }
                    | EffectOption::ConvertStoredCrop { .. }
                    | EffectOption::OccupationGrantCardFood { .. },
                ..
            } => {
                return Err(invalid_record(
                    "runtime crop references are not public decisions",
                ));
            }
            Self::ChooseStoredCropConversion {
                player,
                effect,
                method,
            } => {
                let key = game.resolve_effect_reference(*player, effect)?;
                let EffectReference::Ability { source_card, .. } = effect else {
                    return Err(invalid_record(
                        "stored-crop conversion requires an owned ability",
                    ));
                };
                let quotes: Vec<_> = game
                    .stored_crop_conversion_quotes(*player, *source_card)
                    .into_iter()
                    .filter(|quote| StoredCropConversionChoice::from(&quote.method) == *method)
                    .collect();
                if quotes.len() != 1 {
                    return Err(invalid_record(
                        "stored-crop conversion is not uniquely available",
                    ));
                }
                Command::ChooseEffectOption {
                    player: *player,
                    key,
                    option: EffectOption::ConvertStoredCrop {
                        method: quotes.into_iter().next().unwrap().method,
                    },
                }
            }
            Self::ChooseOccupationGrantCardFood {
                player,
                effect,
                source,
                amount,
            } => {
                let source = game.resolve_occupation_source(*source)?;
                if !crate::headmaster::is_occupation_food_source(source.card())
                    || source.user() != *player
                {
                    return Err(invalid_record("occupation card Food source is unavailable"));
                }
                Command::ChooseEffectOption {
                    player: *player,
                    key: game.resolve_effect_reference(*player, effect)?,
                    option: EffectOption::OccupationGrantCardFood {
                        payment: cards::CardFoodPayment {
                            source,
                            amount: *amount,
                        },
                    },
                }
            }
            Self::ChooseEffectOption {
                player,
                effect,
                option,
            } => Command::ChooseEffectOption {
                player: *player,
                key: game.resolve_effect_reference(*player, effect)?,
                option: option.clone(),
            },
            Self::FinishTiming { player } => Command::FinishTiming { player: *player },
            Self::ChooseEarlyBreeding { player, offspring } => Command::ChooseEarlyBreeding {
                player: *player,
                offspring: offspring.clone(),
            },
            Self::ChooseBreeding {
                player,
                offspring,
                placements,
            } => Command::ChooseBreeding {
                player: *player,
                offspring: offspring.clone(),
                placements: placements.clone(),
            },
        })
    }
}

impl GameRecord {
    pub fn replay(&self) -> Result<ReplayResult, RuleError> {
        let revision = RulesRevision::parse(self.rules_revision.as_deref())?;
        if revision != RulesRevision::CURRENT {
            for entry in &self.commands {
                match &entry.command {
                    RecordDecision::ChooseEffectOption { option, .. } => {
                        revision.check_effect_option(option)?
                    }
                    RecordDecision::ChooseFarm { room_costs, .. } => {
                        revision.check_room_costs(room_costs)?
                    }
                    _ => {}
                }
            }
        }
        let mut game = Game::with_decks(self.seed, self.starting_player, self.decks.clone())
            .map_err(|error| invalid_record(format!("invalid setup: {error}")))?;
        let mut internal_id = 0_u64;
        advance_automatically(
            &mut game,
            &mut internal_id,
            "initial setup",
            revision,
            self.commands.first().map(|entry| &entry.command),
        )?;
        for (index, entry) in self.commands.iter().enumerate() {
            let command = entry.command.resolve(&game).map_err(|error| {
                invalid_record(format!("decision {index} cannot be resolved: {error}"))
            })?;
            let id = next_internal_id(&mut internal_id)?;
            game.apply_bot(&id, command).map_err(|error| {
                invalid_record(format!("decision {index} is not accepted: {error}"))
            })?;
            revision.check_reconstructed_state(&mut game)?;
            advance_automatically(
                &mut game,
                &mut internal_id,
                &format!("after decision {index}"),
                revision,
                self.commands.get(index + 1).map(|entry| &entry.command),
            )?;
        }
        game.validate()
            .map_err(|error| invalid_record(format!("replay result is inconsistent: {error}")))?;
        Ok(ReplayResult {
            game,
            record: self.clone(),
        })
    }
}

#[cfg(test)]
mod crop_bonus_record_tests {
    use super::*;
    use crate::farm::{CellId, Crop, Farm, FarmPlan, Planting};
    use crate::rule_actions::TimingContext;

    fn planted_bonus_game(skipped_ids: usize) -> Game {
        let mut game = Game::new(7, 0).unwrap();
        for _ in 0..skipped_ids {
            game.allocate_id().unwrap();
        }
        let cards = [CardId::Academic, CardId::Dunghill, CardId::Acreage];
        game.state.card_table =
            crate::card_table::CardTable::new([cards.to_vec(), vec![], vec![], vec![], vec![]])
                .unwrap();
        for card in cards {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &goods(&[(Good::Food, 100), (Good::Wood, 100)]),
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
        }
        let cell = CellId::try_from(2).unwrap();
        let farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![cell, CellId::try_from(3).unwrap()],
            })
            .unwrap()
            .0
            .plan(FarmPlan::SowWithScarecrow {
                plantings: vec![Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                }],
                cell,
                smallholder: false,
            })
            .unwrap()
            .0;
        let plan = FarmPlan::Sow {
            plantings: (0..2)
                .map(|slot| Planting {
                    site: SowSite::Card {
                        card: CardId::Acreage,
                        slot,
                    },
                    crop: Crop::Grain,
                })
                .collect(),
        };
        let (farm, _, outcome) = game.plan_farm_crop_body(0, &farm, &plan, None).unwrap();
        game.state.players[0].farm = farm;
        game.state.players[0].card_crops = outcome.unwrap().card_crops;
        game.state.players[0].inventory =
            goods(&[(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 1)]);
        game.state.round = 4;
        game.state.current_player = None;
        let operation = game.operation("harvest-field", None).unwrap();
        game.enter_timing(TimingContext::round_start(operation, 4))
            .unwrap();
        game
    }

    fn command(game: &Game, stacks: Vec<CropStackRef>) -> Command {
        let key = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::Dunghill)
            .unwrap()
            .key;
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::PlaceCrops { stacks },
        }
    }

    #[test]
    fn crop_bonus_record_distinguishes_scarecrow_crops_and_card_slots() {
        let game = planted_bonus_game(0);
        let sources = game.harvest_sources(0);
        assert_eq!(sources.len(), 4);
        for (index, &source) in sources.iter().enumerate() {
            let command = command(&game, vec![source]);
            assert!(game.legal_actions().contains(&command));
            let decision = game.record_decision(&command).unwrap().unwrap();
            let wire = serde_json::to_value(&decision).unwrap();
            assert_eq!(wire["type"], "choose_crop_bonus");
            assert_eq!(
                wire["crops"][0]["crop_ordinal"],
                if index < 2 { index } else { 0 }
            );
            assert_eq!(
                wire["crops"][0]["site"],
                serde_json::to_value(game.crop_site(0, source).unwrap()).unwrap()
            );
            let json = wire.to_string();
            assert!(!json.contains("stack") && !json.contains("event_id"));
            let restored: RecordDecision = serde_json::from_value(wire).unwrap();
            assert_eq!(restored.resolve(&game).unwrap(), command);
        }
        let selected = vec![sources[3], sources[1]];
        let command = command(&game, selected);
        let decision = game.record_decision(&command).unwrap().unwrap();
        assert_eq!(decision.resolve(&game).unwrap(), command);
    }

    #[test]
    fn crop_bonus_record_resolves_the_current_card_activation() {
        let original = planted_bonus_game(0);
        let replay = planted_bonus_game(31);
        let original_source = original.harvest_sources(0)[3];
        let replay_source = replay.harvest_sources(0)[3];
        assert_ne!(original_source, replay_source);
        let decision = original
            .record_decision(&command(&original, vec![original_source]))
            .unwrap()
            .unwrap();
        assert_eq!(
            decision.resolve(&replay).unwrap(),
            command(&replay, vec![replay_source])
        );
    }

    #[test]
    fn crop_bonus_record_rejects_unavailable_sites_ordinals_and_malformed_selections() {
        let game = planted_bonus_game(0);
        let decision = game
            .record_decision(&command(&game, vec![game.harvest_sources(0)[0]]))
            .unwrap()
            .unwrap();
        let wire = serde_json::to_value(&decision).unwrap();
        for site in [
            SowSite::from(CellId::try_from(3).unwrap()),
            SowSite::Card {
                card: CardId::Acreage,
                slot: 2,
            },
        ] {
            let mut unavailable = wire.clone();
            unavailable["crops"][0]["site"] = serde_json::to_value(site).unwrap();
            let decision: RecordDecision = serde_json::from_value(unavailable).unwrap();
            assert!(decision.resolve(&game).is_err());
        }
        let mut unavailable = wire.clone();
        unavailable["crops"][0]["crop_ordinal"] = serde_json::json!(2);
        let unavailable: RecordDecision = serde_json::from_value(unavailable).unwrap();
        assert!(unavailable.resolve(&game).is_err());
        for value in [
            serde_json::json!(-1),
            serde_json::json!(256),
            serde_json::json!(null),
            serde_json::json!("1"),
        ] {
            let mut malformed = wire.clone();
            malformed["crops"][0]["crop_ordinal"] = value;
            assert!(serde_json::from_value::<RecordDecision>(malformed).is_err());
        }
        let mut missing = wire.clone();
        missing["crops"][0]
            .as_object_mut()
            .unwrap()
            .remove("crop_ordinal");
        assert!(serde_json::from_value::<RecordDecision>(missing).is_err());
        for field in ["stack", "field", "activation_event_id"] {
            let mut runtime = wire.clone();
            runtime["crops"][0][field] = serde_json::json!(1);
            assert!(serde_json::from_value::<RecordDecision>(runtime).is_err());
        }
        let mut wrong_player = wire;
        wrong_player["player"] = serde_json::json!(PLAYER_COUNT);
        let wrong_player: RecordDecision = serde_json::from_value(wrong_player).unwrap();
        assert!(wrong_player.resolve(&game).is_err());
    }

    #[test]
    fn crop_bonus_record_rejects_generic_runtime_options_and_duplicate_targets() {
        let mut game = planted_bonus_game(0);
        let source = game.harvest_sources(0)[0];
        let command = command(&game, vec![source]);
        let Command::ChooseEffectOption {
            player,
            key,
            option,
        } = &command
        else {
            unreachable!()
        };
        let effect = game.effect_reference(*player, *key).unwrap();
        let runtime = RecordDecision::ChooseEffectOption {
            player: *player,
            effect: effect.clone(),
            option: option.clone(),
        };
        assert!(runtime.resolve(&game).is_err());
        assert!(
            serde_json::from_value::<RecordDecision>(serde_json::to_value(runtime).unwrap())
                .is_err()
        );
        let duplicate = RecordDecision::ChooseCropBonus {
            player: *player,
            effect,
            crops: vec![CropSelection::capture(&game, *player, source).unwrap(); 2],
        };
        let resolved = duplicate.resolve(&game).unwrap();
        let before = game.clone();
        assert!(
            game.apply("duplicate-public-crop-target", resolved)
                .is_err()
        );
        assert_eq!(game, before);
    }
}

#[cfg(test)]
mod scarecrow_record_tests {
    use super::*;
    use crate::farm::{CellId, Crop, Farm, FarmPlan, Planting};
    use crate::rule_actions::TimingContext;

    fn helper_with_paired_opponent_field() -> (Game, CellId) {
        let mut game = Game::new(7, 0).unwrap();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::HarvestHelper],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        let ready = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::HarvestHelper,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                4,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(ready, activation)
            .unwrap();
        let cell = CellId::try_from(2).unwrap();
        let mut farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![cell],
            })
            .unwrap()
            .0
            .plan(FarmPlan::SowWithScarecrow {
                plantings: vec![Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                }],
                cell,
                smallholder: false,
            })
            .unwrap()
            .0;
        let first = farm.field_stacks(cell)[0].id;
        farm.harvest_stack(first).unwrap();
        farm.harvest_stack(first).unwrap();
        game.state.players[1].farm = farm;
        game.state.phase = Phase::Feeding;
        game.state.round = 4;
        game.state.current_player = None;
        let operation = game.operation("harvest-feeding", None).unwrap();
        game.enter_timing(TimingContext::round_start(operation, 4))
            .unwrap();
        (game, cell)
    }

    fn choose_stack(game: &Game, ordinal: usize) -> Command {
        let timing = game.timing_observation().unwrap();
        let helper = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::HarvestHelper)
            .unwrap();
        let fields = game.other_grain_fields(0);
        assert_eq!(fields.len(), 2);
        Command::ChooseEffectOption {
            player: 0,
            key: helper.key,
            option: EffectOption::HarvestOtherGrainField {
                player: 1,
                source: fields[ordinal].1,
            },
        }
    }

    #[test]
    fn scarecrow_record_each_independent_stack_round_trips() {
        let (mut game, cell) = helper_with_paired_opponent_field();
        for ordinal in 0..2 {
            let command = choose_stack(&game, ordinal);
            let decision = game.record_decision(&command).unwrap().unwrap();
            assert_eq!(decision.resolve(&game).unwrap(), command);
            let wire = serde_json::to_value(&decision).unwrap();
            assert_eq!(wire["crop_ordinal"], ordinal);
            assert_eq!(
                wire["site"],
                serde_json::to_value(SowSite::from(cell)).unwrap()
            );
            let json = wire.to_string();
            assert!(!json.contains("stack") && !json.contains("event_id"));
            let restored: RecordDecision = serde_json::from_value(wire).unwrap();
            assert_eq!(restored.resolve(&game).unwrap(), command);
        }
        let surviving = game.other_grain_fields(0)[1].1;
        let first = game.state.players[1].farm.field_stacks(cell)[0].id;
        game.state.players[1].farm.harvest_stack(first).unwrap();
        let key = game.timing_observation().unwrap().choices[0].key;
        let command = Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::HarvestOtherGrainField {
                player: 1,
                source: surviving,
            },
        };
        let decision = game.record_decision(&command).unwrap().unwrap();
        assert_eq!(serde_json::to_value(&decision).unwrap()["crop_ordinal"], 0);
        assert_eq!(decision.resolve(&game).unwrap(), command);
    }

    #[test]
    fn scarecrow_record_second_stack_pick_only_harvests_selected_stack() {
        let (mut game, cell) = helper_with_paired_opponent_field();
        let before = game.state.players[1].farm.field_stacks(cell).to_vec();
        let before_food = game.state.players[1].inventory[&Good::Food];
        let command = choose_stack(&game, 1);
        let decision = game.record_decision(&command).unwrap().unwrap();
        let resolved = decision.resolve(&game).unwrap();
        assert_eq!(resolved, command);
        assert!(game.legal_actions_for(0).unwrap().contains(&resolved));
        game.apply("scarecrow-helper-second", resolved).unwrap();
        for step in 0..100 {
            if game.state.lifecycle.is_empty() {
                break;
            }
            game.apply(&format!("scarecrow-helper-body-{step}"), Command::Advance)
                .unwrap();
        }
        assert!(game.state.lifecycle.is_empty());
        let after = game.state.players[1].farm.field_stacks(cell);
        assert_eq!(after[0], before[0]);
        assert_eq!(after[1].id, before[1].id);
        assert_eq!(after[1].count, before[1].count - 1);
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
        assert_eq!(
            game.state.players[1].inventory.get(&Good::Food),
            Some(&(before_food + 2))
        );
    }

    #[test]
    fn scarecrow_record_rejects_unavailable_ordinal_and_runtime_crop_identity() {
        let (game, _) = helper_with_paired_opponent_field();
        let command = choose_stack(&game, 1);
        let decision = game.record_decision(&command).unwrap().unwrap();
        let wire = serde_json::to_value(&decision).unwrap();
        let mut unavailable = wire.clone();
        unavailable["crop_ordinal"] = serde_json::json!(2);
        let unavailable: RecordDecision = serde_json::from_value(unavailable).unwrap();
        let before = game.clone();
        assert!(unavailable.resolve(&game).is_err());
        assert_eq!(game, before);
        for value in [
            serde_json::json!(-1),
            serde_json::json!(256),
            serde_json::json!(null),
            serde_json::json!("1"),
        ] {
            let mut malformed = wire.clone();
            malformed["crop_ordinal"] = value;
            assert!(serde_json::from_value::<RecordDecision>(malformed).is_err());
        }
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove("crop_ordinal");
        assert!(serde_json::from_value::<RecordDecision>(missing).is_err());
        for key in ["stack", "event_id", "activation_event_id"] {
            let mut runtime = wire.clone();
            runtime[key] = serde_json::json!(1);
            assert!(serde_json::from_value::<RecordDecision>(runtime).is_err());
        }
        let mut runtime = serde_json::to_value(&command).unwrap();
        runtime.as_object_mut().unwrap().remove("key");
        runtime["effect"] = wire["effect"].clone();
        assert!(serde_json::from_value::<RecordDecision>(runtime).is_err());
    }
}

fn next_internal_id(next: &mut u64) -> Result<String, RuleError> {
    let id = *next;
    *next = next
        .checked_add(1)
        .ok_or_else(|| invalid_record("replay command ID space exhausted"))?;
    Ok(format!("record-replay:{id}"))
}

fn advance_automatically(
    game: &mut Game,
    next_id: &mut u64,
    context: &str,
    revision: RulesRevision,
    next_decision: Option<&RecordDecision>,
) -> Result<(), RuleError> {
    for _ in 0..MAX_AUTOMATIC_ADVANCES_PER_GAP {
        // Anytime decisions preserve their actual boundary without recording runtime IDs.
        if let Some(
            RecordDecision::UseStoredGood { progress, .. }
            | RecordDecision::VegetableSellerLoan { progress, .. }
            | RecordDecision::InspectFutureRounds { progress, .. }
            | RecordDecision::ReorderFutureRounds { progress, .. },
        ) = next_decision
            && game.replay_progress() == *progress
        {
            return Ok(());
        }
        if !game.automatic_advance_available() {
            return Ok(());
        }
        let before = game.state.clone();
        let id = next_internal_id(next_id)?;
        game.apply_bot(&id, Command::Advance).map_err(|error| {
            invalid_record(format!("automatic advance {context} failed: {error}"))
        })?;
        revision.check_reconstructed_state(game)?;
        if game.state == before {
            return Err(invalid_record(format!(
                "automatic advance {context} did not change engine progress"
            )));
        }
    }
    Err(invalid_record(format!(
        "automatic advance {context} exceeded the safety limit"
    )))
}

#[cfg(test)]
fn is_automatic_advance(actions: &[Command]) -> bool {
    actions == [Command::Advance]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule_actions::TimingContext;

    #[test]
    fn clay_feeding_record_keeps_public_source_and_person_without_runtime_ids() {
        for worker in [
            WorkerRef::Family { index: 1 },
            WorkerRef::Guest { index: 2 },
            WorkerRef::ReedHut,
        ] {
            let decision = RecordDecision::FeedWithClay {
                player: 4,
                source_owner: 3,
                source_card: CardId::HungerWall,
                worker,
                food: 2,
            };
            let wire = serde_json::to_value(&decision).unwrap();
            assert_eq!(
                wire,
                serde_json::json!({
                    "type":"feed_with_clay","player":4,"source_owner":3,
                    "source_card":"107023","worker":worker,"food":2,
                })
            );
            assert_eq!(
                serde_json::from_value::<RecordDecision>(wire.clone()).unwrap(),
                decision
            );
            for field in ["source", "activation_event_id", "person", "progress"] {
                let mut runtime = wire.clone();
                runtime[field] = serde_json::json!(1);
                assert!(serde_json::from_value::<RecordDecision>(runtime).is_err());
            }
            let mut private_person = wire;
            private_person["worker"]["activation_event_id"] = serde_json::json!(1);
            assert!(serde_json::from_value::<RecordDecision>(private_person).is_err());
        }
    }

    #[test]
    fn delayed_guest_choice_round_trips_with_an_explicit_strict_boolean() {
        let game = Game::new(7, 0).unwrap();
        for use_guest in [false, true] {
            let command = Command::ChooseDelayedGuest {
                player: 2,
                guest: 1,
                use_guest,
            };
            let wire = serde_json::to_value(&command).unwrap();
            assert_eq!(wire["use_guest"], use_guest);
            let decision: RecordDecision = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(
                game.record_decision(&command).unwrap(),
                Some(decision.clone())
            );
            assert_eq!(decision.resolve(&game).unwrap(), command);
            assert_eq!(serde_json::to_value(decision).unwrap(), wire);
            assert_eq!(crate::observation_policy::command_player(&command), Some(2));
        }
        for invalid in [
            serde_json::json!({"type":"choose_delayed_guest","guest":1,"use_guest":true}),
            serde_json::json!({"type":"choose_delayed_guest","player":2,"use_guest":true}),
            serde_json::json!({"type":"choose_delayed_guest","player":2,"guest":1}),
            serde_json::json!({"type":"choose_delayed_guest","player":2,"guest":1,"use_guest":null}),
            serde_json::json!({"type":"choose_delayed_guest","player":2,"guest":1,"use_guest":"false"}),
            serde_json::json!({"type":"choose_delayed_guest","player":2,"guest":1,"use_guest":false,"space":"forest"}),
        ] {
            assert!(serde_json::from_value::<Command>(invalid.clone()).is_err());
            assert!(serde_json::from_value::<RecordDecision>(invalid).is_err());
        }
    }

    #[test]
    fn work_movement_decisions_keep_source_and_reject_extra_fields() {
        let game = Game::new(7, 0).unwrap();
        for command in [
            Command::MoveFamily {
                player: 0,
                worker: 1,
                source: CardId::Acrobat,
                space: "grain_seeds".into(),
            },
            Command::FinishWorkMovements { player: 0 },
        ] {
            let wire = serde_json::to_value(&command).unwrap();
            let decision: RecordDecision = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(
                game.record_decision(&command).unwrap(),
                Some(decision.clone())
            );
            assert_eq!(decision.resolve(&game).unwrap(), command);
            assert_eq!(serde_json::to_value(&decision).unwrap(), wire);
            let mut invalid = wire;
            invalid["guest"] = serde_json::json!(0);
            assert!(serde_json::from_value::<Command>(invalid.clone()).is_err());
            assert!(serde_json::from_value::<RecordDecision>(invalid).is_err());
        }
    }

    #[test]
    fn reed_hut_choices_round_trip_as_strict_public_decisions() {
        let game = Game::new(7, 0).unwrap();
        for command in [
            Command::PlaceReedHut {
                player: 0,
                space: "plow_field".into(),
            },
            Command::ChooseFamilyGrowthDestination {
                player: 0,
                destination: crate::FamilyGrowthDestination::Supply,
            },
            Command::ChooseFamilyGrowthDestination {
                player: 0,
                destination: crate::FamilyGrowthDestination::ReedHutResident,
            },
        ] {
            let wire = serde_json::to_value(&command).unwrap();
            assert_eq!(
                serde_json::from_value::<Command>(wire.clone()).unwrap(),
                command
            );
            let decision = serde_json::from_value::<RecordDecision>(wire.clone()).unwrap();
            assert_eq!(decision.resolve(&game).unwrap(), command);
            assert_eq!(serde_json::to_value(decision).unwrap(), wire);
        }
        for wire in [
            serde_json::json!({"type":"place_reed_hut","player":0,"space":"forest","worker":0}),
            serde_json::json!({"type":"choose_family_growth_destination","player":0,"destination":"guest"}),
        ] {
            assert!(serde_json::from_value::<Command>(wire.clone()).is_err());
            assert!(serde_json::from_value::<RecordDecision>(wire).is_err());
        }
    }

    #[test]
    fn mixed_house_wire_is_strict_and_round_trips() {
        let plan = cards::HouseCostPlan {
            miser: false,
            cat_lover: None,
            spars: None,
            construction_discount: None,
            contractor_resource: None,
            expert_builder: Default::default(),
            designer: None,
            reed: cards::ReedCostPlan::Roofs { clay: 1, wood: 1 },
            frame: Some(cards::FrameMaterial::Clay),
        };
        let choice = cards::RoomCostChoice::Modified {
            base_card: None,
            substitutions: plan,
        };
        assert_eq!(
            serde_json::from_value::<cards::RoomCostChoice>(serde_json::to_value(choice).unwrap())
                .unwrap(),
            choice
        );
        for invalid in [
            serde_json::json!({"kind":"substitute_reed","base_card":null,"substitution":{"card":"101036","amount":1}}),
            serde_json::json!({"kind":"modified","base_card":null,"substitutions":{"reed":{"kind":"roofs","clay":1,"wood":1,"card":"101136"},"frame":null}}),
            serde_json::json!({"kind":"modified","base_card":null,"substitutions":{"reed":{"kind":"ordinary"},"frame":"wood"}}),
        ] {
            assert!(serde_json::from_value::<cards::RoomCostChoice>(invalid).is_err());
        }
        let removed_choice = serde_json::json!({
            "type": "choose_farm",
            "player": 0,
            "plan": { "type": "renovate", "route": "next_material" },
            "renovation_reed": { "card": "101036", "amount": 1 }
        });
        assert!(serde_json::from_value::<Command>(removed_choice.clone()).is_err());
        assert!(serde_json::from_value::<RecordDecision>(removed_choice).is_err());
    }

    #[test]
    fn clay_roof_renovation_choice_round_trips_through_semantic_record() {
        let choice = cards::HouseCostPlan {
            miser: false,
            cat_lover: None,
            spars: None,
            construction_discount: None,
            contractor_resource: None,
            expert_builder: Default::default(),
            designer: None,
            reed: cards::ReedCostPlan::Roofs { clay: 1, wood: 0 },
            frame: None,
        };
        let command = Command::ChooseFarm {
            decline_hedge_keeper: false,
            construction_payment: None,
            wood_substitution: None,
            wood_carver: None,
            player: 0,
            plan: crate::farm::FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::DirectToStone,
            },
            room_costs: vec![],
            renovation_cost: Some(choice),
        };
        let encoded = serde_json::to_value(&command).unwrap();
        assert_eq!(
            serde_json::from_value::<Command>(encoded.clone()).unwrap(),
            command
        );
        let decision: RecordDecision = serde_json::from_value(encoded).unwrap();
        assert!(
            matches!(&decision, RecordDecision::ChooseFarm { renovation_cost: Some(actual), .. } if *actual == choice)
        );
        let game = Game::new(1, 0).unwrap();
        assert_eq!(decision.resolve(&game).unwrap(), command);
        assert!(serde_json::from_value::<Command>(serde_json::json!({"type":"choose_farm","player":0,"plan":{"type":"renovate","route":"direct_to_stone"},"renovation_cost":{"reed":{"kind":"roofs","clay":1,"wood":0},"frame":null,"unknown":true}})).is_err());
    }

    #[test]
    fn hedge_keeper_decline_round_trips_and_keeps_farm_decisions_strict() {
        let game = Game::new(1, 0).unwrap();
        let base = serde_json::json!({
            "type":"choose_farm", "player":0,
            "plan":{"type":"fence","edges":[2,7,22,23]}
        });
        for decline in [false, true] {
            let mut input = base.clone();
            if decline {
                input["decline_hedge_keeper"] = serde_json::json!(true);
            }
            let command: Command = serde_json::from_value(input.clone()).unwrap();
            assert!(matches!(
                command,
                Command::ChooseFarm { decline_hedge_keeper, .. } if decline_hedge_keeper == decline
            ));
            let encoded = serde_json::to_value(&command).unwrap();
            assert_eq!(
                encoded.get("decline_hedge_keeper").cloned(),
                decline.then_some(serde_json::Value::Bool(true))
            );
            input["decline_hedge_keeper"] = serde_json::json!(decline);
            assert_eq!(
                serde_json::from_value::<Command>(input.clone()).unwrap(),
                command
            );
            let decision: RecordDecision = serde_json::from_value(input).unwrap();
            assert_eq!(decision.resolve(&game).unwrap(), command);
            assert_eq!(serde_json::to_value(&decision).unwrap(), encoded);
            assert_eq!(
                serde_json::from_value::<RecordDecision>(encoded).unwrap(),
                decision
            );
        }
        for malformed in [
            serde_json::json!(null),
            serde_json::json!(1),
            serde_json::json!("true"),
        ] {
            let mut input = base.clone();
            input["decline_hedge_keeper"] = malformed;
            assert!(serde_json::from_value::<Command>(input.clone()).is_err());
            assert!(serde_json::from_value::<RecordDecision>(input).is_err());
        }
        let mut unknown = base;
        unknown["decline_hedge_keeper"] = serde_json::json!(true);
        unknown["extra"] = serde_json::json!(true);
        assert!(serde_json::from_value::<Command>(unknown.clone()).is_err());
        assert!(serde_json::from_value::<RecordDecision>(unknown).is_err());
    }

    #[test]
    fn wood_carver_farm_scope_round_trips_without_accepting_extra_fields() {
        use crate::wood_carver::FarmDiscount;
        let game = Game::new(1, 0).unwrap();
        for scope in [
            FarmDiscount::Room {
                cell: farm::CellId::new(2, 0).unwrap(),
            },
            FarmDiscount::Stables {},
            FarmDiscount::Fences {},
        ] {
            let command = Command::ChooseFarm {
                wood_substitution: None,
                construction_payment: None,
                player: 0,
                plan: farm::FarmPlan::Build {
                    rooms: vec![farm::CellId::new(2, 0).unwrap()],
                    stables: vec![],
                },
                room_costs: vec![cards::RoomCostChoice::Ordinary],
                renovation_cost: None,
                decline_hedge_keeper: false,
                wood_carver: Some(scope),
            };
            let encoded = serde_json::to_value(&command).unwrap();
            assert_eq!(
                serde_json::from_value::<Command>(encoded.clone()).unwrap(),
                command
            );
            let decision: RecordDecision = serde_json::from_value(encoded.clone()).unwrap();
            assert!(matches!(
                           &decision,
                           RecordDecision::ChooseFarm {
            wood_carver: Some(actual), .. } if *actual == scope
                       ));
            assert_eq!(decision.resolve(&game).unwrap(), command);
            assert_eq!(serde_json::to_value(decision).unwrap(), encoded);

            let mut malformed = encoded;
            malformed["wood_carver"]["discount"] = serde_json::json!(99);
            assert!(serde_json::from_value::<Command>(malformed.clone()).is_err());
            assert!(serde_json::from_value::<RecordDecision>(malformed).is_err());
        }
        for scope in [
            serde_json::json!({"kind":"room"}),
            serde_json::json!({"kind":"stables","cell":2}),
            serde_json::json!({"kind":"fences","cell":2}),
            serde_json::json!({"kind":"improvement"}),
        ] {
            let malformed = serde_json::json!({
                "type":"choose_farm", "player":0,
                "plan":{"type":"build","rooms":[],"stables":[2]},
                "wood_carver":scope
            });
            assert!(serde_json::from_value::<Command>(malformed.clone()).is_err());
            assert!(serde_json::from_value::<RecordDecision>(malformed).is_err());
        }
    }

    #[test]
    fn legacy_farm_decisions_preserve_ordinary_costs_and_explicit_choices_stay_strict() {
        for plan in [
            farm::FarmPlan::Build {
                rooms: vec![
                    farm::CellId::new(2, 0).unwrap(),
                    farm::CellId::new(3, 0).unwrap(),
                ],
                stables: vec![],
            },
            farm::FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![farm::CellId::new(2, 0).unwrap()],
            },
        ] {
            let count = match &plan {
                farm::FarmPlan::Build { rooms, .. } => rooms.len(),
                _ => 0,
            };
            let legacy = serde_json::json!({"type":"choose_farm", "player":0, "plan":plan});
            let expected = Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                player: 0,
                plan: plan.clone(),
                room_costs: vec![cards::RoomCostChoice::Ordinary; count],
            };
            assert_eq!(
                serde_json::from_value::<Command>(legacy.clone()).unwrap(),
                expected
            );
            let decision = serde_json::from_value::<RecordDecision>(legacy.clone()).unwrap();
            assert_eq!(
                decision,
                RecordDecision::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    renovation_cost: None,
                    player: 0,
                    plan,
                    room_costs: vec![cards::RoomCostChoice::Ordinary; count]
                }
            );
            let mut explicit = legacy.clone();
            explicit["room_costs"] = serde_json::json!([]);
            assert!(
                matches!(serde_json::from_value::<Command>(explicit).unwrap(), Command::ChooseFarm { room_costs, .. } if room_costs.is_empty())
            );
            let mut malformed = legacy;
            malformed["room_costs"] = serde_json::Value::Null;
            assert!(serde_json::from_value::<Command>(malformed.clone()).is_err());
            assert!(serde_json::from_value::<RecordDecision>(malformed).is_err());
            assert!(
                serde_json::from_value::<cards::RoomCostChoice>(
                    serde_json::json!({"kind":"ordinary","card":"101013"})
                )
                .is_err()
            );
        }
    }

    #[test]
    fn semantic_effect_resolution_rejects_missing_and_ambiguous_matches() {
        let expected = EffectReference::Ability {
            source_card: CardId::Woodcutter,
            ability_index: 0,
        };
        assert!(one_matching_key([], &expected).is_err());
        let first = BoundaryKey::Ability {
            instance_id: 7,
            ability_index: 0,
        };
        let second = BoundaryKey::Ability {
            instance_id: 11,
            ability_index: 0,
        };
        assert!(
            one_matching_key(
                [(expected.clone(), first), (expected.clone(), second)],
                &expected
            )
            .is_err()
        );
        assert_eq!(
            one_matching_key([(expected.clone(), first)], &expected).unwrap(),
            first
        );

        let first_schedule = EffectReference::ScheduledReceive {
            source_card: CardId::Well,
            source_schedule_ordinal: 1,
            target_round: 6,
        };
        let second_schedule = EffectReference::ScheduledReceive {
            source_card: CardId::Well,
            source_schedule_ordinal: 2,
            target_round: 6,
        };
        let first_key = BoundaryKey::Reservation { id: 40 };
        let second_key = BoundaryKey::Reservation { id: 91 };
        assert_eq!(
            one_matching_key(
                [
                    (first_schedule, first_key),
                    (second_schedule.clone(), second_key),
                ],
                &second_schedule,
            )
            .unwrap(),
            second_key
        );
    }

    #[test]
    fn overlapping_reservations_resolve_by_semantic_schedule_occurrence() {
        use crate::card_table::CardTable;

        let mut table =
            CardTable::new([vec![CardId::VillageWell], vec![], vec![], vec![], vec![]]).unwrap();
        let well_cost = goods(&[(Good::Stone, 3), (Good::Wood, 1)]);
        let first_well = table
            .prepare_play(0, CardId::Well, &well_cost, CostChoice::Resources, None, 4)
            .unwrap();
        table.commit_play(first_well, 100).unwrap();
        let village_well = table
            .prepare_play(
                0,
                CardId::VillageWell,
                &Inventory::new(),
                CostChoice::ReturnImprovement { card: CardId::Well },
                None,
                5,
            )
            .unwrap();
        table.commit_play(village_well, 200).unwrap();
        let second_well = table
            .prepare_play(0, CardId::Well, &well_cost, CostChoice::Resources, None, 5)
            .unwrap();
        table.commit_play(second_well, 300).unwrap();

        let mut game = Game::new(9137, 0).unwrap();
        game.state.card_table = table;
        game.state.round = 6;
        let operation = game.operation("round", None).unwrap();
        game.enter_timing(TimingContext::round_start(operation, 6))
            .unwrap();
        let references = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .map(|choice| {
                game.effect_reference(0, choice.key)
                    .map(|reference| (reference, choice.key))
            })
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let old_well = EffectReference::ScheduledReceive {
            source_card: CardId::Well,
            source_schedule_ordinal: 1,
            target_round: 6,
        };
        let new_well = EffectReference::ScheduledReceive {
            source_card: CardId::Well,
            source_schedule_ordinal: 2,
            target_round: 6,
        };
        assert!(
            references
                .iter()
                .any(|(reference, _)| reference == &old_well)
        );
        assert!(
            references
                .iter()
                .any(|(reference, _)| reference == &new_well)
        );
        let key = one_matching_key(references, &old_well).unwrap();
        let command = Command::ChooseEffect { player: 0, key };
        let recorded = game.record_decision(&command).unwrap().unwrap();
        assert_eq!(
            recorded,
            RecordDecision::ChooseEffect {
                player: 0,
                effect: old_well,
            }
        );
        assert_eq!(recorded.resolve(&game).unwrap(), command);
    }

    #[test]
    fn record_decision_json_cannot_express_advance_or_undo() {
        for forbidden in [
            serde_json::json!({"type":"advance"}),
            serde_json::json!({"type":"undo","player":0}),
        ] {
            assert!(serde_json::from_value::<RecordDecision>(forbidden).is_err());
        }
    }

    #[test]
    fn a_single_explicit_choice_is_not_automatic_progress() {
        assert!(is_automatic_advance(&[Command::Advance]));
        assert!(!is_automatic_advance(&[Command::FinishTiming {
            player: 0
        }]));
        assert!(!is_automatic_advance(&[Command::Feed {
            player: 0,
            food: 0
        }]));
        assert!(!is_automatic_advance(&[]));
    }

    #[test]
    fn recorded_farm_decisions_use_complete_generation_and_normal_validation() {
        let mut game = Game::new(7, 0).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 10), (Good::Reed, 4)]);
        game.apply_bot(
            "build-placement",
            Command::Place {
                player: 0,
                worker: 0,
                space: "build_rooms_or_stables".into(),
            },
        )
        .unwrap();
        for step in 0..100 {
            if !is_automatic_advance(&game.legal_actions()) {
                break;
            }
            game.apply_bot(&format!("build-stage-{step}"), Command::Advance)
                .unwrap();
        }
        let command = Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![crate::cards::RoomCostChoice::Ordinary; 2],
            player: 0,
            plan: farm::FarmPlan::Build {
                rooms: vec![
                    farm::CellId::try_from(2).unwrap(),
                    farm::CellId::try_from(3).unwrap(),
                ],
                stables: vec![],
            },
        };
        assert!(game.legal_actions().contains(&command));
        let decision = game.record_decision(&command).unwrap().unwrap();
        let resolved = decision.resolve(&game).unwrap();
        assert_eq!(resolved, command);
        game.apply_bot("unlisted-valid-plan", resolved).unwrap();
    }
}
