//! Cultivation addresses and card-owned crop stacks, separate from farm geometry.
use crate::cards::CardId;
use crate::farm::{Cell, CellId, Crop, CropStackId, EdgeId, Farm, FarmPlan, FieldId, Planting};
use crate::occupation_sources::RuleSource;
use crate::{Good, Inventory};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SowSite {
    FarmCell {
        cell: CellId,
    },
    FarmStack {
        cell: CellId,
        stack_index: usize,
    },
    Card {
        card: CardId,
        /// Field-gap cultivation slots use farm edge IDs.
        #[serde(default)]
        slot: u8,
    },
}
impl From<CellId> for SowSite {
    fn from(cell: CellId) -> Self {
        Self::FarmCell { cell }
    }
}
impl SowSite {
    pub(crate) fn cultivation_site(self) -> Self {
        match self {
            Self::FarmStack { cell, .. } => Self::FarmCell { cell },
            _ => self,
        }
    }
    pub(crate) fn farm_cell(self) -> Result<CellId, String> {
        match self {
            Self::FarmCell { cell } | Self::FarmStack { cell, .. } => Ok(cell),
            Self::Card { .. } => {
                Err("card cultivation is resolved by the game, not farm geometry".into())
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CardCropStackId(u64);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CropStackRef {
    Farm {
        cell: CellId,
        field: FieldId,
        stack: CropStackId,
    },
    Card {
        card: CardId,
        activation_event_id: u64,
        stack: CardCropStackId,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SowSourceRef {
    pub source: RuleSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HarvestReceiptRef {
    pub source: CropStackRef,
    pub harvest_event_id: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HarvestObservation {
    pub player: usize,
    pub receipt: HarvestReceiptRef,
    pub choices: Vec<HarvestUse>,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum SowBase {
    #[default]
    Ordinary,
    ReducedGrain,
    ReducedCrops,
}
impl SowBase {
    pub(crate) fn initial_count(self, crop: Crop) -> u32 {
        crop.initial_count()
            - u32::from(
                (self == Self::ReducedGrain && crop == Crop::Grain)
                    || (self == Self::ReducedCrops
                        && matches!(crop, Crop::Grain | Crop::Vegetable)),
            )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardCropStack {
    pub id: CardCropStackId,
    pub source: RuleSource,
    pub crop: Crop,
    pub count: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardCropState {
    #[serde(deserialize_with = "deserialize_card_crop_stacks")]
    stacks: BTreeMap<CardId, BTreeMap<u8, CardCropStack>>,
    next_stack_id: u64,
}
// JSON object keys are strings. Parse them explicitly so tagged lifecycle
// results and direct snapshots use the same strict slot-key boundary.
fn deserialize_card_crop_stacks<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<CardId, BTreeMap<u8, CardCropStack>>, D::Error> {
    let cards = BTreeMap::<CardId, BTreeMap<String, CardCropStack>>::deserialize(deserializer)?;
    cards
        .into_iter()
        .map(|(card, slots)| {
            let slots = slots
                .into_iter()
                .map(|(key, stack)| {
                    let slot: u8 = key.parse().map_err(serde::de::Error::custom)?;
                    if key != slot.to_string() {
                        return Err(serde::de::Error::custom("noncanonical card crop slot"));
                    }
                    Ok((slot, stack))
                })
                .collect::<Result<_, D::Error>>()?;
            Ok((card, slots))
        })
        .collect()
}

impl Default for CardCropState {
    fn default() -> Self {
        Self {
            stacks: BTreeMap::new(),
            next_stack_id: 1,
        }
    }
}
impl CardCropState {
    pub fn stacks(&self) -> &BTreeMap<CardId, BTreeMap<u8, CardCropStack>> {
        &self.stacks
    }
    pub(crate) fn mixed_fields(&self) -> impl Iterator<Item = CardId> + '_ {
        self.stacks.iter().filter_map(|(&card, stacks)| {
            (stacks.len() == 2 && card_cultivation(card).is_some_and(|r| r.can_mix()))
                .then_some(card)
        })
    }

    pub fn goods(&self) -> Inventory {
        let mut goods = Inventory::new();
        for stack in self.stacks.values().flat_map(|slots| slots.values()) {
            *goods.entry(stack.crop.good()).or_default() += stack.count;
        }
        goods
    }
    pub fn vegetable_count(&self) -> u32 {
        self.goods().get(&Good::Vegetable).copied().unwrap_or(0)
    }
    pub fn planted_count(&self, crop: Crop) -> u32 {
        self.stacks
            .values()
            .flat_map(|slots| slots.values())
            .filter(|stack| stack.crop == crop)
            .count() as u32
    }
    pub(crate) fn empty(&self, card: CardId, slot: u8) -> bool {
        self.stacks
            .get(&card)
            .is_none_or(|slots| !slots.contains_key(&slot))
    }
    pub(crate) fn sow(
        &mut self,
        source: RuleSource,
        slot: u8,
        crop: Crop,
        extra: u32,
    ) -> Result<CropStackRef, String> {
        let card = source.card();
        let activation_event_id = source.activation_event_id();
        let rule = card_cultivation(card).ok_or("not a card cultivation site")?;
        if !rule.crops.allows(crop)
            || !rule.valid_slot(slot)
            || activation_event_id == 0
            || !self.empty(card, slot)
            || match source {
                RuleSource::Physical { source } => source.validate().is_err(),
                RuleSource::Borrowed { source } => source.validate().is_err(),
            }
        {
            return Err("sowing requires an empty active card site for this crop".into());
        }
        self.insert_stack(source, slot, crop, extra)
    }

    fn insert_stack(
        &mut self,
        source: RuleSource,
        slot: u8,
        crop: Crop,
        extra: u32,
    ) -> Result<CropStackRef, String> {
        let card = source.card();
        let activation_event_id = source.activation_event_id();
        let count = crop
            .initial_count()
            .checked_add(extra)
            .ok_or("crop count overflow")?;
        let next = self
            .next_stack_id
            .checked_add(1)
            .ok_or("card stack IDs exhausted")?;
        self.goods()
            .get(&crop.good())
            .copied()
            .unwrap_or(0)
            .checked_add(count)
            .ok_or("crop count overflow")?;
        let id = CardCropStackId(self.next_stack_id);
        self.stacks.entry(card).or_default().insert(
            slot,
            CardCropStack {
                id,
                source,
                crop,
                count,
            },
        );
        self.next_stack_id = next;
        Ok(CropStackRef::Card {
            card,
            activation_event_id,
            stack: id,
        })
    }
    fn sow_companion(
        &mut self,
        source: RuleSource,
        crop: Crop,
        extra: u32,
    ) -> Result<CropStackRef, String> {
        let card = source.card();
        let rule = card_cultivation(card).ok_or("invalid card field")?;
        if !rule.can_mix()
            || !self.stacks.get(&card).is_some_and(|slots| {
                slots.len() == 1
                    && slots.get(&0).is_some_and(|stack| {
                        stack.source == source && stack.crop.companion() == Some(crop)
                    })
            })
        {
            return Err("mixed sowing requires one complementary crop on a field".into());
        }
        self.insert_stack(source, 1, crop, extra)
    }

    pub(crate) fn resow(
        &mut self,
        source: RuleSource,
        slot: u8,
        crop: Crop,
        extra: u32,
    ) -> Result<CropStackRef, String> {
        let addition = crop
            .initial_count()
            .checked_add(extra)
            .ok_or("crop count overflow")?;
        self.goods()
            .get(&crop.good())
            .copied()
            .unwrap_or(0)
            .checked_add(addition)
            .ok_or("crop count overflow")?;
        let rule = card_cultivation(source.card()).ok_or("invalid card cultivation")?;
        let stack = self
            .stacks
            .get_mut(&source.card())
            .and_then(|slots| {
                slots.iter_mut().find_map(|(&key, stack)| {
                    (rule.field_slot(key) == slot && stack.source == source && stack.crop == crop)
                        .then_some(stack)
                })
            })
            .ok_or("resowing requires the same active crop stack and resource")?;
        stack.count = stack
            .count
            .checked_add(addition)
            .ok_or("crop count overflow")?;
        Ok(CropStackRef::Card {
            card: source.card(),
            activation_event_id: source.activation_event_id(),
            stack: stack.id,
        })
    }
    pub(crate) fn harvest(&mut self, source: CropStackRef) -> Result<Inventory, String> {
        self.withdraw(source, 1)
    }
    pub(crate) fn withdraw(
        &mut self,
        source: CropStackRef,
        amount: u32,
    ) -> Result<Inventory, String> {
        if amount == 0 {
            return Err("crop withdrawal must be positive".into());
        }
        let CropStackRef::Card {
            card,
            activation_event_id,
            stack,
        } = source
        else {
            return Err("not a card crop reference".into());
        };
        let slots = self
            .stacks
            .get_mut(&card)
            .ok_or("card crop no longer exists")?;
        let (&slot, current) = slots
            .iter_mut()
            .find(|(_, current)| {
                current.id == stack
                    && current.source.activation_event_id() == activation_event_id
                    && current.count > 0
            })
            .ok_or("stale card crop reference")?;
        if current.count < amount {
            return Err("crop withdrawal exceeds live stack".into());
        }
        let good = current.crop.good();
        current.count -= amount;
        if current.count == 0 {
            slots.remove(&slot);
            if slot == 0
                && card_cultivation(card).is_some_and(|rule| rule.can_mix())
                && let Some(remaining) = slots.remove(&1)
            {
                slots.insert(0, remaining);
            }
        }
        if slots.is_empty() {
            self.stacks.remove(&card);
        }
        Ok(BTreeMap::from([(good, amount)]))
    }
    pub(crate) fn clear_expired_borrowed(&mut self, table: &crate::card_table::CardTable) {
        self.stacks.retain(|_, slots| {
            slots.retain(|_, stack| {
                matches!(stack.source, RuleSource::Physical { .. })
                    || table.rule_source_live(stack.source)
            });
            !slots.is_empty()
        });
    }
    pub(crate) fn clear_removed_ditch_sites(&mut self, farm: &Farm) {
        if let Some(slots) = self.stacks.get_mut(&CardId::Ditch) {
            let rule = card_cultivation(CardId::Ditch).expect("Ditch cultivation");
            slots.retain(|slot, _| rule.has_site(farm, *slot));
            if slots.is_empty() {
                self.stacks.remove(&CardId::Ditch);
            }
        }
    }

    pub(crate) fn remove(&mut self, card: CardId) {
        self.stacks.remove(&card);
    }
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.next_stack_id == 0 {
            return Err("invalid card crop counter".into());
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut counts = Inventory::new();
        for (card, slots) in &self.stacks {
            let rule = card_cultivation(*card).ok_or("invalid card crop state")?;
            if slots.is_empty() {
                return Err("invalid card crop state".into());
            }
            if rule.can_mix() && !slots.contains_key(&0) {
                return Err("mixed field lacks its first stack".into());
            }
            for (&slot, stack) in slots {
                if (rule.can_mix()
                    && slot > 0
                    && (slot != 1
                        || slots[&0].crop.companion() != Some(stack.crop)
                        || slots[&0].source != stack.source))
                    || !rule.valid_slot(rule.field_slot(slot))
                    || !rule.crops.allows(stack.crop)
                    || stack.count == 0
                    || match stack.source {
                        RuleSource::Physical { source } => source.validate().is_err(),
                        RuleSource::Borrowed { source } => source.validate().is_err(),
                    }
                    || stack.source.card() != *card
                    || stack.id.0 == 0
                    || stack.id.0 >= self.next_stack_id
                    || !ids.insert(stack.id)
                {
                    return Err("invalid card crop state".into());
                }
                let total: &mut u32 = counts.entry(stack.crop.good()).or_default();
                *total = total
                    .checked_add(stack.count)
                    .ok_or("crop count overflow")?;
            }
        }
        Ok(())
    }
}
pub(crate) fn emptied_crop_field_count(
    sources: &[CropStackRef],
    farm_before: &Farm,
    farm_after: &Farm,
    cards_before: &CardCropState,
    cards_after: &CardCropState,
) -> u32 {
    emptied_crop_fields(sources, farm_before, farm_after, cards_before, cards_after)
        .into_iter()
        .map(|(_, site, _)| site)
        .collect::<BTreeSet<_>>()
        .len() as u32
}

pub(crate) fn emptied_crop_fields(
    sources: &[CropStackRef],
    farm_before: &Farm,
    farm_after: &Farm,
    cards_before: &CardCropState,
    cards_after: &CardCropState,
) -> Vec<(CropStackRef, SowSite, Crop)> {
    sources
        .iter()
        .filter_map(|&source| match source {
            CropStackRef::Farm { cell, stack, .. } => {
                let crop = farm_before
                    .field_stacks(cell)
                    .iter()
                    .find(|crop| crop.id == stack)?
                    .crop;
                farm_after.field_stacks(cell).is_empty().then_some((
                    source,
                    SowSite::FarmCell { cell },
                    crop,
                ))
            }
            CropStackRef::Card { card, stack, .. } => {
                if card_cultivation(card).is_some_and(|rule| rule.between_fields) {
                    return None;
                }
                let (&slot, crop) = cards_before
                    .stacks
                    .get(&card)?
                    .iter()
                    .find(|(_, crop)| crop.id == stack)?;
                let slot = card_cultivation(card)?.field_slot(slot);
                cards_after.empty(card, slot).then_some((
                    source,
                    SowSite::Card { card, slot },
                    crop.crop,
                ))
            }
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CultivationCrops {
    Only(Crop),
    GrainAndVegetable,
}
impl CultivationCrops {
    pub(crate) fn allows(self, crop: Crop) -> bool {
        match self {
            Self::Only(allowed) => crop == allowed,
            Self::GrainAndVegetable => matches!(crop, Crop::Grain | Crop::Vegetable),
        }
    }
    fn options(self) -> Vec<Crop> {
        match self {
            Self::Only(crop) => vec![crop],
            Self::GrainAndVegetable => vec![Crop::Grain, Crop::Vegetable],
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CardCultivationRule {
    pub crops: CultivationCrops,
    pub slots: u8,
    pub is_field: bool,
    pub(crate) between_fields: bool,
}

impl CardCultivationRule {
    fn can_mix(self) -> bool {
        self.is_field && self.slots == 1 && self.crops == CultivationCrops::GrainAndVegetable
    }

    // A mixed single field has two harvestable stack identities but one cultivation address.
    fn field_slot(self, stack_slot: u8) -> u8 {
        if self.can_mix() { 0 } else { stack_slot }
    }
    fn valid_slot(self, slot: u8) -> bool {
        if self.between_fields {
            EdgeId::try_from(slot).is_ok()
        } else {
            slot < self.slots
        }
    }

    fn has_site(self, farm: &Farm, slot: u8) -> bool {
        if !self.between_fields {
            return slot < self.slots;
        }
        let Ok(edge) = EdgeId::try_from(slot) else {
            return false;
        };
        let mut adjacent = farm.edge_cells(edge);
        matches!((adjacent.next(), adjacent.next()), (Some(left), Some(right))
            if matches!(farm.cell(left), Cell::Field { .. })
                && matches!(farm.cell(right), Cell::Field { .. }))
    }

    fn available_slots(self, farm: &Farm) -> impl Iterator<Item = u8> + '_ {
        (0..self.slots)
            .chain(
                self.between_fields
                    .then(|| farm.farm_edges().map(u8::from))
                    .into_iter()
                    .flatten(),
            )
            .filter(move |&slot| self.has_site(farm, slot))
    }
}
pub(crate) fn card_cultivation(card: CardId) -> Option<CardCultivationRule> {
    crate::cards::card(card)
        .ok()?
        .modifiers
        .iter()
        .find_map(|modifier| match modifier {
            crate::cards::Modifier::CardCropField { crop, slots, .. } => {
                Some(CardCultivationRule {
                    crops: CultivationCrops::Only(*crop),
                    slots: *slots,
                    is_field: true,
                    between_fields: false,
                })
            }
            crate::cards::Modifier::GrainOrVegetableCardField
            | crate::cards::Modifier::GrainOrVegetableCardFields { .. } => {
                let slots = match modifier {
                    crate::cards::Modifier::GrainOrVegetableCardFields { slots } => *slots,
                    _ => 1,
                };
                Some(CardCultivationRule {
                    crops: CultivationCrops::GrainAndVegetable,
                    slots,
                    is_field: true,
                    between_fields: false,
                })
            }
            crate::cards::Modifier::RoomCropCultivation => Some(CardCultivationRule {
                crops: CultivationCrops::GrainAndVegetable,
                slots: 1,
                is_field: false,
                between_fields: false,
            }),
            crate::cards::Modifier::VegetableFieldGaps => Some(CardCultivationRule {
                crops: CultivationCrops::Only(Crop::Vegetable),
                slots: 0,
                is_field: false,
                between_fields: true,
            }),
            _ => None,
        })
}
pub(crate) fn is_card_field(card: CardId) -> bool {
    card_cultivation(card).is_some_and(|rule| rule.is_field)
}

/// The choice applies only to the one freshly harvested Lettuce receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HarvestUse {
    KeepVegetable,
    ConvertToFood4,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SowResult {
    pub before_card_crops: CardCropState,
    pub after_card_crops: CardCropState,
    pub stacks: Vec<CropStackRef>,
}
pub(crate) struct SowOutcome {
    pub farm: Farm,
    pub card_crops: CardCropState,
    pub cost: Inventory,
    pub result: SowResult,
}

#[derive(Debug, Clone, Copy, Default)]
struct SowBonuses {
    smallholder_extra: u32,
    grant_extra: u32,
    extra_crops: u32,
    extra_vegetables: u32,
    few_fields: bool,
    room_adjacent: bool,
    base: SowBase,
    stable_adjacent: bool,
    scarecrow: Option<CellId>,
    resow: bool,
    mixed_site: Option<SowSite>,
    permaculturist: Option<RuleSource>,
}

pub(crate) fn few_fields_bonus(planting_count: usize) -> u32 {
    match planting_count {
        1 => 2,
        2 => 1,
        _ => 0,
    }
}

impl SowBonuses {
    fn extra(self, farm: &Farm, planting: &Planting, planting_count: usize) -> Result<u32, String> {
        let mut extra: u32 = if self.few_fields {
            few_fields_bonus(planting_count)
        } else {
            0
        };
        extra = extra
            .checked_add(self.extra_crops)
            .ok_or("crop count overflow")?;
        if matches!(planting.crop, Crop::Grain | Crop::Vegetable) {
            extra = extra
                .checked_add(self.smallholder_extra)
                .and_then(|extra| extra.checked_add(self.grant_extra))
                .ok_or("crop count overflow")?;
        }
        if planting.crop == Crop::Vegetable {
            extra = extra
                .checked_add(self.extra_vegetables)
                .ok_or("crop count overflow")?;
        }
        if self.room_adjacent
            && matches!(planting.crop, Crop::Grain | Crop::Vegetable)
            && let SowSite::FarmCell { cell } | SowSite::FarmStack { cell, .. } = planting.site
            && matches!(farm.cell(cell), Cell::Field { .. })
            && farm.temporary_grain_source(cell).is_none()
            && farm
                .neighbors(cell)
                .any(|neighbor| matches!(farm.cell(neighbor), Cell::Room))
        {
            extra = extra
                .checked_add(if planting.crop == Crop::Grain { 2 } else { 1 })
                .ok_or("crop count overflow")?;
        }
        if self.stable_adjacent
            && matches!(planting.crop, Crop::Grain | Crop::Vegetable)
            && let SowSite::FarmCell { cell } | SowSite::FarmStack { cell, .. } = planting.site
        {
            let stables = farm.stables();
            extra = extra
                .checked_add(
                    farm.neighbors(cell)
                        .filter(|cell| stables.contains(cell))
                        .count()
                        .min(2) as u32,
                )
                .ok_or("crop count overflow")?;
        }
        Ok(extra)
    }
}

fn plan_sow(
    farm: &Farm,
    card_crops: &CardCropState,
    active: &[SowSourceRef],
    plantings: &[Planting],
    bonuses: SowBonuses,
) -> Result<SowOutcome, String> {
    card_crops.validate()?;
    if plantings.is_empty() {
        return Err("sowing requires at least one seed".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for planting in plantings {
        if !seen.insert(planting.site.cultivation_site()) {
            return Err("duplicate sowing site".into());
        }
        if let SowSite::Card { card, slot } = planting.site
            && (card_cultivation(card)
                .is_none_or(|rule| !rule.crops.allows(planting.crop) || !rule.has_site(farm, slot))
                || !active.iter().any(|source| source.source.card() == card))
        {
            return Err("card field requires an owned active site for this crop".into());
        }
    }
    if let Some(cell) = bonuses.scarecrow
        && !plantings.iter().any(|planting| {
            planting.site == SowSite::FarmCell { cell } && planting.crop == Crop::Grain
        })
    {
        return Err("Scarecrow requires a newly sown physical grain field".into());
    }
    let physical = plantings
        .iter()
        .filter(|p| matches!(p.site, SowSite::FarmCell { .. } | SowSite::FarmStack { .. }))
        .cloned()
        .collect::<Vec<_>>();
    let (mut after, mut cost) = if physical.is_empty() {
        (farm.clone(), Inventory::new())
    } else {
        farm.plan_sow(
            &physical,
            bonuses.base,
            bonuses.scarecrow,
            bonuses.resow,
            bonuses.mixed_site.and_then(|site| site.farm_cell().ok()),
            bonuses.permaculturist,
        )
        .map_err(|e| e.to_string())?
    };
    let mut crops = card_crops.clone();
    let mut stacks = Vec::new();
    for planting in plantings {
        let extra = bonuses.extra(
            farm,
            planting,
            plantings.len() + usize::from(bonuses.scarecrow.is_some()),
        )?;
        match planting.site {
            SowSite::FarmCell { cell } | SowSite::FarmStack { cell, .. } => {
                let Cell::Field {
                    id: field,
                    stacks: field_stacks,
                } = after.cell(cell).clone()
                else {
                    unreachable!("validated sow")
                };
                let selected: Vec<_> = match planting.site {
                    SowSite::FarmStack { stack_index, .. } => {
                        field_stacks.into_iter().skip(stack_index).take(1).collect()
                    }
                    site if bonuses.mixed_site == Some(site) => field_stacks
                        .into_iter()
                        .filter(|stack| stack.crop == planting.crop)
                        .collect(),
                    _ => field_stacks,
                };
                for stack in selected {
                    if extra > 0 {
                        after
                            .add_to_crop_stack(stack.id, extra)
                            .map_err(|e| e.to_string())?;
                    }
                    stacks.push(CropStackRef::Farm {
                        cell,
                        field,
                        stack: stack.id,
                    });
                }
            }
            SowSite::Card { card, slot } => {
                let source = active
                    .iter()
                    .find(|source| source.source.card() == card)
                    .expect("validated active site");
                stacks.push(if bonuses.mixed_site == Some(planting.site) {
                    crops.sow_companion(source.source, planting.crop, extra)?
                } else if bonuses.resow && !crops.empty(card, slot) {
                    crops.resow(source.source, slot, planting.crop, extra)?
                } else {
                    crops.sow(source.source, slot, planting.crop, extra)?
                });
                *cost.entry(planting.crop.good()).or_default() += 1;
            }
        }
    }
    after.validate().map_err(|e| e.to_string())?;
    crops.validate()?;
    let physical_vegetables = after.crops().get(&Good::Vegetable).copied().unwrap_or(0);
    physical_vegetables
        .checked_add(crops.vegetable_count())
        .ok_or("crop count overflow")?;
    Ok(SowOutcome {
        farm: after,
        card_crops: crops.clone(),
        cost,
        result: SowResult {
            before_card_crops: card_crops.clone(),
            after_card_crops: crops,
            stacks,
        },
    })
}

/// A cultivation site and the crops that can be planted there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SowCandidate {
    pub site: SowSite,
    pub crops: Vec<Crop>,
}

const SOW_CANDIDATE_LIMIT: usize = 512;

/// Equivalent planting orders have the same crops; direct commands retain their order.
pub(crate) fn sow_plans(
    sites: &[SowCandidate],
    stock: &Inventory,
    limit: Option<usize>,
    maximum_plantings: Option<usize>,
) -> Vec<FarmPlan> {
    #[derive(Clone, Copy)]
    struct Limits {
        candidates: usize,
        plantings: usize,
        singletons_added: bool,
    }
    fn collect(
        sites: &[SowCandidate],
        index: usize,
        stock: &mut Inventory,
        selected: &mut Vec<Planting>,
        result: &mut Vec<FarmPlan>,
        limits: Limits,
    ) {
        if result.len() >= limits.candidates {
            return;
        }
        if index == sites.len() || selected.len() == limits.plantings {
            if !selected.is_empty() && (!limits.singletons_added || selected.len() > 1) {
                result.push(FarmPlan::Sow {
                    plantings: selected.clone(),
                });
            }
            return;
        }
        collect(sites, index + 1, stock, selected, result, limits);
        if selected.iter().any(|planting| {
            planting.site.cultivation_site() == sites[index].site.cultivation_site()
        }) {
            return;
        }
        for &crop in &sites[index].crops {
            if stock.get(&crop.good()).copied().unwrap_or(0) == 0 {
                continue;
            }
            *stock.get_mut(&crop.good()).unwrap() -= 1;
            selected.push(Planting {
                site: sites[index].site,
                crop,
            });
            collect(sites, index + 1, stock, selected, result, limits);
            selected.pop();
            *stock.get_mut(&crop.good()).unwrap() += 1;
            if result.len() >= limits.candidates {
                break;
            }
        }
    }
    let mut sites = sites.to_vec();
    sites.sort_unstable_by_key(|candidate| candidate.site);
    let mut result = Vec::new();
    let maximum = maximum_plantings.unwrap_or(usize::MAX);
    if limit.is_some() && maximum > 0 {
        for site in &sites {
            for &crop in &site.crops {
                if stock.get(&crop.good()).copied().unwrap_or(0) > 0 {
                    result.push(FarmPlan::Sow {
                        plantings: vec![Planting {
                            site: site.site,
                            crop,
                        }],
                    });
                }
            }
        }
    }
    collect(
        &sites,
        0,
        &mut stock.clone(),
        &mut Vec::new(),
        &mut result,
        Limits {
            candidates: limit.unwrap_or(usize::MAX),
            plantings: maximum,
            singletons_added: limit.is_some(),
        },
    );
    result.sort_by_key(|plan| match plan {
        FarmPlan::Sow { plantings } => plantings
            .iter()
            .map(|p| (p.site, p.crop))
            .collect::<Vec<_>>(),
        _ => unreachable!(),
    });
    result
}

pub(crate) fn card_crop_field_capacity(
    owned: impl IntoIterator<Item = CardId>,
    requested_crop: Option<Crop>,
) -> u32 {
    owned
        .into_iter()
        .filter_map(card_cultivation)
        .filter(|rule| {
            rule.is_field
                && rule.crops.options().iter().any(|kind| {
                    matches!(kind, Crop::Grain | Crop::Vegetable)
                        && requested_crop.is_none_or(|crop| crop == *kind)
                })
        })
        .map(|rule| u32::from(rule.slots))
        .sum()
}

fn plants_winter_room(plantings: &[Planting]) -> bool {
    plantings.iter().any(|planting| {
        matches!(
            planting.site,
            SowSite::Card {
                card: CardId::WinterGarden,
                ..
            }
        )
    })
}

impl crate::Game {
    fn smallholder_eligible(
        &self,
        player: usize,
        farm: &Farm,
        scarecrow: bool,
        planting_winter_room: bool,
    ) -> bool {
        if self
            .state
            .card_table
            .rule_source(player, CardId::Smallholder)
            .is_none()
        {
            return false;
        }
        let owned = self
            .state
            .card_table
            .rule_cards(player)
            .expect("known player");
        let maximum_fields = crate::cards::card(CardId::Smallholder)
            .expect("defined sow source")
            .modifiers
            .into_iter()
            .find_map(|m| match m {
                crate::cards::Modifier::FewOwnedFieldsSowBonus { maximum_fields, .. } => {
                    Some(maximum_fields)
                }
                _ => None,
            })
            .expect("defined Smallholder sow rule");
        farm.crop_field_equivalent_count()
            + card_crop_field_capacity(owned.iter().copied(), None)
            + u32::from(
                owned.contains(&CardId::WinterGarden)
                    && (!self.state.players[player]
                        .card_crops
                        .empty(CardId::WinterGarden, 0)
                        || planting_winter_room),
            )
            + u32::from(scarecrow)
            <= maximum_fields
    }
    pub(crate) fn active_card_cultivations(&self, player: usize) -> Vec<SowSourceRef> {
        self.state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .into_iter()
            .filter(|card| card_cultivation(*card).is_some())
            .map(|card| SowSourceRef {
                source: self
                    .state
                    .card_table
                    .rule_source(player, card)
                    .expect("effective cultivation source"),
            })
            .collect()
    }
    fn sowable_card_cultivations(&self, player: usize) -> impl Iterator<Item = SowSourceRef> {
        let harvest_round = crate::rounds::is_harvest_round(self.state.round);
        self.active_card_cultivations(player)
            .into_iter()
            .filter(move |site| site.source.card() != CardId::EndiveField || harvest_round)
    }

    pub(crate) fn companion_crop(&self, player: usize, site: SowSite) -> Option<Crop> {
        let actor = &self.state.players[player];
        match site {
            SowSite::FarmCell { cell } => match actor.farm.field_stacks(cell) {
                [stack] => stack.crop.companion(),
                _ => None,
            },
            SowSite::Card { card, slot: 0 } if card_cultivation(card)?.can_mix() => {
                let stacks = actor.card_crops.stacks.get(&card)?;
                (stacks.len() == 1)
                    .then(|| stacks.get(&0)?.crop.companion())
                    .flatten()
            }
            _ => None,
        }
    }

    pub(crate) fn farm_cart_site(
        &self,
        player: usize,
        plantings: &[Planting],
    ) -> Result<Option<SowSite>, crate::RuleError> {
        let mut mixed = plantings
            .iter()
            .filter(|p| self.companion_crop(player, p.site) == Some(p.crop));
        let first = mixed.next().map(|p| p.site);
        if first.is_some()
            && (mixed.next().is_some()
                || self
                    .state
                    .card_table
                    .rule_source(player, CardId::FarmCart)
                    .is_none())
        {
            return Err(crate::RuleError::InvalidFarmPlan(
                "mixing one existing field requires Farm Cart".into(),
            ));
        }
        Ok(first)
    }

    pub(crate) fn sow_sources(&self, player: usize, plan: &FarmPlan) -> Vec<SowSourceRef> {
        let Some(plantings) = plan.sow_plantings() else {
            return vec![];
        };
        let active = self.active_card_cultivations(player);
        let permaculturist = self
            .state
            .card_table
            .rule_source(player, CardId::Permaculturist);
        let mut sources: Vec<_> = plantings
            .iter()
            .filter_map(|p| match p.site {
                SowSite::Card { card, .. } => active
                    .iter()
                    .find(|source| source.source.card() == card)
                    .copied(),
                _ => None,
            })
            .collect();
        let farm = &self.state.players[player].farm;
        if let Some(source) = permaculturist
            && plantings.iter().any(|planting| {
                planting.crop == Crop::Grain
                    && match planting.site {
                        SowSite::FarmCell { cell } => {
                            matches!(farm.cell(cell), Cell::Empty)
                                || farm.temporary_grain_source(cell) == Some(source)
                        }
                        SowSite::FarmStack { cell, .. } => {
                            farm.temporary_grain_source(cell) == Some(source)
                        }
                        SowSite::Card { .. } => false,
                    }
            })
        {
            sources.push(SowSourceRef { source });
        }
        let mixed = self.farm_cart_site(player, plantings).ok().flatten();
        if mixed.is_some()
            && let Some(source) = self.state.card_table.rule_source(player, CardId::FarmCart)
        {
            sources.push(SowSourceRef { source });
        }
        if plantings
            .iter()
            .filter(|p| Some(p.site) != mixed)
            .any(|planting| match planting.site {
                SowSite::FarmStack { .. } => true,
                SowSite::FarmCell { cell } => !self.state.players[player]
                    .farm
                    .field_stacks(cell)
                    .is_empty(),
                SowSite::Card { card, slot } => {
                    !self.state.players[player].card_crops.empty(card, slot)
                }
            })
            && let Some(source) = self.state.card_table.rule_source(player, CardId::Scythe)
        {
            sources.push(SowSourceRef { source });
        }
        if plantings.iter().any(|planting| planting.crop == Crop::Reed)
            && let Some(source) = self
                .state
                .card_table
                .rule_source(player, CardId::ReedNursery)
        {
            sources.push(SowSourceRef { source });
        }
        if plan.smallholder()
            && self
                .state
                .card_table
                .rule_cards(player)
                .expect("known player")
                .contains(&CardId::Smallholder)
            && self
                .state
                .card_table
                .rule_source(player, CardId::Smallholder)
                .is_some()
        {
            sources.push(SowSourceRef {
                source: self
                    .state
                    .card_table
                    .rule_source(player, CardId::Smallholder)
                    .expect("active sow source"),
            });
        }
        if plan.scarecrow_cell().is_some()
            && self
                .state
                .card_table
                .rule_source(player, CardId::Scarecrow)
                .is_some()
        {
            sources.push(SowSourceRef {
                source: self
                    .state
                    .card_table
                    .rule_source(player, CardId::Scarecrow)
                    .expect("active sow source"),
            });
        }
        sources
    }
    pub(crate) fn empty_crop_field_count(&self, player: usize) -> u32 {
        self.state.players[player].farm.empty_fields().len() as u32
            + self
                .active_card_cultivations(player)
                .iter()
                .filter_map(|source| {
                    card_cultivation(source.source.card())
                        .filter(|rule| rule.is_field)
                        .map(|rule| (source.source.card(), rule))
                })
                .filter(|(_, rule)| {
                    rule.crops
                        .options()
                        .iter()
                        .any(|crop| matches!(crop, Crop::Grain | Crop::Vegetable))
                })
                .map(|(card, rule)| {
                    (0..rule.slots)
                        .filter(|&slot| self.state.players[player].card_crops.empty(card, slot))
                        .count() as u32
                })
                .sum::<u32>()
    }
    pub(crate) fn sow_candidates(
        &self,
        player: usize,
        grant: Option<&crate::cards::GrantedAction>,
    ) -> Vec<SowCandidate> {
        let actor = &self.state.players[player];
        let reed_nursery = self
            .state
            .card_table
            .rule_source(player, CardId::ReedNursery)
            .is_some();
        let mut physical_crops = vec![Crop::Grain, Crop::Vegetable];
        if reed_nursery {
            physical_crops.push(Crop::Reed);
        }
        let mut sites = actor
            .farm
            .empty_fields()
            .into_iter()
            .map(|cell| SowCandidate {
                site: cell.into(),
                crops: physical_crops.clone(),
            })
            .collect::<Vec<_>>();
        if self
            .state
            .card_table
            .rule_source(player, CardId::Permaculturist)
            .is_some()
        {
            sites.extend(
                actor
                    .farm
                    .empty_cells()
                    .into_iter()
                    .map(|cell| SowCandidate {
                        site: cell.into(),
                        crops: vec![Crop::Grain],
                    }),
            );
        }
        let resow = self.can_resow(player, grant);
        let farm_cart = self
            .state
            .card_table
            .rule_source(player, CardId::FarmCart)
            .is_some();
        if farm_cart {
            for cell in actor.farm.fields() {
                let site = SowSite::FarmCell { cell };
                if let Some(crop) = self.companion_crop(player, site) {
                    sites.push(SowCandidate {
                        site,
                        crops: vec![crop],
                    });
                }
            }
        }
        if resow {
            for cell in actor.farm.fields() {
                for (stack_index, stack) in actor.farm.field_stacks(cell).iter().enumerate() {
                    if stack.crop == Crop::Reed && !reed_nursery {
                        continue;
                    }
                    sites.push(SowCandidate {
                        site: SowSite::FarmStack { cell, stack_index },
                        crops: vec![stack.crop],
                    });
                }
            }
        }
        for source in self.sowable_card_cultivations(player) {
            let rule = card_cultivation(source.source.card()).expect("active cultivation");
            for slot in rule.available_slots(&actor.farm) {
                let stack = actor
                    .card_crops
                    .stacks
                    .get(&source.source.card())
                    .and_then(|slots| slots.get(&slot));
                let card = source.source.card();
                let site = SowSite::Card { card, slot };
                let mut crops = if stack.is_none() {
                    rule.crops.options()
                } else if resow {
                    actor.card_crops.stacks[&card]
                        .iter()
                        .filter(|(key, _)| rule.field_slot(**key) == slot)
                        .map(|(_, stack)| stack.crop)
                        .collect()
                } else {
                    vec![]
                };
                if farm_cart && let Some(crop) = self.companion_crop(player, site) {
                    crops.push(crop);
                }
                if !crops.is_empty() {
                    sites.push(SowCandidate { site, crops });
                }
            }
        }
        match grant.map(crate::cards::GrantedAction::base_action) {
            Some(crate::cards::GrantedAction::SowInFields { cells, crop }) => {
                sites.retain(
                    |site| matches!(site.site, SowSite::FarmCell { cell } if cells.contains(&cell)),
                );
                for site in &mut sites {
                    site.crops.retain(|candidate| candidate == crop);
                }
            }
            Some(crate::cards::GrantedAction::Sow {
                crop: Some(crop), ..
            }) => {
                for site in &mut sites {
                    site.crops.retain(|candidate| candidate == crop);
                }
            }
            Some(crate::cards::GrantedAction::RotateCrops { sites: allowed }) => {
                for site in &mut sites {
                    site.crops
                        .retain(|crop| allowed.contains(&(site.site, *crop)));
                }
            }
            Some(crate::cards::GrantedAction::SowReducedGrain) => {
                for site in &mut sites {
                    site.crops.retain(|crop| *crop == Crop::Grain);
                }
            }
            Some(crate::cards::GrantedAction::SowFiveYearPlan) => {
                for site in &mut sites {
                    site.crops
                        .retain(|crop| matches!(crop, Crop::Grain | Crop::Vegetable));
                }
            }
            _ => {}
        }
        sites.retain(|site| !site.crops.is_empty());
        sites
    }

    pub(crate) fn legal_sow_plans(
        &self,
        player: usize,
        stock: &Inventory,
        grant: Option<&crate::cards::GrantedAction>,
    ) -> Vec<FarmPlan> {
        let actor = &self.state.players[player];
        let sites = self.sow_candidates(player, grant);
        let limit = Some(SOW_CANDIDATE_LIMIT);
        let maximum = match grant.map(crate::cards::GrantedAction::base_action) {
            Some(crate::cards::GrantedAction::Sow {
                maximum_plantings, ..
            }) => maximum_plantings.map(|n| n as usize),
            _ => None,
        };
        let mut plans = sow_plans(&sites, stock, limit, maximum);
        if self
            .state
            .card_table
            .rule_source(player, CardId::FarmCart)
            .is_some()
        {
            plans.retain(|plan| {
                self.farm_cart_site(player, plan.sow_plantings().unwrap())
                    .is_ok()
            });
        }
        let smallholder_without_room = self.smallholder_eligible(player, &actor.farm, false, false);
        let smallholder_with_room = self.smallholder_eligible(player, &actor.farm, false, true);
        if smallholder_without_room || smallholder_with_room {
            let bonuses = plans
                .iter()
                .filter_map(|plan| match plan {
                    FarmPlan::Sow { plantings }
                        if (if plants_winter_room(plantings) {
                            smallholder_with_room
                        } else {
                            smallholder_without_room
                        }) && plantings
                            .iter()
                            .any(|p| matches!(p.crop, Crop::Grain | Crop::Vegetable)) =>
                    {
                        Some(FarmPlan::SowWithSmallholder {
                            plantings: plantings.clone(),
                        })
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            plans.extend(bonuses);
        }
        if self
            .state
            .card_table
            .rule_cards(player)
            .unwrap()
            .contains(&CardId::Scarecrow)
            && stock.get(&Good::Wood).copied().unwrap_or(0) > 0
        {
            let paired = plans
                .iter()
                .flat_map(|plan| {
                    let plantings = plan.sow_plantings().unwrap();
                    plantings.iter().filter_map(move |planting| {
                        let SowSite::FarmCell { cell } = planting.site else {
                            return None;
                        };
                        (planting.crop == Crop::Grain
                            && matches!(actor.farm.cell(cell), Cell::Field { .. }))
                        .then(|| FarmPlan::SowWithScarecrow {
                            plantings: plantings.to_vec(),
                            cell,
                            smallholder: plan.smallholder(),
                        })
                    })
                })
                .filter(|plan| {
                    self.plan_farm_with_crops(player, &actor.farm, plan, grant)
                        .is_ok_and(|(_, cost, _)| crate::farm_actions::affordable(stock, &cost))
                })
                .take(if limit.is_some() {
                    8192_usize.saturating_sub(plans.len())
                } else {
                    usize::MAX
                })
                .collect::<Vec<_>>();
            plans.extend(paired);
        }
        plans
    }
    pub(crate) fn can_resow(
        &self,
        player: usize,
        grant: Option<&crate::cards::GrantedAction>,
    ) -> bool {
        self.state
            .card_table
            .rule_source(player, CardId::Scythe)
            .is_some()
            && !matches!(
                grant.map(crate::cards::GrantedAction::base_action),
                Some(crate::cards::GrantedAction::SowReducedGrain)
            )
    }
    pub(crate) fn has_legal_sow_plan(
        &self,
        player: usize,
        stock: &Inventory,
        grant: Option<&crate::cards::GrantedAction>,
    ) -> bool {
        let actor = &self.state.players[player];
        let reed_nursery = stock.get(&Good::Reed).copied().unwrap_or(0) > 0
            && self
                .state
                .card_table
                .rule_source(player, CardId::ReedNursery)
                .is_some();
        if self
            .state
            .card_table
            .rule_source(player, CardId::FarmCart)
            .is_some()
            || self.can_resow(player, grant)
        {
            return self.sow_candidates(player, grant).iter().any(|site| {
                site.crops
                    .iter()
                    .any(|crop| stock.get(&crop.good()).copied().unwrap_or(0) > 0)
            });
        }
        actor.farm.has_legal_sow_plan(stock)
            || (reed_nursery && !actor.farm.empty_fields().is_empty())
            || (stock.get(&Good::Grain).copied().unwrap_or(0) > 0
                && self
                    .state
                    .card_table
                    .rule_source(player, CardId::Permaculturist)
                    .is_some()
                && !actor.farm.empty_cells().is_empty())
            || (self.can_resow(player, grant)
                && actor
                    .farm
                    .fields()
                    .into_iter()
                    .flat_map(|cell| actor.farm.field_stacks(cell))
                    .any(|stack| {
                        (stack.crop != Crop::Reed || reed_nursery)
                            && stock.get(&stack.crop.good()).copied().unwrap_or(0) > 0
                    }))
            || self.sowable_card_cultivations(player).any(|source| {
                let rule = card_cultivation(source.source.card()).expect("active cultivation");
                rule.available_slots(&actor.farm).any(|slot| {
                    actor.card_crops.empty(source.source.card(), slot)
                        && rule
                            .crops
                            .options()
                            .iter()
                            .any(|crop| stock.get(&crop.good()).copied().unwrap_or(0) > 0)
                })
            })
    }
    pub(crate) fn harvest_sources(&self, player: usize) -> Vec<CropStackRef> {
        let actor = &self.state.players[player];
        let mut sources = actor
            .farm
            .fields()
            .into_iter()
            .flat_map(|cell| {
                let Cell::Field { id: field, stacks } = actor.farm.cell(cell) else {
                    unreachable!()
                };
                stacks.iter().map(move |stack| CropStackRef::Farm {
                    cell,
                    field: *field,
                    stack: stack.id,
                })
            })
            .collect::<Vec<_>>();
        for source in self.active_card_cultivations(player) {
            if let Some(slots) = actor.card_crops.stacks.get(&source.source.card()) {
                let rule = card_cultivation(source.source.card()).expect("active cultivation");
                sources.extend(
                    slots
                        .iter()
                        .filter(|(slot, stack)| {
                            stack.source == source.source
                                && rule.has_site(&actor.farm, rule.field_slot(**slot))
                        })
                        .map(|(_, stack)| CropStackRef::Card {
                            card: source.source.card(),
                            activation_event_id: source.source.activation_event_id(),
                            stack: stack.id,
                        }),
                );
            }
        }
        sources
    }
    pub(crate) fn crop_good(
        &self,
        player: usize,
        source: CropStackRef,
    ) -> Result<Good, crate::RuleError> {
        self.validate_crop_source(player, source)?;
        Ok(match source {
            CropStackRef::Farm { cell, stack, .. } => self.state.players[player]
                .farm
                .field_stacks(cell)
                .iter()
                .find(|current| current.id == stack)
                .expect("validated live field")
                .crop
                .good(),
            CropStackRef::Card { card, stack, .. } => self.state.players[player].card_crops.stacks
                [&card]
                .values()
                .find(|current| current.id == stack)
                .expect("validated live card crop")
                .crop
                .good(),
        })
    }
    pub(crate) fn crop_site(&self, player: usize, source: CropStackRef) -> Option<SowSite> {
        self.validate_crop_source(player, source).ok()?;
        match source {
            CropStackRef::Farm { cell, .. } => Some(SowSite::FarmCell { cell }),
            CropStackRef::Card { card, stack, .. } => self.state.players[player]
                .card_crops
                .stacks
                .get(&card)?
                .iter()
                .find_map(|(&slot, current)| {
                    (current.id == stack).then_some(SowSite::Card {
                        card,
                        slot: card_cultivation(card)?.field_slot(slot),
                    })
                }),
        }
    }
    pub(crate) fn other_grain_fields(&self, owner: usize) -> Vec<(usize, CropStackRef)> {
        (0..crate::PLAYER_COUNT)
            .filter(|&player| player != owner)
            .flat_map(|player| {
                self.harvest_sources(player)
                    .into_iter()
                    .filter(move |&source| self.crop_good(player, source) == Ok(Good::Grain))
                    .map(move |source| (player, source))
            })
            .collect()
    }
    pub(crate) fn planted_card_field_count(&self, player: usize, crop: Crop) -> u32 {
        self.harvest_sources(player)
            .into_iter()
            .filter(|source| {
                matches!(source, CropStackRef::Card { card, .. } if is_card_field(*card))
                    && self.crop_good(player, *source) == Ok(crop.good())
            })
            .count() as u32
    }
    pub(crate) fn validate_crop_source(
        &self,
        player: usize,
        source: CropStackRef,
    ) -> Result<(), crate::RuleError> {
        if !self.harvest_sources(player).contains(&source) {
            return Err(crate::RuleError::InvalidDecision(
                "stale crop source".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn validate_harvest_activation(
        &self,
        player: usize,
        source: CropStackRef,
    ) -> Result<(), crate::RuleError> {
        let CropStackRef::Card {
            card: CardId::LettucePatch,
            activation_event_id,
            ..
        } = source
        else {
            return Err(crate::RuleError::InvalidDecision(
                "immediate harvest conversion requires Lettuce Patch".into(),
            ));
        };
        if !self.active_card_cultivations(player).iter().any(|source| {
            source.source.card() == CardId::LettucePatch
                && source.source.activation_event_id() == activation_event_id
        }) {
            return Err(crate::RuleError::InvalidDecision(
                "stale harvest activation".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn plan_farm_with_crops(
        &self,
        player: usize,
        farm: &Farm,
        plan: &FarmPlan,
        grant: Option<&crate::cards::GrantedAction>,
    ) -> Result<(Farm, Inventory, Option<SowOutcome>), crate::RuleError> {
        self.plan_farm_crop_phase(player, farm, plan, grant, true, None)
    }

    pub(crate) fn plan_farm_crop_body(
        &self,
        player: usize,
        farm: &Farm,
        plan: &FarmPlan,
        grant: Option<&crate::cards::GrantedAction>,
    ) -> Result<(Farm, Inventory, Option<SowOutcome>), crate::RuleError> {
        self.plan_farm_crop_phase(player, farm, plan, grant, false, None)
    }

    pub(crate) fn plan_irrigated_sow_body(
        &self,
        player: usize,
        farm: &Farm,
        plan: &FarmPlan,
    ) -> Result<(Farm, Inventory, Option<SowOutcome>), crate::RuleError> {
        self.plan_farm_crop_phase(player, farm, plan, None, false, Some(SowBase::ReducedCrops))
    }

    fn plan_farm_crop_phase(
        &self,
        player: usize,
        farm: &Farm,
        plan: &FarmPlan,
        grant: Option<&crate::cards::GrantedAction>,
        include_after_bonus: bool,
        sow_base: Option<SowBase>,
    ) -> Result<(Farm, Inventory, Option<SowOutcome>), crate::RuleError> {
        if let FarmPlan::Build { stables, .. } = plan
            && !stables.is_empty()
            && stables.len() > self.available_stable_pieces(player, farm, grant)
        {
            return Err(crate::RuleError::InvalidFarmPlan(
                "reserved stable pieces are unavailable".into(),
            ));
        }
        if let Some(plantings) = plan.sow_plantings() {
            if plantings.iter().any(|planting| planting.crop == Crop::Reed)
                && self
                    .state
                    .card_table
                    .rule_source(player, CardId::ReedNursery)
                    .is_none()
            {
                return Err(crate::RuleError::InvalidFarmPlan(
                    "sowing reed requires active Reed Nursery".into(),
                ));
            }
            let smallholder = plan.smallholder();
            let scarecrow = plan.scarecrow_cell();
            if scarecrow.is_some()
                && !self
                    .state
                    .card_table
                    .rule_cards(player)
                    .unwrap()
                    .contains(&CardId::Scarecrow)
            {
                return Err(crate::RuleError::InvalidFarmPlan(
                    "Scarecrow requires its active owner".into(),
                ));
            }
            if smallholder
                && (!self.smallholder_eligible(
                    player,
                    farm,
                    scarecrow.is_some(),
                    plants_winter_room(plantings),
                ) || !plantings
                    .iter()
                    .any(|p| matches!(p.crop, Crop::Grain | Crop::Vegetable)))
            {
                return Err(crate::RuleError::InvalidFarmPlan(
                    "Smallholder requires its active owner and at most two crop fields".into(),
                ));
            }
            let mut bonuses = self
                .state
                .card_table
                .rule_cards(player)
                .expect("known player")
                .iter()
                .try_fold(SowBonuses::default(), |bonuses, card| {
                    crate::cards::card(*card)?.modifiers.iter().try_fold(
                        bonuses,
                        |mut bonuses, modifier| {
                            match modifier {
                                crate::cards::Modifier::FewOwnedFieldsSowBonus {
                                    extra_crops,
                                    ..
                                } if smallholder => {
                                    bonuses.smallholder_extra = *extra_crops;
                                }
                                crate::cards::Modifier::ExtraCropOnSow { amount } => {
                                    bonuses.extra_crops = bonuses
                                        .extra_crops
                                        .checked_add(*amount)
                                        .ok_or(crate::cards::CardError::QuantityOverflow)?;
                                }
                                crate::cards::Modifier::ExtraVegetableOnSow { amount } => {
                                    bonuses.extra_vegetables = bonuses
                                        .extra_vegetables
                                        .checked_add(*amount)
                                        .ok_or(crate::cards::CardError::QuantityOverflow)?;
                                }
                                crate::cards::Modifier::FewFieldsSowBonus => {
                                    bonuses.few_fields = include_after_bonus
                                }
                                crate::cards::Modifier::StableAdjacentSowBonus => {
                                    bonuses.stable_adjacent = true
                                }
                                crate::cards::Modifier::RoomAdjacentSowBonus => {
                                    bonuses.room_adjacent = true
                                }
                                _ => {}
                            }
                            Ok::<_, crate::cards::CardError>(bonuses)
                        },
                    )
                })
                .map_err(|error| crate::RuleError::InvalidDecision(error.to_string()))?;
            bonuses.grant_extra = if matches!(
                grant.map(crate::cards::GrantedAction::base_action),
                Some(crate::cards::GrantedAction::SowFiveYearPlan)
            ) {
                2
            } else {
                0
            };
            bonuses.mixed_site = self.farm_cart_site(player, plantings)?;
            if sow_base.is_some() && bonuses.mixed_site.is_some() {
                return Err(crate::RuleError::InvalidFarmPlan(
                    "transferred seeds require their designated field".into(),
                ));
            }
            bonuses.scarecrow = scarecrow;
            bonuses.permaculturist = self
                .state
                .card_table
                .rule_source(player, CardId::Permaculturist);
            bonuses.resow = sow_base.is_none() && self.can_resow(player, grant);
            bonuses.base = sow_base.unwrap_or_else(|| {
                if grant.is_some_and(|action| {
                    matches!(
                        action.base_action(),
                        crate::cards::GrantedAction::SowReducedGrain
                    )
                }) {
                    SowBase::ReducedGrain
                } else {
                    SowBase::Ordinary
                }
            });
            let outcome = plan_sow(
                farm,
                &self.state.players[player].card_crops,
                &self.sowable_card_cultivations(player).collect::<Vec<_>>(),
                plantings,
                bonuses,
            )
            .map_err(crate::RuleError::InvalidFarmPlan)?;
            Ok((outcome.farm.clone(), outcome.cost.clone(), Some(outcome)))
        } else {
            let may_fence_room = matches!(plan, FarmPlan::Fence { .. })
                && self.carpenter_available(player).is_some();
            let (mut farm, cost) = farm
                .plan_with_room_fencing(plan.clone(), may_fence_room)
                .map_err(|e| crate::RuleError::InvalidFarmPlan(e.to_string()))?;
            if matches!(
                grant.map(crate::cards::GrantedAction::base_action),
                Some(crate::cards::GrantedAction::BuildBeeStable)
            ) {
                let FarmPlan::Build { stables, rooms } = plan else {
                    return Err(crate::RuleError::InvalidFarmPlan(
                        "Bee Keeper builds a stable".into(),
                    ));
                };
                let ([], [cell]) = (rooms.as_slice(), stables.as_slice()) else {
                    return Err(crate::RuleError::InvalidFarmPlan(
                        "Bee Keeper builds exactly one stable".into(),
                    ));
                };
                let source = self
                    .state
                    .card_table
                    .physical_rule_source(player, CardId::BeeKeeper)
                    .ok_or_else(|| {
                        crate::RuleError::InvalidFarmPlan("Bee Keeper source is inactive".into())
                    })?;
                farm.mark_bee_stable(*cell, source)
                    .map_err(|e| crate::RuleError::InvalidFarmPlan(e.to_string()))?;
            }
            Ok((farm, cost, None))
        }
    }

    pub(crate) fn actual_sow_result(
        &self,
        player: usize,
        operation: &crate::OperationRef,
    ) -> Option<&SowResult> {
        self.state
            .trace
            .iter()
            .rev()
            .find(|event| {
                event.actor == player
                    && event.stage == crate::Stage::FarmBody
                    && event.operation.as_ref() == Some(operation)
            })
            .and_then(|event| event.farm.as_ref()?.result.as_ref()?.sow.as_deref())
            .or_else(|| {
                self.state.lifecycle_trace.iter().rev().find_map(|event| {
                    if event.actor != Some(player)
                        || event.boundary.is_some()
                        || event.operation != *operation
                    {
                        return None;
                    }
                    match &event.result {
                        Some(crate::LifecycleResult::IrrigationSow { sow, .. }) => {
                            Some(sow.as_ref())
                        }
                        _ => None,
                    }
                })
            })
    }
    pub(crate) fn sown_crop_bonus(
        &self,
        player: usize,
        operation: &crate::OperationRef,
    ) -> Option<(Vec<CropStackRef>, u32)> {
        let stacks = &self.actual_sow_result(player, operation)?.stacks;
        let amount = few_fields_bonus(stacks.len());
        (amount > 0).then(|| (stacks.clone(), amount))
    }

    fn bathroom_sown_stacks(
        &self,
        player: usize,
        operation: &crate::OperationRef,
    ) -> Vec<CropStackRef> {
        let Some(sow) = self.actual_sow_result(player, operation) else {
            return vec![];
        };
        let Some(source) = self.state.card_table.rule_source(player, CardId::Bathroom) else {
            return vec![];
        };
        let Some(stock) = self.stored_materials(source) else {
            return vec![];
        };
        let used_sites: BTreeSet<_> = self
            .state
            .lifecycle_trace
            .iter()
            .filter_map(|event| {
                if event.boundary.is_some() || event.actor != Some(player) {
                    return None;
                }
                match event.result.as_ref()? {
                    crate::LifecycleResult::CropPlacement {
                        source: actual,
                        stacks,
                        ..
                    } if actual.source == source
                        && actual.trigger_event_id == operation.event_id =>
                    {
                        stacks
                            .first()
                            .and_then(|&stack| self.crop_site(player, stack))
                    }
                    _ => None,
                }
            })
            .collect();
        sow.stacks
            .iter()
            .copied()
            .filter(|&stack| {
                !matches!(stack, CropStackRef::Card { card, .. } if !is_card_field(card))
                    && self
                        .crop_good(player, stack)
                        .is_ok_and(|good| stock.get(&good).copied().unwrap_or(0) > 0)
                    && self
                        .crop_site(player, stack)
                        .is_some_and(|site| !used_sites.contains(&site))
            })
            .collect()
    }

    pub(crate) fn crop_bonus_choices(
        &self,
        player: usize,
        operation: &crate::OperationRef,
        rule: crate::cards::CropBonusRule,
    ) -> Option<(Vec<CropStackRef>, usize)> {
        let (stacks, maximum) = match rule {
            crate::cards::CropBonusRule::Bathroom => {
                (self.bathroom_sown_stacks(player, operation), 1)
            }
            crate::cards::CropBonusRule::NewlySown => {
                (self.actual_sow_result(player, operation)?.stacks.clone(), 1)
            }
            crate::cards::CropBonusRule::OnePlantedStack => (self.harvest_sources(player), 1),
            crate::cards::CropBonusRule::PlantedByAnimalSpecies => {
                let inventory = &self.state.players[player].inventory;
                let species = [Good::Sheep, Good::Boar, Good::Cattle]
                    .into_iter()
                    .filter(|good| inventory.get(good).copied().unwrap_or(0) > 0)
                    .count();
                (self.harvest_sources(player), species.saturating_sub(1))
            }
        };
        let stacks = stacks
            .into_iter()
            .filter(|reference| self.validate_crop_source(player, *reference).is_ok())
            .collect::<Vec<_>>();
        (!stacks.is_empty() && maximum > 0).then_some((stacks, maximum))
    }

    pub(crate) fn planted_crop_bonus(
        &self,
        player: usize,
        card: CardId,
        crops: &[Crop],
        amount: u32,
    ) -> Option<(Vec<CropStackRef>, u32)> {
        let actor = &self.state.players[player];
        let mut watered = std::collections::BTreeSet::new();
        let stacks: Vec<_> = self
            .harvest_sources(player)
            .into_iter()
            .filter(|reference| {
                let (crop, count) = match *reference {
                    CropStackRef::Farm { cell, stack, .. } => {
                        let current = actor
                            .farm
                            .field_stacks(cell)
                            .iter()
                            .find(|current| current.id == stack)
                            .expect("current field source");
                        (current.crop, current.count)
                    }
                    CropStackRef::Card { card, stack, .. } => {
                        let current = actor.card_crops.stacks[&card]
                            .values()
                            .find(|current| current.id == stack)
                            .expect("current card source");
                        (current.crop, current.count)
                    }
                };
                count > 0
                    && crops.contains(&crop)
                    && (card != CardId::WateringCan
                        || self
                            .crop_site(player, *reference)
                            .is_some_and(|site| watered.insert((site, crop))))
            })
            .collect();
        (!stacks.is_empty() && amount > 0).then_some((stacks, amount))
    }

    pub(crate) fn place_crop_bonus(
        &mut self,
        player: usize,
        source: crate::rule_actions::AbilityReceiptSource,
        stacks: Vec<CropStackRef>,
        amount: u32,
    ) -> Result<crate::rounds::LifecycleResult, crate::RuleError> {
        if !source.key_matches_source()
            || source.source.user() != player
            || !self.state.card_table.rule_source_live(source.source)
        {
            return Err(crate::RuleError::InvalidDecision(
                "stale crop placement ability source".into(),
            ));
        }
        if source.card() == CardId::Bathroom {
            let [crop] = stacks.as_slice() else {
                return Err(crate::RuleError::InvalidDecision(
                    "Bathroom adds one crop to one field".into(),
                ));
            };
            let eligible = self
                .in_flight_ability_operation(&source)
                .is_some_and(|trigger| self.bathroom_sown_stacks(player, trigger).contains(crop));
            if amount != 1 || source.source.user() != player || !eligible {
                return Err(crate::RuleError::InvalidDecision(
                    "Bathroom sowing choice changed".into(),
                ));
            }
            let good = self.crop_good(player, *crop)?;
            let holding = &mut self
                .state
                .card_animal_states
                .iter_mut()
                .find(|state| state.source == source.source)
                .expect("qualified Bathroom stock")
                .holding;
            let crate::card_animals::CardAnimalHolding::StoredGoods { goods } = holding else {
                unreachable!("qualified Bathroom stock");
            };
            crate::farm_actions::pay_inventory(goods, &crate::goods(&[(good, 1)]))?;
        }
        let before = self.state.players[player].farm.clone();
        let before_card_crops = self.state.players[player].card_crops.clone();
        let mut after = before.clone();
        let mut after_card_crops = before_card_crops.clone();
        for reference in &stacks {
            self.validate_crop_source(player, *reference)?;
            match *reference {
                CropStackRef::Farm { cell, field, stack } => {
                    if !matches!(after.cell(cell), Cell::Field { id, stacks }
                        if *id == field && stacks.iter().any(|current| current.id == stack))
                    {
                        return Err(crate::RuleError::InvalidDecision("stale crop field".into()));
                    }
                    after
                        .add_to_crop_stack(stack, amount)
                        .map_err(|error| crate::RuleError::InvalidDecision(error.to_string()))?;
                }
                CropStackRef::Card {
                    card,
                    activation_event_id,
                    stack,
                } => {
                    let current = after_card_crops
                        .stacks
                        .get_mut(&card)
                        .and_then(|slots| slots.values_mut().find(|current| current.id == stack))
                        .filter(|current| {
                            current.id == stack
                                && current.source.activation_event_id() == activation_event_id
                        })
                        .ok_or_else(|| {
                            crate::RuleError::InvalidDecision("stale card crop field".into())
                        })?;
                    current.count = current.count.checked_add(amount).ok_or_else(|| {
                        crate::RuleError::InvalidDecision("crop count overflow".into())
                    })?;
                }
            }
        }
        after_card_crops
            .validate()
            .map_err(crate::RuleError::InvalidDecision)?;
        after
            .crops()
            .get(&Good::Vegetable)
            .copied()
            .unwrap_or(0)
            .checked_add(after_card_crops.vegetable_count())
            .ok_or_else(|| crate::RuleError::InvalidDecision("crop count overflow".into()))?;
        self.state.players[player].farm = after.clone();
        self.state.players[player].card_crops = after_card_crops.clone();
        Ok(crate::rounds::LifecycleResult::CropPlacement {
            source,
            stacks,
            amount,
            before: Box::new(before),
            after: Box::new(after),
            before_card_crops: Box::new(before_card_crops),
            after_card_crops: Box::new(after_card_crops),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn physical_crop_source(card: CardId, activation_event_id: u64) -> RuleSource {
        RuleSource::Physical {
            source: crate::occupation_sources::PhysicalRuleSource {
                card,
                owner: 0,
                activation_event_id,
            },
        }
    }
    use crate::goods;
    fn sow_bonus_game(cards: &[CardId]) -> crate::Game {
        let mut game = crate::Game::new(7, 0).unwrap();
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[0] = cards.to_vec();
        game.state.card_table = crate::card_table::CardTable::new(hands).unwrap();
        for &card in cards {
            let farm = crate::cards::FarmFacts {
                total_animals: if card == CardId::LiquidManure { 4 } else { 0 },
                family_members: if card == CardId::Ditch { 3 } else { 0 },
                ..Default::default()
            };
            let prepared = game
                .state
                .card_table
                .prepare_play_with_conditions(
                    0,
                    card,
                    &BTreeMap::from([(Good::Food, 100), (Good::Wood, 100), (Good::Stone, 100)]),
                    crate::cards::CostChoice::Resources,
                    crate::card_table::CardPlayConditions {
                        occupation_food_cost: Some(0),
                        farm,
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
                    farm,
                    crate::cards::CardPlayTiming::Ordinary,
                )
                .unwrap();
        }
        game
    }

    fn vineyard_planting(slot: u8) -> Planting {
        Planting {
            site: SowSite::Card {
                card: CardId::Vineyard,
                slot,
            },
            crop: Crop::Food,
        }
    }

    #[test]
    fn o_vineyard_slots_seeds_food_harvest_and_physical_boundary() {
        let game = sow_bonus_game(&[
            CardId::Academic,
            CardId::Fieldsman,
            CardId::Vineyard,
            CardId::PlanterBox,
            CardId::PotatoDibber,
        ]);
        let plan = FarmPlan::Sow {
            plantings: (0..3).map(vineyard_planting).collect(),
        };
        let (farm, cost, outcome) = game
            .plan_farm_crop_body(0, &Farm::new(), &plan, None)
            .unwrap();
        assert!(farm.fields().is_empty());
        assert_eq!(cost, goods(&[(Good::Food, 3)]));
        let mut crops = outcome.unwrap().card_crops;
        assert_eq!(crops.goods(), goods(&[(Good::Food, 9)]));
        assert_eq!(crops.planted_count(Crop::Grain), 0);
        assert_eq!(crops.planted_count(Crop::Vegetable), 0);
        let mut restored: CardCropState =
            serde_json::from_value(serde_json::to_value(&crops).unwrap()).unwrap();
        restored.validate().unwrap();
        let sources: Vec<_> = crops.stacks()[&CardId::Vineyard]
            .values()
            .map(|stack| CropStackRef::Card {
                card: CardId::Vineyard,
                activation_event_id: stack.source.activation_event_id(),
                stack: stack.id,
            })
            .collect();
        for &source in &sources {
            assert_eq!(crops.harvest(source).unwrap(), goods(&[(Good::Food, 1)]));
            assert_eq!(restored.harvest(source).unwrap(), goods(&[(Good::Food, 1)]));
        }
        assert_eq!(restored, crops);
        assert_eq!(crops.goods(), goods(&[(Good::Food, 6)]));
        for &source in &sources {
            for _ in 0..2 {
                assert_eq!(crops.harvest(source).unwrap(), goods(&[(Good::Food, 1)]));
            }
        }
        assert!(crops.goods().is_empty());
        let CropStackRef::Card {
            activation_event_id,
            ..
        } = sources[0]
        else {
            unreachable!("Vineyard has card-owned crop stacks")
        };
        let reseeded = crops
            .sow(
                physical_crop_source(CardId::Vineyard, activation_event_id),
                0,
                Crop::Food,
                0,
            )
            .unwrap();
        assert_ne!(reseeded, sources[0]);
        assert!(crops.harvest(sources[0]).is_err());
        assert_eq!(crops.goods(), goods(&[(Good::Food, 3)]));
        crops.validate().unwrap();
        for plantings in [
            vec![vineyard_planting(3)],
            vec![vineyard_planting(0), vineyard_planting(0)],
            vec![Planting {
                crop: Crop::Grain,
                ..vineyard_planting(0)
            }],
        ] {
            assert!(
                game.plan_farm_with_crops(0, &Farm::new(), &FarmPlan::Sow { plantings }, None)
                    .is_err()
            );
        }
        let cell = CellId::try_from(2).unwrap();
        let physical = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![cell],
            })
            .unwrap()
            .0;
        assert!(
            physical
                .plan(FarmPlan::Sow {
                    plantings: vec![Planting {
                        site: cell.into(),
                        crop: Crop::Food
                    }]
                })
                .is_err()
        );
        assert!(
            game.plan_farm_with_crops(1, &Farm::new(), &plan, None)
                .is_err()
        );
        assert_eq!(card_crop_field_capacity([CardId::Vineyard], None), 0);
        assert_eq!(
            card_crop_field_capacity(
                [CardId::Vineyard, CardId::Beanfield, CardId::LettucePatch],
                None
            ),
            2
        );
    }

    #[test]
    fn o_vineyard_grain_bonuses_after_and_smallholder_exclusion() {
        let game = sow_bonus_game(&[
            CardId::Vineyard,
            CardId::Fieldsman,
            CardId::LiquidManure,
            CardId::Smallholder,
            CardId::PlanterBox,
        ]);
        for count in 1..=3 {
            let plan = FarmPlan::Sow {
                plantings: (0..count).map(vineyard_planting).collect(),
            };
            let (_, _, body) = game
                .plan_farm_crop_body(0, &Farm::new(), &plan, None)
                .unwrap();
            let (_, _, forecast) = game
                .plan_farm_with_crops(0, &Farm::new(), &plan, None)
                .unwrap();
            assert_eq!(
                body.unwrap().card_crops.goods()[&Good::Food],
                4 * u32::from(count)
            );
            assert_eq!(
                forecast.unwrap().card_crops.goods()[&Good::Food],
                (4 + few_fields_bonus(count as usize)) * u32::from(count)
            );
            assert!(
                game.plan_farm_with_crops(
                    0,
                    &Farm::new(),
                    &FarmPlan::SowWithSmallholder {
                        plantings: (0..count).map(vineyard_planting).collect()
                    },
                    None
                )
                .is_err()
            );
        }
        let cell = CellId::try_from(2).unwrap();
        let farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![cell],
            })
            .unwrap()
            .0;
        let plan = FarmPlan::SowWithSmallholder {
            plantings: vec![
                vineyard_planting(0),
                Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                },
            ],
        };
        let (after, _, outcome) = game.plan_farm_with_crops(0, &farm, &plan, None).unwrap();
        assert_eq!(outcome.unwrap().card_crops.goods()[&Good::Food], 5);
        assert_eq!(after.crops()[&Good::Grain], 8);
        assert_eq!(game.empty_crop_field_count(0), 0);
    }

    #[test]
    fn o_vineyard_clapper_targets_real_food_stacks_without_sowing() {
        let mut game = sow_bonus_game(&[CardId::Vineyard, CardId::Clapper]);
        let activation = game
            .state
            .card_table
            .activation(CardId::Vineyard)
            .unwrap()
            .event_id;
        let source = game.state.players[0]
            .card_crops
            .sow(
                physical_crop_source(CardId::Vineyard, activation),
                0,
                Crop::Food,
                0,
            )
            .unwrap();
        let definition = crate::cards::card(CardId::Clapper).unwrap();
        let crate::cards::AbilityEffect::AddPlantedCropBonus { crops, amount } =
            &definition.abilities[0].effect
        else {
            panic!("Clapper places on existing stacks")
        };
        let (stacks, actual) = game
            .planted_crop_bonus(0, CardId::Clapper, crops, *amount)
            .unwrap();
        assert_eq!(stacks, vec![source]);
        assert_eq!(actual, 1);
        assert_eq!(game.crop_good(0, source).unwrap(), Good::Food);
        let inventory = game.state.players[0].inventory.clone();
        let result = game
            .place_crop_bonus(0, crop_placement_source(&game), stacks, actual)
            .unwrap();
        assert!(matches!(
            result,
            crate::LifecycleResult::CropPlacement { amount: 1, .. }
        ));
        assert_eq!(
            game.state.players[0].card_crops.goods(),
            goods(&[(Good::Food, 4)])
        );
        assert_eq!(game.state.players[0].inventory, inventory);
        assert_eq!(game.card_farm_facts(0).planted_fields, 0);
    }

    fn crop_placement_source(game: &crate::Game) -> crate::rule_actions::AbilityReceiptSource {
        let activation = game
            .state
            .card_table
            .activation(CardId::Clapper)
            .unwrap()
            .event_id;
        crate::rule_actions::AbilityReceiptSource {
            key: crate::abilities::BoundaryKey::Ability {
                instance_id: activation,
                ability_index: 0,
            },
            source: physical_crop_source(CardId::Clapper, activation),
            trigger_event_id: 999,
        }
    }

    #[test]
    fn k_clapper_positive_grain_wood_refs_and_live_source_recheck() {
        let mut game = sow_bonus_game(&[
            CardId::Forester,
            CardId::Smallholder,
            CardId::OrganicFarmer,
            CardId::Clapper,
            CardId::Copse,
            CardId::Beanfield,
        ]);
        let cells = [2, 3, 4, 7].map(|cell| CellId::try_from(cell).unwrap());
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Plow {
                cells: cells.to_vec(),
                source: crate::ploughs::PlowSource::Ordinary,
            })
            .unwrap()
            .0
            .plan(FarmPlan::Sow {
                plantings: cells[..3]
                    .iter()
                    .enumerate()
                    .map(|(index, &cell)| Planting {
                        site: cell.into(),
                        crop: if index < 2 {
                            Crop::Grain
                        } else {
                            Crop::Vegetable
                        },
                    })
                    .collect(),
            })
            .unwrap()
            .0;
        let beanfield = game.state.card_table.activation(CardId::Beanfield).unwrap();
        game.state.players[0]
            .card_crops
            .sow(
                physical_crop_source(CardId::Beanfield, beanfield.event_id),
                0,
                Crop::Vegetable,
                0,
            )
            .unwrap();
        let source = crop_placement_source(&game);
        for (forester_slots, copse_slots) in [(0, 0), (1, 0), (3, 1), (3, 2)] {
            let mut placed = game.clone();
            for (card, slots) in [
                (CardId::Forester, forester_slots),
                (CardId::Copse, copse_slots),
            ] {
                let activation = placed.state.card_table.activation(card).unwrap().event_id;
                for slot in 0..slots {
                    placed.state.players[0]
                        .card_crops
                        .sow(physical_crop_source(card, activation), slot, Crop::Wood, 0)
                        .unwrap();
                }
            }
            let (stacks, amount) = placed
                .planted_crop_bonus(0, CardId::Clapper, &[Crop::Grain, Crop::Wood], 1)
                .unwrap();
            assert_eq!(stacks.len(), 2 + usize::from(forester_slots + copse_slots));
            assert!(stacks.iter().all(|&stack| {
                matches!(placed.crop_good(0, stack), Ok(Good::Grain | Good::Wood))
            }));
            let inventory = placed.state.players[0].inventory.clone();
            let result = placed
                .place_crop_bonus(0, source.clone(), stacks.clone(), amount)
                .unwrap();
            assert!(matches!(
                result,
                crate::rounds::LifecycleResult::CropPlacement { amount: 1, .. }
            ));
            assert_eq!(placed.state.players[0].inventory, inventory);
            assert_eq!(
                placed.state.players[0].farm.crops(),
                goods(&[(Good::Grain, 8), (Good::Vegetable, 2)])
            );
            assert_eq!(placed.state.players[0].card_crops.vegetable_count(), 2);
            assert_eq!(
                placed.state.players[0]
                    .card_crops
                    .goods()
                    .get(&Good::Wood)
                    .copied()
                    .unwrap_or(0),
                4 * u32::from(forester_slots + copse_slots)
            );
            assert!(matches!(
                placed.state.players[0].farm.cell(cells[3]),
                Cell::Field { stacks, .. } if stacks.is_empty()
            ));
        }
        assert!(
            game.planted_crop_bonus(1, CardId::Clapper, &[Crop::Grain, Crop::Wood], 1)
                .is_none()
        );
        assert!(
            game.planted_crop_bonus(0, CardId::Clapper, &[Crop::Grain, Crop::Wood], 0)
                .is_none()
        );
        let (stacks, amount) = game
            .planted_crop_bonus(0, CardId::Clapper, &[Crop::Grain, Crop::Wood], 1)
            .unwrap();
        let snapshot = game.clone();
        let mut stale = source.clone();
        if let RuleSource::Physical { source } = &mut stale.source {
            source.activation_event_id += 1;
        }
        assert!(
            game.place_crop_bonus(0, stale, stacks.clone(), amount)
                .is_err()
        );
        assert_eq!(game, snapshot);
        game.state.card_table = crate::card_table::CardTable::empty_default();
        let snapshot = game.clone();
        assert!(game.place_crop_bonus(0, source, stacks, amount).is_err());
        assert_eq!(game, snapshot);
    }

    #[test]
    fn cz_five_year_plan_extra_crops_never_create_extra_wood_or_food() {
        let game = sow_bonus_game(&[CardId::Woodcutter, CardId::Copse, CardId::Vineyard]);
        let plan = FarmPlan::Sow {
            plantings: vec![
                Planting {
                    site: SowSite::Card {
                        card: CardId::Copse,
                        slot: 0,
                    },
                    crop: Crop::Wood,
                },
                Planting {
                    site: SowSite::Card {
                        card: CardId::Vineyard,
                        slot: 0,
                    },
                    crop: Crop::Food,
                },
            ],
        };
        let (_, cost, outcome) = game
            .plan_farm_crop_body(
                0,
                &Farm::new(),
                &plan,
                Some(&crate::cards::GrantedAction::SowFiveYearPlan),
            )
            .unwrap();
        assert_eq!(cost, goods(&[(Good::Wood, 1), (Good::Food, 1)]));
        assert_eq!(
            outcome.unwrap().card_crops.goods(),
            goods(&[(Good::Wood, 3), (Good::Food, 3)])
        );
    }

    #[test]
    fn k_clapper_replaced_farm_and_card_stack_refs_are_atomic() {
        let mut game = sow_bonus_game(&[CardId::Forester, CardId::Clapper]);
        let cells = [2, 3].map(|cell| CellId::try_from(cell).unwrap());
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Plow {
                cells: cells.to_vec(),
                source: crate::ploughs::PlowSource::Ordinary,
            })
            .unwrap()
            .0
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
        let activation = game
            .state
            .card_table
            .activation(CardId::Forester)
            .unwrap()
            .event_id;
        let wood = game.state.players[0]
            .card_crops
            .sow(
                physical_crop_source(CardId::Forester, activation),
                0,
                Crop::Wood,
                0,
            )
            .unwrap();
        let source = crop_placement_source(&game);
        let (stacks, amount) = game
            .planted_crop_bonus(0, CardId::Clapper, &[Crop::Grain, Crop::Wood], 1)
            .unwrap();
        for replace_card in [false, true] {
            let mut replaced = game.clone();
            if replace_card {
                for _ in 0..Crop::Wood.initial_count() {
                    replaced.state.players[0].card_crops.harvest(wood).unwrap();
                }
                replaced.state.players[0]
                    .card_crops
                    .sow(
                        physical_crop_source(CardId::Forester, activation),
                        0,
                        Crop::Wood,
                        0,
                    )
                    .unwrap();
            } else {
                let CropStackRef::Farm { stack, .. } = stacks[1] else {
                    panic!("physical stack")
                };
                for _ in 0..Crop::Grain.initial_count() {
                    replaced.state.players[0].farm.harvest_stack(stack).unwrap();
                }
                replaced.state.players[0].farm = replaced.state.players[0]
                    .farm
                    .plan(FarmPlan::Sow {
                        plantings: vec![Planting {
                            site: cells[1].into(),
                            crop: Crop::Grain,
                        }],
                    })
                    .unwrap()
                    .0;
            }
            let snapshot = replaced.clone();
            assert!(
                replaced
                    .place_crop_bonus(0, source.clone(), stacks.clone(), amount)
                    .is_err()
            );
            assert_eq!(replaced, snapshot);
            let (current, _) = replaced
                .planted_crop_bonus(0, CardId::Clapper, &[Crop::Grain, Crop::Wood], 1)
                .unwrap();
            assert_eq!(current.len(), 3);
            assert_ne!(current, stacks);
            replaced
                .place_crop_bonus(0, source.clone(), current, amount)
                .unwrap();
        }
    }

    #[test]
    fn k_clapper_crop_count_limits_preserve_atomicity_and_independent_crops() {
        let game = sow_bonus_game(&[
            CardId::Forester,
            CardId::Smallholder,
            CardId::Clapper,
            CardId::Beanfield,
        ]);
        let source = crop_placement_source(&game);
        let forester = game
            .state
            .card_table
            .activation(CardId::Forester)
            .unwrap()
            .event_id;
        for split_wood in [false, true] {
            let mut overflow = game.clone();
            overflow.state.players[0]
                .card_crops
                .sow(
                    physical_crop_source(CardId::Forester, forester),
                    0,
                    Crop::Wood,
                    u32::MAX - Crop::Wood.initial_count() - if split_wood { 3 } else { 0 },
                )
                .unwrap();
            if split_wood {
                overflow.state.players[0]
                    .card_crops
                    .sow(
                        physical_crop_source(CardId::Forester, forester),
                        1,
                        Crop::Wood,
                        0,
                    )
                    .unwrap();
            }
            let (stacks, amount) = overflow
                .planted_crop_bonus(0, CardId::Clapper, &[Crop::Grain, Crop::Wood], 1)
                .unwrap();
            let snapshot = overflow.clone();
            assert!(
                overflow
                    .place_crop_bonus(0, source.clone(), stacks, amount)
                    .is_err()
            );
            assert_eq!(overflow, snapshot);
        }
        let mut independent = game;
        let beanfield = independent
            .state
            .card_table
            .activation(CardId::Beanfield)
            .unwrap()
            .event_id;
        independent.state.players[0]
            .card_crops
            .sow(
                physical_crop_source(CardId::Beanfield, beanfield),
                0,
                Crop::Vegetable,
                u32::MAX - Crop::Vegetable.initial_count(),
            )
            .unwrap();
        independent.state.players[0]
            .card_crops
            .sow(
                physical_crop_source(CardId::Forester, forester),
                0,
                Crop::Wood,
                0,
            )
            .unwrap();
        let (stacks, amount) = independent
            .planted_crop_bonus(0, CardId::Clapper, &[Crop::Grain, Crop::Wood], 1)
            .unwrap();
        independent
            .place_crop_bonus(0, source, stacks, amount)
            .unwrap();
        assert_eq!(
            independent.state.players[0].card_crops.goods(),
            goods(&[(Good::Vegetable, u32::MAX), (Good::Wood, 4)])
        );
    }

    #[test]
    fn k_smallholder_whole_sow_opt_out_capacity_threshold_and_wood_exclusion() {
        let game = sow_bonus_game(&[
            CardId::Smallholder,
            CardId::Fieldsman,
            CardId::OrganicFarmer,
            CardId::Beanfield,
            CardId::Forester,
            CardId::PotatoDibber,
            CardId::PlanterBox,
            CardId::LiquidManure,
        ]);
        let cell = CellId::try_from(2).unwrap();
        let farm = Farm::new()
            .plan(FarmPlan::Plow {
                cells: vec![cell],
                source: crate::PlowSource::Ordinary,
            })
            .unwrap()
            .0;
        let plantings = vec![
            Planting {
                site: cell.into(),
                crop: Crop::Grain,
            },
            Planting {
                site: SowSite::Card {
                    card: CardId::Beanfield,
                    slot: 0,
                },
                crop: Crop::Vegetable,
            },
        ];
        for enabled in [false, true] {
            let plan = if enabled {
                FarmPlan::SowWithSmallholder {
                    plantings: plantings.clone(),
                }
            } else {
                FarmPlan::Sow {
                    plantings: plantings.clone(),
                }
            };
            let (_, cost, quote) = game.plan_farm_with_crops(0, &farm, &plan, None).unwrap();
            let (_, _, body) = game.plan_farm_crop_body(0, &farm, &plan, None).unwrap();
            assert_eq!(
                cost,
                BTreeMap::from([(Good::Grain, 1), (Good::Vegetable, 1)])
            );
            let extra = if enabled { 1 } else { 0 };
            let body = body.unwrap();
            let quote = quote.unwrap();
            assert_eq!(body.farm.crops()[&Good::Grain], 6 + extra);
            assert_eq!(body.card_crops.goods()[&Good::Vegetable], 4 + extra);
            assert_eq!(quote.farm.crops()[&Good::Grain], 7 + extra);
            assert_eq!(quote.card_crops.goods()[&Good::Vegetable], 5 + extra);
            let sources = game.sow_sources(0, &plan);
            assert_eq!(
                sources
                    .iter()
                    .filter(|source| source.source.card() == CardId::Smallholder)
                    .count(),
                usize::from(enabled)
            );
        }
        let larger = farm
            .plan(FarmPlan::Plow {
                cells: vec![CellId::try_from(3).unwrap()],
                source: crate::PlowSource::Ordinary,
            })
            .unwrap()
            .0;
        assert!(
            game.plan_farm_with_crops(
                0,
                &larger,
                &FarmPlan::SowWithSmallholder {
                    plantings: plantings.clone()
                },
                None
            )
            .is_err()
        );
        let wood = Planting {
            site: SowSite::Card {
                card: CardId::Forester,
                slot: 0,
            },
            crop: Crop::Wood,
        };
        assert!(
            game.plan_farm_with_crops(
                0,
                &farm,
                &FarmPlan::SowWithSmallholder {
                    plantings: vec![wood.clone()]
                },
                None
            )
            .is_err()
        );
        let mixed = FarmPlan::SowWithSmallholder {
            plantings: plantings.into_iter().chain([wood]).collect(),
        };
        let (_, _, body) = game.plan_farm_crop_body(0, &farm, &mixed, None).unwrap();
        let body = body.unwrap();
        assert_eq!(body.farm.crops()[&Good::Grain], 7);
        assert_eq!(
            body.card_crops.goods(),
            BTreeMap::from([(Good::Vegetable, 5), (Good::Wood, 4)])
        );
        let mut extra_card = sow_bonus_game(&[
            CardId::Smallholder,
            CardId::Fieldsman,
            CardId::OrganicFarmer,
            CardId::Beanfield,
            CardId::LettucePatch,
        ]);
        assert!(
            extra_card
                .plan_farm_with_crops(
                    0,
                    &farm,
                    &FarmPlan::SowWithSmallholder {
                        plantings: vec![Planting {
                            site: cell.into(),
                            crop: Crop::Grain
                        }]
                    },
                    None
                )
                .is_err()
        );
        extra_card.state.players[1].farm = farm.clone();
        let other_plans = extra_card.legal_sow_plans(1, &BTreeMap::from([(Good::Grain, 1)]), None);
        assert!(!other_plans.is_empty());
        assert!(
            other_plans
                .iter()
                .all(|plan| !matches!(plan, FarmPlan::SowWithSmallholder { .. }))
        );
        let mut unowned = game.clone();
        unowned.state.card_table = crate::card_table::CardTable::empty_default();
        let physical = FarmPlan::SowWithSmallholder {
            plantings: vec![Planting {
                site: cell.into(),
                crop: Crop::Grain,
            }],
        };
        assert!(
            unowned
                .plan_farm_crop_body(0, &farm, &physical, None)
                .is_err()
        );
        let mut wire = serde_json::to_value(&physical).unwrap();
        wire["per_field_bonus"] = serde_json::json!(true);
        assert!(serde_json::from_value::<FarmPlan>(wire).is_err());
    }

    #[test]
    fn k_forester_liquid_sow_bonuses_stack_without_changing_seed_payment() {
        let game = sow_bonus_game(&[
            CardId::Fieldsman,
            CardId::OrganicFarmer,
            CardId::Constable,
            CardId::Forester,
            CardId::Beanfield,
            CardId::PotatoDibber,
            CardId::PlanterBox,
            CardId::LiquidManure,
        ]);
        let planting = |slot| Planting {
            site: SowSite::Card {
                card: CardId::Forester,
                slot,
            },
            crop: Crop::Wood,
        };
        for count in 1..=3 {
            let plan = FarmPlan::Sow {
                plantings: (0..count).map(planting).collect(),
            };
            let (_, cost, forecast) = game
                .plan_farm_with_crops(0, &Farm::new(), &plan, None)
                .unwrap();
            let (_, _, body) = game
                .plan_farm_crop_body(0, &Farm::new(), &plan, None)
                .unwrap();
            assert_eq!(cost, BTreeMap::from([(Good::Wood, u32::from(count))]));
            assert_eq!(
                body.unwrap().card_crops.goods()[&Good::Wood],
                4 * u32::from(count)
            );
            assert_eq!(
                forecast.unwrap().card_crops.goods()[&Good::Wood],
                (4 + few_fields_bonus(count as usize)) * u32::from(count)
            );
        }
        let cell = crate::farm::CellId::new(4, 2).unwrap();
        let farm = Farm::new()
            .plan(FarmPlan::Plow {
                cells: vec![cell],
                source: crate::PlowSource::Ordinary,
            })
            .unwrap()
            .0;
        let mixed = FarmPlan::Sow {
            plantings: vec![
                planting(0),
                Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                },
                Planting {
                    site: SowSite::Card {
                        card: CardId::Beanfield,
                        slot: 0,
                    },
                    crop: Crop::Vegetable,
                },
            ],
        };
        let (_, cost, body) = game.plan_farm_crop_body(0, &farm, &mixed, None).unwrap();
        assert_eq!(
            cost,
            BTreeMap::from([(Good::Wood, 1), (Good::Grain, 1), (Good::Vegetable, 1)])
        );
        let body = body.unwrap();
        assert_eq!(body.farm.crops(), BTreeMap::from([(Good::Grain, 4)]));
        assert_eq!(
            body.card_crops.goods(),
            BTreeMap::from([(Good::Wood, 4), (Good::Vegetable, 4)])
        );
    }

    #[test]
    fn k_forester_liquid_partial_sowing_preserves_existing_stacks() {
        let mut game = sow_bonus_game(&[CardId::Forester, CardId::LiquidManure]);
        let activation = game
            .state
            .card_table
            .activation(CardId::Forester)
            .unwrap()
            .event_id;
        game.state.players[0]
            .card_crops
            .sow(
                physical_crop_source(CardId::Forester, activation),
                0,
                Crop::Wood,
                0,
            )
            .unwrap();
        let existing = game.state.players[0].card_crops.stacks()[&CardId::Forester][&0].clone();
        let plan = FarmPlan::Sow {
            plantings: vec![Planting {
                site: SowSite::Card {
                    card: CardId::Forester,
                    slot: 1,
                },
                crop: Crop::Wood,
            }],
        };
        let (_, cost, body) = game
            .plan_farm_crop_body(0, &Farm::new(), &plan, None)
            .unwrap();
        let after = body.unwrap().card_crops;
        assert_eq!(cost, BTreeMap::from([(Good::Wood, 1)]));
        assert_eq!(existing.count, 3);
        assert_eq!(after.stacks()[&CardId::Forester][&0], existing);
        assert_eq!(after.stacks()[&CardId::Forester][&1].count, 4);
        assert!(!after.stacks()[&CardId::Forester].contains_key(&2));
        assert_eq!(
            game.state.players[0].card_crops.goods(),
            BTreeMap::from([(Good::Wood, 3)])
        );
    }

    #[test]
    fn i_corn_storehouse_reduced_base_keeps_positive_bonuses_and_seed_cost() {
        for (owned, extra) in [
            (vec![], 0),
            (vec![CardId::Fieldsman], 2),
            (
                vec![CardId::Fieldsman, CardId::Academic, CardId::PlanterBox],
                4,
            ),
            (vec![CardId::LiquidManure], 1),
            (
                vec![
                    CardId::Fieldsman,
                    CardId::Academic,
                    CardId::PlanterBox,
                    CardId::LiquidManure,
                ],
                5,
            ),
        ] {
            let game = sow_bonus_game(&owned);
            let cell = Farm::new()
                .legal_field_cells()
                .into_iter()
                .find(|cell| {
                    cell.neighbors()
                        .iter()
                        .any(|&n| matches!(Farm::new().cell(n), Cell::Room))
                })
                .unwrap();
            let farm = Farm::new()
                .plan(FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells: vec![cell],
                })
                .unwrap()
                .0;
            let plan = FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                }],
            };
            let (ordinary, cost, _) = game.plan_farm_with_crops(0, &farm, &plan, None).unwrap();
            let (reduced, reduced_cost, _) = game
                .plan_farm_with_crops(
                    0,
                    &farm,
                    &plan,
                    Some(&crate::cards::GrantedAction::SowReducedGrain),
                )
                .unwrap();
            assert_eq!(cost, BTreeMap::from([(Good::Grain, 1)]));
            assert_eq!(cost, reduced_cost);
            assert_eq!(ordinary.crops()[&Good::Grain], 3 + extra);
            assert_eq!(reduced.crops()[&Good::Grain], 2 + extra);
            assert!(farm.crops().is_empty());
        }
    }

    #[test]
    fn i_wood_crops_six_field_candidates_have_one_plan_per_assignment() {
        let mut game = sow_bonus_game(&[CardId::Academic, CardId::Copse]);
        let mut farm = Farm::new();
        for _ in 0..6 {
            let cell = farm.legal_field_cells()[0];
            farm = farm
                .plan(FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells: vec![cell],
                })
                .unwrap()
                .0;
        }
        game.state.players[0].farm = farm.clone();
        let stock = BTreeMap::from([(Good::Grain, 6), (Good::Wood, 2)]);
        game.state.players[0].inventory = stock.clone();
        let started = std::time::Instant::now();
        let ordinary = farm.legal_sow_plans(&stock);
        let ordinary_time = started.elapsed();
        let started = std::time::Instant::now();
        let plans = game.legal_sow_plans(0, &stock, None);
        let copse_time = started.elapsed();
        let assignments: std::collections::BTreeSet<_> = plans
            .iter()
            .map(|plan| {
                let FarmPlan::Sow { plantings } = plan else {
                    unreachable!()
                };
                let mut assignment: Vec<_> = plantings
                    .iter()
                    .map(|planting| (planting.site, planting.crop))
                    .collect();
                assignment.sort();
                assignment
            })
            .collect();
        let started = std::time::Instant::now();
        let choices = game.farm_choices(0, "sow_and_bake");
        let choice_time = started.elapsed();
        eprintln!(
            "six-field Grain6/Wood2: ordinary={} {:?}; Copse={} {:?}; assignments={}; full farm choices={} {:?}",
            ordinary.len(),
            ordinary_time,
            plans.len(),
            copse_time,
            assignments.len(),
            choices.len(),
            choice_time
        );
        assert_eq!(ordinary.len(), 63);
        assert_eq!(assignments.len(), 255);
        assert_eq!(
            plans.len(),
            assignments.len(),
            "generated choices repeat the same site-to-crop assignment in different stack-ID orders"
        );
    }

    #[test]
    fn i_wood_crops_snapshot_slot_keys_are_canonical_in_values_and_tagged_results() {
        let mut crops = CardCropState::default();
        let source = crops
            .sow(physical_crop_source(CardId::Copse, 7), 1, Crop::Wood, 0)
            .unwrap();
        let value = serde_json::to_value(&crops).unwrap();
        assert_eq!(
            serde_json::from_value::<CardCropState>(value.clone()).unwrap(),
            crops
        );
        let result = crate::rounds::LifecycleResult::CropHarvest {
            source,
            source_player: 0,
            from: crate::GoodsSource::CropField { player: 0, source },
            before: Box::new(Farm::new()),
            after: Box::new(Farm::new()),
            before_card_crops: Box::new(crops.clone()),
            after_card_crops: Box::new(crops),
            goods: BTreeMap::from([(Good::Wood, 1)]),
        };
        assert_eq!(
            serde_json::from_value::<crate::rounds::LifecycleResult>(
                serde_json::to_value(&result).unwrap()
            )
            .unwrap(),
            result
        );
        let mut malformed = value;
        let stack = malformed["stacks"]["101078"]
            .as_object_mut()
            .unwrap()
            .remove("1")
            .unwrap();
        malformed["stacks"]["101078"]["01"] = stack;
        assert!(serde_json::from_value::<CardCropState>(malformed).is_err());
    }

    #[test]
    fn i_wood_crops_copse_slots_seeds_and_physical_field_boundary() {
        let game = sow_bonus_game(&[
            CardId::Academic,
            CardId::Copse,
            CardId::PotatoDibber,
            CardId::PlanterBox,
        ]);
        let planting = |slot, crop| Planting {
            site: SowSite::Card {
                card: CardId::Copse,
                slot,
            },
            crop,
        };
        for plantings in [
            vec![planting(2, Crop::Wood)],
            vec![planting(0, Crop::Vegetable)],
            vec![planting(0, Crop::Grain)],
            vec![planting(0, Crop::Wood), planting(0, Crop::Wood)],
        ] {
            assert!(
                game.plan_farm_with_crops(0, &Farm::new(), &FarmPlan::Sow { plantings }, None)
                    .is_err()
            );
        }
        let (_, _, outcome) = game
            .plan_farm_with_crops(
                0,
                &Farm::new(),
                &FarmPlan::Sow {
                    plantings: vec![planting(1, Crop::Wood)],
                },
                None,
            )
            .unwrap();
        let mut crops = outcome.unwrap().card_crops;
        assert_eq!(
            crops.goods(),
            BTreeMap::from([(Good::Wood, 3)]),
            "vegetable and room adjacency bonuses do not affect card wood"
        );
        assert_eq!(crops.planted_count(Crop::Vegetable), 0);
        assert_eq!(crops.planted_count(Crop::Wood), 1);
        assert!(
            crops
                .sow(physical_crop_source(CardId::Copse, 1), 1, Crop::Wood, 0)
                .is_err()
        );
        assert!(
            crops
                .sow(physical_crop_source(CardId::Copse, 1), 0, Crop::Wood, 0)
                .is_ok()
        );
        let cell = CellId::try_from(2).unwrap();
        let farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![cell],
            })
            .unwrap()
            .0;
        assert!(
            farm.plan(FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cell.into(),
                    crop: Crop::Wood
                }]
            })
            .is_err()
        );
        assert!(
            game.plan_farm_with_crops(
                1,
                &Farm::new(),
                &FarmPlan::Sow {
                    plantings: vec![planting(0, Crop::Wood)]
                },
                None,
            )
            .is_err()
        );
        let old: SowSite = serde_json::from_str(r#"{"kind":"card","card":"101018"}"#).unwrap();
        assert_eq!(
            old,
            SowSite::Card {
                card: CardId::Beanfield,
                slot: 0
            }
        );
    }

    #[test]
    fn i_wood_crops_fieldsman_counts_mixed_wood_sites_and_preserves_after_body() {
        let game = sow_bonus_game(&[CardId::Fieldsman, CardId::Copse]);
        let cell = CellId::try_from(2).unwrap();
        let farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![cell],
            })
            .unwrap()
            .0;
        for count in 1..=3 {
            let mut plantings: Vec<_> = (0..count.min(2))
                .map(|slot| Planting {
                    site: SowSite::Card {
                        card: CardId::Copse,
                        slot,
                    },
                    crop: Crop::Wood,
                })
                .collect();
            if count == 3 {
                plantings.push(Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                });
            }
            let plan = FarmPlan::Sow { plantings };
            let (_, cost, forecast) = game.plan_farm_with_crops(0, &farm, &plan, None).unwrap();
            let (_, _, body) = game.plan_farm_crop_body(0, &farm, &plan, None).unwrap();
            let stacks = count.min(2) as u32;
            assert_eq!(cost[&Good::Wood], stacks);
            assert_eq!(body.unwrap().card_crops.goods()[&Good::Wood], 3 * stacks);
            assert_eq!(
                forecast.unwrap().card_crops.goods()[&Good::Wood],
                (3 + few_fields_bonus(count as usize)) * stacks
            );
        }
    }

    #[test]
    fn i_wood_crops_planted_wood_scores_only_joinery_and_sawmill_bonuses() {
        let mut game = sow_bonus_game(&[CardId::Academic, CardId::Copse]);
        let before = game.calculate_outcome().scores[0].clone();
        game.state.players[0]
            .card_crops
            .sow(physical_crop_source(CardId::Copse, 1), 0, Crop::Wood, 0)
            .unwrap();
        game.state.players[0]
            .card_crops
            .sow(physical_crop_source(CardId::Copse, 1), 1, Crop::Wood, 0)
            .unwrap();
        let after = game.calculate_outcome().scores[0].clone();
        assert_eq!(game.card_farm_facts(0).card_vegetable_fields, 0);
        assert_eq!(
            before, after,
            "planted wood is neither vegetables nor a physical field nor personal inventory"
        );
        let farm = &game.state.players[0].farm;
        let inventory = &game.state.players[0].inventory;
        let housing = &game.state.players[0].housing;
        let owned = [CardId::Copse, CardId::Joinery, CardId::Sawmill];
        for (workshops, expected) in [(&owned[..2], 5), (&owned[..], 9)] {
            let player = crate::cards::ScorePlayerContext {
                hand_size: 0,
                family_members: game.state.players[0].workers.len() as u32,
                external_crops: game.state.players[0].card_crops.goods(),
                farm,
                inventory,
                housing,
                owned_cards: workshops,
                played_cards: &[],
                worked_people_in_round14: 0,
                goods_harvested_in_round14: 0,
                mastermind_bonus_icon_plays: 0,
            };
            let context = crate::cards::ScoreContext {
                players: &[player],
                card_animal_states: &game.state.card_animal_states,
            };
            let score = crate::cards::evaluate_end_score(
                &context,
                0,
                crate::cards::BaseScore {
                    farm: farm.score(inventory),
                    family: 6,
                    begging: 0,
                    animals: 0,
                },
            )
            .unwrap();
            assert_eq!(score.cards, expected);
        }
        assert!(inventory.get(&Good::Wood).is_none());
    }

    #[test]
    fn i_wood_crops_copse_two_real_wood_stacks_not_vegetables() {
        let copse = CardId::try_from(101078).unwrap();
        let game = sow_bonus_game(&[CardId::Academic, copse]);
        let plans = game.legal_sow_plans(0, &BTreeMap::from([(Good::Wood, 2)]), None);
        let plan = plans
            .iter()
            .find(|plan| matches!(plan, FarmPlan::Sow { plantings } if plantings.len() == 2))
            .expect("two wood sowing slots");
        let (_, cost, outcome) = game
            .plan_farm_with_crops(0, &Farm::new(), plan, None)
            .unwrap();
        assert_eq!(cost, BTreeMap::from([(Good::Wood, 2)]));
        let outcome = outcome.unwrap();
        assert_eq!(outcome.result.stacks.len(), 2);
        assert_eq!(outcome.card_crops.vegetable_count(), 0);
        let mut crops = outcome.card_crops;
        for source in outcome.result.stacks {
            assert_eq!(
                crops.harvest(source).unwrap(),
                BTreeMap::from([(Good::Wood, 1)])
            );
        }
        crops.validate().unwrap();
    }

    #[test]
    fn i_sow_bonuses_reject_empty_and_multiple_adjacent_rooms_add_once() {
        let game = sow_bonus_game(&[CardId::Fieldsman, CardId::Academic, CardId::PlanterBox]);
        let cell = CellId::try_from(2).unwrap();
        let farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![cell],
            })
            .unwrap()
            .0
            .plan(FarmPlan::Build {
                rooms: [6, 7].map(|id| CellId::try_from(id).unwrap()).to_vec(),
                stables: vec![],
            })
            .unwrap()
            .0;
        assert_eq!(
            cell.neighbors()
                .iter()
                .filter(|&&neighbor| matches!(farm.cell(neighbor), Cell::Room))
                .count(),
            2
        );
        let plan = FarmPlan::Sow {
            plantings: vec![Planting {
                site: cell.into(),
                crop: Crop::Grain,
            }],
        };
        let (after, cost, _) = game.plan_farm_with_crops(0, &farm, &plan, None).unwrap();
        assert_eq!(after.crops().get(&Good::Grain), Some(&7));
        assert_eq!(cost.get(&Good::Grain), Some(&1));
        let (body, _, _) = game.plan_farm_crop_body(0, &farm, &plan, None).unwrap();
        assert_eq!(body.crops().get(&Good::Grain), Some(&5));
        let before = game.clone();
        assert!(
            game.plan_farm_with_crops(0, &farm, &FarmPlan::Sow { plantings: vec![] }, None)
                .is_err()
        );
        assert_eq!(game, before);
    }

    #[test]
    fn i_sow_bonuses_fieldsman_counts_all_new_plantings_and_keeps_seed_cost() {
        let fieldsman = CardId::try_from(101219).unwrap();
        let game = sow_bonus_game(&[fieldsman, CardId::Academic, CardId::Beanfield]);
        let cells = [2, 3, 4].map(|n| CellId::try_from(n).unwrap());
        let farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: cells.to_vec(),
            })
            .unwrap()
            .0;
        for count in 1..=3 {
            let mut plantings = vec![Planting {
                site: SowSite::Card {
                    card: CardId::Beanfield,
                    slot: 0,
                },
                crop: Crop::Vegetable,
            }];
            plantings.extend(cells.iter().take(count - 1).map(|&cell| Planting {
                site: cell.into(),
                crop: Crop::Grain,
            }));
            let (after, cost, outcome) = game
                .plan_farm_with_crops(0, &farm, &FarmPlan::Sow { plantings }, None)
                .unwrap();
            let extra = [2, 1, 0][count - 1];
            assert_eq!(outcome.unwrap().card_crops.vegetable_count(), 2 + extra);
            assert_eq!(
                after.crops().get(&Good::Grain).copied().unwrap_or(0),
                (count as u32 - 1) * (3 + extra)
            );
            assert_eq!(cost.get(&Good::Vegetable), Some(&1));
            assert_eq!(
                cost.get(&Good::Grain).copied().unwrap_or(0),
                count as u32 - 1
            );
        }
        // Existing stacks do not enter this operation's planting count.
        let existing = farm
            .plan(FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cells[0].into(),
                    crop: Crop::Vegetable,
                }],
            })
            .unwrap()
            .0;
        let (after, _, _) = game
            .plan_farm_with_crops(
                0,
                &existing,
                &FarmPlan::Sow {
                    plantings: vec![Planting {
                        site: cells[1].into(),
                        crop: Crop::Grain,
                    }],
                },
                None,
            )
            .unwrap();
        assert_eq!(
            after.crops(),
            BTreeMap::from([(Good::Grain, 5), (Good::Vegetable, 2)])
        );
        assert!(!game.state.card_table.owned(1).unwrap().contains(&fieldsman));
        let (after, _, _) = game
            .plan_farm_with_crops(
                1,
                &farm,
                &FarmPlan::Sow {
                    plantings: vec![Planting {
                        site: cells[0].into(),
                        crop: Crop::Grain,
                    }],
                },
                None,
            )
            .unwrap();
        assert_eq!(after.crops().get(&Good::Grain), Some(&3));
    }

    #[test]
    fn i_sow_bonuses_planter_box_uses_current_orthogonal_rooms_and_stacks_with_potato() {
        let planter = CardId::try_from(101090).unwrap();
        let game = sow_bonus_game(&[
            CardId::Academic,
            CardId::Woodcutter,
            planter,
            CardId::PotatoDibber,
            CardId::Beanfield,
        ]);
        let cells = [2, 7, 8].map(|n| CellId::try_from(n).unwrap());
        let farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: cells.to_vec(),
            })
            .unwrap()
            .0;
        for crop in [Crop::Grain, Crop::Vegetable] {
            let (after, cost, _) = game
                .plan_farm_with_crops(
                    0,
                    &farm,
                    &FarmPlan::Sow {
                        plantings: cells
                            .iter()
                            .map(|&cell| Planting {
                                site: cell.into(),
                                crop,
                            })
                            .collect(),
                    },
                    None,
                )
                .unwrap();
            let expected = if crop == Crop::Grain {
                [5, 3, 3]
            } else {
                [4, 3, 3]
            };
            for (&cell, amount) in cells.iter().zip(expected) {
                let Cell::Field { stacks, .. } = after.cell(cell) else {
                    panic!("sown field")
                };
                assert_eq!(stacks[0].count, amount);
            }
            assert_eq!(cost.values().copied().sum::<u32>(), 3);
            let grown = after
                .plan(FarmPlan::Build {
                    rooms: vec![CellId::try_from(6).unwrap()],
                    stables: vec![],
                })
                .unwrap()
                .0;
            assert_eq!(
                grown.crops(),
                after.crops(),
                "new room never alters old stacks"
            );
        }
        let extended = farm
            .plan(FarmPlan::Build {
                rooms: vec![CellId::try_from(6).unwrap()],
                stables: vec![],
            })
            .unwrap()
            .0;
        let (after, _, _) = game
            .plan_farm_with_crops(
                0,
                &extended,
                &FarmPlan::Sow {
                    plantings: vec![Planting {
                        site: cells[1].into(),
                        crop: Crop::Grain,
                    }],
                },
                None,
            )
            .unwrap();
        assert_eq!(
            after.crops().get(&Good::Grain),
            Some(&5),
            "new planting uses current room"
        );
        let all_bonuses = sow_bonus_game(&[
            CardId::Fieldsman,
            CardId::Academic,
            planter,
            CardId::PotatoDibber,
        ]);
        let (after, cost, _) = all_bonuses
            .plan_farm_with_crops(
                0,
                &farm,
                &FarmPlan::Sow {
                    plantings: vec![Planting {
                        site: cells[0].into(),
                        crop: Crop::Vegetable,
                    }],
                },
                None,
            )
            .unwrap();
        assert_eq!(after.crops().get(&Good::Vegetable), Some(&6));
        assert_eq!(cost.get(&Good::Vegetable), Some(&1));
        let (_, cost, outcome) = game
            .plan_farm_with_crops(
                0,
                &farm,
                &FarmPlan::Sow {
                    plantings: vec![Planting {
                        site: SowSite::Card {
                            card: CardId::Beanfield,
                            slot: 0,
                        },
                        crop: Crop::Vegetable,
                    }],
                },
                None,
            )
            .unwrap();
        assert_eq!(
            outcome.unwrap().card_crops.vegetable_count(),
            3,
            "card site gets potato only"
        );
        assert_eq!(cost.get(&Good::Vegetable), Some(&1));
    }

    #[test]
    fn card_crop_fields_pure_sow_preserves_grain_existing_stacks_and_rejects_foreign_sites() {
        let cells = [
            CellId::try_from(2).unwrap(),
            CellId::try_from(3).unwrap(),
            CellId::try_from(4).unwrap(),
        ];
        let farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: cells.to_vec(),
            })
            .unwrap()
            .0;
        let farm = farm
            .plan(FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cells[0].into(),
                    crop: Crop::Vegetable,
                }],
            })
            .unwrap()
            .0;
        let crops = CardCropState::default();
        let active = [SowSourceRef {
            source: physical_crop_source(CardId::Beanfield, 9),
        }];
        let outcome = plan_sow(
            &farm,
            &crops,
            &active,
            &[
                Planting {
                    site: cells[1].into(),
                    crop: Crop::Grain,
                },
                Planting {
                    site: cells[2].into(),
                    crop: Crop::Vegetable,
                },
                Planting {
                    site: SowSite::Card {
                        card: CardId::Beanfield,
                        slot: 0,
                    },
                    crop: Crop::Vegetable,
                },
            ],
            SowBonuses {
                extra_vegetables: 1,
                ..SowBonuses::default()
            },
        )
        .unwrap();
        assert_eq!(
            outcome.farm.crops(),
            BTreeMap::from([(Good::Grain, 3), (Good::Vegetable, 5)])
        );
        assert_eq!(outcome.card_crops.vegetable_count(), 3);
        assert_eq!(
            outcome.cost,
            BTreeMap::from([(Good::Grain, 1), (Good::Vegetable, 2)])
        );
        assert!(
            plan_sow(
                &farm,
                &crops,
                &active,
                &[Planting {
                    site: SowSite::Card {
                        card: CardId::LettucePatch,
                        slot: 0
                    },
                    crop: Crop::Vegetable
                }],
                SowBonuses {
                    extra_vegetables: 1,
                    ..SowBonuses::default()
                }
            )
            .is_err()
        );
        assert!(
            plan_sow(
                &outcome.farm,
                &outcome.card_crops,
                &active,
                &[Planting {
                    site: SowSite::Card {
                        card: CardId::Beanfield,
                        slot: 0
                    },
                    crop: Crop::Vegetable
                }],
                SowBonuses {
                    extra_vegetables: 1,
                    ..SowBonuses::default()
                }
            )
            .is_err()
        );
        assert_eq!(crops.vegetable_count(), 0);
    }

    #[test]
    fn fl_farm_cart_merges_a_paid_seed_into_one_sow_before_and_bonus_uses_only_new_stacks() {
        use crate::e_crop_tests::drive;
        use crate::{Command, EffectOption};
        let mut game = sow_bonus_game(&[CardId::FarmCart, CardId::Fieldsman, CardId::LiquidManure]);
        let cells = [2, 3].map(|i| CellId::try_from(i).unwrap());
        let [existing, empty] = cells;
        let planted = |cell: CellId, crop| Planting {
            site: cell.into(),
            crop,
        };
        let sow = |plantings: Vec<Planting>| FarmPlan::Sow { plantings };
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: cells.to_vec(),
            })
            .unwrap()
            .0
            .plan(sow(vec![planted(existing, Crop::Grain)]))
            .unwrap()
            .0;
        game.state.players[0].inventory = goods(&[(Good::Vegetable, 1), (Good::Grain, 1)]);
        crate::set_current_round_space_for_test(&mut game, "sow_and_bake");
        game.apply(
            "farm-cart-place",
            Command::Place {
                player: 0,
                worker: 0,
                space: "sow_and_bake".into(),
            },
        )
        .unwrap();
        drive(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == crate::Stage::ActionChoice)
        });
        let normal = sow(vec![planted(empty, Crop::Grain)]);
        let choice = game
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command,Command::ChooseFarm{plan,..} if plan==&normal))
            .unwrap();
        game.apply("farm-cart-sow", choice).unwrap();
        let extra = planted(existing, Crop::Vegetable);
        let offered = |game: &crate::Game| {
            game.legal_actions().into_iter().find(|command|matches!(command,Command::ChooseEffectOption{option:EffectOption::MixSownField{planting},..} if planting==&extra))
        };
        drive(&mut game, |game| offered(game).is_some());
        assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 1);
        let command = offered(&game).unwrap();
        game.apply("farm-cart-choose", command).unwrap();
        drive(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        let actor = &game.state.players[0];
        assert!(
            !actor.inventory.contains_key(&Good::Vegetable)
                && !actor.inventory.contains_key(&Good::Grain)
        );
        assert_eq!(
            actor
                .farm
                .field_stacks(existing)
                .iter()
                .map(|s| (s.crop, s.count))
                .collect::<Vec<_>>(),
            [(Crop::Grain, 3), (Crop::Vegetable, 4)]
        );
        assert_eq!(actor.farm.field_stacks(empty)[0].count, 5);
        let events = game
            .state
            .trace
            .iter()
            .filter(|e| {
                e.stage == crate::Stage::FarmBody
                    && e.operation
                        .as_ref()
                        .is_some_and(|op| op.target == "crop-sow")
            })
            .collect::<Vec<_>>();
        assert_eq!(events.len(), 1);
        let fact = events[0].farm.as_ref().unwrap();
        assert!(
            fact.sow_sources
                .iter()
                .any(|s| s.source.card() == CardId::FarmCart)
        );
        assert_eq!(
            fact.result
                .as_ref()
                .unwrap()
                .sow
                .as_ref()
                .unwrap()
                .stacks
                .len(),
            2
        );
        let mut farm = actor.farm.clone();
        assert_eq!(farm.crop_field_equivalent_count(), 2);
        assert_eq!(game.card_farm_facts(0).planted_fields, 2);
        assert_eq!(game.card_farm_facts(0).mixed_crop_fields, 1);
        assert_eq!(
            farm.harvest_fields(),
            goods(&[(Good::Grain, 2), (Good::Vegetable, 1)])
        );
    }

    #[test]
    fn fl_farm_cart_keeps_a_mixed_card_field_and_both_harvest_receipts_at_one_address() {
        let card = CardId::CashCrop;
        let mut game = sow_bonus_game(&[CardId::Academic, CardId::FarmCart, card, CardId::Scythe]);
        let site = SowSite::Card { card, slot: 0 };
        let plan = |crop| FarmPlan::Sow {
            plantings: vec![Planting { site, crop }],
        };
        for crop in [Crop::Vegetable, Crop::Grain] {
            let (_, cost, sown) = game
                .plan_farm_crop_body(0, &Farm::new(), &plan(crop), None)
                .unwrap();
            assert_eq!(cost, goods(&[(crop.good(), 1)]));
            let sown = sown.unwrap();
            assert_eq!(sown.result.stacks.len(), 1);
            game.state.players[0].card_crops = sown.card_crops;
        }
        assert_eq!(game.empty_crop_field_count(0), 0);
        assert_eq!(game.card_farm_facts(0).mixed_crop_fields, 1);
        let refs = game.harvest_sources(0);
        assert_eq!(refs.len(), 2);
        for &stack in &refs {
            assert_eq!(game.crop_site(0, stack), Some(site));
        }
        let (_, _, resown) = game
            .plan_farm_crop_body(0, &Farm::new(), &plan(Crop::Grain), None)
            .unwrap();
        assert_eq!(resown.unwrap().result.stacks, [refs[1]]);
        for _ in 0..2 {
            game.state.players[0].card_crops.harvest(refs[0]).unwrap();
        }
        assert_eq!(game.harvest_sources(0), [refs[1]]);
        assert_eq!(game.crop_site(0, refs[1]), Some(site));
        assert_eq!(game.companion_crop(0, site), Some(Crop::Vegetable));
        let restored: CardCropState = serde_json::from_str(
            &serde_json::to_string(&game.state.players[0].card_crops).unwrap(),
        )
        .unwrap();
        restored.validate().unwrap();
        assert_eq!(restored, game.state.players[0].card_crops);
    }

    #[test]
    fn fl_endive_field_sows_only_in_harvest_rounds_and_keeps_its_crop_between_them() {
        let card = CardId::EndiveField;
        let mut game = sow_bonus_game(&[CardId::Academic, CardId::Tutor, card]);
        let stock = crate::goods(&[(Good::Vegetable, 1)]);
        assert!(
            matches!(&crate::cards::on_play(card,3).unwrap()[..], [crate::cards::Effect::Receive {goods,..}] if *goods == stock)
        );
        let site = SowSite::Card { card, slot: 0 };
        let plan = FarmPlan::Sow {
            plantings: vec![Planting {
                site,
                crop: Crop::Vegetable,
            }],
        };
        for (round, can_sow) in [(3, false), (4, true), (5, false)] {
            game.state.round = round;
            assert_eq!(game.empty_crop_field_count(0), 1);
            assert_eq!(game.has_legal_sow_plan(0, &stock, None), can_sow);
            assert_eq!(
                game.legal_sow_plans(0, &stock, None).contains(&plan),
                can_sow
            );
            assert_eq!(
                game.plan_farm_with_crops(0, &Farm::new(), &plan, None)
                    .is_ok(),
                can_sow
            );
        }
        game.state.round = 4;
        let (_, cost, result) = game
            .plan_farm_crop_body(0, &Farm::new(), &plan, None)
            .unwrap();
        assert_eq!(cost, stock);
        game.state.players[0].card_crops = result.unwrap().card_crops;
        game.state.round = 5;
        let harvest = game.harvest_sources(0);
        assert_eq!(harvest.len(), 1);
        assert_eq!(
            game.state.players[0]
                .card_crops
                .harvest(harvest[0])
                .unwrap(),
            stock
        );
        assert_eq!(game.state.players[0].farm.scoring_field_count(), 0);
    }

    #[test]
    fn fr_witches_dance_ground_opens_ditch_sites_on_new_and_former_boundary_edges() {
        let farm = Farm::new();
        let original = CellId::new(4, 0).unwrap();
        let added = [CellId::at(5, 0).unwrap(), CellId::at(6, 0).unwrap()];
        let expanded = farm
            .change_farm_land(crate::farm::FarmLandChange::Extend { cells: added })
            .unwrap();
        let fields = expanded
            .plan(FarmPlan::Plow {
                cells: vec![original, added[0], added[1]],
                source: crate::PlowSource::Ordinary,
            })
            .unwrap()
            .0;
        let ditch = card_cultivation(CardId::Ditch).unwrap();
        let sites: Vec<_> = ditch.available_slots(&fields).collect();
        assert_eq!(
            sites,
            [u8::from(original.edges()[1]), u8::from(added[0].edges()[1])]
        );
        assert!(sites.iter().all(|&slot| !ditch.has_site(&farm, slot)));
    }

    #[test]
    fn nl_ditch_sows_and_harvests_each_shared_field_edge_without_extra_field_score() {
        use crate::{Command, Phase};
        let mut game = sow_bonus_game(&[CardId::Ditch]);
        let [a, b, c] = [(2, 0), (3, 0), (3, 1)].map(|(x, y)| CellId::new(x, y).unwrap());
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![a, b, c],
            })
            .unwrap()
            .0;
        game.state.players[0].inventory = goods(&[(Good::Vegetable, 2)]);
        let expected = [b.edges()[2], a.edges()[1]].map(|edge| SowSite::Card {
            card: CardId::Ditch,
            slot: edge.into(),
        });
        let before = game.calculate_outcome().scores[0].farm.clone();
        let sow = |sites: &[SowSite], crop| Command::ChooseFarm {
            player: 0,
            plan: FarmPlan::Sow {
                plantings: sites.iter().map(|&site| Planting { site, crop }).collect(),
            },
            room_costs: vec![],
            renovation_cost: None,
            wood_substitution: None,
            wood_carver: None,
            decline_hedge_keeper: false,
            construction_payment: None,
        };
        crate::set_current_round_space_for_test(&mut game, "sow_and_bake");
        game.apply(
            "ditch-place",
            Command::Place {
                player: 0,
                worker: 0,
                space: "sow_and_bake".into(),
            },
        )
        .unwrap();
        crate::e_crop_tests::drive(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == crate::Stage::ActionChoice)
        });
        let outside = SowSite::Card {
            card: CardId::Ditch,
            slot: a.edges()[0].into(),
        };
        assert!(
            game.apply("ditch-outside-edge", sow(&[outside], Crop::Vegetable))
                .is_err()
        );
        assert!(
            game.apply("ditch-grain", sow(&expected, Crop::Grain))
                .is_err()
        );
        let choice = sow(&expected, Crop::Vegetable);
        assert!(game.legal_actions().contains(&choice));
        game.apply("ditch-vegetables", choice).unwrap();
        crate::e_crop_tests::drive(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].card_crops.vegetable_count(), 4);
        assert_eq!(game.state.players[0].inventory.get(&Good::Vegetable), None);
        assert_eq!(game.harvest_sources(0).len(), 2);
        assert_eq!(game.planted_card_field_count(0, Crop::Vegetable), 0);
        let after = &game.calculate_outcome().scores[0].farm;
        assert_eq!(
            (after.fields, after.unused_cells),
            (before.fields, before.unused_cells)
        );

        game.state.round = 4;
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        crate::e_crop_tests::drive(&mut game, |game| {
            game.state.players[0].inventory.get(&Good::Vegetable) == Some(&2)
        });
        assert_eq!(game.state.players[0].card_crops.vegetable_count(), 2);
        assert_eq!(game.harvest_sources(0).len(), 2);
    }

    #[test]
    fn card_crop_fields_deplete_resow_and_preserve_stack_history() {
        let mut crops = CardCropState::default();
        let first = crops
            .sow(
                physical_crop_source(CardId::Beanfield, 7),
                0,
                Crop::Vegetable,
                1,
            )
            .unwrap();
        assert_eq!(crops.vegetable_count(), 3);
        for _ in 0..3 {
            assert_eq!(
                crops.harvest(first).unwrap().get(&Good::Vegetable),
                Some(&1)
            );
        }
        assert_eq!(crops.vegetable_count(), 0);
        let second = crops
            .sow(
                physical_crop_source(CardId::Beanfield, 7),
                0,
                Crop::Vegetable,
                0,
            )
            .unwrap();
        assert_ne!(first, second);
        let before = crops.clone();
        assert!(crops.harvest(first).is_err());
        assert_eq!(crops, before);
        crops.validate().unwrap();
    }
    #[test]
    fn card_crop_fields_stale_activation_and_occupied_sow_are_atomic() {
        let mut crops = CardCropState::default();
        let first = crops
            .sow(
                physical_crop_source(CardId::LettucePatch, 9),
                0,
                Crop::Vegetable,
                0,
            )
            .unwrap();
        let before = crops.clone();
        assert!(
            crops
                .sow(
                    physical_crop_source(CardId::LettucePatch, 9),
                    0,
                    Crop::Vegetable,
                    0
                )
                .is_err()
        );
        let CropStackRef::Card { card, stack, .. } = first else {
            unreachable!()
        };
        assert!(
            crops
                .harvest(CropStackRef::Card {
                    card,
                    stack,
                    activation_event_id: 8
                })
                .is_err()
        );
        assert_eq!(crops, before);
        crops.remove(CardId::LettucePatch);
        assert!(crops.harvest(first).is_err());
        let second = crops
            .sow(
                physical_crop_source(CardId::LettucePatch, 10),
                0,
                Crop::Vegetable,
                0,
            )
            .unwrap();
        assert_ne!(first, second);
        let loaded: CardCropState =
            serde_json::from_str(&serde_json::to_string(&crops).unwrap()).unwrap();
        loaded.validate().unwrap();
        assert_eq!(loaded, crops);
    }
}
