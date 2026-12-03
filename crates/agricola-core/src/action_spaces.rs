//! Card permissions and additional spaces share the ordinary placement boundary.
use crate::{
    Good, Inventory, LifecycleResult, Stage,
    cards::CardId,
    occupation_sources::{PhysicalRuleSource, RuleSource},
};
use serde::{Deserialize, Serialize};

pub const ARCHWAY_SPACE: &str = "archway";
pub const CHAPEL_SPACE: &str = "chapel";
pub const COMIC_SHOP_SPACE: &str = "comic_shop";

pub const CLAY_DIGGER_SPACE: &str = "clay_digger";
pub const MASTER_FORESTER_SPACE: &str = "master_forester";
pub const CLAY_DEPOSIT_SPACE: &str = "clay_deposit";
pub const TINKERER_SPACE: &str = "tinkerer";
pub const BOBBIN_TABLE_SPACE: &str = "bobbin_table";
pub const EDUCATIONAL_BUILDING_SPACE: &str = "educational_building";
pub const TAVERN_SPACE: &str = "tavern";
pub const NIGHT_WATCH_SPACE: &str = "night_watch";
pub const SPIELEFEST_SPACE: &str = "spielefest";
pub const COFFEE_HOUSE_SPACE: &str = "coffee_house";
pub const PRIVATE_SCHOOL_SPACE: &str = "private_school";
pub const PILGRIMAGE_SITE_SPACE: &str = "pilgrimage_site";

pub(crate) const SHEPHERD_FLOCK_SPACE: &str = "shepherd_with_flock";

pub(crate) const HOMO_LUDENS_ACTIONS: [AdditionalActionSpaceRule; 6] = [
    homo_ludens_accumulation("homo_ludens_wood_1", "Wood accumulation", Good::Wood, 1),
    homo_ludens_accumulation("homo_ludens_wood_2", "Wood accumulation", Good::Wood, 2),
    homo_ludens_accumulation("homo_ludens_clay_2", "Clay accumulation", Good::Clay, 2),
    homo_ludens_accumulation("traveling_players", "Traveling players", Good::Food, 1),
    AdditionalActionSpaceRule {
        id: "homo_ludens_market",
        name: "Resource market",
        reward: AdditionalActionSpaceReward::ReceiveBundle {
            goods: &[(Good::Reed, 1), (Good::Stone, 1), (Good::Food, 1)],
        },
        other_player_food_fee: 0,
    },
    AdditionalActionSpaceRule {
        id: "homo_ludens_occupation",
        name: "Occupation",
        reward: AdditionalActionSpaceReward::PlayOccupationWithStandardFee,
        other_player_food_fee: 0,
    },
];

fn well_visit_rule(card: CardId) -> Option<AdditionalActionSpaceRule> {
    let id = match card {
        CardId::Well => "visit_well",
        CardId::VillageWell => "visit_village_well",
        CardId::BackyardWell => "visit_backyard_well",
        CardId::PulleyWell => "visit_pulley_well",
        _ => return None,
    };
    Some(AdditionalActionSpaceRule {
        id,
        name: "Well",
        reward: AdditionalActionSpaceReward::RepeatWell,
        other_player_food_fee: 0,
    })
}

