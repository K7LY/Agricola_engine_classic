//! Ownership, shared major supply, and durable scheduled receipts for the
//! supported physical-card catalog. No hand is implicitly dealt by this module.
//!
//! Game adapters prepare the payment, debit it at pay.body, and commit card
//! activation at card-play.body. Effect execution and event dispatch stay outside.
use crate::cards::{
    self, CardError, CardId, CardKind, CardPlayTiming, CostChoice, Effect, FarmFacts,
    PlayDisposition, PlayPlanContext, PlayQuote, ReservationResolution, ScheduleRepeat,
    ScheduledReceipt,
};
use crate::{Good, Inventory, PLAYER_COUNT, goods};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReservationStatus {
    Pending,
    Redirected,
    Completed,
    Declined,
    Cancelled,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reservation {
    pub id: u64,
    pub source: CardId,
    /// One-based occurrence among successful schedule-producing plays of this
    /// physical card. Unlike runtime IDs, Undo restores this semantic ordinal.
    pub source_schedule_ordinal: u32,
    /// Card instance that generated this schedule. It may no longer be owned.
    pub source_activation_event_id: u64,
    /// Actual event that caused generation (card play, renovation, or Well build).
    pub cause_event_id: u64,
    /// Original card-play round; this provenance is independent of later ownership.
    pub source_played_round: u8,
    /// Exact round.start that admitted this immediate reservation.
    pub current_round_start_event_id: Option<u64>,
    pub owner: usize,
    pub round: u8,
    pub goods: Inventory,
    pub resolution: ReservationResolution,
    pub status: ReservationStatus,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FutureFood {
    pub source_card: CardId,
    pub source_schedule_ordinal: u32,
    pub target_round: u8,
}
impl Reservation {
    pub(crate) fn future_food(&self, player: usize, round: u8) -> Option<FutureFood> {
        (self.owner == player
            && self.round > round
            && self.status == ReservationStatus::Pending
            && self.resolution == ReservationResolution::Receive
            && self.goods.get(&crate::Good::Food).is_some_and(|&n| n > 0))
        .then_some(FutureFood {
            source_card: self.source,
            source_schedule_ordinal: self.source_schedule_ordinal,
            target_round: self.round,
        })
    }

    pub(crate) fn reserves_family(&self) -> bool {
        matches!(self.source, CardId::LadyInWaiting | CardId::FamilyPlanner)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum OccupationEffectStatus {
    Active,
    FaceDown { cause_event_id: u64 },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardActivation {
    pub status: OccupationEffectStatus,
    pub event_id: u64,
    pub round: u8,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardPlayHistory {
    pub card: CardId,
    pub owner: usize,
    pub event_id: u64,
    pub round: u8,
}
pub(crate) struct ReservationBatch {
    pub owner: usize,
    pub source: CardId,
    pub source_activation_event_id: u64,
    pub cause_event_id: u64,
    pub created_round: u8,
    pub receipts: Vec<ScheduledReceipt>,
    pub repeat: ScheduleRepeat,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CardPlayConditions {
    pub occupation_food_cost: Option<u32>,
    pub farm: FarmFacts,
    pub owner_on_fishing: bool,
}
/// A card-cost plan, retained across pay.before/body/after until activation.
/// plan_play does not check stock; prepare_play checks final affordability.
/// External saved games must validate their command history before execution;
/// commit_play independently checks this quote against current card rules/state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedPlay {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    meeting_post: Option<crate::occupation_sources::PhysicalRuleSource>,
    player: usize,
    card: CardId,
    round: u8,
    cost_choice: CostChoice,
    occupation_food_cost: Option<u32>,
    #[serde(default)]
    contextual_play_cost: Inventory,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    gold_weigher_sources: Vec<crate::occupation_sources::RuleSource>,
    quote: PlayQuote,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    village_school_discount: Option<crate::Good>,
    resource_reduction_sources: Vec<crate::occupation_sources::RuleSource>,
}
impl PreparedPlay {
    pub fn player(&self) -> usize {
        self.player
    }
    pub fn card(&self) -> CardId {
        self.card
    }
    pub fn round(&self) -> u8 {
        self.round
    }
    pub fn cost_choice(&self) -> &CostChoice {
        &self.cost_choice
    }
    pub fn occupation_food_cost(&self) -> Option<u32> {
        self.occupation_food_cost
    }
    pub(crate) fn gold_weigher_sources(&self) -> &[crate::occupation_sources::RuleSource] {
        &self.gold_weigher_sources
    }
    pub fn contextual_play_cost(&self) -> &Inventory {
        &self.contextual_play_cost
    }
    pub fn quote(&self) -> &PlayQuote {
        &self.quote
    }
    pub(crate) fn use_stored_wood_for_stock_check(&mut self) {
        crate::village_school::reduce(&mut self.quote.pay, crate::Good::Wood);
    }
    pub(crate) fn uses_village_school(&self) -> bool {
        self.village_school_discount.is_some()
    }
    pub(crate) fn apply_village_school_discount(
        &mut self,
        resource: crate::Good,
    ) -> Result<(), TableError> {
        if self.village_school_discount.is_some()
            || !crate::village_school::reduce(&mut self.quote.pay, resource)
        {
            return Err(TableError::PreparedQuoteChanged);
        }
        self.village_school_discount = Some(resource);
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlayOutcome {
    pub quote: PlayQuote,
    pub play_disposition: PlayDisposition,
    /// ScheduleReceive effects are already stored in the table; these are only
    /// the remaining immediate effects (such as an oven's baking opportunity).
    pub immediate_effects: Vec<Effect>,
    pub reservation_ids: Vec<u64>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableError {
    InvalidPlayer(usize),
    InvalidRound(u8),
    InvalidState(&'static str),
    MajorUnavailable(CardId),
    MissingFromHand(CardId),
    Card(CardError),
    UnknownReservation(u64),
    WrongReservationRound { expected: u8, actual: u8 },
    IdExhausted,
    PreparedQuoteChanged,
}
impl fmt::Display for TableError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for TableError {}
impl From<CardError> for TableError {
    fn from(error: CardError) -> Self {
        Self::Card(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "TableWire", into = "TableWire")]
pub struct CardTable {
    meeting_occupations: Vec<CardId>,
    occupation_pile: Vec<CardId>,
    occupation_draw: Option<crate::governor::OccupationDraw>,
    geode_draw: Vec<CardId>,
    occupation_lease: Option<crate::occupation_sources::OccupationLease>,
    major_supply: BTreeSet<CardId>,
    hands: [BTreeSet<CardId>; PLAYER_COUNT],
    owned: [BTreeSet<CardId>; PLAYER_COUNT],
    occupation_markers: Vec<OccupationMarker>,
    writing_maniac_occupations: Vec<WritingManiacOccupation>,
    /// All physical minor/occupation cards dealt at setup or by a card effect.
    dealt: BTreeSet<CardId>,
    /// Dealt improvements discarded or returned as a prerequisite leave circulation.
    discarded: BTreeSet<CardId>,
    pawned_improvements: BTreeSet<CardId>,
    /// Retained only for currently owned cards; validates reservation origins.
    activations: BTreeMap<CardId, CardActivation>,
    linen_weaver_rotations: Option<std::num::NonZeroU8>,
    play_history: Vec<CardPlayHistory>,
    fence_markers: BTreeMap<CardId, String>,
    baking_marker: Option<crate::marked_baking::BakingActionMarker>,
    reservations: BTreeMap<u64, Reservation>,
    next_reservation_id: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OccupationMarker {
    play: CardPlayHistory,
    face_down: Option<CardId>,
}

pub(crate) const WRITING_MANIAC_ROUNDS: [u8; 4] = [5, 7, 9, 11];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WritingManiacOccupation {
    pub owner: usize,
    pub source_event_id: u64,
    pub round: u8,
    pub card: CardId,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlayedActivation {
    card: CardId,
    activation: CardActivation,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FenceActionMarker {
    source: CardId,
    space: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TableWire {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    meeting_occupations: Vec<CardId>,
    occupation_pile: Vec<CardId>,
    occupation_draw: Option<crate::governor::OccupationDraw>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    geode_draw: Vec<CardId>,
    occupation_lease: Option<crate::occupation_sources::OccupationLease>,
    major_supply: Vec<CardId>,
    hands: [Vec<CardId>; PLAYER_COUNT],
    owned: [Vec<CardId>; PLAYER_COUNT],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    occupation_markers: Vec<OccupationMarker>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    writing_maniac_occupations: Vec<WritingManiacOccupation>,
    dealt: Vec<CardId>,
    discarded: Vec<CardId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pawned_improvements: Vec<CardId>,
    activations: Vec<PlayedActivation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    linen_weaver_rotations: Option<std::num::NonZeroU8>,
    play_history: Vec<CardPlayHistory>,
    fence_markers: Vec<FenceActionMarker>,
    baking_marker: Option<crate::marked_baking::BakingActionMarker>,
    reservations: Vec<Reservation>,
    next_reservation_id: u64,
}
fn unique_cards(cards: Vec<CardId>) -> Result<BTreeSet<CardId>, TableError> {
    let length = cards.len();
    let set: BTreeSet<_> = cards.into_iter().collect();
    if set.len() != length {
        Err(TableError::InvalidState("duplicate physical card"))
    } else {
        Ok(set)
    }
}
fn card_sets(
    lists: [Vec<CardId>; PLAYER_COUNT],
) -> Result<[BTreeSet<CardId>; PLAYER_COUNT], TableError> {
    let sets: Vec<_> = lists
        .into_iter()
        .map(unique_cards)
        .collect::<Result<_, _>>()?;
    Ok(sets.try_into().expect("five player lists"))
}
impl TryFrom<TableWire> for CardTable {
    type Error = TableError;
    fn try_from(wire: TableWire) -> Result<Self, Self::Error> {
        let mut reservations = BTreeMap::new();
        for reservation in wire.reservations {
            if reservations.insert(reservation.id, reservation).is_some() {
                return Err(TableError::InvalidState("duplicate reservation ID"));
            }
        }
        let mut activations = BTreeMap::new();
        for played in wire.activations {
            if activations.insert(played.card, played.activation).is_some() {
                return Err(TableError::InvalidState("duplicate played card"));
            }
        }
        let mut fence_markers = BTreeMap::new();
        for marker in wire.fence_markers {
            if fence_markers.insert(marker.source, marker.space).is_some() {
                return Err(TableError::InvalidState("duplicate fence marker"));
            }
        }
        let table = Self {
            occupation_markers: wire.occupation_markers,
            meeting_occupations: wire.meeting_occupations,
            writing_maniac_occupations: wire.writing_maniac_occupations,
            occupation_pile: wire.occupation_pile,
            occupation_draw: wire.occupation_draw,
            geode_draw: wire.geode_draw,
            occupation_lease: wire.occupation_lease,
            fence_markers,
            baking_marker: wire.baking_marker,
            major_supply: unique_cards(wire.major_supply)?,
            hands: card_sets(wire.hands)?,
            owned: card_sets(wire.owned)?,
            dealt: unique_cards(wire.dealt)?,
            discarded: unique_cards(wire.discarded)?,
            pawned_improvements: unique_cards(wire.pawned_improvements)?,
            activations,
            linen_weaver_rotations: wire.linen_weaver_rotations,
            play_history: wire.play_history,
            reservations,
            next_reservation_id: wire.next_reservation_id,
        };
        table.validate()?;
        Ok(table)
    }
}
impl From<CardTable> for TableWire {
    fn from(table: CardTable) -> Self {
        Self {
            occupation_markers: table.occupation_markers,
            meeting_occupations: table.meeting_occupations,
            writing_maniac_occupations: table.writing_maniac_occupations,
            occupation_pile: table.occupation_pile,
            occupation_draw: table.occupation_draw,
            geode_draw: table.geode_draw,
            occupation_lease: table.occupation_lease,
            major_supply: table.major_supply.into_iter().collect(),
            hands: table.hands.map(|set| set.into_iter().collect()),
            owned: table.owned.map(|set| set.into_iter().collect()),
            dealt: table.dealt.into_iter().collect(),
            discarded: table.discarded.into_iter().collect(),
            pawned_improvements: table.pawned_improvements.into_iter().collect(),
            activations: table
                .activations
                .into_iter()
                .map(|(card, activation)| PlayedActivation { card, activation })
                .collect(),
            linen_weaver_rotations: table.linen_weaver_rotations,
            play_history: table.play_history,
            baking_marker: table.baking_marker,
            fence_markers: table
                .fence_markers
                .into_iter()
                .map(|(source, space)| FenceActionMarker { source, space })
                .collect(),
            reservations: table.reservations.into_values().collect(),
            next_reservation_id: table.next_reservation_id,
        }
    }
}
fn majors() -> BTreeSet<CardId> {
    CardId::MAJORS.into_iter().collect()
}
fn check_player(player: usize) -> Result<(), TableError> {
    if player < PLAYER_COUNT {
        Ok(())
    } else {
        Err(TableError::InvalidPlayer(player))
    }
}
fn check_round(round: u8) -> Result<(), TableError> {
    if (1..=14).contains(&round) {
        Ok(())
    } else {
        Err(TableError::InvalidRound(round))
    }
}
impl Default for CardTable {
    fn default() -> Self {
        Self::empty_default()
    }
}
impl CardTable {
    pub fn empty_default() -> Self {
        Self::new(std::array::from_fn(|_| vec![])).expect("empty hands and ten majors are valid")
    }
    pub fn new(hands: [Vec<CardId>; PLAYER_COUNT]) -> Result<Self, TableError> {
        let hands = card_sets(hands)?;
        let dealt = hands.iter().flatten().copied().collect();
        let table = Self {
            meeting_occupations: vec![],
            occupation_pile: vec![],
            occupation_markers: vec![],
            writing_maniac_occupations: vec![],
            occupation_draw: None,
            geode_draw: Vec::new(),
            occupation_lease: None,
            major_supply: majors(),
            hands,
            owned: std::array::from_fn(|_| BTreeSet::new()),
            dealt,
            discarded: BTreeSet::new(),
            pawned_improvements: BTreeSet::new(),
            activations: BTreeMap::new(),
            linen_weaver_rotations: None,
            play_history: Vec::new(),
            fence_markers: BTreeMap::new(),
            baking_marker: None,
            reservations: BTreeMap::new(),
            next_reservation_id: 1,
        };
        table.validate()?;
        Ok(table)
    }
    pub(crate) fn from_deal(dealt: crate::setup::DealtCards) -> Result<Self, TableError> {
        let mut table = Self::new(dealt.hands)?;
        table.occupation_pile = dealt.remaining_occupations;
        table.validate()?;
        Ok(table)
    }
    pub(crate) fn meeting_occupations(&self) -> &[CardId] {
        &self.meeting_occupations
    }
    pub(crate) fn meeting_post_source(
        &self,
    ) -> Option<crate::occupation_sources::PhysicalRuleSource> {
        let activation = self.activation(CardId::MeetingPost)?;
        let owner = self
            .play_history
            .iter()
            .rev()
            .find(|play| play.event_id == activation.event_id)?
            .owner;
        self.physical_rule_source(owner, CardId::MeetingPost)
    }
    fn meeting_source_for(
        &self,
        card: CardId,
    ) -> Option<crate::occupation_sources::PhysicalRuleSource> {
        self.meeting_occupations
            .contains(&card)
            .then(|| self.meeting_post_source())
            .flatten()
    }
    pub(crate) fn contribute_meeting_occupation(
        &mut self,
        player: usize,
        card: CardId,
    ) -> Result<(), TableError> {
        check_player(player)?;
        if cards::metadata(card).kind != CardKind::Occupation || !self.hands[player].remove(&card) {
            return Err(TableError::MissingFromHand(card));
        }
        self.meeting_occupations.push(card);
        Ok(())
    }
    pub(crate) fn fill_meeting_occupations(&mut self) -> bool {
        let count = PLAYER_COUNT
            .saturating_sub(self.meeting_occupations.len())
            .min(self.occupation_pile.len());
        for card in self.occupation_pile.drain(..count) {
            self.dealt.insert(card);
            self.meeting_occupations.push(card);
        }
        count > 0
    }
    pub(crate) fn occupation_pile(&self) -> &[CardId] {
        &self.occupation_pile
    }
    pub(crate) fn minor_occupation_exchange_positions(&self, player: usize) -> Vec<usize> {
        if self.occupation_pile.is_empty()
            || self.occupation_draw.is_some()
            || !self.may_discard_hand_cards(player)
        {
            return vec![];
        }
        self.hands[player]
            .iter()
            .enumerate()
            .filter_map(|(position, &card)| {
                (cards::metadata(card).kind == CardKind::MinorImprovement).then_some(position)
            })
            .collect()
    }
    pub(crate) fn exchange_minor_for_occupation(
        &mut self,
        player: usize,
        minor: CardId,
    ) -> Result<(), TableError> {
        check_player(player)?;
        self.require_hand_discard(player)?;
        if self.occupation_draw.is_some()
            || self.occupation_pile.is_empty()
            || cards::metadata(minor).kind != CardKind::MinorImprovement
            || !self.hands[player].contains(&minor)
        {
            return Err(TableError::InvalidState("minor or occupation pile changed"));
        }
        let occupation = self.occupation_pile.remove(0);
        self.hands[player].remove(&minor);
        self.discarded.insert(minor);
        self.hands[player].insert(occupation);
        self.dealt.insert(occupation);
        Ok(())
    }
    pub(crate) fn draw_occupations_into_hand(
        &mut self,
        player: usize,
        count: usize,
    ) -> Result<Vec<CardId>, TableError> {
        check_player(player)?;
        if self.occupation_draw.is_some() {
            return Err(TableError::InvalidState(
                "an occupation draw is already active",
            ));
        }
        let cards: Vec<_> = self
            .occupation_pile
            .drain(..count.min(self.occupation_pile.len()))
            .collect();
        self.hands[player].extend(cards.iter().copied());
        self.dealt.extend(cards.iter().copied());
        Ok(cards)
    }

    pub(crate) fn occupation_draw(&self) -> Option<&crate::governor::OccupationDraw> {
        self.occupation_draw.as_ref()
    }
    pub(crate) fn draw_occupations(
        &mut self,
        draw: crate::governor::OccupationDraw,
    ) -> Result<(), TableError> {
        if self.occupation_draw.is_some()
            || draw.cards
                != self
                    .occupation_pile
                    .iter()
                    .take(4)
                    .copied()
                    .collect::<Vec<_>>()
            || !draw.valid()
        {
            return Err(TableError::InvalidState("occupation draw changed"));
        }
        self.occupation_pile.drain(..draw.cards.len());
        self.dealt.extend(draw.cards.iter().copied());
        self.occupation_draw = Some(draw);
        Ok(())
    }
    pub(crate) fn keep_drawn_occupations(
        &mut self,
        owner: usize,
        positions: &[u8],
    ) -> Result<Vec<CardId>, TableError> {
        let draw = self
            .occupation_draw
            .as_ref()
            .ok_or(TableError::InvalidState("no occupation draw"))?;
        let expected = draw.cards.len().min(2);
        if owner != draw.owner
            || positions.len() != expected
            || positions.windows(2).any(|p| p[0] >= p[1])
            || positions
                .iter()
                .any(|&p| usize::from(p) >= draw.cards.len())
        {
            return Err(TableError::InvalidState("invalid occupation positions"));
        }
        let draw = self.occupation_draw.take().expect("validated draw");
        let mut kept = Vec::new();
        for (index, card) in draw.cards.into_iter().enumerate() {
            if positions.contains(&(index as u8)) {
                self.hands[owner].insert(card);
                kept.push(card);
            } else {
                self.discarded.insert(card);
            }
        }
        Ok(kept)
    }
    pub fn baking_marker(&self) -> Option<&crate::marked_baking::BakingActionMarker> {
        self.baking_marker.as_ref().filter(|marker| {
            self.rule_source_live(crate::occupation_sources::RuleSource::Physical {
                source: marker.source,
            })
        })
    }
    pub(crate) fn place_baking_marker(
        &mut self,
        marker: crate::marked_baking::BakingActionMarker,
    ) -> Result<(), TableError> {
        if marker.source.card != CardId::MasterBakersApprentice
            || marker.space.trim().is_empty()
            || !self.rule_source_live(crate::occupation_sources::RuleSource::Physical {
                source: marker.source,
            })
        {
            return Err(TableError::InvalidState("invalid baking marker source"));
        }
        if self
            .baking_marker
            .as_ref()
            .is_some_and(|existing| existing != &marker)
        {
            return Err(TableError::InvalidState("baking marker is already placed"));
        }
        self.baking_marker = Some(marker);
        Ok(())
    }
    pub fn fence_marker(&self, player: usize) -> Option<&str> {
        self.owned
            .get(player)?
            .iter()
            .find_map(|card| self.fence_markers.get(card).map(String::as_str))
    }
    pub(crate) fn place_fence_marker(
        &mut self,
        player: usize,
        source: CardId,
        space: String,
    ) -> Result<(), TableError> {
        if source != CardId::FencePlacer
            || !self.active_owned(player)?.contains(&source)
            || space.trim().is_empty()
        {
            return Err(TableError::InvalidState(
                "invalid fence marker source or space",
            ));
        }
        if let Some(existing) = self.fence_markers.get(&source) {
            return if *existing == space {
                Ok(())
            } else {
                Err(TableError::InvalidState("fence marker is already placed"))
            };
        }
        self.fence_markers.insert(source, space);
        Ok(())
    }
    /// Currently owned physical plough cards; usage counters do not remove cards.
    pub(crate) fn active_plough_count(&self) -> u32 {
        self.owned
            .iter()
            .flatten()
            .filter(|&&card| {
                self.effect_is_active(card)
                    && cards::card(card).is_ok_and(|definition| {
                        definition.modifiers.iter().any(|modifier| {
                            matches!(
                                modifier,
                                cards::Modifier::PloughIdentity
                                    | cards::Modifier::PlowUpgrade { .. }
                            )
                        })
                    })
            })
            .count() as u32
    }
    pub fn activation(&self, card: CardId) -> Option<CardActivation> {
        self.activations.get(&card).copied()
    }

    pub(crate) fn linen_weaver_holder(&self) -> Option<usize> {
        self.owned
            .iter()
            .position(|cards| cards.contains(&CardId::LinenWeaver))
    }

    pub(crate) fn linen_weaver_original_holder(&self, player: usize) -> bool {
        self.linen_weaver_holder() == Some(player)
            && self
                .physical_rule_source(player, CardId::LinenWeaver)
                .is_some_and(|source| {
                    self.play_history.iter().any(|play| {
                        play.event_id == source.activation_event_id && play.owner == player
                    })
                })
    }

    pub(crate) fn pass_linen_weaver(
        &mut self,
        round: u8,
    ) -> Result<Option<(crate::occupation_sources::PhysicalRuleSource, usize)>, TableError> {
        let card = CardId::LinenWeaver;
        let Some(owner) = self.linen_weaver_holder() else {
            return Ok(None);
        };
        let Some(source) = self.physical_rule_source(owner, card) else {
            return Ok(None);
        };
        let activation = self.activation(card).expect("live Linen Weaver");
        let rotations = self
            .linen_weaver_rotations
            .map_or(0, std::num::NonZeroU8::get);
        let due = round.saturating_sub(activation.round);
        if due <= rotations {
            return Ok(None);
        }
        if due != rotations + 1 {
            return Err(TableError::InvalidState(
                "Linen Weaver missed a round rotation",
            ));
        }
        let recipient = (owner + 1) % PLAYER_COUNT;
        self.owned[owner].remove(&card);
        self.owned[recipient].insert(card);
        self.linen_weaver_rotations = std::num::NonZeroU8::new(due);
        self.clear_invalid_occupation_lease();
        Ok(Some((source, recipient)))
    }
    pub fn major_supply(&self) -> &BTreeSet<CardId> {
        &self.major_supply
    }
    pub fn effect_is_active(&self, card: CardId) -> bool {
        self.activations
            .get(&card)
            .is_some_and(|a| a.status == OccupationEffectStatus::Active)
    }
    pub(crate) fn activation_is_face_down(&self, card: CardId, event_id: u64) -> bool {
        self.activations.get(&card).is_some_and(|activation| {
            activation.event_id == event_id
                && matches!(activation.status, OccupationEffectStatus::FaceDown { .. })
        })
    }
    pub fn active_owned(&self, player: usize) -> Result<BTreeSet<CardId>, TableError> {
        Ok(self
            .owned(player)?
            .iter()
            .copied()
            .filter(|&card| self.effect_is_active(card))
            .collect())
    }
    pub(crate) fn physical_rule_source(
        &self,
        owner: usize,
        card: CardId,
    ) -> Option<crate::occupation_sources::PhysicalRuleSource> {
        if !self.owned(owner).ok()?.contains(&card) || !self.effect_is_active(card) {
            return None;
        }
        Some(crate::occupation_sources::PhysicalRuleSource {
            card,
            owner,
            activation_event_id: self.activation(card)?.event_id,
        })
    }
    pub(crate) fn rule_source(
        &self,
        owner: usize,
        card: CardId,
    ) -> Option<crate::occupation_sources::RuleSource> {
        self.physical_rule_source(owner, card)
            .map(|source| crate::occupation_sources::RuleSource::Physical { source })
            .or_else(|| {
                self.occupation_lease
                    .filter(|lease| {
                        lease.source.jack.owner == owner && lease.source.copied.card == card
                    })
                    .map(|lease| lease.rule_source())
                    .filter(|&source| self.rule_source_live(source))
            })
    }
    pub(crate) fn rule_cards(&self, owner: usize) -> Result<BTreeSet<CardId>, TableError> {
        let mut cards = self.active_owned(owner)?;
        if let Some(lease) = self
            .occupation_lease
            .filter(|lease| lease.source.jack.owner == owner)
            && self.rule_source_live(lease.rule_source())
        {
            cards.insert(lease.source.copied.card);
        }
        Ok(cards)
    }
    pub(crate) fn rule_source_live(&self, source: crate::occupation_sources::RuleSource) -> bool {
        if source.physical().validate().is_err()
            || self.physical_rule_source(source.physical().owner, source.card())
                != Some(source.physical())
        {
            return false;
        }
        match source {
            crate::occupation_sources::RuleSource::Physical { .. } => true,
            crate::occupation_sources::RuleSource::Borrowed { source } => {
                self.occupation_lease
                    .is_some_and(|lease| lease.source == source)
                    && self.physical_rule_source(source.jack.owner, source.jack.card)
                        == Some(source.jack)
            }
        }
    }
    pub(crate) fn occupation_lease(&self) -> Option<crate::occupation_sources::OccupationLease> {
        self.occupation_lease
    }
    pub(crate) fn install_occupation_lease(
        &mut self,
        lease: crate::occupation_sources::OccupationLease,
    ) -> Result<(), TableError> {
        lease.validate().map_err(TableError::InvalidState)?;
        if self.physical_rule_source(lease.source.jack.owner, lease.source.jack.card)
            != Some(lease.source.jack)
            || self.physical_rule_source(lease.source.copied.owner, lease.source.copied.card)
                != Some(lease.source.copied)
        {
            return Err(TableError::InvalidState("occupation lease source changed"));
        }
        self.occupation_lease = Some(lease);
        Ok(())
    }
    fn clear_invalid_occupation_lease(&mut self) {
        if self.occupation_lease.is_some_and(|lease| {
            self.physical_rule_source(lease.source.jack.owner, lease.source.jack.card)
                != Some(lease.source.jack)
                || self.physical_rule_source(lease.source.copied.owner, lease.source.copied.card)
                    != Some(lease.source.copied)
        }) {
            self.occupation_lease = None;
        }
    }
    pub(crate) fn expire_occupation_lease(
        &mut self,
        expiry: crate::occupation_sources::LeaseExpiry,
    ) -> Option<crate::occupation_sources::OccupationLease> {
        if self
            .occupation_lease
            .is_some_and(|lease| lease.expiry == expiry)
        {
            self.occupation_lease.take()
        } else {
            None
        }
    }
    pub(crate) fn bind_occupation_lease_turn(
        &mut self,
        work_phase_event_id: u64,
        actor: usize,
        turn_event_id: u64,
    ) {
        if let Some(lease) = self.occupation_lease.as_mut()
            && lease.expiry
                == (crate::occupation_sources::LeaseExpiry::NextWorkTurn {
                    work_phase_event_id,
                    actor,
                })
        {
            lease.expiry = crate::occupation_sources::LeaseExpiry::WorkTurnEnd {
                event_id: turn_event_id,
            };
        }
    }
    pub(crate) fn discard_ram(
        &mut self,
        source: crate::occupation_sources::PhysicalRuleSource,
    ) -> Result<(), TableError> {
        if source.card != CardId::Ram
            || self.physical_rule_source(source.owner, source.card) != Some(source)
        {
            return Err(TableError::InvalidState("Ram discard source changed"));
        }
        self.discard_owned_card(source.owner, source.card);
        Ok(())
    }

    pub(crate) fn discard_owned_card(&mut self, owner: usize, card: CardId) {
        self.owned[owner].remove(&card);
        if card == CardId::LinenWeaver {
            self.linen_weaver_rotations = None;
        }
        let activation = self
            .activations
            .remove(&card)
            .expect("owned occupation activation");
        self.discarded.insert(card);
        if card == CardId::WritingManiac {
            self.unseal_all_writing_maniac_occupations(owner, activation.event_id);
        }
        self.fence_markers.remove(&card);
        if self
            .baking_marker
            .as_ref()
            .is_some_and(|marker| marker.source.card == card)
        {
            self.baking_marker = None;
        }
        for r in self.reservations.values_mut().filter(|r| {
            r.source == card
                && r.source_activation_event_id == activation.event_id
                && r.status == ReservationStatus::Pending
        }) {
            r.status = ReservationStatus::Cancelled;
        }
        self.clear_invalid_occupation_lease();
    }
    pub(crate) fn deactivate_occupation(
        &mut self,
        player: usize,
        card: CardId,
        activation: u64,
        cause_event_id: u64,
    ) -> Result<(), TableError> {
        check_player(player)?;
        if cause_event_id == 0
            || !cards::counts_as_occupation(card)
            || !self.owned[player].contains(&card)
            || !self.activations.get(&card).is_some_and(|a| {
                a.event_id == activation && a.status == OccupationEffectStatus::Active
            })
        {
            return Err(TableError::InvalidState(
                "occupation deactivation source changed",
            ));
        }
        self.activations
            .get_mut(&card)
            .expect("validated activation")
            .status = OccupationEffectStatus::FaceDown { cause_event_id };
        if card == CardId::WritingManiac {
            self.unseal_all_writing_maniac_occupations(player, activation);
        }
        self.clear_invalid_occupation_lease();
        self.fence_markers.remove(&card);
        if self
            .baking_marker
            .as_ref()
            .is_some_and(|marker| marker.source.card == card)
        {
            self.baking_marker = None;
        }
        for r in self.reservations.values_mut().filter(|r| {
            r.source == card
                && r.source_activation_event_id == activation
                && r.status == ReservationStatus::Pending
        }) {
            r.status = ReservationStatus::Cancelled;
        }
        Ok(())
    }
    pub(crate) fn owned_bielefeld_count(&self, player: usize) -> u32 {
        cards::count_deck_cards(
            self.owned(player).expect("known player").iter().copied(),
            cards::Deck::Bi,
        )
    }

    pub(crate) fn writing_maniac_occupations(&self) -> &[WritingManiacOccupation] {
        &self.writing_maniac_occupations
    }

    fn validates_writing_maniac_slot(&self, owner: usize, source_event_id: u64, round: u8) -> bool {
        self.physical_rule_source(owner, CardId::WritingManiac)
            .is_some_and(|source| source.activation_event_id == source_event_id)
            && WRITING_MANIAC_ROUNDS.contains(&round)
            && self
                .activation(CardId::WritingManiac)
                .is_some_and(|source| source.round < round)
    }

    pub(crate) fn seal_writing_maniac_occupation(
        &mut self,
        entry: WritingManiacOccupation,
    ) -> Result<(), TableError> {
        check_player(entry.owner)?;
        if !self.validates_writing_maniac_slot(entry.owner, entry.source_event_id, entry.round)
            || self
                .writing_maniac_occupations
                .iter()
                .any(|other| other.owner == entry.owner && other.round == entry.round)
            || cards::metadata(entry.card).kind != CardKind::Occupation
            || !self.hands[entry.owner].remove(&entry.card)
        {
            return Err(TableError::InvalidState(
                "invalid Writing Maniac occupation reservation",
            ));
        }
        self.writing_maniac_occupations.push(entry);
        self.writing_maniac_occupations
            .sort_by_key(|entry| (entry.owner, entry.round));
        Ok(())
    }

    pub(crate) fn unseal_writing_maniac_occupation(
        &mut self,
        entry: WritingManiacOccupation,
    ) -> Result<(), TableError> {
        let index = self
            .writing_maniac_occupations
            .iter()
            .position(|candidate| *candidate == entry)
            .ok_or(TableError::InvalidState(
                "Writing Maniac reservation changed",
            ))?;
        self.writing_maniac_occupations.remove(index);
        self.hands[entry.owner].insert(entry.card);
        Ok(())
    }

    fn unseal_all_writing_maniac_occupations(&mut self, owner: usize, source_event_id: u64) {
        let hand = &mut self.hands[owner];
        self.writing_maniac_occupations.retain(|entry| {
            if entry.owner == owner && entry.source_event_id == source_event_id {
                hand.insert(entry.card);
                false
            } else {
                true
            }
        });
    }

    pub fn owned(&self, player: usize) -> Result<&BTreeSet<CardId>, TableError> {
        check_player(player)?;
        Ok(&self.owned[player])
    }
    /// Hands are private information. A public observation must expose this only
    /// to its owner; serializing CardTable is a trusted save, not an observation.
    pub(crate) fn was_dealt(&self, card: CardId) -> bool {
        self.dealt.contains(&card)
    }

    pub fn hand(&self, player: usize) -> Result<&BTreeSet<CardId>, TableError> {
        check_player(player)?;
        Ok(&self.hands[player])
    }
    pub(crate) fn may_discard_hand_cards(&self, player: usize) -> bool {
        !self.effect_is_active(CardId::LanternWonder)
            || !self.owned[player].contains(&CardId::LanternWonder)
    }
    fn require_hand_discard(&self, player: usize) -> Result<(), TableError> {
        if !self.may_discard_hand_cards(player) {
            return Err(TableError::InvalidState(
                "Lantern Wonder requires hand cards to be played",
            ));
        }
        Ok(())
    }
    pub(crate) fn archive_hand(&mut self, player: usize) -> Result<(), TableError> {
        check_player(player)?;
        if !self.hands[player].is_empty() {
            self.require_hand_discard(player)?;
        }
        self.discarded.append(&mut self.hands[player]);
        Ok(())
    }

    pub(crate) fn exchange_begging_letter(
        &mut self,
        source: CardPlayHistory,
        offers: &[(usize, CardId)],
        kept: Option<CardId>,
        redistribution: &[(usize, CardId)],
    ) -> Result<(), TableError> {
        check_player(source.owner)?;
        if source.card != CardId::BeggingLetter
            || !self.owned[source.owner].contains(&source.card)
            || self.activation(source.card).is_none_or(|active| {
                active.event_id != source.event_id
                    || active.round != source.round
                    || active.status != OccupationEffectStatus::Active
            })
            || kept.is_some() == offers.is_empty()
            || kept.is_some_and(|kept| !offers.iter().any(|&(_, card)| card == kept))
        {
            return Err(TableError::InvalidState("invalid Begging Letter exchange"));
        }
        let donors: BTreeSet<_> = offers.iter().map(|&(player, _)| player).collect();
        let recipients: BTreeSet<_> = redistribution.iter().map(|&(player, _)| player).collect();
        let expected: BTreeSet<_> = std::iter::once(source.card)
            .chain(
                offers
                    .iter()
                    .map(|&(_, card)| card)
                    .filter(|&card| Some(card) != kept),
            )
            .collect();
        let dealt: BTreeSet<_> = redistribution.iter().map(|&(_, card)| card).collect();
        if donors.len() != offers.len()
            || recipients.len() != redistribution.len()
            || recipients.contains(&source.owner)
            || (!donors.is_empty() && donors != recipients)
            || dealt.len() != redistribution.len()
            || dealt != expected
        {
            return Err(TableError::InvalidState(
                "Begging Letter distribution changed",
            ));
        }
        let mut next = self.clone();
        for &(donor, card) in offers {
            check_player(donor)?;
            if cards::metadata(card).kind != CardKind::MinorImprovement
                || !next.hands[donor].remove(&card)
            {
                return Err(TableError::InvalidState(
                    "Begging Letter offers require a minor improvement from hand",
                ));
            }
        }
        next.owned[source.owner].remove(&source.card);
        next.activations.remove(&source.card);
        if let Some(card) = kept {
            next.hands[source.owner].insert(card);
        }
        for &(recipient, card) in redistribution {
            check_player(recipient)?;
            next.hands[recipient].insert(card);
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    pub(crate) fn archive_hand_card(
        &mut self,
        player: usize,
        position: usize,
    ) -> Result<(), TableError> {
        let card = *self
            .hand(player)?
            .iter()
            .nth(position)
            .ok_or(TableError::InvalidState("hand position is out of range"))?;
        self.discard_from_hand(player, card)
    }

    pub(crate) fn discard_from_hand(
        &mut self,
        player: usize,
        card: CardId,
    ) -> Result<(), TableError> {
        check_player(player)?;
        self.require_hand_discard(player)?;
        if !self.hands[player].remove(&card) {
            return Err(TableError::InvalidState("discarded card is not in hand"));
        }
        self.discarded.insert(card);
        Ok(())
    }

    pub(crate) fn project_carriage_play(&mut self, player: usize, card: CardId) {
        self.move_hand_card_to_archive(player, card);
    }
    fn move_hand_card_to_archive(&mut self, player: usize, card: CardId) {
        if self.hands[player].remove(&card) {
            self.discarded.insert(card);
        }
    }

    pub(crate) fn reserve_geode_draw(&mut self, drawn: &[CardId]) -> Result<(), TableError> {
        if !self.geode_draw.is_empty()
            || drawn.len() > 3
            || drawn.iter().copied().collect::<BTreeSet<_>>().len() != drawn.len()
            || drawn.iter().any(|card| {
                self.dealt.contains(card)
                    || cards::metadata(*card).kind != CardKind::MinorImprovement
            })
        {
            return Err(TableError::InvalidState("invalid Geode draw"));
        }
        self.dealt.extend(drawn.iter().copied());
        self.geode_draw = drawn.to_vec();
        Ok(())
    }
    pub(crate) fn keep_geode_draw(
        &mut self,
        player: usize,
        drawn: &[CardId],
        position: u8,
    ) -> Result<(), TableError> {
        check_player(player)?;
        if self.geode_draw != drawn || usize::from(position) >= drawn.len() {
            return Err(TableError::InvalidState("invalid Geode selection"));
        }
        for (index, card) in self.geode_draw.drain(..).enumerate() {
            if index == usize::from(position) {
                self.hands[player].insert(card);
            } else {
                self.discarded.insert(card);
            }
        }
        Ok(())
    }
    pub(crate) fn undealt_minors(&self, decks: &[cards::Deck]) -> Vec<CardId> {
        cards::all_metadata()
            .iter()
            .filter(|metadata| {
                metadata.kind == CardKind::MinorImprovement
                    && metadata.deck.is_some_and(|deck| decks.contains(&deck))
                    && !self.dealt.contains(&metadata.id)
            })
            .map(|metadata| metadata.id)
            .collect()
    }

    pub(crate) fn replace_minor_hand(
        &mut self,
        player: usize,
        drawn: &[CardId],
    ) -> Result<Vec<CardId>, TableError> {
        check_player(player)?;
        let unique: BTreeSet<_> = drawn.iter().copied().collect();
        if drawn.len() != 7
            || unique.len() != drawn.len()
            || drawn.iter().any(|id| {
                cards::metadata(*id).kind != CardKind::MinorImprovement || self.dealt.contains(id)
            })
        {
            return Err(TableError::InvalidState(
                "replacement hand must contain seven undealt minor improvements",
            ));
        }
        let mut next = self.clone();
        let discarded = next.replace_hand_kind(player, CardKind::MinorImprovement, drawn)?;
        next.validate()?;
        *self = next;
        Ok(discarded)
    }

    pub(crate) fn redraw_occupation_hand(
        &mut self,
        player: usize,
    ) -> Result<(usize, usize), TableError> {
        check_player(player)?;
        let drawn: Vec<_> = self.occupation_pile.iter().copied().take(7).collect();
        let discarded = self.replace_hand_kind(player, CardKind::Occupation, &drawn)?;
        self.occupation_pile.drain(..drawn.len());
        Ok((discarded.len(), drawn.len()))
    }

    fn replace_hand_kind(
        &mut self,
        player: usize,
        kind: CardKind,
        drawn: &[CardId],
    ) -> Result<Vec<CardId>, TableError> {
        let discarded: Vec<_> = self.hands[player]
            .iter()
            .filter(|&&id| cards::metadata(id).kind == kind)
            .copied()
            .collect();
        if !discarded.is_empty() {
            self.require_hand_discard(player)?;
        }
        for &id in &discarded {
            self.move_hand_card_to_archive(player, id);
        }
        self.hands[player].extend(drawn.iter().copied());
        self.dealt.extend(drawn.iter().copied());
        Ok(discarded)
    }

    pub(crate) fn marked_occupation_plays(
        &self,
        player: usize,
    ) -> impl Iterator<Item = CardPlayHistory> + '_ {
        self.occupation_markers
            .iter()
            .map(|marker| marker.play)
            .filter(move |play| play.owner == player)
    }

    pub fn occupation_count(&self, player: usize) -> Result<u32, TableError> {
        let active_and_face_down = self
            .owned(player)?
            .iter()
            .filter(|&&id| cards::counts_as_occupation(id))
            .count();
        Ok((active_and_face_down + self.marked_occupation_plays(player).count()) as u32)
    }
    fn other_player_minor_occupation_counts(&self, player: usize) -> [u32; PLAYER_COUNT - 1] {
        std::array::from_fn(|offset| {
            let other = (player + offset + 1) % PLAYER_COUNT;
            self.occupation_count(other).expect("known player")
                + u32::from(
                    self.owned[other].contains(&CardId::Academic)
                        && self.effect_is_active(CardId::Academic),
                )
        })
    }
    pub(crate) fn pawned_improvements(&self) -> &BTreeSet<CardId> {
        &self.pawned_improvements
    }

    fn pawn_value(card: CardId) -> Option<u32> {
        let definition = cards::card(card).ok()?;
        (definition.kind != CardKind::Occupation
            && definition.play_disposition == PlayDisposition::Keep
            && definition.printed_points > 0)
            .then(|| u32::try_from(i64::from(definition.printed_points) * 3).ok())
            .flatten()
    }

    pub(crate) fn pawnable_improvements(&self, player: usize) -> Vec<(CardId, u32)> {
        self.owned[player]
            .iter()
            .filter_map(|&card| {
                if self.pawned_improvements.contains(&card) {
                    return None;
                }
                Self::pawn_value(card).map(|food| (card, food))
            })
            .collect()
    }

    pub(crate) fn pawn_improvement(
        &mut self,
        player: usize,
        card: CardId,
    ) -> Result<(), TableError> {
        if !self.owned(player)?.contains(&card)
            || Self::pawn_value(card).is_none()
            || !self.pawned_improvements.insert(card)
        {
            return Err(TableError::InvalidState("improvement cannot be pawned"));
        }
        Ok(())
    }

    pub(crate) fn take_future_food(
        &mut self,
        player: usize,
        round: u8,
        target: FutureFood,
    ) -> Result<(), TableError> {
        let receipt = self
            .reservations
            .values_mut()
            .find(|r| r.future_food(player, round) == Some(target))
            .ok_or(TableError::InvalidState(
                "scheduled food is no longer available",
            ))?;
        let quantity = receipt
            .goods
            .get_mut(&crate::Good::Food)
            .expect("eligible food");
        *quantity -= 1;
        if *quantity == 0 {
            receipt.goods.remove(&crate::Good::Food);
        }
        if receipt.goods.is_empty() {
            receipt.status = ReservationStatus::Redirected;
        }
        Ok(())
    }
    pub fn reservations(&self) -> impl Iterator<Item = &Reservation> {
        self.reservations.values()
    }
    pub fn has_been_played(&self, card: CardId) -> bool {
        self.play_history.iter().any(|played| played.card == card)
    }
    pub(crate) fn has_played_occupation(&self, owner: usize, card: CardId) -> bool {
        self.owned
            .get(owner)
            .is_some_and(|owned| owned.contains(&card))
            || self.discarded.contains(&card)
                && self
                    .play_history
                    .iter()
                    .any(|play| play.owner == owner && play.card == card)
    }
    pub(crate) fn successful_plays(&self) -> impl Iterator<Item = CardPlayHistory> + '_ {
        self.play_history.iter().copied()
    }
    pub(crate) fn played_in_round(&self, owner: usize, card: CardId, round: u8) -> bool {
        self.play_history
            .iter()
            .rev()
            .take_while(|play| play.round == round)
            .any(|play| play.owner == owner && play.card == card)
    }
    pub fn played_cards(&self) -> impl Iterator<Item = CardId> + '_ {
        self.play_history.iter().map(|played| played.card)
    }
    fn validate_play_source(&self, player: usize, id: CardId) -> Result<(), TableError> {
        check_player(player)?;
        if matches!(id, CardId::Broom | CardId::Professor)
            && !self.may_discard_hand_cards(player)
            && self.hands[player].iter().any(|&other| {
                other != id && cards::metadata(other).kind == cards::metadata(id).kind
            })
        {
            return Err(CardError::PrerequisiteNotMet.into());
        }
        if cards::metadata(id).kind == CardKind::MajorImprovement {
            if !self.major_supply.contains(&id) {
                return Err(TableError::MajorUnavailable(id));
            }
        } else if !(self.hands[player].contains(&id)
            || (self.meeting_occupations.contains(&id)
                && self.effect_is_active(CardId::MeetingPost)))
        {
            return Err(TableError::MissingFromHand(id));
        }
        if id == CardId::FarmSchoolGraduate
            && self.successful_plays().any(|played| {
                played.owner == player && cards::metadata(played.card).kind == CardKind::Occupation
            })
        {
            return Err(CardError::PrerequisiteNotMet.into());
        }
        Ok(())
    }
    fn validate_investor_price_source(
        &self,
        player: usize,
        choice: &CostChoice,
    ) -> Result<(), TableError> {
        if choice.uses_investor_price()
            && !matches!(choice, CostChoice::Investor { source }
                if self.physical_rule_source(player, CardId::Investor)
                    .is_some_and(|physical| *source == crate::occupation_sources::RuleSource::Physical { source: physical }))
        {
            return Err(TableError::InvalidState(
                "Investor price requires its active occupation",
            ));
        }
        Ok(())
    }

    pub(crate) fn validate_occupation_fee_discount(
        &self,
        choice: &CostChoice,
    ) -> Result<(), TableError> {
        if let CostChoice::OccupationCardFood { budget, base } = choice {
            if !crate::headmaster::is_occupation_food_source(budget.source.card())
                || !self.rule_source_live(budget.source)
            {
                return Err(TableError::InvalidState(
                    "occupation card Food source is no longer active",
                ));
            }
            return self.validate_occupation_fee_discount(base);
        }
        if let CostChoice::GoldenRose { base, .. } = choice {
            return self.validate_occupation_fee_discount(base);
        }
        if let CostChoice::OccupationFeeDiscount { source } = choice
            && (source.card() != CardId::TeacherOfNations || !self.rule_source_live(*source))
        {
            return Err(TableError::InvalidState(
                "occupation fee source is no longer owned",
            ));
        }
        Ok(())
    }
    /// Validate the source, non-stock prerequisites, and cost shape without
    /// requiring stock. `prepare_play` checks affordability and stock-possession
    /// prerequisites after before-effects, immediately before payment.
    fn with_contextual_play_cost(
        mut quote: PlayQuote,
        contextual_play_cost: &Inventory,
    ) -> Result<PlayQuote, TableError> {
        for (&good, &amount) in contextual_play_cost {
            let current = quote.pay.get(&good).copied().unwrap_or(0);
            quote.pay.insert(
                good,
                current
                    .checked_add(amount)
                    .ok_or(TableError::Card(CardError::QuantityOverflow))?,
            );
        }
        Ok(quote)
    }

    fn gold_weigher_sources(
        &self,
        player: usize,
        card: CardId,
    ) -> Vec<crate::occupation_sources::RuleSource> {
        if self.activation(CardId::GoldWeigher).is_none()
            || !cards::card(card).is_ok_and(|definition| {
                definition.kind != cards::CardKind::Occupation && definition.printed_points >= 2
            })
        {
            return Vec::new();
        }
        (0..PLAYER_COUNT)
            .filter(|&owner| owner != player)
            .filter_map(|owner| self.rule_source(owner, CardId::GoldWeigher))
            .collect()
    }

    fn quote_with_context(
        &self,
        id: CardId,
        ctx: &PlayPlanContext<'_>,
        choice: CostChoice,
        contextual_cost: &Inventory,
        improvement_fee: u32,
    ) -> Result<PlayQuote, TableError> {
        let (base, budgets) = choice.into_occupation_food_budgets();
        let (base, discount) = match base {
            CostChoice::GoldenRose { maximum, base }
                if maximum.get() <= 2
                    && ctx.owned_cards.contains(&CardId::GoldenRose)
                    && (cards::metadata(id).kind == cards::CardKind::Occupation
                        || cards::is_minor_improvement_for(id, ctx.owned_cards, ctx.farm)) =>
            {
                (*base, maximum.get())
            }
            CostChoice::GoldenRose { .. } => return Err(CardError::InvalidCostChoice.into()),
            base => (base, 0),
        };
        let quote =
            Self::with_contextual_play_cost(cards::plan_play(id, ctx, base)?, contextual_cost)?;
        let mut quote = if improvement_fee > 0 {
            Self::with_contextual_play_cost(
                quote,
                &crate::goods(&[(crate::Good::Food, improvement_fee)]),
            )?
        } else {
            quote
        };
        if discount > 0
            && let Some(food) = quote.pay.get_mut(&Good::Food)
        {
            *food = food.saturating_sub(discount);
            if *food == 0 {
                quote.pay.remove(&Good::Food);
            }
        }
        if quote
            .return_cards
            .iter()
            .any(|card| self.pawned_improvements.contains(card))
        {
            return Err(TableError::InvalidState(
                "a pawned improvement cannot leave play",
            ));
        }
        cards::split_card_food_budgets(quote, budgets, ctx.owned_cards).map_err(TableError::Card)
    }
    #[cfg(test)]
    pub fn plan_play(
        &self,
        player: usize,
        id: CardId,
        choice: CostChoice,
        occupation_food_cost: Option<u32>,
        round: u8,
    ) -> Result<PreparedPlay, TableError> {
        self.plan_play_with_conditions(
            player,
            id,
            choice,
            CardPlayConditions {
                occupation_food_cost,
                farm: FarmFacts::default(),
                owner_on_fishing: false,
            },
            round,
        )
    }
    pub fn plan_play_with_conditions(
        &self,
        player: usize,
        id: CardId,
        choice: CostChoice,
        conditions: CardPlayConditions,
        round: u8,
    ) -> Result<PreparedPlay, TableError> {
        self.plan_play_with_conditions_and_cost(
            player,
            id,
            choice,
            conditions,
            Inventory::new(),
            round,
        )
    }
    pub(crate) fn plan_play_with_conditions_and_cost(
        &self,
        player: usize,
        id: CardId,
        choice: CostChoice,
        conditions: CardPlayConditions,
        contextual_play_cost: Inventory,
        round: u8,
    ) -> Result<PreparedPlay, TableError> {
        let CardPlayConditions {
            occupation_food_cost,
            farm,
            owner_on_fishing,
        } = conditions;
        self.validate_play_source(player, id)?;
        self.validate_occupation_fee_discount(&choice)?;
        self.validate_investor_price_source(player, &choice)?;
        check_round(round)?;
        if matches!(
            cards::card(id)?.prerequisite,
            cards::Prerequisite::OwnerFamilyOnFishing
        ) && !owner_on_fishing
        {
            return Err(CardError::PrerequisiteNotMet.into());
        }
        let owned_cards: Vec<_> = self.rule_cards(player)?.into_iter().collect();
        let other_player_occupations = self.other_player_minor_occupation_counts(player);
        let gold_weigher_sources = self.gold_weigher_sources(player, id);
        let quote = self.quote_with_context(
            id,
            &PlayPlanContext {
                owned_cards: &owned_cards,
                occupations: self.occupation_count(player)?,
                other_player_occupations: &other_player_occupations,
                farm: FarmFacts {
                    linen_weaver_original_holder: self.linen_weaver_original_holder(player),
                    ..farm
                },
                occupation_food_cost,
                round,
            },
            choice.clone(),
            &contextual_play_cost,
            gold_weigher_sources.len() as u32,
        )?;
        let resource_reduction_sources =
            self.chosen_resource_reduction_sources(player, id, &choice, farm)?;
        Ok(PreparedPlay {
            meeting_post: self.meeting_source_for(id),
            resource_reduction_sources,
            player,
            card: id,
            round,
            cost_choice: choice,
            occupation_food_cost,
            contextual_play_cost,
            gold_weigher_sources,
            quote,
            village_school_discount: None,
        })
    }
    /// Prepare against final stock after before-effects. This method leaves the
    /// supply, ownership and reservations unchanged, including on success.
    #[cfg(test)]
    pub fn prepare_play(
        &self,
        player: usize,
        id: CardId,
        inventory: &Inventory,
        choice: CostChoice,
        occupation_food_cost: Option<u32>,
        round: u8,
    ) -> Result<PreparedPlay, TableError> {
        self.prepare_play_with_conditions(
            player,
            id,
            inventory,
            choice,
            CardPlayConditions {
                occupation_food_cost,
                farm: FarmFacts::default(),
                owner_on_fishing: false,
            },
            round,
        )
    }
    pub fn prepare_play_with_conditions(
        &self,
        player: usize,
        id: CardId,
        inventory: &Inventory,
        choice: CostChoice,
        conditions: CardPlayConditions,
        round: u8,
    ) -> Result<PreparedPlay, TableError> {
        self.prepare_play_with_conditions_and_cost(
            player,
            id,
            inventory,
            choice,
            conditions,
            Inventory::new(),
            round,
        )
    }
    // Keep contextual grant fees distinct from printed card/action costs.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare_play_with_conditions_and_cost(
        &self,
        player: usize,
        id: CardId,
        inventory: &Inventory,
        choice: CostChoice,
        conditions: CardPlayConditions,
        contextual_play_cost: Inventory,
        round: u8,
    ) -> Result<PreparedPlay, TableError> {
        let prepared = self.plan_play_with_conditions_and_cost(
            player,
            id,
            choice,
            conditions,
            contextual_play_cost,
            round,
        )?;
        self.validate_prepared_play_stock(&prepared, inventory, conditions.farm)?;
        Ok(prepared)
    }

    pub(crate) fn validate_prepared_play_stock(
        &self,
        prepared: &PreparedPlay,
        inventory: &Inventory,
        farm: FarmFacts,
    ) -> Result<(), TableError> {
        cards::validate_play_stock(
            prepared.card,
            inventory,
            farm,
            prepared.round,
            &prepared.quote,
        )?;
        Ok(())
    }

    fn chosen_resource_reduction_sources(
        &self,
        player: usize,
        id: CardId,
        choice: &CostChoice,
        farm: FarmFacts,
    ) -> Result<Vec<crate::occupation_sources::RuleSource>, TableError> {
        let cards: Vec<_> = self.rule_cards(player)?.into_iter().collect();
        cards::resource_reduction_sources(id, &cards, farm, choice)?
            .into_iter()
            .map(|card| {
                self.rule_source(player, card)
                    .ok_or(TableError::PreparedQuoteChanged)
            })
            .collect()
    }
    pub(crate) fn improvements_used_for_payment(
        &self,
        prepared: &PreparedPlay,
        farm: FarmFacts,
    ) -> Result<Vec<crate::occupation_sources::PhysicalRuleSource>, TableError> {
        if cards::metadata(prepared.card).kind == CardKind::Occupation {
            return Ok(vec![]);
        }
        let owner = prepared.player;
        let cards: Vec<_> = self.rule_cards(owner)?.into_iter().collect();
        let occupation_count = self.occupation_count(owner)?;
        let others = self.other_player_minor_occupation_counts(owner);
        let mut sources = Vec::new();
        for source in cards
            .iter()
            .copied()
            .filter_map(|card| self.physical_rule_source(owner, card))
        {
            if cards::metadata(source.card).kind == CardKind::Occupation {
                continue;
            }
            if prepared
                .resource_reduction_sources
                .iter()
                .any(|selected| selected.physical() == source)
            {
                sources.push(source);
                continue;
            }
            if !cards::card(source.card)?.modifiers.iter().any(|modifier| {
                matches!(
                    modifier,
                    cards::Modifier::CostReduction { .. }
                        | cards::Modifier::FreeImprovement { .. }
                        | cards::Modifier::ImprovementResourceSubstitution { .. }
                )
            }) {
                continue;
            }
            let others_owned: Vec<_> = cards
                .iter()
                .copied()
                .filter(|&card| card != source.card)
                .collect();
            let other_payment = self.quote_with_context(
                prepared.card,
                &PlayPlanContext {
                    owned_cards: &others_owned,
                    occupations: occupation_count,
                    other_player_occupations: &others,
                    farm,
                    occupation_food_cost: prepared.occupation_food_cost,
                    round: prepared.round,
                },
                prepared.cost_choice.clone(),
                &prepared.contextual_play_cost,
                prepared.gold_weigher_sources.len() as u32,
            );
            let used = match other_payment {
                Ok(mut quote) => {
                    if let Some(resource) = prepared.village_school_discount {
                        crate::village_school::reduce(&mut quote.pay, resource);
                    }
                    quote.pay != prepared.quote.pay
                }
                Err(TableError::Card(CardError::InvalidCostChoice)) => true,
                Err(_) => false,
            };
            if used {
                sources.push(source);
            }
        }
        Ok(sources)
    }

    pub(crate) fn validate_resource_reduction_sources(
        &self,
        prepared: &PreparedPlay,
        farm: FarmFacts,
    ) -> Result<(), TableError> {
        let expected = self.chosen_resource_reduction_sources(
            prepared.player,
            prepared.card,
            &prepared.cost_choice,
            farm,
        )?;
        if self.meeting_source_for(prepared.card) != prepared.meeting_post
            || expected != prepared.resource_reduction_sources
            || expected
                .iter()
                .any(|&source| !self.rule_source_live(source))
        {
            return Err(TableError::PreparedQuoteChanged);
        }
        Ok(())
    }
    /// Activate only at card-play.body, after the caller has paid. Recheck the
    /// current source, ownership, non-stock prerequisites, and cost shape. Stock
    /// possession prerequisites were fixed by `prepare_play` before payment and
    /// are not rechecked against the spent stock. The latest table is updated, so
    /// intervening independent card changes stay.
    #[cfg(test)]
    pub fn commit_play(
        &mut self,
        prepared: PreparedPlay,
        activation_event_id: u64,
    ) -> Result<PlayOutcome, TableError> {
        self.commit_play_with_farm(
            prepared,
            activation_event_id,
            FarmFacts::default(),
            CardPlayTiming::Ordinary,
        )
    }
    pub fn commit_play_with_farm(
        &mut self,
        prepared: PreparedPlay,
        activation_event_id: u64,
        farm: FarmFacts,
        timing: CardPlayTiming,
    ) -> Result<PlayOutcome, TableError> {
        self.validate_resource_reduction_sources(&prepared, farm)?;
        let PreparedPlay {
            meeting_post: _,
            resource_reduction_sources: _,
            player,
            card: id,
            round,
            cost_choice,
            occupation_food_cost,
            contextual_play_cost,
            gold_weigher_sources,
            quote,
            village_school_discount,
        } = prepared;
        self.validate_play_source(player, id)?;
        self.validate_occupation_fee_discount(&cost_choice)?;
        self.validate_investor_price_source(player, &cost_choice)?;
        check_round(round)?;
        if matches!(timing, CardPlayTiming::RoundStart { round_event_id: 0 }) {
            return Err(TableError::InvalidState(
                "round.start play requires its operation",
            ));
        }
        if activation_event_id == 0
            || self
                .play_history
                .iter()
                .any(|played| played.event_id == activation_event_id)
        {
            return Err(TableError::InvalidState(
                "activation ID must be nonzero and unused",
            ));
        }
        let owned_cards: Vec<_> = self.rule_cards(player)?.into_iter().collect();
        let other_player_occupations = self.other_player_minor_occupation_counts(player);
        let mut current = self.quote_with_context(
            id,
            &PlayPlanContext {
                owned_cards: &owned_cards,
                occupations: self.occupation_count(player)?,
                other_player_occupations: &other_player_occupations,
                farm: FarmFacts {
                    linen_weaver_original_holder: self.linen_weaver_original_holder(player),
                    ..farm
                },
                occupation_food_cost,
                round,
            },
            cost_choice,
            &contextual_play_cost,
            gold_weigher_sources.len() as u32,
        )?;
        if let Some(resource) = village_school_discount
            && !crate::village_school::reduce(&mut current.pay, resource)
        {
            return Err(TableError::PreparedQuoteChanged);
        }
        if current != quote {
            return Err(TableError::PreparedQuoteChanged);
        }
        let definition = cards::card(id)?;
        let effects = cards::on_play_with_facts(
            id,
            round,
            cards::OnPlayFacts {
                farm,
                active_ploughs: self.active_plough_count(),
                well_has_goblet: id == CardId::Well && owned_cards.contains(&CardId::Goblet),
                first_occupation_play: id == CardId::WealthiestEuropean
                    && !self.successful_plays().any(|play| {
                        play.owner == player
                            && cards::metadata(play.card).kind == CardKind::Occupation
                    }),
                uniquely_fewest_occupations: id == CardId::Apprenticeship && {
                    let owner_count = self.occupation_count(player)?
                        + u32::from(owned_cards.contains(&CardId::Academic));
                    other_player_occupations
                        .iter()
                        .all(|&count| owner_count < count)
                },
                timing,
            },
        )?;
        let mut next = self.clone();
        if definition.kind == CardKind::MajorImprovement {
            next.major_supply.remove(&id);
        } else if !next.hands[player].remove(&id) {
            next.meeting_occupations.retain(|&card| card != id);
        }
        for &returned in &quote.return_cards {
            next.owned[player].remove(&returned);
            let activation = next
                .activations
                .remove(&returned)
                .expect("owned returned card has an activation");
            if definition.returned_reservations
                == cards::ReturnedReservationPolicy::CancelCurrentActivation
            {
                for reservation in next.reservations.values_mut() {
                    if reservation.owner == player
                        && reservation.source == returned
                        && reservation.source_activation_event_id == activation.event_id
                        && reservation.status == ReservationStatus::Pending
                    {
                        reservation.status = ReservationStatus::Cancelled;
                    }
                }
            }
            if cards::metadata(returned).kind == CardKind::MajorImprovement {
                next.major_supply.insert(returned);
            } else {
                next.discarded.insert(returned);
            }
        }
        if id == CardId::Retirement {
            for card in next
                .active_owned(player)?
                .into_iter()
                .filter(|&card| cards::counts_as_occupation(card))
            {
                let event = next.activations[&card].event_id;
                next.deactivate_occupation(player, card, event, activation_event_id)?;
            }
        }
        if definition.kind == CardKind::Occupation {
            if next.owned[player].contains(&CardId::CoffeeBreak)
                && let Some(activation) = next.activations.get(&CardId::CoffeeBreak)
            {
                for reservation in next.reservations.values_mut().filter(|reservation| {
                    reservation.owner == player
                        && reservation.source == CardId::CoffeeBreak
                        && reservation.source_activation_event_id == activation.event_id
                        && reservation.round > round
                        && reservation.status == ReservationStatus::Pending
                }) {
                    reservation.status = ReservationStatus::Cancelled;
                }
            }
            let discarded: Vec<_> = next.owned[player]
                .iter()
                .copied()
                .filter(|&card| {
                    cards::counts_as_occupation(card)
                        && (id == CardId::JackOfAllTrades || card == CardId::JackOfAllTrades)
                })
                .collect();
            for card in discarded {
                next.discard_owned_card(player, card);
            }
        }
        next.owned[player].insert(id);
        next.activations.insert(
            id,
            CardActivation {
                status: OccupationEffectStatus::Active,
                event_id: activation_event_id,
                round,
            },
        );
        next.play_history.push(CardPlayHistory {
            card: id,
            owner: player,
            event_id: activation_event_id,
            round,
        });
        let mut immediate_effects = vec![];
        let mut reservation_ids = vec![];
        let mut scheduled = vec![];
        for effect in effects {
            match effect {
                Effect::ScheduleReceive {
                    round: due_round,
                    goods,
                    resolution,
                    ..
                } => scheduled.push(ScheduledReceipt {
                    round: due_round,
                    goods,
                    resolution,
                }),
                other => immediate_effects.push(other),
            }
        }
        reservation_ids.extend(next.create_reservations_inner(
            ReservationBatch {
                owner: player,
                source: id,
                source_activation_event_id: activation_event_id,
                cause_event_id: activation_event_id,
                created_round: round,
                receipts: scheduled,
                repeat: ScheduleRepeat::PerTrigger,
            },
            timing,
        )?);
        next.validate()?;
        *self = next;
        Ok(PlayOutcome {
            quote,
            play_disposition: definition.play_disposition,
            immediate_effects,
            reservation_ids,
        })
    }
    /// Complete a pass-left card's printed disposition after its immediate
    /// effects. The activation ID ties the handoff to the concrete play being
    /// resolved, so a resumed or repeated step cannot move a different card.
    pub fn pass_left(
        &mut self,
        player: usize,
        id: CardId,
        activation_event_id: u64,
    ) -> Result<usize, TableError> {
        self.return_active_to_hand(
            player,
            id,
            activation_event_id,
            PlayDisposition::PassLeft,
            None,
        )
    }
    pub(crate) fn pass_left_after_use(
        &mut self,
        source: crate::occupation_sources::PhysicalRuleSource,
    ) -> Result<usize, TableError> {
        self.return_active_to_hand(
            source.owner,
            source.card,
            source.activation_event_id,
            PlayDisposition::PassLeftAfterUse,
            None,
        )
    }
    pub fn return_own_hand(
        &mut self,
        player: usize,
        id: CardId,
        activation_event_id: u64,
    ) -> Result<(), TableError> {
        self.return_active_to_hand(
            player,
            id,
            activation_event_id,
            PlayDisposition::ReturnOwnHand,
            None,
        )
        .map(|_| ())
    }
    pub(crate) fn return_active_to_hand(
        &mut self,
        player: usize,
        id: CardId,
        activation_event_id: u64,
        disposition: PlayDisposition,
        chosen_player: Option<usize>,
    ) -> Result<usize, TableError> {
        check_player(player)?;
        let recipient = match disposition {
            PlayDisposition::PassLeft | PlayDisposition::PassLeftAfterUse => {
                (player + 1) % PLAYER_COUNT
            }
            PlayDisposition::PassToChosenNeighbor => chosen_player
                .filter(|seat| crate::spittoon::neighbors(player).contains(seat))
                .ok_or(TableError::InvalidState(
                    "card recipient must be a neighbor",
                ))?,
            PlayDisposition::PassToChosenPlayerWithOccupationMarker => chosen_player
                .filter(|&seat| seat < PLAYER_COUNT && seat != player)
                .ok_or(TableError::InvalidState(
                    "card recipient must be another player",
                ))?,
            PlayDisposition::ReturnOwnHand => player,
            PlayDisposition::Keep => {
                return Err(TableError::InvalidState("card does not return to a hand"));
            }
        };
        if cards::card(id)?.play_disposition != disposition
            || self.pawned_improvements.contains(&id)
            || !self.owned[player].contains(&id)
            || self
                .activations
                .get(&id)
                .map(|activation| activation.event_id)
                != Some(activation_event_id)
        {
            return Err(TableError::InvalidState(
                "card disposition is not the active play",
            ));
        }
        let mut next = self.clone();
        next.owned[player].remove(&id);
        next.activations.remove(&id);
        next.hands[recipient].insert(id);
        if disposition == PlayDisposition::PassToChosenPlayerWithOccupationMarker {
            let play = next
                .play_history
                .iter()
                .find(|play| {
                    play.card == id && play.owner == player && play.event_id == activation_event_id
                })
                .copied()
                .ok_or(TableError::InvalidState(
                    "occupation marker lost its played card",
                ))?;
            let face_down =
                (!next.occupation_pile.is_empty()).then(|| next.occupation_pile.remove(0));
            next.dealt.extend(face_down);
            next.occupation_markers
                .push(OccupationMarker { play, face_down });
        }
        next.validate()?;
        *self = next;
        Ok(recipient)
    }
    pub(crate) fn create_reservations(
        &mut self,
        batch: ReservationBatch,
    ) -> Result<Vec<u64>, TableError> {
        let mut next = self.clone();
        let ids = next.create_reservations_inner(batch, CardPlayTiming::Ordinary)?;
        next.validate()?;
        *self = next;
        Ok(ids)
    }
    fn scheduled_action_matches(
        source: CardId,
        played_round: u8,
        due: u8,
        resolution: &ReservationResolution,
    ) -> bool {
        match (source, resolution) {
            (CardId::Absinthe, ReservationResolution::PlaceNextVisitorFood) => {
                (played_round + 1..=(played_round + 5).min(14)).contains(&due)
            }
            (CardId::Absinthe, _) | (_, ReservationResolution::PlaceNextVisitorFood) => false,
            (CardId::StableDeliveryman, ReservationResolution::GrantAction { action }) => {
                *action == cards::stable_delivery_action()
                    && cards::stable_delivery_rounds(played_round).any(|round| round == due)
            }
            (CardId::StableDeliveryman, _) => false,
            (CardId::SunriseAdmirer, ReservationResolution::GrantAction { action }) => {
                *action == cards::sunrise_admirer_action()
                    && cards::sunrise_admirer_rounds(played_round).any(|round| round == due)
            }
            (CardId::SunriseAdmirer, _) => false,
            (CardId::SundaySchool, ReservationResolution::GrantAction { action }) => {
                *action == cards::GrantedAction::SundaySchoolLessons { remaining: 2 }
                    && due == played_round + 1
            }
            (CardId::SundaySchool, _) => false,
            (CardId::ImpossibleCrate, ReservationResolution::GrantAction { action }) => {
                *action == cards::GrantedAction::FenceAfterCrate && played_round + 3 == due
            }
            (CardId::ImpossibleCrate, _) => false,
            (_, ReservationResolution::GrantAction { action }) => !matches!(
                action.base_action(),
                cards::GrantedAction::StableDelivery { .. }
                    | cards::GrantedAction::FenceAfterCrate
                    | cards::GrantedAction::SundaySchoolLessons { .. }
            ),
            _ => true,
        }
    }

    fn current_round_receipt_matches(
        source: CardId,
        round: u8,
        receipt: &ScheduledReceipt,
        round_event_id: u64,
    ) -> bool {
        if receipt.round != round {
            return false;
        }
        cards::on_play_with_facts(source, round, cards::OnPlayFacts {
            timing: CardPlayTiming::RoundStart { round_event_id },
            ..cards::OnPlayFacts::default()
        }).is_ok_and(|effects| effects.into_iter().any(|effect| matches!(
                effect,
                Effect::ScheduleReceive { round: due, goods, resolution, .. }
                    if due == receipt.round && goods == receipt.goods && resolution == receipt.resolution
            )))
    }

    fn create_reservations_inner(
        &mut self,
        batch: ReservationBatch,
        timing: CardPlayTiming,
    ) -> Result<Vec<u64>, TableError> {
        let ReservationBatch {
            owner,
            source,
            source_activation_event_id,
            cause_event_id,
            created_round,
            receipts,
            repeat,
        } = batch;
        check_player(owner)?;
        check_round(created_round)?;
        if receipts.is_empty() {
            return Ok(vec![]);
        }
        if self
            .activations
            .get(&source)
            .is_none_or(|activation| activation.event_id != source_activation_event_id)
            || !self.owned[owner].contains(&source)
            || !self.effect_is_active(source)
        {
            return Err(TableError::InvalidState(
                "scheduling source activation does not match its owner",
            ));
        }
        if source == CardId::StableDeliveryman
            && (cause_event_id != source_activation_event_id
                || self.activations[&source].round != created_round
                || repeat != ScheduleRepeat::OncePerSource)
        {
            return Err(TableError::InvalidState(
                "stable delivery must originate at card play",
            ));
        }
        if cause_event_id == 0 {
            return Err(TableError::InvalidState(
                "reservation cause must be nonzero",
            ));
        }
        if repeat == ScheduleRepeat::OncePerSource
            && self
                .reservations
                .values()
                .any(|reservation| reservation.source == source)
        {
            return Ok(vec![]);
        }
        if self.reservations.values().any(|reservation| {
            reservation.source == source && reservation.cause_event_id == cause_event_id
        }) {
            return Ok(vec![]);
        }
        let mut due_rounds = BTreeSet::new();
        for receipt in &receipts {
            check_round(receipt.round)?;
            let valid_payload = match &receipt.resolution {
                ReservationResolution::PlaceNextVisitorFood => {
                    receipt.goods == goods(&[(Good::Food, 1)])
                }
                ReservationResolution::Receive | ReservationResolution::Auction => {
                    !receipt.goods.is_empty()
                }
                ReservationResolution::MatureWine => {
                    crate::wine_closet::wine_payload_valid(source, &receipt.goods)
                }
                ReservationResolution::PayThenReceive { cost } => {
                    !receipt.goods.is_empty() && !cost.is_empty()
                }
                ReservationResolution::GrantAction { .. } => receipt.goods.is_empty(),
                ReservationResolution::AdmitAdult { food } => *food > 0 && receipt.goods.is_empty(),
            };
            let current_round = match timing {
                CardPlayTiming::RoundStart { round_event_id } => {
                    round_event_id != 0
                        && cause_event_id == source_activation_event_id
                        && self.activations[&source].round == created_round
                        && Self::current_round_receipt_matches(
                            source,
                            created_round,
                            receipt,
                            round_event_id,
                        )
                }
                CardPlayTiming::Ordinary => false,
            };
            if receipt.round < created_round
                || receipt.round == created_round && !current_round
                || !Self::scheduled_action_matches(
                    source,
                    created_round,
                    receipt.round,
                    &receipt.resolution,
                )
                || !valid_payload
                || !due_rounds.insert(receipt.round)
            {
                return Err(TableError::InvalidState("invalid scheduled receipt"));
            }
        }
        let ordinal = self
            .reservations
            .values()
            .filter(|reservation| reservation.source == source)
            .map(|reservation| reservation.source_schedule_ordinal)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(TableError::IdExhausted)?;
        let source_played_round = self
            .play_history
            .iter()
            .find(|played| played.event_id == source_activation_event_id)
            .filter(|played| played.card == source && played.owner == owner)
            .map(|played| played.round)
            .ok_or(TableError::InvalidState("missing scheduling source play"))?;
        let mut ids = Vec::with_capacity(receipts.len());
        for receipt in receipts {
            let id = self.next_reservation_id;
            self.next_reservation_id = id.checked_add(1).ok_or(TableError::IdExhausted)?;
            self.reservations.insert(
                id,
                Reservation {
                    id,
                    source,
                    source_schedule_ordinal: ordinal,
                    source_activation_event_id,
                    cause_event_id,
                    source_played_round,
                    current_round_start_event_id: match timing {
                        CardPlayTiming::RoundStart { round_event_id }
                            if receipt.round == created_round =>
                        {
                            Some(round_event_id)
                        }
                        _ => None,
                    },
                    owner,
                    round: receipt.round,
                    goods: receipt.goods,
                    resolution: receipt.resolution,
                    status: ReservationStatus::Pending,
                },
            );
            ids.push(id);
        }
        Ok(ids)
    }
    pub(crate) fn source_has_schedule(&self, source: CardId) -> bool {
        self.reservations
            .values()
            .any(|reservation| reservation.source == source)
    }
    /// Pending receipts for this concrete round.start. The caller orders their
    /// owners and dispatches ordinary goods-receive operations; this is no clock.
    pub fn due(&self, round: u8) -> Result<Vec<Reservation>, TableError> {
        check_round(round)?;
        Ok(self
            .reservations
            .values()
            .filter(|reservation| {
                reservation.round == round && reservation.status == ReservationStatus::Pending
            })
            .cloned()
            .collect())
    }
    /// Mark a receipt and return its effect once. The Game adapter must commit
    /// this status and the resulting operation in one transaction. An identical
    /// round retry returns None; a wrong round is rejected even after completion.
    pub fn complete_reservation(
        &mut self,
        id: u64,
        round: u8,
    ) -> Result<Option<Effect>, TableError> {
        check_round(round)?;
        let reservation = self
            .reservations
            .get_mut(&id)
            .ok_or(TableError::UnknownReservation(id))?;
        if reservation.round != round {
            return Err(TableError::WrongReservationRound {
                expected: reservation.round,
                actual: round,
            });
        }
        if reservation.status != ReservationStatus::Pending {
            return Ok(None);
        }
        reservation.status = ReservationStatus::Completed;
        Ok(Some(Effect::Receive {
            source: reservation.source,
            goods: reservation.goods.clone(),
        }))
    }
    pub(crate) fn decline_reservation(&mut self, id: u64, round: u8) -> Result<(), TableError> {
        check_round(round)?;
        let reservation = self
            .reservations
            .get_mut(&id)
            .ok_or(TableError::UnknownReservation(id))?;
        if reservation.round != round {
            return Err(TableError::WrongReservationRound {
                expected: reservation.round,
                actual: round,
            });
        }
        if reservation.status == ReservationStatus::Pending {
            reservation.status = ReservationStatus::Declined;
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<(), TableError> {
        if self.pawned_improvements.iter().any(|&card| {
            Self::pawn_value(card).is_none()
                || !self.owned.iter().any(|owned| owned.contains(&card))
        }) {
            return Err(TableError::InvalidState(
                "pawned improvement must remain in play",
            ));
        }
        if let Some(lease) = self.occupation_lease {
            lease.validate().map_err(TableError::InvalidState)?;
            if !self.rule_source_live(lease.rule_source()) {
                return Err(TableError::InvalidState("invalid occupation lease source"));
            }
        }

        if let Some(marker) = &self.baking_marker
            && (marker.source.card != CardId::MasterBakersApprentice
                || marker.space.trim().is_empty()
                || !self.rule_source_live(crate::occupation_sources::RuleSource::Physical {
                    source: marker.source,
                }))
        {
            return Err(TableError::InvalidState("invalid baking marker"));
        }
        for (&source, space) in &self.fence_markers {
            if source != CardId::FencePlacer
                || !self.owned.iter().any(|owned| owned.contains(&source))
                || !self.effect_is_active(source)
                || space.trim().is_empty()
            {
                return Err(TableError::InvalidState(
                    "invalid action-space fence marker",
                ));
            }
        }
        let major_cards = majors();
        if !self.major_supply.is_subset(&major_cards)
            || self.dealt.iter().any(|card| major_cards.contains(card))
            || self.discarded.iter().any(|card| major_cards.contains(card))
            || !self.discarded.is_subset(&self.dealt)
        {
            return Err(TableError::InvalidState(
                "wrong card kind in supply or dealt set",
            ));
        }
        let mut located = self.major_supply.clone();
        located.extend(self.discarded.iter().copied());
        let mut owned_all = BTreeSet::new();
        let mut nonmajor_all = self.discarded.clone();
        let mut scheduled_slots = BTreeSet::new();
        for entry in &self.writing_maniac_occupations {
            check_player(entry.owner)?;
            if cards::metadata(entry.card).kind != CardKind::Occupation
                || !self.validates_writing_maniac_slot(
                    entry.owner,
                    entry.source_event_id,
                    entry.round,
                )
                || !scheduled_slots.insert((entry.owner, entry.round))
                || !located.insert(entry.card)
            {
                return Err(TableError::InvalidState(
                    "invalid face-down scheduled occupation",
                ));
            }
            nonmajor_all.insert(entry.card);
        }
        let mut marked_plays = BTreeSet::new();
        for marker in &self.occupation_markers {
            if marker.play.card != CardId::FarmLawyer
                || !self.play_history.contains(&marker.play)
                || !marked_plays.insert(marker.play.event_id)
                || self
                    .activation(marker.play.card)
                    .is_some_and(|activation| activation.event_id == marker.play.event_id)
            {
                return Err(TableError::InvalidState(
                    "invalid occupation marker provenance",
                ));
            }
            if let Some(card) = marker.face_down {
                if cards::metadata(card).kind != CardKind::Occupation || !located.insert(card) {
                    return Err(TableError::InvalidState(
                        "invalid face-down occupation marker",
                    ));
                }
                nonmajor_all.insert(card);
            }
        }
        if self.meeting_occupations.len() > PLAYER_COUNT
            || (!self.meeting_occupations.is_empty() && !self.has_been_played(CardId::MeetingPost))
        {
            return Err(TableError::InvalidState("invalid Meeting Post pool"));
        }
        for &card in &self.meeting_occupations {
            if cards::metadata(card).kind != CardKind::Occupation || !located.insert(card) {
                return Err(TableError::InvalidState("invalid public occupation"));
            }
            nonmajor_all.insert(card);
        }
        for &card in &self.occupation_pile {
            if cards::metadata(card).kind != CardKind::Occupation
                || self.dealt.contains(&card)
                || !located.insert(card)
            {
                return Err(TableError::InvalidState("invalid undealt occupation pile"));
            }
        }
        if self.geode_draw.len() > 3
            || (!self.geode_draw.is_empty() && !self.effect_is_active(CardId::Geode))
        {
            return Err(TableError::InvalidState("invalid Geode draw"));
        }
        for &card in &self.geode_draw {
            if cards::metadata(card).kind != CardKind::MinorImprovement || !located.insert(card) {
                return Err(TableError::InvalidState("invalid minor in Geode draw"));
            }
            nonmajor_all.insert(card);
        }
        if let Some(draw) = &self.occupation_draw {
            if !draw.valid() {
                return Err(TableError::InvalidState("invalid occupation draw"));
            }
            for &card in &draw.cards {
                if !located.insert(card) {
                    return Err(TableError::InvalidState("drawn occupation occurs twice"));
                }
                nonmajor_all.insert(card);
            }
        }
        for player in 0..PLAYER_COUNT {
            for &id in &self.hands[player] {
                if major_cards.contains(&id) {
                    return Err(TableError::InvalidState(
                        "major improvement cannot be in a hand",
                    ));
                }
                if !located.insert(id) {
                    return Err(TableError::InvalidState(
                        "physical card appears in multiple locations",
                    ));
                }
                nonmajor_all.insert(id);
            }
            for &id in &self.owned[player] {
                if !located.insert(id) {
                    return Err(TableError::InvalidState(
                        "physical card appears in multiple locations",
                    ));
                }
                owned_all.insert(id);
                if !major_cards.contains(&id) {
                    nonmajor_all.insert(id);
                }
            }
        }
        if !major_cards.is_subset(&located) {
            return Err(TableError::InvalidState("major improvement is missing"));
        }
        if nonmajor_all != self.dealt {
            return Err(TableError::InvalidState(
                "dealt cards must remain in a hand, owned, or discarded",
            ));
        }
        if owned_all != self.activations.keys().copied().collect() {
            return Err(TableError::InvalidState(
                "played round metadata must match ownership",
            ));
        }
        let rotations = self
            .linen_weaver_rotations
            .map_or(0, std::num::NonZeroU8::get);
        if rotations > 0
            && self
                .activation(CardId::LinenWeaver)
                .is_none_or(|activation| rotations > 14_u8.saturating_sub(activation.round))
        {
            return Err(TableError::InvalidState(
                "invalid Linen Weaver rotation count",
            ));
        }
        let mut activation_ids = BTreeSet::new();
        for activation in self.activations.values() {
            check_round(activation.round)?;
            if activation.event_id == 0 || !activation_ids.insert(activation.event_id) {
                return Err(TableError::InvalidState(
                    "invalid or duplicate live activation ID",
                ));
            }
        }
        let mut played_event_ids = BTreeSet::new();
        for played in &self.play_history {
            check_player(played.owner)?;
            check_round(played.round)?;
            cards::card(played.card)?;
            if played.event_id == 0 || !played_event_ids.insert(played.event_id) {
                return Err(TableError::InvalidState(
                    "invalid or duplicate card-play history event",
                ));
            }
        }
        for player in 0..PLAYER_COUNT {
            for (&card, activation) in &self.activations {
                if matches!(activation.status, OccupationEffectStatus::FaceDown { cause_event_id } if cause_event_id == 0 || !cards::counts_as_occupation(card))
                {
                    return Err(TableError::InvalidState(
                        "face-down activation must be an occupation with a cause",
                    ));
                }
                if self.owned[player].contains(&card)
                    && !self.play_history.iter().any(|played| {
                        let expected_owner = if card == CardId::LinenWeaver {
                            (played.owner + usize::from(rotations)) % PLAYER_COUNT
                        } else {
                            played.owner
                        };
                        played.card == card
                            && expected_owner == player
                            && played.event_id == activation.event_id
                            && played.round == activation.round
                    })
                {
                    return Err(TableError::InvalidState(
                        "live activation is missing from card-play history",
                    ));
                }
            }
        }
        if self.next_reservation_id == 0
            || self.next_reservation_id != self.reservations.len() as u64 + 1
        {
            return Err(TableError::InvalidState("invalid next reservation ID"));
        }
        type Origin = (CardId, usize, u32, u64, u64, u8);
        let mut groups: BTreeMap<Origin, BTreeMap<u8, Inventory>> = BTreeMap::new();
        for (index, (&id, reservation)) in self.reservations.iter().enumerate() {
            if id != index as u64 + 1 || reservation.id != id {
                return Err(TableError::InvalidState("invalid reservation ID"));
            }
            if reservation.status == ReservationStatus::Pending
                && self.activation_is_face_down(
                    reservation.source,
                    reservation.source_activation_event_id,
                )
            {
                return Err(TableError::InvalidState(
                    "face-down occupation retains a pending reservation",
                ));
            }
            if reservation.status == ReservationStatus::Redirected
                && (reservation.resolution != ReservationResolution::Receive
                    || !self.play_history.iter().any(|play| {
                        play.card == CardId::AngryDuck
                            && play.owner == reservation.owner
                            && play.round >= reservation.source_played_round
                            && play.round < reservation.round
                    }))
            {
                return Err(TableError::InvalidState(
                    "redirected food requires an earlier Angry Duck play",
                ));
            }
            if reservation.cause_event_id == 0
                || reservation.source_activation_event_id == 0
                || reservation.source_schedule_ordinal == 0
                || match &reservation.resolution {
                    ReservationResolution::PlaceNextVisitorFood => {
                        reservation.goods != goods(&[(Good::Food, 1)])
                    }
                    ReservationResolution::Receive => {
                        reservation.goods.is_empty()
                            != (reservation.status == ReservationStatus::Redirected)
                    }
                    ReservationResolution::Auction => reservation.goods.is_empty(),
                    ReservationResolution::MatureWine => !crate::wine_closet::wine_payload_valid(
                        reservation.source,
                        &reservation.goods,
                    ),
                    ReservationResolution::PayThenReceive { cost } => {
                        reservation.goods.is_empty() || cost.is_empty()
                    }
                    ReservationResolution::GrantAction { .. } => !reservation.goods.is_empty(),
                    ReservationResolution::AdmitAdult { food } => {
                        *food == 0 || !reservation.goods.is_empty()
                    }
                }
            {
                return Err(TableError::InvalidState(
                    "reservation origin must be nonzero",
                ));
            }
            check_player(reservation.owner)?;
            check_round(reservation.source_played_round)?;
            check_round(reservation.round)?;
            let current_round =
                reservation
                    .current_round_start_event_id
                    .is_some_and(|round_event_id| {
                        round_event_id != 0
                            && reservation.cause_event_id == reservation.source_activation_event_id
                            && Self::current_round_receipt_matches(
                                reservation.source,
                                reservation.source_played_round,
                                &ScheduledReceipt {
                                    round: reservation.round,
                                    goods: reservation.goods.clone(),
                                    resolution: reservation.resolution.clone(),
                                },
                                round_event_id,
                            )
                    });
            if reservation.round < reservation.source_played_round
                || reservation.source == CardId::StableDeliveryman
                    && (reservation.cause_event_id != reservation.source_activation_event_id
                        || reservation.source_schedule_ordinal != 1)
                || !Self::scheduled_action_matches(
                    reservation.source,
                    reservation.source_played_round,
                    reservation.round,
                    &reservation.resolution,
                )
                || reservation.round == reservation.source_played_round && !current_round
                || reservation.round > reservation.source_played_round
                    && reservation.current_round_start_event_id.is_some()
            {
                return Err(TableError::InvalidState(
                    "reservation must follow its source play",
                ));
            }
            let valid_family_reservation = match (reservation.source, &reservation.resolution) {
                (CardId::LadyInWaiting, ReservationResolution::AdmitAdult { food: 2 }) => {
                    reservation.source_played_round <= 4 && reservation.round == 12
                }
                (CardId::FamilyPlanner, resolution) => {
                    *resolution == cards::family_planner_resolution()
                        && cards::family_planner_rounds(reservation.source_played_round)
                            .any(|round| round == reservation.round)
                }
                (CardId::LadyInWaiting, _) | (_, ReservationResolution::AdmitAdult { .. }) => false,
                _ => true,
            };
            if !valid_family_reservation
                || reservation.reserves_family()
                    && (reservation.source_schedule_ordinal != 1
                        || reservation.cause_event_id != reservation.source_activation_event_id)
            {
                return Err(TableError::InvalidState("invalid reserved family member"));
            }
            let origin = (
                reservation.source,
                reservation.owner,
                reservation.source_schedule_ordinal,
                reservation.source_activation_event_id,
                reservation.cause_event_id,
                reservation.source_played_round,
            );
            if groups
                .entry(origin)
                .or_default()
                .insert(reservation.round, reservation.goods.clone())
                .is_some()
            {
                return Err(TableError::InvalidState(
                    "duplicate reservation round for one source play",
                ));
            }
        }

        let mut ordinal_origins = BTreeMap::new();
        let mut cause_ordinals = BTreeMap::new();
        let mut ordinals: BTreeMap<CardId, BTreeSet<u32>> = BTreeMap::new();
        for (origin, actual) in &groups {
            let source = origin.0;
            let owner = origin.1;
            let ordinal = origin.2;
            let source_activation = origin.3;
            let cause = origin.4;
            let played_round = origin.5;
            if let Some(existing) = ordinal_origins.insert((source, ordinal), *origin)
                && existing != *origin
            {
                return Err(TableError::InvalidState(
                    "schedule ordinal identifies multiple source plays",
                ));
            }
            if let Some(existing) =
                cause_ordinals.insert((source, source_activation, cause), ordinal)
                && existing != ordinal
            {
                return Err(TableError::InvalidState(
                    "one schedule cause must have one ordinal",
                ));
            }
            ordinals.entry(source).or_default().insert(ordinal);
            if actual.is_empty()
                || !self.play_history.iter().any(|played| {
                    played.card == source
                        && played.owner == owner
                        && played.event_id == source_activation
                        && played.round == played_round
                })
            {
                return Err(TableError::InvalidState(
                    "reservation source does not match card-play history",
                ));
            }
        }
        for source_ordinals in ordinals.values() {
            if source_ordinals
                .iter()
                .copied()
                .ne(1..=source_ordinals.len() as u32)
            {
                return Err(TableError::InvalidState(
                    "schedule ordinals must be contiguous",
                ));
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Good;
    use serde_json::json;

    #[test]
    fn scholar_current_round_reservation_requires_its_exact_on_play_receipt() {
        let mut table =
            CardTable::new([vec![CardId::AnimalHandler], vec![], vec![], vec![], vec![]]).unwrap();
        let prepared = table
            .prepare_play(
                0,
                CardId::AnimalHandler,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                7,
            )
            .unwrap();
        table
            .commit_play_with_farm(
                prepared,
                100,
                FarmFacts::default(),
                CardPlayTiming::RoundStart { round_event_id: 99 },
            )
            .unwrap();
        let current = table.due(7).unwrap();
        assert_eq!(current.len(), 1);
        assert_eq!(current[0].current_round_start_event_id, Some(99));
        assert_eq!(current[0].goods, crate::goods(&[(Good::Sheep, 1)]));
        assert!(
            table
                .reservations()
                .filter(|receipt| receipt.round > 7)
                .all(|receipt| receipt.current_round_start_event_id.is_none())
        );
        let saved: CardTable =
            serde_json::from_value(serde_json::to_value(&table).unwrap()).unwrap();
        assert_eq!(saved, table);
        for fault in 0..5 {
            let mut changed = table.clone();
            let reservation = changed.reservations.get_mut(&current[0].id).unwrap();
            match fault {
                0 => reservation.current_round_start_event_id = None,
                1 => reservation.current_round_start_event_id = Some(0),
                2 => reservation.goods = crate::goods(&[(Good::Sheep, 2)]),
                3 => reservation.resolution = ReservationResolution::Receive,
                4 => reservation.cause_event_id += 1,
                _ => unreachable!(),
            }
            assert!(changed.validate().is_err(), "fault={fault}");
        }
        let before = table.clone();
        assert!(
            table
                .create_reservations(ReservationBatch {
                    owner: 0,
                    source: CardId::AnimalHandler,
                    source_activation_event_id: 100,
                    cause_event_id: 101,
                    created_round: 7,
                    receipts: vec![ScheduledReceipt {
                        round: 7,
                        goods: crate::goods(&[(Good::Sheep, 1)]),
                        resolution: ReservationResolution::PayThenReceive {
                            cost: crate::goods(&[(Good::Food, 1)])
                        },
                    }],
                    repeat: ScheduleRepeat::PerTrigger,
                })
                .is_err()
        );
        assert_eq!(table, before);
    }

    #[test]
    fn beta_apprenticeship_passes_even_if_a_tie_prevents_the_free_occupation() {
        let loan = CardId::Apprenticeship;
        let opponents = [
            CardId::Woodcutter,
            CardId::Fieldsman,
            CardId::Tutor,
            CardId::Bricklayer,
        ];
        let mut table = CardTable::new([
            vec![loan],
            vec![opponents[0]],
            vec![opponents[1]],
            vec![opponents[2]],
            vec![opponents[3]],
        ])
        .unwrap();
        let stock = crate::goods(&[(Good::Food, 1)]);
        let play = |table: &mut CardTable| {
            let plan = table
                .prepare_play(0, loan, &stock, CostChoice::Resources, None, 1)
                .unwrap();
            let result = table.commit_play(plan, 9).unwrap();
            assert_eq!(result.quote.pay, stock);
            table.pass_left(0, loan, 9).unwrap();
            assert!(table.hand(1).unwrap().contains(&loan));
            result.immediate_effects
        };
        for (index, &occupation) in opponents.iter().enumerate() {
            if index == 3 {
                assert!(play(&mut table.clone()).is_empty());
            }
            let plan = table
                .prepare_play(
                    index + 1,
                    occupation,
                    &stock,
                    CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
            table.commit_play(plan, index as u64 + 1).unwrap();
        }
        assert_eq!(
            play(&mut table),
            vec![Effect::ImmediateAction {
                source: loan,
                action: cards::GrantedAction::PlayCard {
                    occupation_food_cost: 0,
                    allow_occupation: true,
                    allow_minor: false
                },
                optional: true,
            }]
        );
    }

    #[test]
    fn delta_farm_school_graduate_requires_no_previously_played_occupation() {
        let prior = CardId::Fieldsman;
        let graduate = CardId::FarmSchoolGraduate;
        let mut table =
            CardTable::new([vec![prior, graduate], vec![], vec![], vec![], vec![]]).unwrap();
        let stock = Inventory::new();
        let prepared = table
            .prepare_play(0, prior, &stock, CostChoice::Resources, Some(0), 1)
            .unwrap();
        table.commit_play(prepared, 1).unwrap();
        table.discard_owned_card(0, prior);
        assert_eq!(table.occupation_count(0).unwrap(), 0);

        assert_eq!(
            table
                .prepare_play(0, graduate, &stock, CostChoice::Resources, Some(0), 1)
                .unwrap_err(),
            TableError::Card(CardError::PrerequisiteNotMet)
        );
    }

    #[test]
    fn k_yoke_ox_current_shared_plough_count_excludes_returned_cards() {
        let mut table = CardTable::new(std::array::from_fn(|player| match player {
            0 => vec![
                CardId::Harrow,
                CardId::Punner,
                CardId::StumpJumpPlow,
                CardId::MadonnaStatue,
                CardId::Yoke,
            ],
            1 => vec![CardId::OrganicFarmer, CardId::CrookedPlough],
            _ => vec![],
        }))
        .unwrap();
        let stock = BTreeMap::from([
            (crate::Good::Food, 100),
            (crate::Good::Wood, 100),
            (crate::Good::Cattle, 1),
        ]);
        for (player, card, event) in [
            (0, CardId::Harrow, 1),
            (0, CardId::Punner, 2),
            (1, CardId::OrganicFarmer, 3),
            (1, CardId::CrookedPlough, 4),
            (0, CardId::StumpJumpPlow, 5),
        ] {
            let prepared = table
                .prepare_play(player, card, &stock, CostChoice::Resources, Some(0), 1)
                .unwrap();
            table.commit_play(prepared, event).unwrap();
        }
        assert_eq!(table.active_plough_count(), 3);
        let prepared = table
            .prepare_play(0, CardId::Yoke, &stock, CostChoice::Resources, None, 1)
            .unwrap();
        let outcome = table.commit_play(prepared, 6).unwrap();
        assert!(matches!(
            &outcome.immediate_effects[..],
            [Effect::ImmediateAction {
                action: cards::GrantedAction::Plow {
                    maximum_fields: 3,
                    ..
                },
                ..
            }]
        ));
        let prepared = table
            .prepare_play(
                0,
                CardId::MadonnaStatue,
                &stock,
                CostChoice::ReturnImprovements {
                    cards: vec![CardId::Harrow, CardId::StumpJumpPlow],
                },
                None,
                1,
            )
            .unwrap();
        table.commit_play(prepared, 7).unwrap();
        assert_eq!(table.active_plough_count(), 1);
        assert!(table.has_been_played(CardId::Harrow));
    }

    #[test]
    fn madonna_statue_returns_two_majors_or_two_minors_in_canonical_order() {
        for returned in [
            [CardId::Fireplace2, CardId::Pottery],
            [CardId::FishingRod, CardId::Spices],
        ] {
            let minors = returned
                .iter()
                .copied()
                .filter(|&id| cards::metadata(id).kind == CardKind::MinorImprovement);
            let mut hand = vec![CardId::MadonnaStatue];
            hand.extend(minors);
            let mut table = table_with(0, hand);
            let inventory = stock(&[(Good::Clay, 10), (Good::Stone, 10), (Good::Wood, 10)]);
            for id in returned {
                activate(
                    &mut table,
                    0,
                    id,
                    &inventory,
                    CostChoice::Resources,
                    None,
                    1,
                )
                .unwrap();
            }
            let outcome = activate(
                &mut table,
                0,
                CardId::MadonnaStatue,
                &Inventory::new(),
                CostChoice::ReturnImprovements {
                    cards: returned.into_iter().rev().collect(),
                },
                None,
                2,
            )
            .unwrap();
            assert_eq!(outcome.quote.return_cards, returned);
            assert_eq!(
                table.owned(0).unwrap(),
                &BTreeSet::from([CardId::MadonnaStatue])
            );
            for id in returned {
                assert!(table.activation(id).is_none());
                assert_eq!(
                    table.major_supply().contains(&id),
                    cards::metadata(id).kind == CardKind::MajorImprovement
                );
                assert_eq!(
                    table.discarded.contains(&id),
                    cards::metadata(id).kind == CardKind::MinorImprovement
                );
            }
            table.validate().unwrap();
            assert_eq!(
                serde_json::from_value::<CardTable>(serde_json::to_value(&table).unwrap()).unwrap(),
                table
            );
        }
    }

    #[test]
    fn madonna_statue_cancels_all_trigger_generations_from_the_returned_activation() {
        let mut table = table_with(
            0,
            vec![
                CardId::MadonnaStatue,
                CardId::HerringPot,
                CardId::FishingRod,
            ],
        );
        let inventory = stock(&[(Good::Clay, 10), (Good::Wood, 10)]);
        for id in [CardId::HerringPot, CardId::FishingRod] {
            activate(
                &mut table,
                0,
                id,
                &inventory,
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        }
        let activation = table.activation(CardId::HerringPot).unwrap().event_id;
        for cause in [30, 40] {
            table
                .create_reservations(ReservationBatch {
                    owner: 0,
                    source: CardId::HerringPot,
                    source_activation_event_id: activation,
                    cause_event_id: cause,
                    created_round: 2,
                    receipts: (3..=5)
                        .map(|round| ScheduledReceipt {
                            round,
                            goods: stock(&[(Good::Food, 1)]),
                            resolution: ReservationResolution::Receive,
                        })
                        .collect(),
                    repeat: ScheduleRepeat::PerTrigger,
                })
                .unwrap();
        }
        let before = table.reservations().cloned().collect::<Vec<_>>();
        assert_eq!(before.len(), 6);
        assert_eq!(before[0].source_schedule_ordinal, 1);
        assert_eq!(before[3].source_schedule_ordinal, 2);
        activate(
            &mut table,
            0,
            CardId::MadonnaStatue,
            &Inventory::new(),
            CostChoice::ReturnImprovements {
                cards: vec![CardId::HerringPot, CardId::FishingRod],
            },
            None,
            2,
        )
        .unwrap();
        let expected = before
            .into_iter()
            .map(|mut receipt| {
                receipt.status = ReservationStatus::Cancelled;
                receipt
            })
            .collect::<Vec<_>>();
        assert_eq!(table.reservations().cloned().collect::<Vec<_>>(), expected);
        assert!(table.due(3).unwrap().is_empty());
        table.validate().unwrap();
    }

    #[test]
    fn madonna_statue_returns_two_cards_and_cancels_only_current_activation_receipts() {
        for original_owner in [0, 1] {
            let mut hands = std::array::from_fn(|_| vec![]);
            hands[0] = vec![CardId::MadonnaStatue, CardId::FishingRod];
            hands[original_owner].push(CardId::VillageWell);
            let mut table = CardTable::new(hands).unwrap();
            let well_cost = stock(&[(Good::Stone, 3), (Good::Wood, 1)]);
            activate(
                &mut table,
                original_owner,
                CardId::Well,
                &well_cost,
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
            let original_activation = table.activation(CardId::Well).unwrap().event_id;
            activate(
                &mut table,
                original_owner,
                CardId::VillageWell,
                &Inventory::new(),
                CostChoice::ReturnImprovement { card: CardId::Well },
                None,
                2,
            )
            .unwrap();
            activate(
                &mut table,
                0,
                CardId::Well,
                &well_cost,
                CostChoice::Resources,
                None,
                2,
            )
            .unwrap();
            let current_activation = table.activation(CardId::Well).unwrap().event_id;
            activate(
                &mut table,
                0,
                CardId::FishingRod,
                &stock(&[(Good::Wood, 1)]),
                CostChoice::Resources,
                None,
                2,
            )
            .unwrap();
            let current_receipts = table
                .reservations()
                .filter(|r| r.source_activation_event_id == current_activation)
                .cloned()
                .collect::<Vec<_>>();
            let completed_id = current_receipts[0].id;
            assert!(
                table
                    .complete_reservation(completed_id, 3)
                    .unwrap()
                    .is_some()
            );
            let outcome = activate(
                &mut table,
                0,
                CardId::MadonnaStatue,
                &Inventory::new(),
                CostChoice::ReturnImprovements {
                    cards: vec![CardId::FishingRod, CardId::Well],
                },
                None,
                3,
            )
            .unwrap();
            assert_eq!(
                outcome.quote.return_cards,
                vec![CardId::Well, CardId::FishingRod]
            );
            assert!(outcome.quote.pay.is_empty());
            assert!(table.major_supply().contains(&CardId::Well));
            assert!(table.discarded.contains(&CardId::FishingRod));
            assert!(!table.owned(0).unwrap().contains(&CardId::Well));
            assert!(!table.owned(0).unwrap().contains(&CardId::FishingRod));
            assert!(table.activation(CardId::Well).is_none());
            assert!(table.activation(CardId::FishingRod).is_none());
            let current = table
                .reservations()
                .filter(|r| r.source_activation_event_id == current_activation)
                .collect::<Vec<_>>();
            assert_eq!(current.len(), 5);
            for (actual, original) in current.iter().zip(&current_receipts) {
                let mut expected = original.clone();
                expected.status = if expected.id == completed_id {
                    ReservationStatus::Completed
                } else {
                    ReservationStatus::Cancelled
                };
                assert_eq!(**actual, expected);
            }
            assert!(
                table
                    .reservations()
                    .filter(|r| r.source_activation_event_id == original_activation)
                    .all(|r| r.status == ReservationStatus::Pending)
            );
            assert!(
                table
                    .reservations()
                    .filter(|r| r.source == CardId::VillageWell)
                    .all(|r| r.status == ReservationStatus::Pending)
            );
            assert_eq!(table.due(4).unwrap().len(), 2);
            let cancelled_id = current[1].id;
            let cancelled_round = current[1].round;
            assert_eq!(
                table
                    .complete_reservation(cancelled_id, cancelled_round)
                    .unwrap(),
                None
            );
            table.validate().unwrap();
            let saved = serde_json::to_string(&table).unwrap();
            assert_eq!(serde_json::from_str::<CardTable>(&saved).unwrap(), table);
            activate(
                &mut table,
                2,
                CardId::Well,
                &well_cost,
                CostChoice::Resources,
                None,
                3,
            )
            .unwrap();
            assert_eq!(table.due(4).unwrap().len(), 3);
        }
    }

    #[test]
    fn madonna_statue_rejects_invalid_and_stale_returns_without_mutation() {
        let mut table = table_with(
            0,
            vec![
                CardId::MadonnaStatue,
                CardId::FishingRod,
                CardId::Spices,
                CardId::Cook,
            ],
        );
        activate(
            &mut table,
            0,
            CardId::Fireplace2,
            &stock(&[(Good::Clay, 2)]),
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
        activate(
            &mut table,
            0,
            CardId::FishingRod,
            &stock(&[(Good::Wood, 1)]),
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
        activate(
            &mut table,
            0,
            CardId::Cook,
            &Inventory::new(),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
        activate(
            &mut table,
            1,
            CardId::Pottery,
            &stock(&[(Good::Clay, 2), (Good::Stone, 2)]),
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
        for returned in [
            vec![],
            vec![CardId::Fireplace2],
            vec![CardId::Fireplace2, CardId::FishingRod, CardId::Cook],
            vec![CardId::Fireplace2, CardId::Fireplace2],
            vec![CardId::Cook, CardId::FishingRod],
            vec![CardId::Fireplace2, CardId::Spices],
            vec![CardId::Fireplace2, CardId::Pottery],
        ] {
            let before = table.clone();
            let choice = CostChoice::ReturnImprovements { cards: returned };
            assert!(
                table
                    .plan_play(0, CardId::MadonnaStatue, choice.clone(), None, 2)
                    .is_err()
            );
            assert!(
                table
                    .prepare_play(0, CardId::MadonnaStatue, &Inventory::new(), choice, None, 2)
                    .is_err()
            );
            assert_eq!(table, before);
        }
        assert!(
            table
                .plan_play(0, CardId::MadonnaStatue, CostChoice::Resources, None, 2)
                .is_err()
        );
        let prepared = table
            .prepare_play(
                0,
                CardId::MadonnaStatue,
                &Inventory::new(),
                CostChoice::ReturnImprovements {
                    cards: vec![CardId::Fireplace2, CardId::FishingRod],
                },
                None,
                2,
            )
            .unwrap();
        let mut forged = prepared.clone();
        forged.quote.return_cards = vec![CardId::Pottery, CardId::FishingRod];
        let before = table.clone();
        assert_eq!(
            table.commit_play(forged, 100),
            Err(TableError::PreparedQuoteChanged)
        );
        assert_eq!(table, before);
        activate(
            &mut table,
            0,
            CardId::CookingHearth4,
            &Inventory::new(),
            CostChoice::ReturnImprovement {
                card: CardId::Fireplace2,
            },
            None,
            2,
        )
        .unwrap();
        let before = table.clone();
        assert_eq!(
            table.commit_play(prepared, 101),
            Err(TableError::Card(CardError::ReturnImprovementNotOwned))
        );
        assert_eq!(table, before);
    }

    #[test]
    fn contextual_granted_cost_is_preserved_and_checked() {
        let table = CardTable::default();
        let conditions = CardPlayConditions::default();
        let extra: Inventory = [(Good::Food, 1)].into_iter().collect();
        let base = table
            .plan_play_with_conditions(0, CardId::Fireplace2, CostChoice::Resources, conditions, 1)
            .unwrap();
        let granted = table
            .plan_play_with_conditions_and_cost(
                0,
                CardId::Fireplace2,
                CostChoice::Resources,
                conditions,
                extra.clone(),
                1,
            )
            .unwrap();
        let mut expected = base.quote().pay.clone();
        *expected.entry(Good::Food).or_insert(0) += 1;
        assert_eq!(granted.quote().pay, expected);
        assert_eq!(granted.contextual_play_cost(), &extra);

        let mut legacy_wire = serde_json::to_value(&base).unwrap();
        legacy_wire
            .as_object_mut()
            .unwrap()
            .remove("contextual_play_cost");
        let legacy: PreparedPlay = serde_json::from_value(legacy_wire).unwrap();
        assert!(legacy.contextual_play_cost().is_empty());

        assert!(matches!(
            table.prepare_play_with_conditions_and_cost(
                0,
                CardId::Fireplace2,
                &base.quote().pay,
                CostChoice::Resources,
                conditions,
                extra.clone(),
                1,
            ),
            Err(TableError::Card(CardError::InsufficientGoods(Good::Food)))
        ));
        assert!(
            table
                .prepare_play_with_conditions_and_cost(
                    0,
                    CardId::Fireplace2,
                    &expected,
                    CostChoice::Resources,
                    conditions,
                    extra,
                    1,
                )
                .is_ok()
        );
    }

    #[test]
    fn stock_free_plans_activate_atomically_with_durable_source_identity() {
        let mut table = CardTable::default();
        let before = table.clone();
        let plan = table
            .plan_play(0, CardId::Well, CostChoice::Resources, None, 4)
            .unwrap();
        assert_eq!(table, before);
        assert!(
            table
                .prepare_play(
                    0,
                    CardId::Well,
                    &Inventory::new(),
                    CostChoice::Resources,
                    None,
                    4
                )
                .is_err()
        );
        assert!(table.commit_play(plan.clone(), 0).is_err());
        assert_eq!(table, before);
        table.commit_play(plan, 71).unwrap();
        assert_eq!(
            table.activation(CardId::Well),
            Some(CardActivation {
                status: OccupationEffectStatus::Active,
                event_id: 71,
                round: 4
            })
        );
        for r in table.reservations() {
            assert_eq!(r.cause_event_id, 71);
            assert_eq!(r.source_played_round, 4);
            assert_eq!(r.owner, 0);
        }
        let duplicate_id = table
            .plan_play(1, CardId::Fireplace2, CostChoice::Resources, None, 4)
            .unwrap();
        let before = table.clone();
        assert!(table.commit_play(duplicate_id, 71).is_err());
        assert_eq!(table, before);
        let saved = serde_json::to_value(&table).unwrap();
        assert_eq!(
            serde_json::from_value::<CardTable>(saved.clone()).unwrap(),
            table
        );
        for (field, value) in [
            ("source_activation_event_id", json!(72)),
            ("source_played_round", json!(3)),
        ] {
            let mut corrupt = saved.clone();
            corrupt["reservations"][0][field] = value;
            assert!(serde_json::from_value::<CardTable>(corrupt).is_err());
        }
    }

    #[test]
    fn unsupported_hand_cards_survive_save_but_cannot_be_activated() {
        let unsupported_card = cards::all_metadata()
            .iter()
            .map(|metadata| metadata.id)
            .find(|card| !CardId::IMPLEMENTED.contains(card))
            .expect("metadata contains unsupported cards");
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[0].push(unsupported_card);
        let table = CardTable::new(hands).unwrap();
        let restored: CardTable =
            serde_json::from_str(&serde_json::to_string(&table).unwrap()).unwrap();
        assert_eq!(restored, table);
        let before = table.clone();
        assert_eq!(
            table.prepare_play(
                0,
                unsupported_card,
                &Inventory::new(),
                CostChoice::Resources,
                None,
                1
            ),
            Err(TableError::Card(CardError::UnsupportedCard(
                unsupported_card
            )))
        );
        assert_eq!(table, before);
        assert!(table.hand(0).unwrap().contains(&unsupported_card));
        assert!(table.owned(0).unwrap().is_empty());
        let mut forged = serde_json::to_value(&table).unwrap();
        forged["hands"][0] = serde_json::json!([]);
        forged["owned"][0] = serde_json::json!([unsupported_card]);
        forged["activations"] = serde_json::json!([{ "card": unsupported_card, "activation": { "event_id": 99, "round": 1 } }]);
        assert!(serde_json::from_value::<CardTable>(forged).is_err());
    }
    fn activate(
        table: &mut CardTable,
        player: usize,
        card: CardId,
        inventory: &Inventory,
        choice: CostChoice,
        occupation_food_cost: Option<u32>,
        round: u8,
    ) -> Result<PlayOutcome, TableError> {
        let prepared =
            table.prepare_play(player, card, inventory, choice, occupation_food_cost, round)?;
        let event_id = table
            .activations
            .values()
            .map(|a| a.event_id)
            .chain(table.reservations.values().map(|r| r.cause_event_id))
            .max()
            .unwrap_or(0)
            + 1;
        table.commit_play(prepared, event_id)
    }
    fn stock(entries: &[(Good, u32)]) -> Inventory {
        entries.iter().copied().collect()
    }
    fn table_with(player: usize, cards: Vec<CardId>) -> CardTable {
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[player] = cards;
        CardTable::new(hands).unwrap()
    }
    #[test]
    fn oven_minor_permissions_end_when_madonna_statue_returns_their_cards() {
        let mut table = table_with(
            0,
            vec![CardId::BakingTray, CardId::Ceramics, CardId::MadonnaStatue],
        );
        let inventory = stock(&[(Good::Wood, 1), (Good::Clay, 3), (Good::Stone, 3)]);
        for (id, choice) in [
            (CardId::BakingTray, CostChoice::Resources),
            (
                CardId::ClayOven,
                CostChoice::ResourceReduction {
                    base: Box::new(CostChoice::Resources),
                    goods: crate::goods(&[(Good::Clay, 1)]),
                },
            ),
            (CardId::Ceramics, CostChoice::Resources),
        ] {
            activate(&mut table, 0, id, &inventory, choice, None, 1).unwrap();
        }
        let stone = table
            .prepare_play(
                0,
                CardId::StoneOven,
                &inventory,
                CostChoice::ResourceReduction {
                    base: Box::new(CostChoice::Resources),
                    goods: crate::goods(&[(Good::Clay, 1)]),
                },
                None,
                1,
            )
            .unwrap();
        let pottery = table
            .prepare_play(
                0,
                CardId::Pottery,
                &Inventory::new(),
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        let returned = vec![CardId::BakingTray, CardId::Ceramics];
        let choice = CostChoice::ReturnImprovements {
            cards: returned.clone(),
        };
        let owned: Vec<_> = table.owned(0).unwrap().iter().copied().collect();
        assert!(
            cards::play_cost_choices(CardId::MadonnaStatue, &owned, FarmFacts::default())
                .unwrap()
                .contains(&choice)
        );
        let outcome = activate(
            &mut table,
            0,
            CardId::MadonnaStatue,
            &Inventory::new(),
            choice,
            None,
            2,
        )
        .unwrap();
        assert_eq!(outcome.quote.return_cards, returned);
        assert!(outcome.quote.pay.is_empty());
        let owned: Vec<_> = table.owned(0).unwrap().iter().copied().collect();
        assert!(!cards::is_minor_improvement_for(
            CardId::StoneOven,
            &owned,
            FarmFacts::default()
        ));
        assert!(!cards::is_minor_improvement_for(
            CardId::Pottery,
            &owned,
            FarmFacts::default()
        ));
        assert_eq!(
            cards::play_cost_choices(CardId::StoneOven, &owned, FarmFacts::default()).unwrap(),
            vec![CostChoice::Resources]
        );
        let unchanged = table.clone();
        assert!(table.commit_play(stone, 100).is_err());
        assert_eq!(table, unchanged);
        assert!(table.commit_play(pottery, 101).is_err());
        assert_eq!(table, unchanged);
        assert_eq!(
            table
                .plan_play(0, CardId::Pottery, CostChoice::Resources, None, 2)
                .unwrap()
                .quote()
                .pay,
            stock(&[(Good::Clay, 2), (Good::Stone, 2)])
        );
        assert!(table.major_supply().contains(&CardId::Pottery));
        assert!(table.major_supply().contains(&CardId::StoneOven));
        table.validate().unwrap();
    }

    #[test]
    fn oven_minor_prepared_choices_supply_and_ownership_are_revalidated() {
        let mut table = table_with(
            0,
            vec![CardId::BakingTray, CardId::Ceramics, CardId::Stonecutter],
        );
        activate(
            &mut table,
            0,
            CardId::BakingTray,
            &stock(&[(Good::Wood, 1)]),
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
        activate(
            &mut table,
            0,
            CardId::Stonecutter,
            &Inventory::new(),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
        let choice = CostChoice::ResourceReduction {
            base: Box::new(CostChoice::Resources),
            goods: crate::goods(&[(Good::Clay, 1)]),
        };
        let plan = table
            .plan_play(0, CardId::ClayOven, choice.clone(), None, 1)
            .unwrap();
        let prepared = table
            .prepare_play(
                0,
                CardId::ClayOven,
                &stock(&[(Good::Clay, 2)]),
                choice.clone(),
                None,
                1,
            )
            .unwrap();
        assert_eq!(prepared.quote(), plan.quote());
        assert_eq!(prepared.cost_choice(), &choice);
        let restored: PreparedPlay =
            serde_json::from_value(serde_json::to_value(&prepared).unwrap()).unwrap();
        assert_eq!(prepared, restored);
        let oven = table.commit_play(restored, 100).unwrap();
        assert_eq!(oven.quote.pay, stock(&[(Good::Clay, 2)]));
        assert_eq!(
            oven.immediate_effects,
            vec![Effect::BakeOpportunity {
                source: CardId::ClayOven
            }]
        );
        assert!(!table.major_supply().contains(&CardId::ClayOven));
        assert!(table.owned(0).unwrap().contains(&CardId::ClayOven));
        let ceramic = table
            .prepare_play(
                0,
                CardId::Ceramics,
                &stock(&[(Good::Clay, 1)]),
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        table.owned[0].remove(&CardId::ClayOven);
        let before = table.clone();
        assert_eq!(
            table.commit_play(ceramic.clone(), 101),
            Err(TableError::Card(CardError::PrerequisiteNotMet))
        );
        assert_eq!(table, before);
        table.owned[0].insert(CardId::ClayOven);
        let ceramic = table.commit_play(ceramic, 101).unwrap();
        assert_eq!(
            ceramic.immediate_effects,
            vec![Effect::Receive {
                source: CardId::Ceramics,
                goods: stock(&[(Good::Food, 2)])
            }]
        );
        let free = table
            .prepare_play(
                0,
                CardId::Pottery,
                &Inventory::new(),
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        assert!(free.quote().pay.is_empty());
        assert!(table.commit_play(free, 102).unwrap().quote.pay.is_empty());
        assert!(table.owned(0).unwrap().contains(&CardId::Pottery));
        assert_eq!(
            cards::metadata(CardId::Pottery).kind,
            cards::CardKind::MajorImprovement
        );
        let before = table.clone();
        assert!(
            table
                .plan_play(1, CardId::Pottery, CostChoice::Resources, None, 1)
                .is_err()
        );
        assert_eq!(table, before);
        let stone = table
            .prepare_play(
                0,
                CardId::StoneOven,
                &stock(&[(Good::Stone, 2)]),
                CostChoice::ResourceReduction {
                    base: Box::new(CostChoice::Resources),
                    goods: crate::goods(&[(Good::Clay, 1)]),
                },
                None,
                1,
            )
            .unwrap();
        table.owned[0].remove(&CardId::BakingTray);
        let before = table.clone();
        assert_eq!(
            table.commit_play(stone, 103),
            Err(TableError::PreparedQuoteChanged)
        );
        assert_eq!(table, before);
    }

    #[test]
    fn cost_reductions_prepare_and_commit_preserve_printed_choices_and_final_pay() {
        let mut table = table_with(
            0,
            vec![
                CardId::Thatcher,
                CardId::Stonecutter,
                CardId::ChickenCoop,
                CardId::Lumber,
            ],
        );
        for card in [CardId::Thatcher, CardId::Stonecutter] {
            activate(
                &mut table,
                0,
                card,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        }
        let printed = CostChoice::ResourceAlternative {
            goods: stock(&[(Good::Wood, 2), (Good::Reed, 1)]),
        };
        let inventory = stock(&[(Good::Wood, 2)]);
        let planned = table
            .plan_play(0, CardId::ChickenCoop, printed.clone(), None, 1)
            .unwrap();
        let prepared = table
            .prepare_play(0, CardId::ChickenCoop, &inventory, printed.clone(), None, 1)
            .unwrap();
        assert_eq!(prepared.cost_choice(), &printed);
        assert_eq!(prepared.quote(), planned.quote());
        assert_eq!(prepared.quote().pay, inventory);
        assert_eq!(
            table.prepare_play(
                0,
                CardId::ChickenCoop,
                &inventory,
                CostChoice::ResourceAlternative {
                    goods: inventory.clone()
                },
                None,
                1
            ),
            Err(TableError::Card(CardError::InvalidCostChoice))
        );
        let played = table.commit_play(prepared, 100).unwrap();
        assert_eq!(played.quote.pay, inventory);
        let free = table
            .prepare_play(
                0,
                CardId::Lumber,
                &Inventory::new(),
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        assert!(free.quote().pay.is_empty());
        assert!(table.commit_play(free, 101).unwrap().quote.pay.is_empty());
        let oven = table
            .prepare_play(
                0,
                CardId::StoneOven,
                &stock(&[(Good::Stone, 2), (Good::Clay, 1)]),
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        assert_eq!(
            table.commit_play(oven, 102).unwrap().quote.pay,
            stock(&[(Good::Stone, 2), (Good::Clay, 1)])
        );
    }

    #[test]
    fn cost_reductions_reject_a_prepared_quote_after_new_discount_ownership() {
        let mut table = table_with(0, vec![CardId::Stonecutter]);
        let original = table
            .prepare_play(
                0,
                CardId::StoneOven,
                &stock(&[(Good::Stone, 3), (Good::Clay, 1)]),
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        activate(
            &mut table,
            0,
            CardId::Stonecutter,
            &Inventory::new(),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
        let before = table.clone();
        assert_eq!(
            table.commit_play(original, 100),
            Err(TableError::PreparedQuoteChanged)
        );
        assert_eq!(table, before);
        let current = table
            .prepare_play(
                0,
                CardId::StoneOven,
                &stock(&[(Good::Stone, 2), (Good::Clay, 1)]),
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        assert_eq!(
            table.commit_play(current, 100).unwrap().quote.pay,
            stock(&[(Good::Stone, 2), (Good::Clay, 1)])
        );
    }

    fn other_occupation_improvement_table(
        improvement: CardId,
        other_occupations: [u32; 4],
        owner_occupations: u32,
    ) -> CardTable {
        let occupations = [
            CardId::Woodcutter,
            CardId::BerryPicker,
            CardId::Fisherman,
            CardId::ClayMixer,
            CardId::SeasonalWorker,
            CardId::PigCatcher,
            CardId::Stockman,
            CardId::Potter,
            CardId::Weaver,
            CardId::NetFisherman,
            CardId::Tanner,
            CardId::Swineherd,
        ];
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[0].push(improvement);
        let mut available = occupations.into_iter();
        for (player, count) in std::iter::once(owner_occupations)
            .chain(other_occupations)
            .enumerate()
        {
            hands[player].extend(available.by_ref().take(count as usize));
        }
        let mut table = CardTable::new(hands).unwrap();
        for player in 0..PLAYER_COUNT {
            let cards: Vec<_> = table
                .hand(player)
                .unwrap()
                .iter()
                .copied()
                .filter(|&id| id != improvement)
                .collect();
            for card in cards {
                activate(
                    &mut table,
                    player,
                    card,
                    &stock(&[(Good::Food, 100)]),
                    CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
            }
        }
        table
    }

    #[test]
    fn other_occupation_improvements_require_any_other_player_below_two_occupations() {
        for id in [CardId::Outhouse, CardId::Bust] {
            let inventory = if id == CardId::Bust {
                stock(&[(Good::Stone, 1)])
            } else {
                stock(&[(Good::Wood, 1), (Good::Clay, 1)])
            };
            for (other, owner, allowed) in [
                ([0, 2, 2, 2], 0, true),
                ([1, 2, 2, 2], 3, true),
                ([2, 2, 2, 1], 3, true),
                ([2, 2, 2, 2], 0, false),
                ([2, 2, 2, 2], 3, false),
            ] {
                let table = other_occupation_improvement_table(id, other, owner);
                let before = table.clone();
                let planned = table.plan_play(0, id, CostChoice::Resources, None, 1);
                let prepared =
                    table.prepare_play(0, id, &inventory, CostChoice::Resources, None, 1);
                if allowed {
                    assert_eq!(planned.unwrap().quote.pay, inventory);
                    assert_eq!(prepared.unwrap().quote.pay, inventory);
                } else {
                    assert_eq!(
                        planned,
                        Err(TableError::Card(CardError::PrerequisiteNotMet))
                    );
                    assert_eq!(
                        prepared,
                        Err(TableError::Card(CardError::PrerequisiteNotMet))
                    );
                }
                assert_eq!(table, before);
            }
        }
    }

    #[test]
    fn other_occupation_improvements_commit_rechecks_other_occupations_and_academic_counts_as_two()
    {
        for id in [CardId::Outhouse, CardId::Bust] {
            let inventory = if id == CardId::Bust {
                stock(&[(Good::Stone, 1)])
            } else {
                stock(&[(Good::Wood, 1), (Good::Clay, 1)])
            };
            let mut table = other_occupation_improvement_table(id, [1, 2, 2, 2], 0);
            // Add an unplayed occupation before preparing; its later play changes the condition.
            table.hands[1].insert(CardId::Cook);
            table.dealt.insert(CardId::Cook);
            let prepared = table
                .prepare_play(0, id, &inventory, CostChoice::Resources, None, 1)
                .unwrap();
            activate(
                &mut table,
                1,
                CardId::Cook,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
            let before = table.clone();
            assert_eq!(table.occupation_count(1).unwrap(), 2);
            assert_eq!(
                table.commit_play(prepared, 100),
                Err(TableError::Card(CardError::PrerequisiteNotMet))
            );
            assert_eq!(table, before);
            assert!(table.hand(0).unwrap().contains(&id));

            let mut academic_only = other_occupation_improvement_table(id, [0, 2, 2, 2], 0);
            academic_only.hands[1].insert(CardId::Academic);
            academic_only.dealt.insert(CardId::Academic);
            activate(
                &mut academic_only,
                1,
                CardId::Academic,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
            assert_eq!(academic_only.occupation_count(1).unwrap(), 1);
            assert_eq!(
                academic_only.prepare_play(0, id, &inventory, CostChoice::Resources, None, 1),
                Err(TableError::Card(CardError::PrerequisiteNotMet))
            );
        }
    }

    #[test]
    fn other_occupation_improvements_normal_play_keeps_card_and_two_printed_points() {
        for id in [CardId::Outhouse, CardId::Bust] {
            let inventory = if id == CardId::Bust {
                stock(&[(Good::Stone, 1)])
            } else {
                stock(&[(Good::Wood, 1), (Good::Clay, 1)])
            };
            let mut table = other_occupation_improvement_table(id, [1, 2, 2, 2], 3);
            let outcome = activate(
                &mut table,
                0,
                id,
                &inventory,
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
            assert_eq!(outcome.quote.pay, inventory);
            assert!(outcome.immediate_effects.is_empty());
            assert!(table.owned(0).unwrap().contains(&id));
            assert!(!table.hand(0).unwrap().contains(&id));
            assert_eq!(cards::score(id, &Inventory::new()).unwrap(), 2);
        }
    }

    #[test]
    fn other_occupation_improvements_rechecks_academic_at_each_boundary_and_ignores_past_ownership()
    {
        for id in [CardId::Outhouse, CardId::Bust] {
            let inventory = if id == CardId::Bust {
                stock(&[(Good::Stone, 1)])
            } else {
                stock(&[(Good::Wood, 1), (Good::Clay, 1)])
            };
            let mut table = other_occupation_improvement_table(id, [0, 2, 2, 2], 0);
            table.hands[1].insert(CardId::Academic);
            table.dealt.insert(CardId::Academic);
            let planned = table
                .plan_play(0, id, CostChoice::Resources, None, 1)
                .unwrap();
            let prepared = table
                .prepare_play(0, id, &inventory, CostChoice::Resources, None, 1)
                .unwrap();
            activate(
                &mut table,
                1,
                CardId::Academic,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
            let before = table.clone();
            assert_eq!(table.occupation_count(1).unwrap(), 1);
            let rejected = Err(TableError::Card(CardError::PrerequisiteNotMet));
            assert_eq!(
                table.plan_play(0, id, CostChoice::Resources, None, 1),
                rejected
            );
            assert_eq!(
                table.prepare_play(0, id, &inventory, CostChoice::Resources, None, 1),
                rejected
            );
            assert_eq!(
                table.commit_play(prepared, 100),
                Err(TableError::Card(CardError::PrerequisiteNotMet))
            );
            assert_eq!(table, before);

            // A valid table with past play history but no current Academic owner.
            // The runtime has no occupation-discard action; this is a state fixture.
            table.owned[1].remove(&CardId::Academic);
            table.activations.remove(&CardId::Academic);
            table.discarded.insert(CardId::Academic);
            table.validate().unwrap();
            let wire = serde_json::to_string(&table).unwrap();
            let mut table: CardTable = serde_json::from_str(&wire).unwrap();
            assert_eq!(table.occupation_count(1).unwrap(), 0);
            assert!(
                table
                    .plan_play(0, id, CostChoice::Resources, None, 1)
                    .is_ok()
            );
            assert!(
                table
                    .prepare_play(0, id, &inventory, CostChoice::Resources, None, 1)
                    .is_ok()
            );
            table.commit_play(planned, 100).unwrap();
            assert!(table.owned(0).unwrap().contains(&id));
        }
    }

    #[test]
    fn other_occupation_improvements_excludes_the_actor_at_every_seat_even_with_academic() {
        for id in [CardId::Outhouse, CardId::Bust] {
            for actor in 0..PLAYER_COUNT {
                let mut table = other_occupation_improvement_table(id, [2, 2, 2, 2], 0);
                table.hands[0].insert(CardId::Academic);
                table.dealt.insert(CardId::Academic);
                activate(
                    &mut table,
                    0,
                    CardId::Academic,
                    &Inventory::new(),
                    CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
                table.hands.rotate_right(actor);
                table.owned.rotate_right(actor);
                for played in &mut table.play_history {
                    played.owner = (played.owner + actor) % PLAYER_COUNT;
                }
                table.validate().unwrap();
                assert_eq!(
                    table.plan_play(actor, id, CostChoice::Resources, None, 1),
                    Err(TableError::Card(CardError::PrerequisiteNotMet))
                );

                // The owner's Academic cannot block a qualifying opponent.
                let other = (actor + 1) % PLAYER_COUNT;
                let occupation = *table.owned[other].iter().next().unwrap();
                table.owned[other].remove(&occupation);
                table.activations.remove(&occupation);
                table.discarded.insert(occupation);
                table.validate().unwrap();
                assert_eq!(table.occupation_count(actor).unwrap(), 1);
                assert_eq!(table.occupation_count(other).unwrap(), 1);
                assert!(
                    table
                        .plan_play(actor, id, CostChoice::Resources, None, 1)
                        .is_ok()
                );
            }
        }
    }

    #[test]
    fn initial_table_has_ten_majors_and_no_invented_hands() {
        let table = CardTable::default();
        assert_eq!(table.major_supply().len(), 10);
        for player in 0..5 {
            assert!(table.hand(player).unwrap().is_empty());
            assert!(table.owned(player).unwrap().is_empty());
        }
        assert_eq!(table.hand(5), Err(TableError::InvalidPlayer(5)));
    }
    #[test]
    fn owned_fireplace_returns_to_shared_supply_and_can_be_bought_again() {
        let mut table = CardTable::default();
        let inventory = stock(&[(Good::Clay, 2)]);
        let bought = activate(
            &mut table,
            0,
            CardId::Fireplace2,
            &inventory,
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
        assert_eq!(bought.quote.pay, inventory);
        assert!(!table.major_supply().contains(&CardId::Fireplace2));
        let before = table.clone();
        assert_eq!(
            activate(
                &mut table,
                1,
                CardId::Fireplace2,
                &inventory,
                CostChoice::Resources,
                None,
                1
            ),
            Err(TableError::MajorUnavailable(CardId::Fireplace2))
        );
        assert_eq!(table, before);
        let upgraded = activate(
            &mut table,
            0,
            CardId::CookingHearth5,
            &Inventory::new(),
            CostChoice::ReturnImprovement {
                card: CardId::Fireplace2,
            },
            None,
            2,
        )
        .unwrap();
        assert!(upgraded.quote.pay.is_empty());
        assert!(table.major_supply().contains(&CardId::Fireplace2));
        assert!(!table.owned(0).unwrap().contains(&CardId::Fireplace2));
        assert!(table.owned(0).unwrap().contains(&CardId::CookingHearth5));
        activate(
            &mut table,
            1,
            CardId::Fireplace2,
            &inventory,
            CostChoice::Resources,
            None,
            3,
        )
        .unwrap();
        assert!(table.owned(1).unwrap().contains(&CardId::Fireplace2));
        table.validate().unwrap();
        assert_eq!(inventory[&Good::Clay], 2, "payment is caller-owned");
    }
    #[test]
    fn baking_upgrade_returns_an_owned_major_oven_and_keeps_its_resource_cost() {
        let mut table = table_with(0, vec![CardId::BakersKitchen]);
        activate(
            &mut table,
            0,
            CardId::ClayOven,
            &stock(&[(Good::Clay, 3), (Good::Stone, 1)]),
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
        assert!(!table.major_supply().contains(&CardId::ClayOven));

        let outcome = activate(
            &mut table,
            0,
            CardId::BakersKitchen,
            &stock(&[(Good::Stone, 2)]),
            CostChoice::ReturnImprovement {
                card: CardId::ClayOven,
            },
            None,
            2,
        )
        .unwrap();
        assert_eq!(outcome.quote.pay, stock(&[(Good::Stone, 2)]));
        assert_eq!(outcome.quote.return_cards, vec![CardId::ClayOven]);
        assert!(table.major_supply().contains(&CardId::ClayOven));
        assert!(!table.owned(0).unwrap().contains(&CardId::ClayOven));
        assert!(table.owned(0).unwrap().contains(&CardId::BakersKitchen));
        assert_eq!(
            outcome.immediate_effects,
            vec![Effect::BakeOpportunity {
                source: CardId::BakersKitchen
            }]
        );
        table.validate().unwrap();
    }
    #[test]
    fn returned_minor_oven_is_discarded_and_survives_save_roundtrip() {
        let mut table = table_with(0, vec![CardId::WoodFiredOven, CardId::BakersKitchen]);
        activate(
            &mut table,
            0,
            CardId::WoodFiredOven,
            &stock(&[(Good::Wood, 3), (Good::Stone, 1)]),
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
        let outcome = activate(
            &mut table,
            0,
            CardId::BakersKitchen,
            &stock(&[(Good::Stone, 2)]),
            CostChoice::ReturnImprovement {
                card: CardId::WoodFiredOven,
            },
            None,
            2,
        )
        .unwrap();
        assert_eq!(outcome.quote.return_cards, vec![CardId::WoodFiredOven]);
        assert!(!table.owned(0).unwrap().contains(&CardId::WoodFiredOven));
        assert!(!table.major_supply().contains(&CardId::WoodFiredOven));
        assert!(table.discarded.contains(&CardId::WoodFiredOven));
        table.validate().unwrap();
        let saved = serde_json::to_string(&table).unwrap();
        assert_eq!(serde_json::from_str::<CardTable>(&saved).unwrap(), table);
    }
    #[test]
    fn village_well_returns_the_major_well_and_keeps_its_reservations() {
        let mut table = table_with(0, vec![CardId::VillageWell]);
        activate(
            &mut table,
            0,
            CardId::Well,
            &stock(&[(Good::Stone, 3), (Good::Wood, 1)]),
            CostChoice::Resources,
            None,
            4,
        )
        .unwrap();
        let outcome = activate(
            &mut table,
            0,
            CardId::VillageWell,
            &Inventory::new(),
            CostChoice::ReturnImprovement { card: CardId::Well },
            None,
            5,
        )
        .unwrap();
        assert_eq!(outcome.quote.pay, Inventory::new());
        assert_eq!(outcome.quote.return_cards, vec![CardId::Well]);
        assert!(table.major_supply().contains(&CardId::Well));
        assert!(!table.owned(0).unwrap().contains(&CardId::Well));
        assert!(table.owned(0).unwrap().contains(&CardId::VillageWell));
        let reservations = table
            .reservations()
            .filter(|reservation| reservation.source == CardId::VillageWell)
            .collect::<Vec<_>>();
        assert_eq!(reservations.len(), 3);
        assert_eq!(
            reservations
                .iter()
                .map(|reservation| reservation.round)
                .collect::<Vec<_>>(),
            vec![6, 7, 8]
        );
        assert!(reservations.iter().all(|reservation| {
            reservation.source == CardId::VillageWell
                && reservation.source_schedule_ordinal == 1
                && reservation.goods == stock(&[(Good::Food, 1)])
        }));

        activate(
            &mut table,
            0,
            CardId::Well,
            &stock(&[(Good::Stone, 3), (Good::Wood, 1)]),
            CostChoice::Resources,
            None,
            5,
        )
        .unwrap();
        let overlapping_well_receipts = table
            .reservations()
            .filter(|reservation| reservation.source == CardId::Well && reservation.round == 6)
            .collect::<Vec<_>>();
        assert_eq!(overlapping_well_receipts.len(), 2);
        assert_eq!(
            overlapping_well_receipts
                .iter()
                .map(|reservation| reservation.source_schedule_ordinal)
                .collect::<Vec<_>>(),
            vec![1, 2]
        );
        table.validate().unwrap();
    }
    #[test]
    fn dynamic_schedule_ordinals_are_stable_per_successful_trigger() {
        let mut table = table_with(0, vec![CardId::WaterCarrier]);
        activate(
            &mut table,
            0,
            CardId::WaterCarrier,
            &Inventory::new(),
            CostChoice::Resources,
            Some(0),
            3,
        )
        .unwrap();
        let activation = table.activation(CardId::WaterCarrier).unwrap();
        let receipt = |round| {
            vec![ScheduledReceipt {
                round,
                goods: stock(&[(Good::Food, 1)]),
                resolution: ReservationResolution::Receive,
            }]
        };
        assert_eq!(
            table
                .create_reservations(ReservationBatch {
                    owner: 0,
                    source: CardId::WaterCarrier,
                    source_activation_event_id: activation.event_id,
                    cause_event_id: 800,
                    created_round: 3,
                    receipts: receipt(4),
                    repeat: ScheduleRepeat::PerTrigger,
                })
                .unwrap(),
            vec![1]
        );
        assert!(
            table
                .create_reservations(ReservationBatch {
                    owner: 0,
                    source: CardId::WaterCarrier,
                    source_activation_event_id: activation.event_id,
                    cause_event_id: 800,
                    created_round: 3,
                    receipts: receipt(4),
                    repeat: ScheduleRepeat::PerTrigger,
                })
                .unwrap()
                .is_empty(),
            "retrying one trigger must be idempotent"
        );
        assert_eq!(
            table
                .create_reservations(ReservationBatch {
                    owner: 0,
                    source: CardId::WaterCarrier,
                    source_activation_event_id: activation.event_id,
                    cause_event_id: 801,
                    created_round: 4,
                    receipts: receipt(5),
                    repeat: ScheduleRepeat::PerTrigger,
                })
                .unwrap(),
            vec![2]
        );
        assert_eq!(
            table
                .reservations()
                .map(|reservation| (
                    reservation.source_schedule_ordinal,
                    reservation.cause_event_id,
                    reservation.round,
                ))
                .collect::<Vec<_>>(),
            vec![(1, 800, 4), (2, 801, 5)]
        );
        let restored: CardTable =
            serde_json::from_str(&serde_json::to_string(&table).unwrap()).unwrap();
        assert_eq!(restored, table);
    }
    #[test]
    fn hand_ownership_prerequisites_and_fees_are_checked_before_any_commit() {
        let mut table = table_with(
            0,
            vec![CardId::Canoe, CardId::WoodCollector, CardId::ReedCollector],
        );
        let inventory = stock(&[(Good::Wood, 2), (Good::Food, 2)]);
        let before = table.clone();
        assert_eq!(
            activate(
                &mut table,
                1,
                CardId::WoodCollector,
                &inventory,
                CostChoice::Resources,
                Some(0),
                1
            ),
            Err(TableError::MissingFromHand(CardId::WoodCollector))
        );
        assert_eq!(
            activate(
                &mut table,
                0,
                CardId::Canoe,
                &inventory,
                CostChoice::Resources,
                None,
                1
            ),
            Err(TableError::Card(CardError::PrerequisiteNotMet))
        );
        assert_eq!(
            activate(
                &mut table,
                0,
                CardId::WoodCollector,
                &inventory,
                CostChoice::Resources,
                None,
                1
            ),
            Err(TableError::Card(CardError::OccupationFeeRequired))
        );
        assert_eq!(table, before);
        activate(
            &mut table,
            0,
            CardId::WoodCollector,
            &inventory,
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
        activate(
            &mut table,
            0,
            CardId::ReedCollector,
            &inventory,
            CostChoice::Resources,
            Some(1),
            1,
        )
        .unwrap();
        assert_eq!(table.occupation_count(0).unwrap(), 2);
        let canoe = activate(
            &mut table,
            0,
            CardId::Canoe,
            &inventory,
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
        assert_eq!(canoe.quote.pay, stock(&[(Good::Wood, 2)]));
        assert!(table.hand(0).unwrap().is_empty());
        let before = table.clone();
        assert!(
            activate(
                &mut table,
                0,
                CardId::Canoe,
                &inventory,
                CostChoice::Resources,
                None,
                2
            )
            .is_err()
        );
        assert_eq!(table, before);
    }
    #[test]
    fn wrong_fireplace_or_unaffordable_major_leaves_everything_unchanged() {
        let mut table = CardTable::default();
        let before = table.clone();
        assert_eq!(
            activate(
                &mut table,
                0,
                CardId::CookingHearth4,
                &Inventory::new(),
                CostChoice::ReturnImprovement {
                    card: CardId::Fireplace2
                },
                None,
                1
            ),
            Err(TableError::Card(CardError::ReturnImprovementNotOwned))
        );
        assert!(matches!(
            activate(
                &mut table,
                0,
                CardId::Well,
                &stock(&[(Good::Stone, 3)]),
                CostChoice::Resources,
                None,
                1
            ),
            Err(TableError::Card(CardError::InsufficientGoods(Good::Wood)))
        ));
        assert_eq!(
            activate(
                &mut table,
                0,
                CardId::Well,
                &stock(&[(Good::Stone, 3), (Good::Wood, 1)]),
                CostChoice::Resources,
                None,
                15
            ),
            Err(TableError::InvalidRound(15))
        );
        assert_eq!(table, before);
    }
    #[test]
    fn reservations_are_round_start_receipts_with_exactly_once_completion() {
        let mut table = CardTable::default();
        let outcome = activate(
            &mut table,
            2,
            CardId::Well,
            &stock(&[(Good::Stone, 3), (Good::Wood, 1)]),
            CostChoice::Resources,
            None,
            12,
        )
        .unwrap();
        assert!(outcome.immediate_effects.is_empty());
        assert_eq!(outcome.reservation_ids, vec![1, 2]);
        assert!(table.due(12).unwrap().is_empty());
        let due = table.due(13).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].owner, 2);
        assert_eq!(due[0].goods, stock(&[(Good::Food, 1)]));
        let before = table.clone();
        assert_eq!(
            table.complete_reservation(1, 12),
            Err(TableError::WrongReservationRound {
                expected: 13,
                actual: 12
            })
        );
        assert_eq!(table, before);
        let receipt = table.complete_reservation(1, 13).unwrap();
        assert_eq!(
            receipt,
            Some(Effect::Receive {
                source: CardId::Well,
                goods: stock(&[(Good::Food, 1)])
            })
        );
        assert!(table.due(13).unwrap().is_empty());
        assert_eq!(table.complete_reservation(1, 13).unwrap(), None);
        assert_eq!(
            table.complete_reservation(1, 14),
            Err(TableError::WrongReservationRound {
                expected: 13,
                actual: 14
            })
        );
        let mut restored: CardTable =
            serde_json::from_str(&serde_json::to_string(&table).unwrap()).unwrap();
        assert_eq!(restored, table);
        assert_eq!(restored.complete_reservation(1, 13).unwrap(), None);
        assert_eq!(restored.due(14).unwrap().len(), 1);
        assert_eq!(
            cards::reservation_trigger().boundary,
            crate::Boundary::Start
        );
    }
    #[test]
    fn late_scheduling_and_oven_immediate_effects_are_not_duplicate_reservations() {
        let mut table = table_with(0, vec![CardId::ClayDeliveryman, CardId::ReedCollector]);
        let clay = activate(
            &mut table,
            0,
            CardId::ClayDeliveryman,
            &Inventory::new(),
            CostChoice::Resources,
            Some(0),
            13,
        )
        .unwrap();
        assert_eq!(clay.reservation_ids, vec![1]);
        let reeds = activate(
            &mut table,
            0,
            CardId::ReedCollector,
            &Inventory::new(),
            CostChoice::Resources,
            Some(0),
            14,
        )
        .unwrap();
        assert!(reeds.reservation_ids.is_empty());
        let oven = activate(
            &mut table,
            1,
            CardId::ClayOven,
            &stock(&[(Good::Clay, 3), (Good::Stone, 1)]),
            CostChoice::Resources,
            None,
            14,
        )
        .unwrap();
        assert!(oven.reservation_ids.is_empty());
        assert_eq!(
            oven.immediate_effects,
            vec![Effect::BakeOpportunity {
                source: CardId::ClayOven
            }]
        );
        assert_eq!(table.reservations().count(), 1);
        assert_eq!(table.due(14).unwrap()[0].goods, stock(&[(Good::Clay, 1)]));
    }
    #[test]
    fn setup_rejects_major_hands_and_duplicate_physical_cards() {
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[0] = vec![CardId::Fireplace2];
        assert!(CardTable::new(hands).is_err());
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[0] = vec![CardId::Woodcutter, CardId::Woodcutter];
        assert!(CardTable::new(hands).is_err());
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[0] = vec![CardId::Woodcutter];
        hands[4] = vec![CardId::Woodcutter];
        assert!(CardTable::new(hands).is_err());
    }
    #[test]
    fn deserialization_validates_supply_ownership_and_reservation_provenance() {
        let mut table = CardTable::default();
        activate(
            &mut table,
            0,
            CardId::Well,
            &stock(&[(Good::Wood, 1), (Good::Stone, 3)]),
            CostChoice::Resources,
            None,
            12,
        )
        .unwrap();
        let valid = serde_json::to_value(&table).unwrap();
        let mut bad = valid.clone();
        bad["major_supply"]
            .as_array_mut()
            .unwrap()
            .push(json!(CardId::Well));
        assert!(serde_json::from_value::<CardTable>(bad).is_err());
        let mut bad = valid.clone();
        bad["owned"][1] = json!([CardId::Well]);
        assert!(serde_json::from_value::<CardTable>(bad).is_err());
        let mut bad = valid.clone();
        bad["major_supply"].as_array_mut().unwrap().pop();
        assert!(serde_json::from_value::<CardTable>(bad).is_err());
        for (field, value) in [
            ("id", json!(0)),
            ("owner", json!(1)),
            ("source", json!(CardId::Fireplace2)),
            ("source_schedule_ordinal", json!(2)),
            ("round", json!(12)),
            ("goods", json!({})),
        ] {
            let mut bad = valid.clone();
            bad["reservations"][0][field] = value;
            assert!(
                serde_json::from_value::<CardTable>(bad).is_err(),
                "accepted corrupt reservation {field}"
            );
        }
        let mut bad = valid;
        bad["next_reservation_id"] = json!(0);
        assert!(serde_json::from_value::<CardTable>(bad).is_err());
    }
    #[test]
    fn preparation_leaves_card_in_supply_until_activation_after_payment() {
        let mut table = CardTable::default();
        let mut inventory = stock(&[(Good::Stone, 3), (Good::Wood, 1)]);
        let before = table.clone();
        let prepared = table
            .prepare_play(0, CardId::Well, &inventory, CostChoice::Resources, None, 4)
            .unwrap();
        assert_eq!(table, before);
        assert!(table.owned(0).unwrap().is_empty());
        assert!(table.major_supply().contains(&CardId::Well));
        assert_eq!(table.reservations().count(), 0);
        assert_eq!(prepared.quote().pay, inventory);
        // The Game adapter's pay.body debits stock before card-play.body.
        inventory.clear();
        assert!(inventory.is_empty());
        // An independent before/after effect's table change must survive the
        // original activation: commit does not restore its preparation snapshot.
        activate(
            &mut table,
            1,
            CardId::Fireplace2,
            &stock(&[(Good::Clay, 2)]),
            CostChoice::Resources,
            None,
            4,
        )
        .unwrap();
        let prepared: PreparedPlay =
            serde_json::from_str(&serde_json::to_string(&prepared).unwrap()).unwrap();
        let duplicate = prepared.clone();
        let outcome = table.commit_play(prepared, 100).unwrap();
        assert_eq!(outcome.reservation_ids.len(), 5);
        assert!(table.owned(0).unwrap().contains(&CardId::Well));
        assert!(table.owned(1).unwrap().contains(&CardId::Fireplace2));
        assert!(!table.major_supply().contains(&CardId::Fireplace2));
        let after = table.clone();
        assert_eq!(
            table.commit_play(duplicate, 100),
            Err(TableError::MajorUnavailable(CardId::Well))
        );
        assert_eq!(table, after);
    }
    #[test]
    fn pass_left_removes_activation_and_wraps_into_the_next_hand() {
        let mut table = table_with(4, vec![CardId::CornSheaf]);
        let outcome = activate(
            &mut table,
            4,
            CardId::CornSheaf,
            &Inventory::new(),
            CostChoice::Resources,
            None,
            3,
        )
        .unwrap();
        assert_eq!(outcome.play_disposition, PlayDisposition::PassLeft);
        assert!(table.owned(4).unwrap().contains(&CardId::CornSheaf));
        assert_eq!(table.activation(CardId::CornSheaf).unwrap().event_id, 1);

        assert_eq!(table.pass_left(4, CardId::CornSheaf, 1).unwrap(), 0);
        assert!(table.owned(4).unwrap().is_empty());
        assert!(table.hand(0).unwrap().contains(&CardId::CornSheaf));
        assert_eq!(table.activation(CardId::CornSheaf), None);
        assert!(table.pass_left(4, CardId::CornSheaf, 1).is_err());
        table.validate().unwrap();
    }
    #[test]
    fn commit_rechecks_current_supply_returned_ownership_and_prepared_cost() {
        let mut table = CardTable::default();
        let clay = stock(&[(Good::Clay, 5)]);
        let stale = table
            .prepare_play(0, CardId::Fireplace2, &clay, CostChoice::Resources, None, 1)
            .unwrap();
        activate(
            &mut table,
            1,
            CardId::Fireplace2,
            &clay,
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
        let before = table.clone();
        assert_eq!(
            table.commit_play(stale, 100),
            Err(TableError::MajorUnavailable(CardId::Fireplace2))
        );
        assert_eq!(table, before);
        let upgrade = table
            .prepare_play(
                1,
                CardId::CookingHearth5,
                &Inventory::new(),
                CostChoice::ReturnImprovement {
                    card: CardId::Fireplace2,
                },
                None,
                1,
            )
            .unwrap();
        activate(
            &mut table,
            1,
            CardId::CookingHearth4,
            &Inventory::new(),
            CostChoice::ReturnImprovement {
                card: CardId::Fireplace2,
            },
            None,
            1,
        )
        .unwrap();
        let before = table.clone();
        assert_eq!(
            table.commit_play(upgrade, 100),
            Err(TableError::Card(CardError::ReturnImprovementNotOwned))
        );
        assert_eq!(table, before);
        let valid = table
            .prepare_play(2, CardId::Fireplace3, &clay, CostChoice::Resources, None, 1)
            .unwrap();
        let mut forged = serde_json::to_value(valid).unwrap();
        forged["quote"]["pay"] = json!({"clay": 1});
        let forged: PreparedPlay = serde_json::from_value(forged).unwrap();
        let before = table.clone();
        assert_eq!(
            table.commit_play(forged, 100),
            Err(TableError::PreparedQuoteChanged)
        );
        assert_eq!(table, before);
    }
    #[test]
    fn fence_deliveryman_partial_reservation_shares_one_schedule_origin() {
        let mut table = table_with(0, vec![CardId::FenceDeliveryman]);
        let prepared = table
            .prepare_play(
                0,
                CardId::FenceDeliveryman,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let outcome = table
            .commit_play_with_farm(
                prepared,
                1,
                FarmFacts {
                    unbuilt_fences: 6,
                    ..FarmFacts::default()
                },
                CardPlayTiming::Ordinary,
            )
            .unwrap();
        assert_eq!(outcome.reservation_ids, vec![1, 2]);
        table.validate().unwrap();
        let restored: CardTable =
            serde_json::from_value(serde_json::to_value(&table).unwrap()).unwrap();
        assert_eq!(restored, table);
        assert!(
            table
                .reservations()
                .all(|reservation| reservation.source_schedule_ordinal == 1)
        );
    }
}