const fn homo_ludens_accumulation(
    id: &'static str,
    name: &'static str,
    good: Good,
    amount: u32,
) -> AdditionalActionSpaceRule {
    AdditionalActionSpaceRule {
        id,
        name,
        reward: AdditionalActionSpaceReward::Accumulate {
            good,
            amount,
            initial_amount: 0,
        },
        other_player_food_fee: 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AdditionalActionSpaceRule {
    pub id: &'static str,
    pub name: &'static str,
    pub reward: AdditionalActionSpaceReward,
    pub other_player_food_fee: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AdditionalActionSpaceReward {
    OccupiedAccessUntilHarvest,
    RepeatWell,
    ScheduleAlternatingMaterials,
    DuplicateAnimalsUpToUnusedFarm {
        animal: Good,
    },
    PlayOccupationWithStandardFee,
    ReceiveBundle {
        goods: &'static [(Good, u32)],
    },
    PlayOccupation {
        occupation_food_cost: u32,
    },
    ReturnBegging,
    ComicShop,
    ReceiveForUserAndOwner {
        good: Good,
        amount: u32,
    },
    BonusPoints {
        points: u32,
    },
    PayForGoodsAndPoints {
        payment: (Good, u32),
        reward: &'static [(Good, u32)],
        points: u32,
    },
    Accumulate {
        good: Good,
        amount: u32,
        initial_amount: u32,
    },
    AccumulateWithSupplyFee {
        good: Good,
        amount: u32,
        food_fee: u32,
    },
    Receive {
        good: Good,
        amount: u32,
        owner_bonus_points: Option<u32>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CardActionSpaceChoice {
    ExchangeNightWatchGrain { amount: u32 },
    ReturnBegging { amount: u8 },
    Goods,
    BonusPoints,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardActionSpaceBonus {
    pub source: CardActionSpaceRef,
    pub points: u32,
}

/// A completed visit retains the real card source and visiting person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardActionSpaceVisit {
    pub source: CardActionSpaceRef,
    pub visitor: crate::WorkerIdentity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ComicShopPass {
    pub(crate) source: CardActionSpaceRef,
    pub(crate) user: usize,
    pub(crate) action_event_id: u64,
    pub(crate) visit_round: u8,
}
impl ComicShopPass {
    pub(crate) fn active(self, round: u8) -> bool {
        round > self.visit_round && round <= self.visit_round.saturating_add(2)
    }
}

/// Successful bodies are the single source of earned action-space points.
pub(crate) fn earned_card_action_space_points(trace: &[crate::TraceEntry], player: usize) -> i32 {
    let mut completed = std::collections::BTreeSet::new();
    trace
        .iter()
        .filter_map(|event| {
            if event.actor != player || event.stage != crate::Stage::ActionUseBody {
                return None;
            }
            let bonus = event.action_use.as_ref()?.card_space_bonus?;
            let operation = event.operation.as_ref()?;
            completed
                .insert(operation.event_id)
                .then_some(bonus.points as i32)
        })
        .sum()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardActionSpaceRef {
    pub card: CardId,
    pub owner: usize,
    pub activation_event_id: u64,
}

impl CardActionSpaceRef {
    pub(crate) fn physical_rule_source(self) -> RuleSource {
        RuleSource::Physical {
            source: PhysicalRuleSource {
                card: self.card,
                owner: self.owner,
                activation_event_id: self.activation_event_id,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ActionSpaceSource {
    Board,
    Card { source: CardActionSpaceRef },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionSpaceFee {
    pub space: String,
    pub source: CardActionSpaceRef,
    pub goods: Inventory,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub to_general_supply: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GrandPensionaryMarks {
    pub(crate) owner: usize,
    pub(crate) spaces: [String; 3],
}

impl crate::Game {
    fn grand_pensionary_reserved(&self, marks: &GrandPensionaryMarks, space: &str) -> bool {
        if !marks.spaces.iter().any(|marked| marked == space) {
            return false;
        }
        let mut used = [false; 3];
        for entry in self
            .state
            .trace
            .iter()
            .skip(self.state.round_context.work_trace_start)
        {
            if entry.actor == marks.owner
                || !matches!(entry.stage, Stage::WorkerPlaceBody | Stage::WorkerMoveBody)
            {
                continue;
            }
            if let Some(index) = marks
                .spaces
                .iter()
                .position(|marked| marked == &entry.space)
            {
                if entry.space == space {
                    return false;
                }
                used[index] = true;
            }
        }
        used.into_iter().filter(|used| *used).count() >= 2
    }

    pub(crate) fn validate_board_action_access(
        &self,
        player: usize,
        space: &str,
    ) -> Result<(), crate::RuleError> {
        if self
            .state
            .round_context
            .grand_pensionary_marks
            .iter()
            .any(|marks| marks.owner != player && self.grand_pensionary_reserved(marks, space))
        {
            return Err(crate::RuleError::InvalidDecision(
                "the remaining marked action space is reserved for Grand Pensionary".into(),
            ));
        }
        let hunt = CardId::WildBoarHunt;
        if space == "wild_boar"
            && self.state.card_table.effect_is_active(hunt)
            && self
                .state
                .card_table
                .physical_rule_source(player, hunt)
                .is_none()
            && self.has_placed_person_this_round(player)
        {
            return Err(crate::RuleError::NoLegalAction(space.into()));
        }
        Ok(())
    }

    pub(crate) fn create_card_action_space(
        &mut self,
        owner: usize,
        card: CardId,
        activation_event_id: u64,
    ) -> Result<(), crate::RuleError> {
        if card == CardId::HomoLudens {
            return Ok(());
        }
        if card == CardId::JeannekePis || crate::cards::is_well_improvement(card) {
            self.create_jeanneke_well_spaces(owner)?;
        }
        let definition = crate::cards::card(card)
            .map_err(|error| crate::RuleError::InvalidDecision(format!("card: {error}")))?;
        for modifier in definition.modifiers {
            let crate::cards::Modifier::AdditionalActionSpace { rule } = modifier else {
                continue;
            };
            self.add_card_action_space(
                CardActionSpaceRef {
                    card,
                    owner,
                    activation_event_id,
                },
                rule,
            )?;
        }
        Ok(())
    }

    fn add_card_action_space(
        &mut self,
        source: CardActionSpaceRef,
        rule: AdditionalActionSpaceRule,
    ) -> Result<(), crate::RuleError> {
        self.validate_owned_action_source(source)?;
        if let Some(existing) = self.state.spaces.iter().find(|space| space.id == rule.id) {
            if existing.source != (ActionSpaceSource::Card { source }) {
                return Err(crate::RuleError::InvalidDecision(
                    "additional space already has another source".into(),
                ));
            }
            return Ok(());
        }
        let (accumulation, refill, immediate) = match rule.reward {
            AdditionalActionSpaceReward::OccupiedAccessUntilHarvest
            | AdditionalActionSpaceReward::RepeatWell
            | AdditionalActionSpaceReward::ScheduleAlternatingMaterials
            | AdditionalActionSpaceReward::ReturnBegging
            | AdditionalActionSpaceReward::DuplicateAnimalsUpToUnusedFarm { .. }
            | AdditionalActionSpaceReward::PlayOccupationWithStandardFee
            | AdditionalActionSpaceReward::PlayOccupation { .. }
            | AdditionalActionSpaceReward::ComicShop
            | AdditionalActionSpaceReward::BonusPoints { .. } => {
                (Inventory::new(), Inventory::new(), Inventory::new())
            }
            AdditionalActionSpaceReward::Accumulate {
                good,
                amount,
                initial_amount,
            } => (
                if initial_amount == 0 {
                    Inventory::new()
                } else {
                    crate::goods(&[(good, initial_amount)])
                },
                crate::goods(&[(good, amount)]),
                Inventory::new(),
            ),
            AdditionalActionSpaceReward::AccumulateWithSupplyFee { good, amount, .. } => (
                Inventory::new(),
                crate::goods(&[(good, amount)]),
                Inventory::new(),
            ),
            AdditionalActionSpaceReward::Receive { good, amount, .. }
            | AdditionalActionSpaceReward::ReceiveForUserAndOwner { good, amount } => (
                Inventory::new(),
                Inventory::new(),
                crate::goods(&[(good, amount)]),
            ),
            AdditionalActionSpaceReward::ReceiveBundle { goods }
            | AdditionalActionSpaceReward::PayForGoodsAndPoints { reward: goods, .. } => {
                (Inventory::new(), Inventory::new(), crate::goods(goods))
            }
        };
        self.state.spaces.push(crate::ActionSpace {
            id: rule.id.into(),
            name: rule.name.into(),
            accumulation,
            refill,
            immediate,
            source: ActionSpaceSource::Card { source },
            implementation: crate::ImplementationStatus::Supported,
        });
        Ok(())
    }

    fn create_jeanneke_well_spaces(&mut self, owner: usize) -> Result<(), crate::RuleError> {
        let table = &self.state.card_table;
        if table.rule_source(owner, CardId::JeannekePis).is_none() {
            return Ok(());
        }
        let wells: Vec<_> = table
            .active_owned(owner)
            .map_err(crate::card_actions::card_error)?
            .into_iter()
            .filter_map(|card| {
                let rule = well_visit_rule(card)?;
                let source = table.rule_source(owner, card)?.physical();
                Some((
                    CardActionSpaceRef {
                        card,
                        owner,
                        activation_event_id: source.activation_event_id,
                    },
                    rule,
                ))
            })
            .collect();
        for (source, rule) in wells {
            if let Some(space) = self
                .state
                .spaces
                .iter_mut()
                .find(|space| space.id == rule.id)
            {
                space.source = ActionSpaceSource::Card { source };
            } else {
                self.add_card_action_space(source, rule)?;
            }
        }
        Ok(())
    }

    fn jeanneke_well_active(&self, source: CardActionSpaceRef) -> bool {
        self.validate_owned_action_source(source).is_ok()
            && self
                .state
                .card_table
                .rule_source(source.owner, CardId::JeannekePis)
                .is_some()
    }

    pub(crate) fn repeat_well_on_visit(
        &mut self,
        pending: &crate::Pending,
    ) -> Result<(), crate::RuleError> {
        let Some(source) = pending
            .action_use
            .card_space_visit
            .map(|visit| visit.source)
        else {
            return Ok(());
        };
        if !well_visit_rule(source.card).is_some_and(|rule| rule.id == pending.space) {
            return Ok(());
        }
        self.action_space_fee(pending.player, &pending.space)?;
        let created_round = self.state.round;
        let receipts = if source.card == CardId::BackyardWell {
            crate::cards::backyard_well_receipts(created_round)
        } else {
            crate::cards::on_play_with_facts(
                source.card,
                created_round,
                crate::cards::OnPlayFacts {
                    farm: self.card_farm_facts(pending.player),
                    ..Default::default()
                },
            )
            .map_err(crate::card_actions::card_error)?
            .into_iter()
            .filter_map(|effect| match effect {
                crate::cards::Effect::ScheduleReceive {
                    round,
                    goods,
                    resolution,
                    ..
                } => Some(crate::cards::ScheduledReceipt {
                    round,
                    goods,
                    resolution,
                }),
                _ => None,
            })
            .collect()
        };
        self.state
            .card_table
            .create_reservations(crate::card_table::ReservationBatch {
                owner: pending.player,
                source: source.card,
                source_activation_event_id: source.activation_event_id,
                cause_event_id: pending.action_event_id,
                created_round,
                receipts,
                repeat: crate::cards::ScheduleRepeat::PerTrigger,
            })
            .map_err(crate::card_actions::card_error)?;
        Ok(())
    }

    pub(crate) fn homo_ludens_source(&self) -> Option<CardActionSpaceRef> {
        let card = CardId::HomoLudens;
        let activation = self.state.card_table.activation(card)?;
        if !self.state.card_table.effect_is_active(card) {
            return None;
        }
        let history = self
            .state
            .card_table
            .successful_plays()
            .find(|play| play.card == card && play.event_id == activation.event_id)?;
        Some(CardActionSpaceRef {
            card,
            owner: history.owner,
            activation_event_id: activation.event_id,
        })
    }

    pub(crate) fn draw_homo_ludens_space(
        &mut self,
        source: CardActionSpaceRef,
    ) -> Result<String, crate::RuleError> {
        if self.homo_ludens_source() != Some(source)
            || self
                .state
                .spaces
                .iter()
                .any(|space| space.source == (ActionSpaceSource::Card { source }))
        {
            return Err(crate::RuleError::InvalidDecision(
                "stale alternate action-space draw".into(),
            ));
        }
        let draw = self
            .state
            .card_random
            .draw_indices(HOMO_LUDENS_ACTIONS.len() as u32, 1)?[0] as usize;
        let rule = HOMO_LUDENS_ACTIONS[draw];
        self.add_card_action_space(source, rule)?;
        self.undo = None;
        Ok(rule.id.into())
    }

    pub(crate) fn expire_homo_ludens_space(&mut self) {
        self.state.spaces.retain(|space| {
            !matches!(space.source, ActionSpaceSource::Card { source } if source.card == CardId::HomoLudens)
        });
    }

    pub(crate) fn validate_owned_action_source(
        &self,
        source: CardActionSpaceRef,
    ) -> Result<(), crate::RuleError> {
        let owned = self
            .state
            .card_table
            .active_owned(source.owner)
            .map_err(|error| crate::RuleError::InvalidDecision(format!("card: {error}")))?;
        if !owned.contains(&source.card)
            || !self
                .state
                .card_table
                .activation(source.card)
                .is_some_and(|activation| activation.event_id == source.activation_event_id)
        {
            return Err(crate::RuleError::InvalidDecision(
                "inactive action-space permission source".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn additional_space_owner_rule_source(
        &self,
        player: usize,
        space_id: &str,
    ) -> Option<RuleSource> {
        let space = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == space_id)?;
        let ActionSpaceSource::Card { source } = space.source else {
            return None;
        };
        self.validate_owned_action_source(source).ok()?;
        let rule = self.state.card_table.rule_source(player, source.card)?;
        (rule.physical()
            == PhysicalRuleSource {
                card: source.card,
                owner: source.owner,
                activation_event_id: source.activation_event_id,
            }
            && self.state.card_table.rule_source_live(rule))
        .then_some(rule)
    }
    pub(crate) fn additional_space_occupation_fee(&self, space_id: &str) -> Option<u32> {
        let space = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == space_id)?;
        let ActionSpaceSource::Card { source } = space.source else {
            return None;
        };
        self.validate_owned_action_source(source).ok()?;
        crate::cards::card(source.card)
            .ok()?
            .modifiers
            .into_iter()
            .find_map(|modifier| match modifier {
                crate::cards::Modifier::AdditionalActionSpace { rule } if rule.id == space_id => {
                    match rule.reward {
                        AdditionalActionSpaceReward::PlayOccupation {
                            occupation_food_cost,
                        } => Some(occupation_food_cost),
                        AdditionalActionSpaceReward::PlayOccupationWithStandardFee => {
                            let occupations =
                                self.state.card_table.occupation_count(source.owner).ok()?;
                            Some(if occupations < 2 { 1 } else { 2 })
                        }
                        _ => None,
                    }
                }
                _ => None,
            })
    }
    pub(crate) fn validate_additional_space_owner_rule(
        &self,
        pending: &crate::Pending,
    ) -> Result<(), crate::RuleError> {
        if let Some(space) = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == pending.space)
            && let ActionSpaceSource::Card { source } = space.source
        {
            self.validate_owned_action_source(source)?;
        }
        let frozen = pending.action_use.additional_space_owner_rule;
        if frozen.is_some_and(|source| !self.state.card_table.rule_source_live(source))
            || frozen != self.additional_space_owner_rule_source(pending.player, &pending.space)
        {
            return Err(crate::RuleError::InvalidDecision(
                "additional-space owner rule changed".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn action_space_fee(
        &self,
        player: usize,
        space_id: &str,
    ) -> Result<Option<ActionSpaceFee>, crate::RuleError> {
        let space = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == space_id)
            .ok_or_else(|| crate::RuleError::UnknownSpace(space_id.into()))?;
        let (source, good, amount, to_general_supply) = match space.source {
            ActionSpaceSource::Board => {
                let mut permission = None;
                for owner in 0..self.state.players.len() {
                    for &card in &self.state.card_table.active_owned(owner).map_err(|error| {
                        crate::RuleError::InvalidDecision(format!("card: {error}"))
                    })? {
                        let definition = crate::cards::card(card).map_err(|error| {
                            crate::RuleError::InvalidDecision(format!("card: {error}"))
                        })?;
                        for modifier in definition.modifiers {
                            if let crate::cards::Modifier::ActionSpaceFoodFee { space, amount } =
                                modifier
                                && space == space_id
                            {
                                let activation =
                                    self.state.card_table.activation(card).ok_or_else(|| {
                                        crate::RuleError::InvalidDecision(
                                            "inactive action-space fee source".into(),
                                        )
                                    })?;
                                permission = Some((
                                    CardActionSpaceRef {
                                        card,
                                        owner,
                                        activation_event_id: activation.event_id,
                                    },
                                    amount,
                                ));
                            }
                        }
                    }
                }
                let Some((source, amount)) = permission else {
                    return Ok(None);
                };
                (source, Good::Food, amount, false)
            }
            ActionSpaceSource::Card { source } => {
                self.validate_owned_action_source(source)?;
                if well_visit_rule(source.card).is_some_and(|rule| rule.id == space_id) {
                    if source.owner != player
                        || !self.jeanneke_well_active(source)
                        || source.card == CardId::BackyardWell
                            && self.state.players[player]
                                .farm
                                .card_site(crate::farm::FarmSiteCard::BackyardWell)
                                .is_none()
                    {
                        return Err(crate::RuleError::NoLegalAction(space_id.into()));
                    }
                    return Ok(None);
                }
                if matches!(
                    source.card,
                    CardId::HomoLudens
                        | CardId::EducationalBuilding
                        | CardId::BobbinTable
                        | CardId::Tinkerer
                ) && source.owner != player
                {
                    return Err(crate::RuleError::NoLegalAction(space_id.into()));
                }
                let definition = crate::cards::card(source.card)
                    .map_err(|error| crate::RuleError::InvalidDecision(format!("card: {error}")))?;
                let rule = definition
                    .modifiers
                    .iter()
                    .find_map(|modifier| match modifier {
                        crate::cards::Modifier::AdditionalActionSpace { rule }
                            if rule.id == space_id =>
                        {
                            Some(*rule)
                        }
                        _ => None,
                    })
                    .ok_or_else(|| {
                        crate::RuleError::InvalidDecision(
                            "additional space does not match its card".into(),
                        )
                    })?;
                if matches!(
                    rule.reward,
                    AdditionalActionSpaceReward::DuplicateAnimalsUpToUnusedFarm { .. }
                ) && self
                    .additional_space_owner_rule_source(player, space_id)
                    .is_none()
                {
                    return Err(crate::RuleError::NoLegalAction(space_id.into()));
                }
                if matches!(
                    rule.reward,
                    AdditionalActionSpaceReward::Accumulate { .. }
                        | AdditionalActionSpaceReward::AccumulateWithSupplyFee { .. }
                ) && space.accumulation.is_empty()
                {
                    return Err(crate::RuleError::NoLegalAction(space_id.into()));
                }
                match rule.reward {
                    AdditionalActionSpaceReward::AccumulateWithSupplyFee { food_fee, .. } => {
                        (source, Good::Food, food_fee, true)
                    }
                    AdditionalActionSpaceReward::PayForGoodsAndPoints { payment, .. } => {
                        (source, payment.0, payment.1, player == source.owner)
                    }
                    _ => (source, Good::Food, rule.other_player_food_fee, false),
                }
            }
        };
        self.validate_owned_action_source(source)?;
        if amount == 0
            || !to_general_supply
                && (player == source.owner
                    || self
                        .additional_space_owner_rule_source(player, space_id)
                        .is_some())
        {
            return Ok(None);
        }
        let fee = ActionSpaceFee {
            space: space_id.into(),
            source,
            goods: crate::goods(&[(good, amount)]),
            to_general_supply,
        };
        let mut payer = self.state.players[player].inventory.clone();
        crate::farm_actions::pay_inventory(&mut payer, &fee.goods)?;
        if !to_general_supply
            && self.state.players[source.owner]
                .inventory
                .get(&good)
                .copied()
                .unwrap_or(0)
                .checked_add(amount)
                .is_none()
        {
            return Err(crate::RuleError::InvalidDecision(
                "additional-space payment overflow".into(),
            ));
        }
        Ok(Some(fee))
    }

    pub(crate) fn transfer_action_space_fee(
        &mut self,
        payer: usize,
        fee: &ActionSpaceFee,
    ) -> Result<(), crate::RuleError> {
        if self.action_space_fee(payer, &fee.space)?.as_ref() != Some(fee) {
            return Err(crate::RuleError::InvalidDecision(
                "stale additional-space payment".into(),
            ));
        }
        crate::farm_actions::pay_inventory(&mut self.state.players[payer].inventory, &fee.goods)?;
        if !fee.to_general_supply {
            crate::add_goods(
                &mut self.state.players[fee.source.owner].inventory,
                &fee.goods,
            );
        }
        Ok(())
    }

    pub(crate) fn queue_action_space_fee(
        &mut self,
        pending: &mut crate::Pending,
    ) -> Result<(), crate::RuleError> {
        if matches!(pending.space.as_str(), "farm_grant" | "card_grant") {
            return Ok(());
        }
        // Ordinary free board actions need no additional-space preparation.
        if pending.action_space_fee.is_none()
            && self
                .state
                .spaces
                .iter()
                .find(|space| space.id == pending.space)
                .is_some_and(|space| matches!(space.source, ActionSpaceSource::Board))
        {
            return Ok(());
        }
        let operation =
            self.operation("action-space-fee-prepare", Some(pending.action_event_id))?;
        let mut queue = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(pending.player),
            crate::rounds::LifecycleEffect::PrepareActionSpaceFee {
                action_event_id: pending.action_event_id,
            },
        );
        self.state.lifecycle.extend(queue);
        Ok(())
    }

    pub(crate) fn prepare_action_space_fee(
        &mut self,
        action_event_id: u64,
    ) -> Result<(), crate::RuleError> {
        let mut pending = self
            .state
            .pending
            .take()
            .ok_or(crate::RuleError::NoResolutionPending)?;
        if pending.action_event_id != action_event_id {
            return Err(crate::RuleError::InvalidDecision(
                "additional-space preparation changed action".into(),
            ));
        }
        self.queue_prepared_action_space_fee(&mut pending)?;
        self.state.pending = Some(pending);
        Ok(())
    }

    fn queue_prepared_action_space_fee(
        &mut self,
        pending: &mut crate::Pending,
    ) -> Result<(), crate::RuleError> {
        // ActionUse.Before may itself buy a new occupation lease. Freeze the
        // effective owner benefit after that real choice, before its cost/body.
        let current = self.additional_space_owner_rule_source(pending.player, &pending.space);
        let quoted = pending.action_use.additional_space_owner_rule;
        if quoted.is_some_and(|source| !self.state.card_table.rule_source_live(source))
            || quoted.is_some() && quoted != current
        {
            return Err(crate::RuleError::InvalidDecision(
                "additional-space owner rule changed".into(),
            ));
        }
        let fee = self.action_space_fee(pending.player, &pending.space)?;
        let new_benefit = quoted.is_none() && matches!(current, Some(RuleSource::Borrowed { .. }));
        if !new_benefit && fee != pending.action_space_fee {
            return Err(crate::RuleError::InvalidDecision(
                "stale additional-space payment".into(),
            ));
        }
        pending.action_use.additional_space_owner_rule = current;
        pending.action_space_fee = fee;
        let Some(fee) = pending.action_space_fee.as_ref() else {
            return Ok(());
        };
        let target = if fee.to_general_supply {
            "goods-pay"
        } else {
            "goods-transfer"
        };
        let operation = self.operation(target, Some(pending.action_event_id))?;
        let mut queue = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(pending.player),
            crate::rounds::LifecycleEffect::TransferActionSpaceFee {
                payer: pending.player,
                fee: fee.clone(),
            },
        );
        for step in &mut queue {
            step.event.subject =
                Some(crate::rounds::LifecycleSubject::ActionSpaceFee { fee: fee.clone() });
        }
        self.state.lifecycle.extend(queue);
        Ok(())
    }

    pub(crate) fn largest_action_space_goods(&self) -> Vec<Good> {
        let piles = self
            .state
            .spaces
            .iter()
            .flat_map(|space| &space.accumulation);
        let largest = piles.clone().map(|(_, &amount)| amount).max().unwrap_or(0);
        if largest == 0 {
            return vec![];
        }
        piles
            .filter_map(|(&good, &amount)| (amount == largest).then_some(good))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    pub(crate) fn space_occupants(&self, space: &str) -> Vec<crate::WorkerPlacement> {
        self.state
            .players
            .iter()
            .flat_map(|player| {
                player.people().into_iter().filter_map(move |worker| {
                    (player
                        .person_location(worker)
                        .and_then(|location| location.as_deref())
                        == Some(space))
                    .then_some(crate::WorkerPlacement {
                        player: player.id,
                        worker,
                    })
                })
            })
            .chain(self.joy_house_upper_occupant(space))
            .chain(self.mother_second_occupants(space))
            .chain(self.draisine_occupants(space))
            .collect()
    }

    fn round_placements_before(
        &self,
        player: usize,
        action: Option<u64>,
    ) -> impl Iterator<Item = ()> + '_ {
        self.state.trace.iter().filter(move |entry| {
            entry.actor == player
                && entry.stage == Stage::WorkerPlaceBody && Some(entry.work_turn.event_id) != action
                && entry.work_turn.event_id >= self.state.round_context.round_id
                && entry.action_use.as_ref().is_some_and(|action| action.placement.is_some())
        }).map(|_| ()).chain(self.state.lifecycle_trace.iter().filter(move |event| {
            event.round == self.state.round
                && event.boundary.is_none()
                && matches!(event.result, Some(LifecycleResult::CardWorkerPlacement { source, .. }) if source.user() == player)
        }).map(|_| ()))
    }
    pub(crate) fn current_round_placements(&self, player: usize) -> impl Iterator<Item = ()> + '_ {
        self.round_placements_before(player, None)
    }
    pub(crate) fn has_placed_person_this_round(&self, player: usize) -> bool {
        self.has_placed_person_before_action(player, None)
    }
    pub(crate) fn has_placed_person_before_action(
        &self,
        player: usize,
        action: Option<u64>,
    ) -> bool {
        self.round_placements_before(player, action)
            .next()
            .is_some()
    }
    pub(crate) fn cowboy_animal(space: &str) -> Option<Good> {
        match space {
            "sheep" => Some(Good::Sheep),
            "wild_boar" => Some(Good::Boar),
            "cattle" => Some(Good::Cattle),
            _ => None,
        }
    }

    fn final_round_foreign_family_access(
        &self,
        player: usize,
        occupants: &[crate::WorkerPlacement],
    ) -> Option<crate::occupation_sources::RuleSource> {
        if self.state.round != 14
            || !occupants.iter().any(|occupant| {
                occupant.player != player
                    && matches!(occupant.worker, crate::WorkerRef::Family { .. })
            })
        {
            return None;
        }
        let source = self
            .state
            .card_table
            .rule_cards(player)
            .ok()?
            .iter()
            .find_map(|&card| {
                crate::cards::card(card)
                    .ok()?
                    .modifiers
                    .iter()
                    .any(|modifier| {
                        matches!(
                            modifier,
                            crate::cards::Modifier::FinalRoundForeignFamilyAccess
                        )
                    })
                    .then(|| self.state.card_table.rule_source(player, card))
                    .flatten()
            })?;
        let early = matches!(
            source,
            crate::occupation_sources::RuleSource::Physical { .. }
        ) && self
            .state
            .card_table
            .activation(source.card())
            .is_some_and(|activation| activation.round <= 7);
        (self.source_uses(source.use_key()) < 1 + u32::from(early)).then_some(source)
    }

    fn companion_occupied_access(
        &self,
        player: usize,
        space: &str,
        occupants: &[crate::WorkerPlacement],
    ) -> Option<crate::occupation_sources::RuleSource> {
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::Companion)?;
        if matches!(
            source,
            crate::occupation_sources::RuleSource::Physical { .. }
        ) && self
            .state
            .card_table
            .activation(CardId::Companion)
            .is_some_and(|activation| activation.round == self.state.round)
        {
            return Some(source);
        }
        let other_last_placement = self
            .state
            .trace
            .iter()
            .rev()
            .take_while(|event| event.work_turn.event_id >= self.state.round_context.round_id)
            .any(|event| {
                event.stage == crate::Stage::WorkerPlaceBody
                    && event.space == space
                    && event.actor != player
                    && event
                        .action_use
                        .as_ref()
                        .and_then(|action| action.placement)
                        .is_some_and(|placement| {
                            placement.last_person
                                && occupants.contains(&crate::WorkerPlacement {
                                    player: event.actor,
                                    worker: placement.worker,
                                })
                        })
            });
        other_last_placement.then_some(source)
    }

    pub(crate) fn can_visit_comic_shop(&self, player: usize, worker: crate::WorkerRef) -> bool {
        self.state.players[player]
            .workers
            .iter()
            .enumerate()
            .all(|(index, space)| space.is_some() || worker == crate::WorkerRef::Family { index })
    }

    pub(crate) fn record_comic_shop_visit(
        &mut self,
        pending: &crate::Pending,
    ) -> Result<(), crate::RuleError> {
        if pending.space != COMIC_SHOP_SPACE {
            return Ok(());
        }
        let visit = pending
            .action_use
            .card_space_visit
            .filter(|visit| visit.source.card == CardId::ComicShop)
            .ok_or_else(|| {
                crate::RuleError::InvalidDecision("Comic Shop visit lost its source".into())
            })?;
        if self.state.players[pending.player]
            .workers
            .iter()
            .any(Option::is_none)
        {
            return Err(crate::RuleError::InvalidDecision(
                "Comic Shop requires the entire family to be away from home".into(),
            ));
        }
        let pass = ComicShopPass {
            source: visit.source,
            user: pending.player,
            action_event_id: pending.action_event_id,
            visit_round: self.state.round,
        };
        let visits = &mut self.state.round_context.comic_shop_visits;
        if !visits.contains(&pass) {
            visits.push(pass);
        }
        Ok(())
    }

    pub(crate) fn bobbin_table_access(&self, player: usize, space: &str) -> Option<RuleSource> {
        let activation = self.state.card_table.activation(CardId::BobbinTable)?;
        if !self.state.card_table.effect_is_active(CardId::BobbinTable)
            || !self
                .state
                .card_table
                .owned(player)
                .ok()?
                .contains(&CardId::BobbinTable)
        {
            return None;
        }
        let (visit, index) = self.state.trace.iter().rev().find_map(|entry| {
            if entry.actor != player
                || entry.stage != crate::Stage::ActionUseBody
                || entry.space != BOBBIN_TABLE_SPACE
            {
                return None;
            }
            let action = entry.action_use.as_ref()?;
            let visit = action.card_space_visit?;
            (visit.source.activation_event_id == activation.event_id)
                .then_some((visit, action.bobbin_table_lifecycle_index?))
        })?;
        if self
            .state
            .lifecycle_trace
            .get(index..)?
            .iter()
            .any(|e| e.operation.target == "harvest" && e.boundary == Some(crate::Boundary::Before))
        {
            return None;
        }
        let action = self.state.spaces.iter().find(|a| a.id == space)?;
        if !action.refill.is_empty()
            && action.accumulation.values().all(|&n| n == 0)
            && action.immediate.is_empty()
            && space != "p5_build_room_or_traveling_players"
            && !self.marked_space_bake_available(player, space)
        {
            return None;
        }
        Some(visit.source.physical_rule_source())
    }
    fn first_educational_visit(&self, player: usize, worker: crate::WorkerRef) -> bool {
        let crate::WorkerRef::Family {
            index: index @ (2 | 3),
        } = worker
        else {
            return false;
        };
        self.state.round < 14 &&
        !self.state.trace.iter().any(|entry|entry.actor==player && entry.action_use.as_ref().is_some_and(|action|
            (entry.stage==crate::Stage::WorkerPlaceBody && action.placement.is_some_and(|p|p.worker==worker))
            || (entry.stage==crate::Stage::WorkerMoveBody && action.movement.as_ref().is_some_and(|m|m.worker==crate::work_movements::MovementPerson::Family(index)))))
        && !self.state.lifecycle_trace.iter().any(|event|event.actor==Some(player) && event.boundary.is_none()
            && matches!(event.result,Some(crate::LifecycleResult::CardWorkerPlacement{person:crate::WorkerIdentity::Family{index:acted},..}) if acted==index))
    }
    pub(crate) fn schedule_educational_materials(
        &mut self,
        pending: &crate::Pending,
    ) -> Result<(), crate::RuleError> {
        if pending.space != EDUCATIONAL_BUILDING_SPACE || pending.action_use.placement.is_none() {
            return Ok(());
        }
        let source = pending
            .action_use
            .card_space_visit
            .ok_or_else(|| {
                crate::RuleError::InvalidDecision("missing educational placement".into())
            })?
            .source;
        let receipts = ((self.state.round + 1)..=14)
            .enumerate()
            .map(|(i, round)| crate::cards::ScheduledReceipt {
                round,
                goods: crate::goods(&[(if i % 2 == 0 { Good::Wood } else { Good::Stone }, 1)]),
                resolution: crate::cards::ReservationResolution::Receive,
            })
            .collect();
        self.state
            .card_table
            .create_reservations(crate::card_table::ReservationBatch {
                owner: source.owner,
                source: source.card,
                source_activation_event_id: source.activation_event_id,
                cause_event_id: pending.action_event_id,
                created_round: self.state.round,
                receipts,
                repeat: crate::cards::ScheduleRepeat::PerTrigger,
            })
            .map_err(|error| crate::RuleError::InvalidDecision(error.to_string()))?;
        Ok(())
    }

    pub(crate) fn hay_rake_access(
        &self,
        player: usize,
        space: &str,
    ) -> Option<crate::stored_goods::PlacementPermission> {
        if space != "plow_field" {
            return None;
        }
        self.state
            .card_table
            .rule_source(player, CardId::HayRake)
            .map(crate::stored_goods::PlacementPermission::SourceAccess)
    }

    pub(crate) fn placement_permission(
        &self,
        player: usize,
        worker: crate::WorkerRef,
        space: &str,
    ) -> Result<Option<crate::stored_goods::PlacementPermission>, crate::RuleError> {
        if self.oyster_requires_skip_before(player, worker) {
            return Err(crate::RuleError::InvalidDecision(
                "a work turn must be skipped before placing the last family member".into(),
            ));
        }
        self.board_space_permission(player, worker, space)
    }

    pub(crate) fn board_space_permission(
        &self,
        player: usize,
        worker: crate::WorkerRef,
        space: &str,
    ) -> Result<Option<crate::stored_goods::PlacementPermission>, crate::RuleError> {
        if self.is_shelter_worker(player, worker) && !crate::field_shelter::allows_space(space) {
            return Err(crate::RuleError::NoLegalAction(space.into()));
        }
        self.validate_board_action_access(player, space)?;
        if space == EDUCATIONAL_BUILDING_SPACE && !self.first_educational_visit(player, worker) {
            return Err(crate::RuleError::NoLegalAction(space.into()));
        }
        if self.state.card_table.effect_is_active(CardId::Cart)
            && !self
                .state
                .card_table
                .owned(player)
                .is_ok_and(|owned| owned.contains(&CardId::Cart))
            && self
                .state
                .spaces
                .iter()
                .find(|action| action.id == space)
                .is_some_and(|action| {
                    !action.refill.is_empty()
                        && [
                            (Good::Wood, 6),
                            (Good::Clay, 5),
                            (Good::Reed, 4),
                            (Good::Stone, 3),
                        ]
                        .into_iter()
                        .any(|(good, minimum)| {
                            action
                                .accumulation
                                .get(&good)
                                .is_some_and(|&stock| stock >= minimum)
                        })
                })
            && !self.has_placed_person_this_round(player)
        {
            return Err(crate::RuleError::NoLegalAction(space.into()));
        }
        if self.anatomist_guest_source(player, worker).is_some()
            && !self
                .state
                .spaces
                .iter()
                .any(|action| action.id == space && !action.refill.is_empty())
        {
            return Err(crate::RuleError::NoLegalAction(space.into()));
        }
        self.validate_mink_breeder_food(player, worker, space)?;
        if space == COMIC_SHOP_SPACE && !self.can_visit_comic_shop(player, worker) {
            return Err(crate::RuleError::InvalidDecision(
                "Comic Shop requires the entire family to be away from home after placement".into(),
            ));
        }
        if self.caregiver_restricts_space(player, worker, space)
            || (space == TINKERER_SPACE && self.has_placed_person_this_round(player))
        {
            return Err(crate::RuleError::NoLegalAction(space.into()));
        }
        let first_person_rule = self
            .state
            .card_table
            .rule_source(player, CardId::Freeloader)
            .and_then(|source| {
                let definition = crate::cards::card(CardId::Freeloader).ok()?;
                let forbidden =
                    definition
                        .modifiers
                        .iter()
                        .find_map(|modifier| match modifier {
                            crate::cards::Modifier::FirstPersonOccupiedAccess {
                                forbidden_space,
                            } => Some(*forbidden_space),
                            _ => None,
                        })?;
                Some((source, forbidden))
            });
        let first_person =
            first_person_rule.is_some() && !self.has_placed_person_this_round(player);
        let inherited_first_person = first_person_rule.is_some()
            && matches!(worker, crate::WorkerRef::Guest { index }
            if self.state.players[player].guest_workers.get(index).is_some_and(|guest| {
                guest.round == self.state.round && matches!(guest.timing, crate::worker_availability::GuestPlacementTiming::Chef { first_person: true, .. })
            }));
        if (first_person || inherited_first_person)
            && let Some((_, forbidden)) = first_person_rule
        {
            let action = self
                .state
                .spaces
                .iter()
                .find(|action| action.id == space)
                .ok_or_else(|| crate::RuleError::UnknownSpace(space.into()))?;
            if space == forbidden
                || (!action.refill.is_empty()
                    && action.accumulation.values().all(|amount| *amount == 0)
                    && action.immediate.is_empty()
                    && space != "p5_build_room_or_traveling_players")
            {
                return Err(crate::RuleError::NoLegalAction(space.into()));
            }
        }
        let early_source = if self
            .scheduled_space_round(space)
            .is_some_and(|round| round > self.state.round)
        {
            Some(
                self.early_round_rule_source(player, space)
                    .ok_or_else(|| crate::RuleError::NoLegalAction(space.into()))?,
            )
        } else {
            None
        };
        let resident_source = if let crate::WorkerRef::Guest { index } = worker
            && let Some(guest) = self.state.players[player].guest_workers.get(index)
            && let crate::worker_availability::GuestPlacementTiming::RoomResident {
                activation_event_id,
            } = guest.timing
            && self.state.card_table.successful_plays().any(|play| {
                play.card == CardId::GuestWorker
                    && play.owner == player
                    && play.event_id == activation_event_id
            })
            && self
                .round_order
                .get(usize::from(self.state.round - 1))
                .is_some_and(|id| id == space)
        {
            let action = self
                .state
                .spaces
                .iter()
                .find(|action| action.id == space)
                .ok_or_else(|| crate::RuleError::UnknownSpace(space.into()))?;
            if !action.refill.is_empty() && action.accumulation.values().all(|amount| *amount == 0)
            {
                return Err(crate::RuleError::NoLegalAction(space.into()));
            }
            Some(
                CardActionSpaceRef {
                    card: CardId::GuestWorker,
                    owner: player,
                    activation_event_id,
                }
                .physical_rule_source(),
            )
        } else {
            None
        };
        let occupants = self.space_occupants(space);
        let family_member = |person| match person {
            crate::WorkerRef::Family { .. } | crate::WorkerRef::Guest { .. } => true,
            crate::WorkerRef::ReedHut => false,
        };
        let second_family_source = if family_member(worker)
            && occupants.len() == 1
            && occupants[0].player == player
            && family_member(occupants[0].worker)
        {
            self.state
                .card_table
                .rule_cards(player)
                .expect("known player")
                .into_iter()
                .find_map(|card| {
                    crate::cards::card(card)
                        .ok()?
                        .modifiers
                        .contains(&crate::cards::Modifier::SecondFamilyOnOwnSpace)
                        .then(|| self.state.card_table.rule_source(player, card))
                        .flatten()
                })
        } else {
            None
        };
        if second_family_source.is_some()
            && self
                .state
                .spaces
                .iter()
                .find(|action| action.id == space)
                .is_some_and(|action| {
                    !action.refill.is_empty()
                        && action.accumulation.values().all(|amount| *amount == 0)
                        && action.immediate.is_empty()
                        && space != "p5_build_room_or_traveling_players"
                })
        {
            return Err(crate::RuleError::NoLegalAction(space.into()));
        }
        if self.claimed_space_used(player, space) && second_family_source.is_none() {
            return Err(crate::RuleError::OccupiedSpace(space.into()));
        }
        if !occupants.is_empty()
            && let Some(source) = self.bobbin_table_access(player, space)
        {
            return Ok(Some(
                crate::stored_goods::PlacementPermission::SourceAccess(source),
            ));
        }
        if !occupants.is_empty()
            && let Some(source) = self.companion_occupied_access(player, space, &occupants)
        {
            return Ok(Some(
                crate::stored_goods::PlacementPermission::SourceAccess(source),
            ));
        }
        let stored_permission = (occupants.len() == 1)
            .then(|| self.bureaucrat_placement_source(player, space))
            .flatten()
            .map(
                |source| crate::stored_goods::PlacementPermission::StoredFood {
                    source,
                    payment_event_id: None,
                },
            );
        if !occupants.is_empty()
            && self.state.phase == crate::Phase::Work
            && let Some(permission) = self.hay_rake_access(player, space)
            && self.current_round_placements(player).take(3).count() == 2
        {
            return Ok(Some(permission));
        }
        if !occupants.is_empty()
            && family_member(worker)
            && Self::cowboy_animal(space).is_some()
            && let Some(source) = self.state.card_table.rule_source(player, CardId::Cowboy)
        {
            return Ok(Some(
                crate::stored_goods::PlacementPermission::SourceAccess(source),
            ));
        }
        if occupants.iter().any(|occupant| occupant.player == player) {
            return second_family_source
                .map(crate::stored_goods::PlacementPermission::SourceAccess)
                .or(stored_permission)
                .map(Some)
                .ok_or_else(|| crate::RuleError::OccupiedSpace(space.into()));
        }
        if occupants.is_empty() {
            return Ok(early_source.map(crate::stored_goods::PlacementPermission::SourceAccess));
        }
        if resident_source.is_some() {
            return Ok(resident_source.map(crate::stored_goods::PlacementPermission::SourceAccess));
        }
        let allowed = self
            .state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .into_iter()
            .find_map(|card| {
                let source = self.state.card_table.rule_source(player, card)?;
                let definition = crate::cards::card(card).ok()?;
                definition
                    .modifiers
                    .iter()
                    .any(|modifier| match modifier {
                        crate::cards::Modifier::OccupiedActionSpaces {
                            spaces,
                            minimum_round,
                        } => self.state.round >= *minimum_round && spaces.contains(&space),
                        crate::cards::Modifier::OccupiedOtherSpacesUntilNextHarvest => {
                            !self.state.lifecycle_trace.iter().rev().any(|event| {
                                event.operation.event_id > source.activation_event_id()
                                    && event.operation.target == "harvest"
                                    && event.boundary == Some(crate::Boundary::Before)
                            })
                        }
                        crate::cards::Modifier::OccupiedRoundSpace { round } => {
                            self.state.round >= *round
                                && self.scheduled_space_round(space) == Some(*round)
                        }
                        _ => false,
                    })
                    .then_some(source)
            });
        allowed
            .or_else(|| {
                self.active_action_space_claim(space)
                    .map(|claim| claim.source.physical_rule_source())
            })
            .or_else(|| {
                first_person_rule
                    .filter(|_| first_person)
                    .map(|(source, _)| source)
            })
            .or_else(|| self.final_round_foreign_family_access(player, &occupants))
            .map(crate::stored_goods::PlacementPermission::SourceAccess)
            .or(stored_permission)
            .map(Some)
            .ok_or_else(|| crate::RuleError::OccupiedSpace(space.into()))
    }

    pub(crate) fn card_space_visit(
        &self,
        player: usize,
        space_id: &str,
        worker: crate::WorkerRef,
    ) -> Option<CardActionSpaceVisit> {
        let space = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == space_id)?;
        let ActionSpaceSource::Card { source } = space.source else {
            return None;
        };
        Some(CardActionSpaceVisit {
            source,
            visitor: self.worker_identity(player, worker)?,
        })
    }

    pub(crate) fn card_space_immediate(
        &self,
        player: usize,
        space: &crate::ActionSpace,
    ) -> Inventory {
        let mut goods = space.immediate.clone();
        if let ActionSpaceSource::Card { source } = space.source
            && self.additional_space_owner_rule_source(player,&space.id).is_some()
            && let Ok(definition) = crate::cards::card(source.card)
            && definition.modifiers.iter().any(|modifier| {
                matches!(modifier, crate::cards::Modifier::AdditionalActionSpace { rule }
                    if rule.id == space.id && matches!(rule.reward, AdditionalActionSpaceReward::ReceiveForUserAndOwner { .. }))
            })
        {
            crate::add_goods(&mut goods, &space.immediate);
        }
        goods
    }

    fn flock_duplication_reward(&self, player: usize, animal: Good) -> u32 {
        let state = &self.state.players[player];
        state
            .inventory
            .get(&animal)
            .copied()
            .unwrap_or(0)
            .min(state.farm.unused_cells().len() as u32)
    }

    pub(crate) fn queue_card_space_dynamic_receipt(
        &mut self,
        pending: &crate::Pending,
    ) -> Result<(), crate::RuleError> {
        let Some(rule_source) = pending.action_use.additional_space_owner_rule else {
            return Ok(());
        };
        let definition = crate::cards::card(rule_source.card())
            .map_err(|error| crate::RuleError::InvalidDecision(format!("card: {error}")))?;
        let Some(animal) = definition
            .modifiers
            .iter()
            .find_map(|modifier| match modifier {
                crate::cards::Modifier::AdditionalActionSpace { rule }
                    if rule.id == pending.space =>
                {
                    match rule.reward {
                        AdditionalActionSpaceReward::DuplicateAnimalsUpToUnusedFarm { animal } => {
                            Some(animal)
                        }
                        _ => None,
                    }
                }
                _ => None,
            })
        else {
            return Ok(());
        };
        let quantity = self.flock_duplication_reward(pending.player, animal);
        if quantity > 0 {
            self.queue_rule_card_receipts(
                rule_source,
                pending.action_event_id,
                vec![(pending.player, crate::goods(&[(animal, quantity)]))],
                pending.action_cause(),
            )?;
        }
        Ok(())
    }

    pub(crate) fn queue_card_space_owner_receipt(
        &mut self,
        pending: &crate::Pending,
    ) -> Result<(), crate::RuleError> {
        let Some(visit) = pending.action_use.card_space_visit else {
            return Ok(());
        };
        if visit.source.owner == pending.player {
            return Ok(());
        }
        let definition = crate::cards::card(visit.source.card)
            .map_err(|error| crate::RuleError::InvalidDecision(format!("card: {error}")))?;
        let Some(goods) = definition.modifiers.iter().find_map(|modifier| {
            let crate::cards::Modifier::AdditionalActionSpace { rule } = modifier else {
                return None;
            };
            if rule.id != pending.space {
                return None;
            }
            let AdditionalActionSpaceReward::ReceiveForUserAndOwner { good, amount } = rule.reward
            else {
                return None;
            };
            Some(crate::goods(&[(good, amount)]))
        }) else {
            return Ok(());
        };
        self.validate_owned_action_source(visit.source)?;
        self.queue_card_receipts(
            visit.source.card,
            visit.source.activation_event_id,
            pending.action_event_id,
            vec![(visit.source.owner, goods)],
            pending.action_cause(),
        )
    }

    pub(crate) fn card_space_fixed_bonus(&self, space_id: &str) -> Option<CardActionSpaceBonus> {
        let space = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == space_id)?;
        let ActionSpaceSource::Card { source } = space.source else {
            return None;
        };
        self.validate_owned_action_source(source).ok()?;
        crate::cards::card(source.card)
            .ok()?
            .modifiers
            .iter()
            .find_map(|modifier| {
                let crate::cards::Modifier::AdditionalActionSpace { rule } = modifier else {
                    return None;
                };
                if rule.id != space_id {
                    return None;
                }
                let points = match rule.reward {
                    AdditionalActionSpaceReward::BonusPoints { points }
                    | AdditionalActionSpaceReward::PayForGoodsAndPoints { points, .. } => points,
                    _ => return None,
                };
                Some(CardActionSpaceBonus { source, points })
            })
    }

    pub(crate) fn card_space_owner_bonus(
        &self,
        player: usize,
        space_id: &str,
    ) -> Option<(CardActionSpaceRef, u32)> {
        let space = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == space_id)?;
        let ActionSpaceSource::Card { source } = space.source else {
            return None;
        };
        self.additional_space_owner_rule_source(player, space_id)?;
        self.validate_owned_action_source(source).ok()?;
        crate::cards::card(source.card)
            .ok()?
            .modifiers
            .iter()
            .find_map(|modifier| {
                let crate::cards::Modifier::AdditionalActionSpace { rule } = modifier else {
                    return None;
                };
                if rule.id != space_id {
                    return None;
                }
                let AdditionalActionSpaceReward::Receive {
                    owner_bonus_points: Some(points),
                    ..
                } = rule.reward
                else {
                    return None;
                };
                Some((source, points))
            })
    }

    pub(crate) fn choose_card_action_space(
        &mut self,
        player: usize,
        choice: CardActionSpaceChoice,
    ) -> Result<(), crate::RuleError> {
        match choice {
            CardActionSpaceChoice::ReturnBegging { amount } => {
                return self.choose_chapel(player, amount);
            }
            CardActionSpaceChoice::ExchangeNightWatchGrain { amount } => {
                return self.choose_night_watch_exchange(player, amount);
            }
            _ => {}
        }
        crate::check_player(player)?;
        if !self.state.lifecycle.is_empty() {
            return Err(crate::RuleError::ResolutionPending);
        }
        let mut pending = self
            .state
            .pending
            .take()
            .ok_or(crate::RuleError::NoResolutionPending)?;
        if pending.player != player {
            return Err(crate::RuleError::WrongPlayer {
                expected: pending.player,
                actual: player,
            });
        }
        let (source, points) = self
            .card_space_owner_bonus(player, &pending.space)
            .ok_or_else(|| {
                crate::RuleError::InvalidDecision("space has no owner reward choice".into())
            })?;
        self.validate_additional_space_owner_rule(&pending)?;
        self.action_space_fee(player, &pending.space)?;
        if pending.stage != crate::Stage::ActionChoice || !pending.completion.is_work_turn() {
            return Err(crate::RuleError::InvalidDecision(
                "card action-space reward is already selected".into(),
            ));
        }
        let space = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == pending.space)
            .expect("validated space")
            .clone();
        let mut rewards = vec![(
            crate::GoodsSource::ActionSpace {
                space: pending.space.clone(),
            },
            space.accumulation,
        )];
        if choice == CardActionSpaceChoice::Goods {
            rewards.push((crate::GoodsSource::GeneralStock, space.immediate));
        } else {
            pending.action_use.card_space_bonus = Some(CardActionSpaceBonus { source, points });
        }
        for (from, goods) in rewards {
            if goods.is_empty() {
                continue;
            }
            let take_event_id = match pending.take_event_id {
                Some(id) => id,
                None => {
                    let id = self.allocate_id()?;
                    pending.take_event_id = Some(id);
                    id
                }
            };
            pending.bundles.push(crate::GoodsFact {
                bundle_id: self.allocate_id()?,
                goods,
                from,
                cause: crate::ActionCause {
                    event_id: pending.action_event_id,
                    space: pending.space.clone(),
                },
                take_event_id,
                receive_event_id: self.allocate_id()?,
                base: true,
            });
        }
        pending.stage = if choice == CardActionSpaceChoice::BonusPoints {
            crate::Stage::ActionUseBody
        } else {
            crate::Stage::GoodsTakeBefore
        };
        self.state.pending = Some(pending);
        Ok(())
    }

    pub(crate) fn action_space_observations(&self) -> Vec<crate::ActionSpaceObservation> {
        let agrarian_food = self.agrarian_food_on_field();
        self.state
            .spaces
            .iter()
            .filter(|space| {
                !matches!(space.source, ActionSpaceSource::Card { source }
                    if well_visit_rule(source.card).is_some_and(|rule| rule.id == space.id)
                        && !self.jeanneke_well_active(source))
            })
            .map(|space| crate::ActionSpaceObservation {
                chisel_arrow: self
                    .live_chisel_arrow()
                    .filter(|arrow| arrow.space == space.id)
                    .cloned(),
                wood_worker_food: self.state.next_visitor_food.get(&space.id).copied(),
                returnee_grain: self.returnee_grain_observations(space),
                agrarian_food: (space.id == crate::agrarian::FIELD_SPACE && agrarian_food > 0)
                    .then_some(agrarian_food),
                early_access: self.early_round_access(&space.id),
                grand_pensionary_marked_by: self
                    .state
                    .round_context
                    .grand_pensionary_marks
                    .iter()
                    .filter(|marks| marks.spaces.contains(&space.id))
                    .map(|marks| marks.owner)
                    .collect(),
                grand_pensionary_reserved_for: self
                    .state
                    .round_context
                    .grand_pensionary_marks
                    .iter()
                    .filter(|marks| self.grand_pensionary_reserved(marks, &space.id))
                    .map(|marks| marks.owner)
                    .collect(),
                id: space.id.clone(),
                name: space.name.clone(),
                accumulation: space.accumulation.clone(),
                refill: space.refill.clone(),
                immediate: space.immediate.clone(),
                source: space.source,
                implementation: space.implementation.clone(),
                occupants: self.space_occupants(&space.id),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Game, card_table::CardTable, cards};

    fn owned_game(card: CardId) -> Game {
        let mut game = Game::new(0, 0).unwrap();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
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
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
        game
    }

    #[test]
    fn i_sycophant_fee_is_before_use_owner_free_and_actual_source_bound() {
        let mut game = owned_game(CardId::Sycophant);
        assert_eq!(game.action_space_fee(0, "grain_seeds").unwrap(), None);
        assert_eq!(game.action_space_fee(1, "forest").unwrap(), None);
        let fee = game.action_space_fee(1, "grain_seeds").unwrap().unwrap();
        assert_eq!(fee.source.card, CardId::Sycophant);
        assert_eq!(
            game.state
                .spaces
                .iter()
                .find(|s| s.id == "grain_seeds")
                .unwrap()
                .source,
            ActionSpaceSource::Board
        );
        game.state.players[1].inventory.remove(&Good::Food);
        assert!(game.action_space_fee(1, "grain_seeds").is_err());
        game.state.current_player = Some(1);
        let before = game.clone();
        assert!(
            game.apply(
                "no-food",
                Command::Place {
                    player: 1,
                    worker: 0,
                    space: "grain_seeds".into()
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        game.state.players[1].inventory.insert(Good::Food, 1);
        game.transfer_action_space_fee(1, &fee).unwrap();
        assert_eq!(game.state.players[1].inventory.get(&Good::Food), None);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
        assert!(game.transfer_action_space_fee(1, &fee).is_err());
        assert_eq!(game.state.players[1].inventory.get(&Good::Grain), None);
        let mut stale = fee;
        stale.source.activation_event_id += 1;
        game.state.players[1].inventory.insert(Good::Food, 1);
        let before = game.clone();
        assert!(game.transfer_action_space_fee(1, &stale).is_err());
        assert_eq!(game, before);
    }
    #[test]
    fn additional_space_fee_keeps_original_source_empty_stock_and_owner_contract() {
        let mut game = owned_game(CardId::MasterForester);
        let activation = game
            .state
            .card_table
            .activation(CardId::MasterForester)
            .unwrap()
            .event_id;
        game.create_card_action_space(0, CardId::MasterForester, activation)
            .unwrap();
        assert!(game.action_space_fee(1, MASTER_FORESTER_SPACE).is_err());
        game.state
            .spaces
            .iter_mut()
            .find(|space| space.id == MASTER_FORESTER_SPACE)
            .unwrap()
            .accumulation = crate::goods(&[(Good::Wood, 2)]);
        assert_eq!(
            game.action_space_fee(0, MASTER_FORESTER_SPACE).unwrap(),
            None
        );
        let fee = game
            .action_space_fee(1, MASTER_FORESTER_SPACE)
            .unwrap()
            .unwrap();
        assert_eq!(fee.goods, crate::goods(&[(Good::Food, 2)]));
        assert_eq!(fee.source.card, CardId::MasterForester);
        game.transfer_action_space_fee(1, &fee).unwrap();
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&4));
    }
}
