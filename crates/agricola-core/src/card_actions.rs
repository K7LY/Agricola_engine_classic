//! Supported improvements and occupations connected to ordinary game operations.
//! During conversions currently use work, feeding, housing, and baking decisions;
//! the catalog's timing vocabulary also describes later integration points.
use super::*;
use crate::card_table::{CardPlayConditions, Reservation, ReservationBatch};
use crate::cards::{ConversionContext, ConversionQuote, Limit, Target};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardPlayResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disaster_rounds: Option<std::ops::RangeInclusive<u8>>,
    pub bonus_points: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub major_played_as_minor: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub improvement_payment_sources: Vec<crate::occupation_sources::PhysicalRuleSource>,
    pub original_improvements: Option<cards::OriginalImprovementFact>,
    pub card: CardId,
    pub returned_cards: Vec<CardId>,
    pub passed_to: Option<usize>,
    pub returned_to_own_hand: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardPlayFact {
    pub school_replacement: Option<crate::schoolhouse::SchoolReplacement>,
    pub occupation_fee_discount: Option<crate::occupation_sources::RuleSource>,
    pub original_improvements: Option<cards::OriginalImprovementFact>,
    pub card: CardId,
    pub payment: Inventory,
    pub card_food: Option<cards::CardFoodPayment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_card_food: Vec<cards::CardFoodPayment>,
    /// Unpaid food covered by the forced random occupation, after payment Body.
    pub begging: u32,
    pub return_cards: Vec<CardId>,
    /// Body creates the result; disposition is finalized before card-play.after.
    pub result: Option<CardPlayResult>,
}
/// A before-payment receipt belongs to the chosen hand card, not an activation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelfBeforePaymentSource {
    pub player: usize,
    pub card: CardId,
    pub card_play_event_id: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConversionUsageScope {
    Recipe { recipe_index: usize },
    Card,
}
impl<'de> Deserialize<'de> for ConversionUsageScope {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Decode the unit variant as an empty struct to reject extra fields.
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum Input {
            Recipe { recipe_index: usize },
            Card {},
        }
        Ok(match Input::deserialize(deserializer)? {
            Input::Recipe { recipe_index } => Self::Recipe { recipe_index },
            Input::Card {} => Self::Card,
        })
    }
}
impl ConversionUsageScope {
    pub(crate) fn for_recipe(recipe_index: usize, limit: Limit) -> Option<Self> {
        match limit {
            Limit::InputPerOpportunity { .. } => Some(Self::Recipe { recipe_index }),
            Limit::InputPerCardOpportunity { .. } => Some(Self::Card),
            Limit::None
            | Limit::OncePerSource
            | Limit::TimesPerSource { .. }
            | Limit::OncePerWorkTurn
            | Limit::OncePerBoundary
            | Limit::OncePerFeedingOpportunity
            | Limit::OncePerFullHarvest
            | Limit::OncePerRound => None,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConversionUsage {
    pub source: crate::mooch::ConversionSource,
    pub scope: ConversionUsageScope,
    pub opportunity_id: u64,
    pub used_input: u32,
}
impl ConversionUsage {
    pub fn card(&self) -> CardId {
        self.source.card()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardStockSelection {
    TopFirst,
    Any,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardStockObservation {
    pub owner: usize,
    pub card: CardId,
    pub selection: CardStockSelection,
    /// Remaining goods after accepted purchases. They stay in the general
    /// supply until their receipt credits the buyer; order restricts purchases
    /// only when selection is `TopFirst`.
    pub goods: Vec<Good>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledOccupationObservation {
    pub owner: usize,
    pub round: u8,
    pub card: Option<CardId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardObservation {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub writing_maniac_occupations: Vec<ScheduledOccupationObservation>,
    pub occupation_lease: Option<crate::occupation_sources::OccupationLease>,
    pub major_supply: Vec<CardId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub meeting_occupations: Vec<CardId>,
    pub owned: [Vec<CardId>; PLAYER_COUNT],
    pub face_down_occupations: Vec<CardId>,
    #[serde(default)]
    pub marked_occupations: [u32; PLAYER_COUNT],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pawned_improvements: Vec<CardId>,
    /// Only the viewer's private card identities.
    pub hand: Vec<CardId>,
    pub hand_counts: [usize; PLAYER_COUNT],
    /// Whether any hand-card play is enabled. Individual choices still require
    /// an implemented definition, the correct action, prerequisites, and cost.
    pub hand_play_enabled: bool,
    pub reservations: Vec<Reservation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mail_lots: Vec<MailLot>,
    pub fence_markers: [Option<String>; PLAYER_COUNT],
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub virtuous_hero_fences: BTreeMap<usize, BTreeSet<usize>>,
    pub conversion_usage: Vec<ConversionUsage>,
    pub stocks: Vec<CardStockObservation>,
    pub major_food_markers: Vec<crate::major_food_markers::MajorFoodMarkerObservation>,
    pub price_markers: Vec<crate::styrian_oak::PriceMarkerObservation>,
    pub stored_crops: Vec<crate::crop_storage::StoredCropObservation>,
    pub stored_goods: Vec<crate::card_resource_storage::CardStoredGoodsObservation>,
    pub unsupported_majors: Vec<CardId>,
    pub animal_states: Vec<CardAnimalState>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OccupationPayment {
    pub(crate) goods: Inventory,
    pub(crate) begging: u32,
}
impl Pending {
    pub(crate) fn card_fact(&self) -> Option<CardPlayFact> {
        if !matches!(
            self.stage,
            Stage::CardBefore
                | Stage::CardPaymentBefore
                | Stage::CardPaymentBody
                | Stage::CardPaymentAfter
                | Stage::CardBody
                | Stage::CardDisposition
                | Stage::CardAfter
        ) {
            return None;
        }
        let quote = self.card_play.as_ref()?.quote();
        Some(CardPlayFact {
            school_replacement: self.school_replacement,
            occupation_fee_discount: self
                .card_play
                .as_ref()?
                .cost_choice()
                .occupation_fee_source(),
            card_food: quote.card_food,
            additional_card_food: quote.additional_card_food.clone(),
            original_improvements: self
                .card_result
                .as_ref()
                .and_then(|result| result.original_improvements.clone()),
            card: quote.card,
            payment: self.forced_occupation_payment.as_ref().map_or_else(
                || quote.total_payment().ok(),
                |payment| Some(payment.goods.clone()),
            )?,
            begging: self
                .forced_occupation_payment
                .as_ref()
                .map_or(0, |payment| payment.begging),
            return_cards: quote.return_cards.clone(),
            result: self.card_result.clone(),
        })
    }
}
impl Game {
    /// The work phase uses a single frozen fact record.  It is captured at the
    /// phase boundaries so end abilities remain stable while their receipts,
    /// housing, and worker-return lifecycle steps are resolved.
    pub(crate) fn capture_work_phase_start(&mut self) {
        self.state.round_context.work_trace_start = self.state.trace.len();
        self.state.work_phase_facts = cards::WorkPhaseFacts {
            growth_and_build_spaces_full: false,
            players: self
                .state
                .players
                .iter()
                .map(|player| cards::WorkPhasePlayerFacts {
                    building_resources_gained: 0,
                    spaces: Vec::new(),
                    worked_people: 0,
                    completed_board_actions: 0,
                    family_members: 0,
                    on_lowest_occupied_round_space: false,
                    marked_intersection: None,
                    start_unused_farm_spaces: u32::try_from(player.farm.unused_cells().len())
                        .expect("farm size fits u32"),
                    end_unused_farm_spaces: 0,
                    built_stable_on_action_space: false,
                    built_fences_on_action_space: false,
                })
                .collect(),
            wood_accumulation: self.accumulation_total(Good::Wood),
            forest_wood_accumulation: self
                .state
                .spaces
                .iter()
                .find(|space| space.id == "forest")
                .and_then(|space| space.accumulation.get(&Good::Wood).copied())
                .unwrap_or(0),
            clay_accumulation: self.accumulation_total(Good::Clay),
        };
    }

    pub(crate) fn capture_work_phase_end(&mut self) {
        self.state.work_phase_facts.growth_and_build_spaces_full =
            self.state.card_table.effect_is_active(CardId::LoveGarden)
                && self
                    .state
                    .spaces
                    .iter()
                    .filter(|space| {
                        cards::family_growth_space(&space.id, self.state.round)
                            || matches!(
                                space.id.as_str(),
                                "build_rooms_or_stables" | "p5_build_room_or_traveling_players"
                            )
                    })
                    .all(|space| !self.space_occupants(&space.id).is_empty());
        let lowest_occupants = if self.state.card_table.effect_is_active(CardId::LionsMound) {
            self.round_order
                .iter()
                .take(usize::from(self.state.round))
                .map(|space| self.space_occupants(space))
                .find(|people| !people.is_empty())
                .unwrap_or_default()
        } else {
            vec![]
        };
        let worked_admissions: BTreeSet<_> = self
            .state
            .trace
            .iter()
            .skip(self.state.round_context.work_trace_start)
            .filter_map(|entry| {
                entry
                    .family
                    .as_ref()
                    .and_then(|fact| fact.reed_hut_admission.as_ref())
                    .filter(|admission| admission.space_before.is_some())
                    .map(|admission| (entry.actor, admission.family_worker))
            })
            .collect();
        let mut completed_board_actions = [0_u32; PLAYER_COUNT];
        for entry in &self.state.trace[self.state.round_context.work_trace_start..] {
            if entry.stage == Stage::ActionUseAfter
                && self
                    .state
                    .spaces
                    .iter()
                    .any(|space| space.id == entry.space)
            {
                completed_board_actions[entry.actor] += 1;
            }
        }
        for (index, player) in self.state.players.iter().enumerate() {
            let worked_people = self.worked_people_at_end(index);
            let marked_intersection = self.musketeer_occupied_spaces(index);
            let facts = self
                .state
                .work_phase_facts
                .players
                .get_mut(index)
                .expect("work facts follow player count");
            facts.spaces = player
                .workers
                .iter()
                .enumerate()
                .filter(|(worker, _)| {
                    !player.newborns.contains(worker)
                        || worked_admissions.contains(&(index, *worker))
                })
                .filter_map(|(_, space)| space.clone())
                .chain(
                    player
                        .guest_workers
                        .iter()
                        .filter(|guest| guest.is_active_in_round(self.state.round))
                        .filter_map(|guest| guest.space.clone()),
                )
                .chain(
                    player
                        .reed_hut_resident
                        .iter()
                        .filter_map(|resident| resident.space.clone()),
                )
                .collect();
            facts.worked_people = worked_people;
            facts.completed_board_actions = completed_board_actions[index];
            facts.family_members = player.family_count() as u32;
            facts.on_lowest_occupied_round_space =
                lowest_occupants.iter().any(|person| person.player == index);
            facts.marked_intersection = marked_intersection;
            facts.end_unused_farm_spaces =
                u32::try_from(player.farm.unused_cells().len()).expect("farm size fits u32");
            facts.built_stable_on_action_space = self.state.trace.iter().any(|entry| {
                entry.actor == index
                    && entry.work_turn.event_id == self.state.round_context.work_id
                    && entry.action_use.as_ref().is_some_and(|use_fact| {
                        use_fact
                            .completed_branches
                            .contains(&ActionBranch::BuildStable)
                    })
            });
            facts.built_fences_on_action_space = self.state.trace.iter().any(|entry| {
                entry.actor == index
                    && entry.work_turn.event_id == self.state.round_context.work_id
                    && entry.action_use.as_ref().is_some_and(|use_fact| {
                        use_fact
                            .completed_branches
                            .contains(&ActionBranch::BuildFences)
                    })
            });
        }
    }

    fn accumulation_total(&self, good: Good) -> u32 {
        self.state
            .spaces
            .iter()
            .filter(|space| space.refill.get(&good).copied().unwrap_or(0) > 0)
            .map(|space| space.accumulation.get(&good).copied().unwrap_or(0))
            .sum()
    }
    /// Whether the current decision descends from a normal or card breeding
    /// operation. This remains true through the receive and housing children
    /// created for a birth, whose immediate target is no longer breeding.
    pub(crate) fn resolving_breeding(&self) -> bool {
        let Some(front) = self.state.lifecycle.front() else {
            return false;
        };
        let mut event_id = Some(front.event.operation.event_id);
        let mut visited = std::collections::BTreeSet::new();
        while let Some(id) = event_id {
            if !visited.insert(id) {
                return false;
            }
            let operation = self
                .state
                .lifecycle
                .iter()
                .map(|step| &step.event.operation)
                .chain(
                    self.state
                        .lifecycle_trace
                        .iter()
                        .map(|event| &event.operation),
                )
                .find(|operation| operation.event_id == id);
            let Some(operation) = operation else {
                return false;
            };
            if matches!(
                operation.target.as_str(),
                "harvest-breeding" | "card-breeding"
            ) {
                return true;
            }
            event_id = operation.parent_event_id;
        }
        false
    }

    pub(crate) fn resolving_birth_settlement(&self) -> bool {
        if !self.resolving_breeding() {
            return false;
        }
        self.state.lifecycle.iter().any(|step| {
            let rounds::LifecycleEffect::ApplyHousing { plan, .. } = &step.effect else {
                return false;
            };
            if !plan.released.is_empty() {
                return false;
            }
            // The accepted joint birth layout is a direct child of breeding;
            // ordinary prebirth receipt housing has a different parent.
            self.state
                .lifecycle
                .iter()
                .map(|step| &step.event.operation)
                .chain(
                    self.state
                        .lifecycle_trace
                        .iter()
                        .map(|event| &event.operation),
                )
                .any(|operation| {
                    Some(operation.event_id) == step.event.operation.parent_event_id
                        && matches!(
                            operation.target.as_str(),
                            "harvest-breeding" | "card-breeding"
                        )
                })
        })
    }

    pub(crate) fn owner_and_others_receipts(
        &self,
        owner: usize,
        owner_goods: Inventory,
        other_goods: Inventory,
    ) -> Vec<(usize, Inventory)> {
        let mut receipts = vec![(owner, owner_goods)];
        receipts.extend((0..PLAYER_COUNT).filter_map(|offset| {
            let recipient = (self.state.round_starting_player + offset) % PLAYER_COUNT;
            (recipient != owner).then(|| (recipient, other_goods.clone()))
        }));
        receipts
    }

    pub(crate) fn planted_crop_stack_count(&self, player_index: usize, crop: farm::Crop) -> u32 {
        let player = &self.state.players[player_index];
        player.farm.planted_crop_stack_count(crop)
            + self.planted_card_field_count(player_index, crop)
    }

    fn opponents_with_more_improvements(&self, player: usize) -> u32 {
        if self
            .state
            .card_table
            .rule_source(player, CardId::Prosecutor)
            .is_none()
        {
            return 0;
        }
        let count = |owner| {
            self.state
                .card_table
                .owned(owner)
                .expect("valid seat")
                .iter()
                .filter(|&&card| cards::metadata(card).kind != cards::CardKind::Occupation)
                .count()
        };
        let own = count(player);
        (0..PLAYER_COUNT)
            .filter(|&other| other != player && count(other) > own)
            .count() as u32
    }

    pub(crate) fn card_farm_facts(&self, player: usize) -> cards::FarmFacts {
        let empty_crop_fields = self.empty_crop_field_count(player);
        let grain_plantings = self.planted_crop_stack_count(player, farm::Crop::Grain);
        let unbuilt_fences = self.available_fence_pieces(player, None);
        let planted_card_fields = self.planted_card_field_count(player, farm::Crop::Vegetable);
        let bee_keeper = self
            .state
            .card_table
            .physical_rule_source(player, CardId::BeeKeeper);
        let actor = &self.state.players[player];
        let mixed_card_fields = actor
            .card_crops
            .mixed_fields()
            .filter(|&card| self.state.card_table.rule_source(player, card).is_some())
            .count() as u32;
        let mixed_physical = actor.farm.fields().into_iter().filter(|&cell|
            matches!(actor.farm.field_stacks(cell), [a,b] if a.crop.companion()==Some(b.crop))).count() as u32;
        let player = actor;
        let unused_cells = player.farm.unused_cells();
        let center_three_unused = (1..=3).all(|x| {
            unused_cells.contains(&farm::CellId::new(x, 1).expect("center farm coordinate"))
        });
        cards::FarmFacts {
            five_rings_material: self
                .state
                .card_table
                .rule_source(player.id, CardId::FiveRings)
                .and_then(|source| {
                    self.state
                        .card_animal_states
                        .iter()
                        .find(|state| state.source == source)
                })
                .and_then(|state| match &state.holding {
                    crate::card_animals::CardAnimalHolding::DistinctMarkers { goods } => {
                        goods.iter().copied().next()
                    }
                    _ => None,
                }),
            heatwave_fireplace: false,
            banked_stone: self
                .stored_good_source(player.id, CardId::StoneBank)
                .map_or(0, |source| self.stored_good_remaining(source, Good::Stone)),
            begging_cards: 0,
            owned_sheep: 0,
            opponent_owns_well: false,
            opponents_with_more_improvements: self.opponents_with_more_improvements(player.id),
            back_door_possible: false,
            saxophone_possible: false,
            pig_wallow_possible: false,
            extra_person_placement_possible: false,
            placed_family_members: None,
            owned_bielefeld_cards: None,
            linen_weaver_original_holder: self
                .state
                .card_table
                .linen_weaver_original_holder(player.id),
            vampire_right_accumulation: false,
            white_brazilian_stable_available: false,
            remodeling_possible: None,
            built_stables: player.farm.built_stable_count() as u32,
            has_bee_stable: bee_keeper.is_some_and(|source| player.farm.has_bee_stable(source)),
            unfenced_stables: player.farm.unfenced_stable_count(),
            family_members: player.family_count() as u32,
            eligible_family_action: false,
            remaining_harvests_at_most_players: false,
            normal_growth_space_in_play: false,
            vacant_family_rooms: (player.farm.family_room_count() as u32
                + self.carpenter_family_rooms(player.id))
            .saturating_sub(player.room_occupant_count() as u32),
            unused_cells: unused_cells.len() as u32,
            unused_house_neighbors: 0,
            vegetable_fields: player.farm.planted_field_count(farm::Crop::Vegetable),
            card_vegetable_fields: planted_card_fields,
            fields: player.farm.fields().len() as u32,
            additional_crop_fields: player.farm.planted_crop_stack_count(farm::Crop::Grain)
                - player.farm.planted_field_count(farm::Crop::Grain),
            empty_crop_fields,
            empty_physical_fields: player.farm.empty_fields().len() as u32,
            animal_species: [Good::Sheep, Good::Boar, Good::Cattle]
                .into_iter()
                .filter(|g| player.inventory.get(g).copied().unwrap_or(0) > 0)
                .count() as u32,
            total_animals: [Good::Sheep, Good::Boar, Good::Cattle]
                .into_iter()
                .map(|good| player.inventory.get(&good).copied().unwrap_or(0))
                .fold(0, u32::saturating_add),
            house_material: player.farm.material(),
            rooms: player.farm.room_count() as u32,
            pastures: player.farm.pastures().len() as u32,
            planted_fields: player.farm.planted_field_count(farm::Crop::Grain)
                + player.farm.planted_field_count(farm::Crop::Vegetable)
                - mixed_physical,
            mixed_crop_fields: mixed_physical + mixed_card_fields,
            grain_fields: player.farm.planted_field_count(farm::Crop::Grain),
            grain_plantings,
            temporary_grain_fields: player.farm.temporary_grain_fields().count() as u32,
            planted_grain: player.farm.crops().get(&Good::Grain).copied().unwrap_or(0),
            card_planted_grain: player
                .card_crops
                .goods()
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0),
            center_three_unused,
            unbuilt_fences,
        }
    }
    pub(crate) fn card_play_conditions(
        &self,
        player: usize,
        occupation_food_cost: Option<u32>,
    ) -> CardPlayConditions {
        let actor = &self.state.players[player];
        CardPlayConditions {
            occupation_food_cost,
            farm: self.card_farm_facts(player),
            owner_on_fishing: actor.people().into_iter().any(|worker| {
                actor
                    .person_location(worker)
                    .and_then(|location| location.as_deref())
                    == Some("fishing")
            }),
        }
    }
    fn returnable_empty_fields(
        &self,
        player: usize,
        card: CardId,
    ) -> impl Iterator<Item = farm::CellId> + '_ {
        let farm = &self.state.players[player].farm;
        farm.empty_fields().into_iter().filter(move |&field| {
            farm.return_empty_field(field)
                .is_ok_and(|after| match card {
                    CardId::AbandonedWillow => true,
                    CardId::PigWallow => after
                        .single_cell_fence_plans(self.available_fence_pieces(player, None))
                        .next()
                        .is_some(),
                    _ => false,
                })
        })
    }
    pub(crate) fn card_farm_facts_for_play(&self, player: usize, card: CardId) -> cards::FarmFacts {
        let mut farm = self.card_farm_facts(player);
        self.fill_card_specific_farm_facts(player, card, &mut farm, self.state.pending.as_ref());
        farm
    }
    fn fill_card_specific_farm_facts(
        &self,
        player: usize,
        card: CardId,
        farm: &mut cards::FarmFacts,
        pending: Option<&Pending>,
    ) {
        if card == CardId::LoveGarden {
            farm.normal_growth_space_in_play =
                self.round_card_is_revealed(crate::future_rounds::NORMAL_GROWTH_SPACE);
        }
        if card == CardId::LionsMound {
            farm.remaining_harvests_at_most_players =
                self.remaining_full_harvests() as usize <= self.state.players.len();
        }
        if card == CardId::PigWallow {
            farm.pig_wallow_possible = self.returnable_empty_fields(player, card).next().is_some();
        }
        if card == CardId::AbandonedWillow {
            farm.empty_physical_fields = self.returnable_empty_fields(player, card).count() as u32;
        }
        if card == CardId::GardenWood {
            farm.unused_house_neighbors = self.state.players[player].farm.unused_house_neighbors();
        }
        if card == CardId::Saxophone {
            farm.saxophone_possible = self.saxophone_first_person_board(player).is_some();
        }
        if matches!(card, CardId::StorageShed | CardId::EmergencyHousing) {
            farm.built_stables = self.state.players[player].farm.removable_stables().count() as u32;
        }
        if card == CardId::BackDoor {
            farm.back_door_possible = !self.back_door_people(player).is_empty();
        }
        if card == CardId::Cypress {
            farm.eligible_family_action = self.state.phase == Phase::Work
                && pending.map_or_else(
                    || self.has_available_family(player),
                    |pending| {
                        matches!(
                            self.acting_worker_for_pending(player, pending),
                            Some(WorkerRef::Family { .. })
                        )
                    },
                );
        }
        if card == CardId::CarriageTrip {
            farm.extra_person_placement_possible =
                !self.carriage_placement_options(player, card).is_empty();
        }
        if card == CardId::StuckCart {
            farm.placed_family_members = self.stuck_cart_placed_family(player);
        }
        if card == CardId::NoPotato {
            farm.begging_cards = self.state.players[player].begging;
        }
        if card == CardId::MarlyMachine {
            farm.opponent_owns_well =
                (0..PLAYER_COUNT)
                    .filter(|&other| other != player)
                    .any(|other| {
                        self.state.card_table.owned(other).is_ok_and(|cards| {
                            cards.iter().copied().any(cards::is_well_improvement)
                        })
                    });
        }
        if card == CardId::LaGraceFountain {
            farm.owned_sheep = self.state.players[player]
                .inventory
                .get(&Good::Sheep)
                .copied()
                .unwrap_or(0);
        }
        if card == CardId::Conspiracy {
            farm.owned_bielefeld_cards = Some(self.state.card_table.owned_bielefeld_count(player));
        }
        if card == CardId::Vampire {
            farm.vampire_right_accumulation = self.vampire_accumulation(player).is_some();
        }
        if card == CardId::WhiteBrazilian {
            farm.white_brazilian_stable_available =
                !self.white_brazilian_stable_sites(player).is_empty();
        }
        if card == CardId::Remodeling {
            farm.remodeling_possible = Some(crate::remodeling::has_remodel_choice(
                &self.state.players[player].farm,
            ));
        }
    }
    pub(crate) fn card_play_conditions_for(
        &self,
        player: usize,
        card: CardId,
        occupation_food_cost: Option<u32>,
    ) -> CardPlayConditions {
        self.card_play_conditions_with_pending(
            player,
            card,
            occupation_food_cost,
            self.state.pending.as_ref(),
        )
    }

    pub(crate) fn vampire_accumulation(&self, player: usize) -> Option<Inventory> {
        let trace = self
            .state
            .trace
            .get(self.state.round_context.work_trace_start..)?;
        let active_turn = self
            .state
            .pending
            .as_ref()
            .and_then(Pending::worker_action)
            .map(|pending| pending.work_turn_event_id);
        let previous = trace.iter().rev().find(|entry| {
            entry.stage == Stage::Handoff
                && entry.work_turn.parent_event_id.is_none()
                && active_turn != Some(entry.work_turn.event_id)
        })?;
        let right = (player + PLAYER_COUNT - 1) % PLAYER_COUNT;
        if previous.actor != right
            || self
                .state
                .lifecycle_trace
                .iter()
                .rev()
                .take_while(|entry| entry.round == self.state.round)
                .any(|entry| {
                    matches!(entry.result, Some(LifecycleResult::WorkTurnSkipped { .. }))
                        && entry
                            .operation
                            .parent_event_id
                            .is_some_and(|turn| turn > previous.work_turn.event_id)
                })
        {
            return None;
        }
        let cause = previous.action_cause?;
        let space = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == previous.space && !space.refill.is_empty())?;
        let taken = trace.iter().rev().find(|entry| {
            entry.stage == Stage::GoodsTakeAfter
                && entry.action_cause == Some(cause)
                && entry.actor == right
        })?;
        let mut goods = Inventory::new();
        for bundle in &taken.goods {
            if bundle.base
                && matches!(&bundle.from, GoodsSource::ActionSpace { space: source } if source == &space.id)
            {
                add_goods(&mut goods, &bundle.goods);
            }
        }
        Some(goods)
    }
    fn card_play_conditions_with_pending(
        &self,
        player: usize,
        card: CardId,
        occupation_food_cost: Option<u32>,
        pending: Option<&Pending>,
    ) -> CardPlayConditions {
        let mut conditions = self.card_play_conditions(player, occupation_food_cost);
        self.fill_card_specific_farm_facts(player, card, &mut conditions.farm, pending);
        conditions.farm.heatwave_fireplace = pending.is_some_and(|active| {
            matches!(
                active.granted_action,
                Some(cards::GrantedAction::HeatwaveCooking)
            ) && matches!(
                active.completion,
                PendingCompletion::ImmediateCardEffect { .. }
            ) && active.suspended_pending.as_ref().is_some_and(|parent| {
                parent.player == player
                    && parent
                        .card_play
                        .as_ref()
                        .is_some_and(|play| play.card() == CardId::Heatwave)
                    && self
                        .state
                        .card_table
                        .physical_rule_source(player, CardId::Heatwave)
                        .is_some_and(|source| {
                            Some(source.activation_event_id) == parent.card_event_id
                        })
            })
        });
        conditions
    }
    pub(crate) fn queue_card_receipts(
        &mut self,
        card: CardId,
        activation_event_id: u64,
        cause_event_id: u64,
        receipts: Vec<(usize, Inventory)>,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        self.queue_card_receipts_from(
            card,
            activation_event_id,
            cause_event_id,
            receipts
                .into_iter()
                .map(|(player, goods)| (player, goods, GoodsSource::GeneralStock)),
            action_cause,
        )
    }
    pub(crate) fn queue_card_receipts_from(
        &mut self,
        card: CardId,
        activation_event_id: u64,
        cause_event_id: u64,
        receipts: impl IntoIterator<Item = (usize, Inventory, GoodsSource)>,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let mut steps = std::collections::VecDeque::new();
        for (player, goods, from) in receipts {
            let operation = self.operation("goods-receive", Some(cause_event_id))?;
            let bundle_id = self.allocate_id()?;
            let first = steps.len();
            Self::queue_operation(
                &mut steps,
                self.state.phase,
                self.state.round,
                &operation,
                Some(player),
                rounds::LifecycleEffect::ReceiveImmediateCard {
                    player,
                    bundle_id,
                    card,
                    activation_event_id,
                    goods: goods.clone(),
                },
            );
            for step in steps.iter_mut().skip(first) {
                step.event.action_cause = action_cause;
                step.event.subject = Some(LifecycleSubject::ImmediateCardReceipt {
                    bundle_id,
                    card,
                    activation_event_id,
                    from: from.clone(),
                    goods: goods.clone(),
                });
            }
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }

    fn queue_future_food_choice(
        &mut self,
        player: usize,
        activation: u64,
        parent: u64,
        cause: Option<ActionUseCause>,
    ) {
        let mut options: Vec<_> = self
            .state
            .card_table
            .reservations()
            .filter_map(|r| r.future_food(player, self.state.round))
            .map(|target| ImmediateCardOption::StoreFutureFood { target })
            .collect();
        if !options.is_empty() {
            options.push(ImmediateCardOption::KeepFutureFood);
            self.queue_immediate_card_choice(
                player,
                CardId::AngryDuck,
                activation,
                options,
                parent,
                cause,
            );
        }
    }
    fn queue_franki_stones(
        &mut self,
        player: usize,
        activation_event_id: u64,
        parent_event_id: u64,
        cause: Option<ActionUseCause>,
    ) {
        let sites = self.state.players[player].farm.construction_empty_cells();
        if sites.is_empty() {
            return;
        }
        let options = sites
            .into_iter()
            .map(|cell| ImmediateCardOption::FrankiStone { cell })
            .chain([ImmediateCardOption::FinishFrankiStones])
            .collect();
        self.queue_immediate_card_choice(
            player,
            CardId::FrankiPile,
            activation_event_id,
            options,
            parent_event_id,
            cause,
        );
    }

    fn camembert_food_options(&self, activation_event_id: u64) -> Vec<ImmediateCardOption> {
        let chosen: std::collections::BTreeSet<_> = self
            .state
            .lifecycle_trace
            .iter()
            .filter_map(|event| {
                if event.operation.event_id != activation_event_id || event.boundary.is_some() {
                    return None;
                }
                match event.result.as_ref()? {
                    LifecycleResult::ImmediateCardChoice {
                        source_card: CardId::Camembert,
                        option: ImmediateCardOption::DistributeVisitorFood { space },
                    } => Some(space.as_str()),
                    _ => None,
                }
            })
            .collect();
        if chosen.len() == 3 {
            return vec![];
        }
        self.next_visitor_food_destinations()
            .into_iter()
            .filter(|space| !chosen.contains(space.as_str()))
            .map(|space| ImmediateCardOption::DistributeVisitorFood { space })
            .collect()
    }

    fn park_cemetery_stone(&self) -> u32 {
        self.state
            .spaces
            .iter()
            .find(|space| space.id == "plow_field")
            .and_then(|space| space.accumulation.get(&Good::Stone))
            .copied()
            .unwrap_or_default()
    }

    pub(crate) fn park_cemetery_can_discard(&self, player: usize) -> bool {
        self.state
            .card_table
            .physical_rule_source(player, CardId::ParkCemetery)
            .is_some()
            && !self
                .state
                .card_table
                .pawned_improvements()
                .contains(&CardId::ParkCemetery)
            && self.park_cemetery_stone() == 0
            && !self.state.mail_lots.iter().any(|lot| {
                lot.space == "plow_field"
                    && lot.goods.get(&Good::Stone).is_some_and(|&count| count > 0)
            })
    }

    pub(crate) fn queue_park_cemetery_visit(&mut self, pending: &Pending) -> Result<(), RuleError> {
        if pending.space != "plow_field" || self.park_cemetery_stone() == 0 {
            return Ok(());
        }
        let Some(source) = self
            .state
            .card_table
            .successful_plays()
            .filter(|play| play.card == CardId::ParkCemetery)
            .last()
        else {
            return Ok(());
        };
        let operation = self.operation("park-cemetery-stone", Some(pending.action_event_id))?;
        let mut step = rounds::LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &operation,
            None,
            Some(pending.player),
            rounds::LifecycleEffect::AwaitImmediateCardChoice {
                player: pending.player,
                source_card: source.card,
                activation_event_id: source.event_id,
                options: [false, true]
                    .map(|take| ImmediateCardOption::ParkCemeteryStone { take })
                    .to_vec(),
            },
        );
        step.event.action_cause = pending.action_cause();
        self.state.lifecycle.push_back(step);
        Ok(())
    }

    fn choose_park_cemetery_stone(
        &mut self,
        player: usize,
        card: CardId,
        activation: u64,
        take: bool,
    ) -> Result<(), RuleError> {
        if card != CardId::ParkCemetery
            || self.park_cemetery_stone() == 0
            || !self
                .state
                .card_table
                .successful_plays()
                .any(|play| play.card == card && play.event_id == activation)
        {
            return Err(RuleError::InvalidDecision(
                "Park Cemetery no longer has an available stone".into(),
            ));
        }
        let pending = self
            .state
            .pending
            .as_mut()
            .filter(|pending| {
                pending.player == player
                    && pending.stage == Stage::ActionChoice
                    && pending.space == "plow_field"
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("Park Cemetery requires its current plow action".into())
            })?;
        if take {
            let bundle = pending
                .bundles
                .iter_mut()
                .find(|bundle| {
                    matches!(&bundle.from,
                GoodsSource::ActionSpace { space } if space == "plow_field")
                })
                .ok_or_else(|| {
                    RuleError::InvalidDecision("Park Cemetery lost its take bundle".into())
                })?;
            bundle.goods = goods(&[(Good::Stone, 1)]);
            let selected = bundle.clone();
            pending.bundles = vec![selected];
            pending.stage = Stage::GoodsTakeBefore;
        } else {
            pending.bundles.clear();
            pending.take_event_id = None;
        }
        Ok(())
    }

    pub(crate) fn stroller_stock(&self, player: usize, activation_event_id: u64) -> Vec<Good> {
        self.state
            .lifecycle_trace
            .iter()
            .filter_map(|event| match event.result.as_ref()? {
                LifecycleResult::ImmediateCardChoice {
                    source_card: CardId::Stroller,
                    option: ImmediateCardOption::StrollerMaterial { good },
                } if event.actor == Some(player)
                    && event.operation.event_id == activation_event_id =>
                {
                    Some(*good)
                }
                _ => None,
            })
            .collect()
    }

    fn queue_stroller_stock(
        &mut self,
        player: usize,
        activation_event_id: u64,
        parent_event_id: u64,
        action_cause: Option<ActionUseCause>,
    ) {
        let materials = [Good::Wood, Good::Clay, Good::Reed, Good::Stone];
        let chosen = self.stroller_stock(player, activation_event_id);
        let remaining = (cards::STROLLER_STOCK_SIZE as usize).saturating_sub(chosen.len());
        if remaining == 0 {
            return;
        }
        let missing = materials
            .iter()
            .filter(|good| !chosen.contains(good))
            .count();
        let options = materials
            .into_iter()
            .filter(|good| remaining > missing || !chosen.contains(good))
            .map(|good| ImmediateCardOption::StrollerMaterial { good })
            .collect();
        self.queue_immediate_card_choice(
            player,
            CardId::Stroller,
            activation_event_id,
            options,
            parent_event_id,
            action_cause,
        );
    }

    fn queue_writing_maniac_occupations(
        &mut self,
        player: usize,
        activation_event_id: u64,
        parent_event_id: u64,
        action_cause: Option<ActionUseCause>,
    ) {
        let hand = self.state.card_table.hand(player).expect("valid player");
        let slots = crate::card_table::WRITING_MANIAC_ROUNDS
            .into_iter()
            .filter(|&round| {
                round > self.state.round
                    && !self
                        .state
                        .card_table
                        .writing_maniac_occupations()
                        .iter()
                        .any(|entry| entry.owner == player && entry.round == round)
            });
        let options: Vec<_> = slots
            .flat_map(|round| {
                hand.iter()
                    .enumerate()
                    .filter(|&(_, &card)| cards::metadata(card).kind == cards::CardKind::Occupation)
                    .map(
                        move |(position, _)| ImmediateCardOption::WritingManiacSlot {
                            round,
                            position,
                        },
                    )
            })
            .collect();
        if !options.is_empty() {
            self.queue_immediate_card_choice(
                player,
                CardId::WritingManiac,
                activation_event_id,
                options,
                parent_event_id,
                action_cause,
            );
        }
    }

    pub(crate) fn queue_immediate_card_choice(
        &mut self,
        player: usize,
        source_card: CardId,
        activation_event_id: u64,
        options: Vec<ImmediateCardOption>,
        parent_event_id: u64,
        action_cause: Option<ActionUseCause>,
    ) {
        if source_card == CardId::FamilyPlanner && self.free_family_pieces(player) == 0 {
            return;
        }
        let operation = OperationRef {
            event_id: activation_event_id,
            parent_event_id: Some(parent_event_id),
            target: "card-play".into(),
        };
        let available_stables = (source_card == CardId::StableDeliveryman)
            .then(|| self.available_stable_pieces(player, &self.state.players[player].farm, None));
        let options: Vec<_> = options
            .into_iter()
            .filter(|option| match option {
                ImmediateCardOption::BeggingLetterCard { .. } => false,
                ImmediateCardOption::FrankiStone { .. }
                | ImmediateCardOption::FinishFrankiStones => true,
                ImmediateCardOption::ContributeOccupation { .. }
                | ImmediateCardOption::KeepGeodeMinor { .. }
                | ImmediateCardOption::StockMarketSquare { .. }
                | ImmediateCardOption::KeepDrawnResource { .. }
                | ImmediateCardOption::PlaceChiselArrow { .. }
                | ImmediateCardOption::ParlorRoom { .. }
                | ImmediateCardOption::StoreFutureFood { .. }
                | ImmediateCardOption::KeepFutureFood
                | ImmediateCardOption::SpittoonNeighbor { .. }
                | ImmediateCardOption::FarmLawyerRecipient { .. }
                | ImmediateCardOption::MarkNeighborCell { .. }
                | ImmediateCardOption::FishPondSite { .. }
                | ImmediateCardOption::Cosmography { .. }
                | ImmediateCardOption::ReturnEmptyField { .. }
                | ImmediateCardOption::MarkActionSpace { .. }
                | ImmediateCardOption::MarkIntersection { .. }
                | ImmediateCardOption::DistributeVisitorFood { .. }
                | ImmediateCardOption::BackDoorFamily { .. }
                | ImmediateCardOption::CarriageBoardPlacement { .. }
                | ImmediateCardOption::CarriageCardPlacement { .. }
                | ImmediateCardOption::LeaveWildAnimals
                | ImmediateCardOption::TakeWildAnimal { .. }
                | ImmediateCardOption::RaspberrySites { .. }
                | ImmediateCardOption::PlaceTulipFood { .. }
                | ImmediateCardOption::MedalCategory { .. }
                | ImmediateCardOption::Receive { .. }
                | ImmediateCardOption::ScheduleGoods { .. }
                | ImmediateCardOption::StrollerMaterial { .. }
                | ImmediateCardOption::DebtCollectorRound { .. }
                | ImmediateCardOption::WritingManiacSlot { .. }
                | ImmediateCardOption::HarvestCropRotatorField { .. }
                | ImmediateCardOption::ReserveFamily { .. }
                | ImmediateCardOption::PlaceMail { .. }
                | ImmediateCardOption::RetireFamily { .. }
                | ImmediateCardOption::AcceptSpinningMillFood { .. }
                | ImmediateCardOption::ParkCemeteryStone { .. } => true,
                ImmediateCardOption::StoreKitchenTableFood => false,
                ImmediateCardOption::ReserveStableDeliveries { rounds } => {
                    available_stables.is_some_and(|pieces| rounds.len() <= pieces)
                }
                ImmediateCardOption::WinterDeadwood { keep } => {
                    !keep
                        || self.state.players[player]
                            .inventory
                            .get(&Good::Wood)
                            .copied()
                            .unwrap_or(0)
                            > 0
                }
                ImmediateCardOption::DiscardBegging { amount } => {
                    *amount > 0 && *amount <= self.state.players[player].begging
                }
            })
            .collect();
        if available_stables == Some(0) {
            return;
        }
        self.state.lifecycle.push_front(rounds::LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &operation,
            None,
            Some(player),
            rounds::LifecycleEffect::AwaitImmediateCardChoice {
                player,
                source_card,
                activation_event_id,
                options,
            },
        ));
        self.state
            .lifecycle
            .front_mut()
            .expect("queued immediate choice")
            .event
            .action_cause = action_cause;
    }

    pub(crate) fn fence_marker_choice_observation(
        &self,
    ) -> Option<rounds::FenceMarkerChoiceObservation> {
        let rounds::LifecycleEffect::AwaitFenceMarker {
            player,
            source_card,
        } = self.state.lifecycle.front()?.effect
        else {
            return None;
        };
        Some(rounds::FenceMarkerChoiceObservation {
            player,
            source_card,
            spaces: self
                .state
                .spaces
                .iter()
                .map(|space| space.id.clone())
                .collect(),
        })
    }

    pub(crate) fn choose_fence_marker(
        &mut self,
        player: usize,
        source_card: CardId,
        space: String,
    ) -> Result<(), RuleError> {
        let choice = self.fence_marker_choice_observation().ok_or_else(|| {
            RuleError::InvalidDecision("fence marker is not awaiting placement".into())
        })?;
        if player != choice.player {
            return Err(RuleError::WrongPlayer {
                expected: choice.player,
                actual: player,
            });
        }
        if source_card != choice.source_card
            || !choice.spaces.contains(&space)
            || self.available_fence_pieces(player, None) == 0
        {
            return Err(RuleError::InvalidDecision(
                "invalid fence marker source or current action space".into(),
            ));
        }
        self.state
            .card_table
            .place_fence_marker(player, source_card, space.clone())
            .map_err(card_error)?;
        let mut marker = self
            .state
            .lifecycle
            .pop_front()
            .expect("observed fence marker choice");
        marker.event.result = Some(LifecycleResult::FenceMarkerPlacement { source_card, space });
        self.state.lifecycle_trace.push(marker.event);
        self.refresh_lifecycle_state();
        Ok(())
    }

    pub(crate) fn immediate_card_choice_observation(
        &self,
    ) -> Option<ImmediateCardChoiceObservation> {
        self.immediate_card_choice_with_viewer(None)
    }

    pub(crate) fn immediate_card_choice_for(
        &self,
        viewer: usize,
    ) -> Option<ImmediateCardChoiceObservation> {
        self.immediate_card_choice_with_viewer(Some(viewer))
    }

    fn immediate_card_choice_with_viewer(
        &self,
        viewer: Option<usize>,
    ) -> Option<ImmediateCardChoiceObservation> {
        if let rounds::LifecycleEffect::AwaitBeggingLetter { exchange } =
            &self.state.lifecycle.front()?.effect
        {
            let player = exchange.actor();
            let (options, cards) = self.begging_letter_choices(exchange);
            return Some(ImmediateCardChoiceObservation {
                player,
                source_card: CardId::BeggingLetter,
                options: if viewer.is_none_or(|viewer| viewer == player) {
                    options
                } else {
                    vec![]
                },
                private_cards: if viewer == Some(player) {
                    cards
                } else {
                    vec![]
                },
            });
        }
        let rounds::LifecycleEffect::AwaitImmediateCardChoice {
            player,
            source_card,
            options,
            ..
        } = &self.state.lifecycle.front()?.effect
        else {
            return None;
        };
        let mut options = options.clone();
        if *source_card == CardId::FamilyPlanner {
            let available = self.free_family_pieces(*player) as usize;
            options.retain(|option| {
                !matches!(option, ImmediateCardOption::ReserveFamily { rounds } if rounds.len() > available)
            });
        }
        let private = matches!(*source_card, CardId::WritingManiac | CardId::MeetingPost);
        Some(ImmediateCardChoiceObservation {
            player: *player,
            source_card: *source_card,
            options: if private && viewer.is_some_and(|viewer| viewer != *player) {
                vec![]
            } else {
                options
            },
            private_cards: if *source_card == CardId::MeetingPost && viewer == Some(*player) {
                self.meeting_post_hand(*player)
            } else if *source_card == CardId::Geode && viewer == Some(*player) {
                self.state
                    .card_table
                    .activation(CardId::Geode)
                    .and_then(|activation| self.geode_draw_for_play(*player, activation.event_id))
                    .unwrap_or_default()
                    .to_vec()
            } else if *source_card == CardId::WritingManiac && viewer == Some(*player) {
                self.state
                    .card_table
                    .hand(*player)
                    .ok()?
                    .iter()
                    .copied()
                    .collect()
            } else {
                vec![]
            },
        })
    }

    pub(crate) fn choose_immediate_card_effect(
        &mut self,
        player: usize,
        source_card: CardId,
        option: ImmediateCardOption,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if option == ImmediateCardOption::StoreKitchenTableFood {
            if source_card != CardId::KitchenTable {
                return Err(RuleError::InvalidDecision(
                    "invalid Kitchen Table source".into(),
                ));
            }
            return self.store_food_instead_of_baking(player);
        }
        let choice = self.immediate_card_choice_observation().ok_or_else(|| {
            RuleError::InvalidDecision("an immediate card effect is not awaiting a choice".into())
        })?;
        if player != choice.player {
            return Err(RuleError::WrongPlayer {
                expected: choice.player,
                actual: player,
            });
        }
        if source_card != choice.source_card {
            return Err(RuleError::InvalidDecision(
                "immediate card effect source does not match the pending card".into(),
            ));
        }
        if !choice.options.contains(&option) {
            return Err(RuleError::InvalidDecision(
                "immediate card effect option is not available".into(),
            ));
        }

        if let ImmediateCardOption::BeggingLetterCard { position } = option {
            return self.choose_begging_letter_card(player, position);
        }
        let mut marker = self
            .state
            .lifecycle
            .pop_front()
            .expect("observed immediate-card choice marker");
        let rounds::LifecycleEffect::AwaitImmediateCardChoice {
            activation_event_id,
            ..
        } = marker.effect
        else {
            unreachable!("observation matched immediate-card choice")
        };
        marker.event.result = Some(
            if let ImmediateCardOption::ContributeOccupation { position } = option {
                let card = self
                    .meeting_post_hand(player)
                    .get(position)
                    .copied()
                    .ok_or_else(|| {
                        RuleError::InvalidDecision(
                            "occupation has left the contributor's hand".into(),
                        )
                    })?;
                self.state
                    .card_table
                    .contribute_meeting_occupation(player, card)
                    .map_err(card_error)?;
                self.undo = None;
                LifecycleResult::MeetingPostContribution { card }
            } else {
                LifecycleResult::ImmediateCardChoice {
                    source_card,
                    option: option.clone(),
                }
            },
        );
        let action_cause = marker.event.action_cause;
        let parent_event_id = marker.event.operation.parent_event_id;
        let operation = marker.event.operation.clone();
        self.state.lifecycle_trace.push(marker.event);
        match option {
            ImmediateCardOption::ContributeOccupation { .. } => {
                self.queue_meeting_contribution(
                    Some(player),
                    activation_event_id,
                    parent_event_id.expect("Meeting Post's card play"),
                    action_cause,
                )?;
            }
            ImmediateCardOption::KeepGeodeMinor { position } if source_card == CardId::Geode => {
                self.keep_geode_minor(player, activation_event_id, position)?;
            }
            ImmediateCardOption::KeepGeodeMinor { .. } => {
                return Err(RuleError::InvalidDecision(
                    "minor selection requires Geode".into(),
                ));
            }
            ImmediateCardOption::StockMarketSquare { goods } => {
                self.stock_market_square(player, source_card, activation_event_id, goods)?;
            }
            ImmediateCardOption::KeepDrawnResource { good } => {
                self.keep_contortionist_resource(player, &operation, good)?
            }
            ImmediateCardOption::PlaceChiselArrow { space } => {
                self.place_chisel_arrow(player, activation_event_id, space)?;
            }
            ImmediateCardOption::KeepFutureFood => {}
            ImmediateCardOption::StoreFutureFood { target } => {
                let source = self
                    .state
                    .card_table
                    .rule_source(player, CardId::AngryDuck)
                    .filter(|s| {
                        source_card == CardId::AngryDuck
                            && s.activation_event_id() == activation_event_id
                    })
                    .ok_or_else(|| {
                        RuleError::InvalidDecision(
                            "future food requires the current Angry Duck play".into(),
                        )
                    })?;
                self.state
                    .card_table
                    .take_future_food(player, self.state.round, target)
                    .map_err(card_error)?;
                if let Some(state) = self
                    .state
                    .card_animal_states
                    .iter_mut()
                    .find(|s| s.source == source)
                {
                    let card_animals::CardAnimalHolding::StoredGoods { goods: stock } =
                        &mut state.holding
                    else {
                        return Err(RuleError::InvalidDecision(
                            "invalid Angry Duck stock".into(),
                        ));
                    };
                    let n = stock.entry(Good::Food).or_default();
                    *n = n
                        .checked_add(1)
                        .ok_or_else(|| RuleError::InvalidDecision("stored food overflow".into()))?;
                } else {
                    self.state.card_animal_states.push(CardAnimalState {
                        source,
                        holding: card_animals::CardAnimalHolding::StoredGoods {
                            goods: goods(&[(Good::Food, 1)]),
                        },
                    });
                }
                self.queue_future_food_choice(
                    player,
                    activation_event_id,
                    parent_event_id.expect("card play parent"),
                    action_cause,
                );
            }
            ImmediateCardOption::FrankiStone { cell } => {
                let source = self
                    .state
                    .card_table
                    .physical_rule_source(player, CardId::FrankiPile)
                    .filter(|source| source.activation_event_id == activation_event_id)
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("Franki Pile lost its active play".into())
                    })?;
                let actor = &mut self.state.players[player];
                actor.farm = actor
                    .farm
                    .place_franki_stone(cell, source)
                    .map_err(|error| RuleError::InvalidFarmPlan(error.to_string()))?;
                self.queue_franki_stones(
                    player,
                    activation_event_id,
                    parent_event_id.expect("card action"),
                    action_cause,
                );
            }
            ImmediateCardOption::FinishFrankiStones => {}
            ImmediateCardOption::StoreKitchenTableFood => {
                unreachable!("baking alternative handled before immediate choices")
            }
            ImmediateCardOption::ParkCemeteryStone { take } => {
                self.choose_park_cemetery_stone(player, source_card, activation_event_id, take)?;
            }
            ImmediateCardOption::WinterDeadwood { keep } => {
                let source = self
                    .state
                    .card_table
                    .physical_rule_source(player, CardId::WinterDeadwood)
                    .filter(|source| {
                        source.card == source_card
                            && source.activation_event_id == activation_event_id
                    })
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("Winter Deadwood lost its card play".into())
                    })?;
                if keep {
                    let pending = self
                        .state
                        .pending
                        .as_mut()
                        .filter(|pending| {
                            pending.player == player
                                && pending.card_event_id == Some(activation_event_id)
                                && pending.stage == Stage::CardDisposition
                        })
                        .ok_or_else(|| {
                            RuleError::InvalidDecision(
                                "Winter Deadwood lost its disposition".into(),
                            )
                        })?;
                    pending.stage = Stage::CardAfter;
                    let offer = crate::table_conversions::TableConversionObservation {
                        player,
                        offer: crate::table_conversions::TableConversionRef {
                            opportunity_event_id: activation_event_id,
                            source: action_spaces::CardActionSpaceRef {
                                card: source.card,
                                owner: source.owner,
                                activation_event_id,
                            },
                        },
                        input: goods(&[(Good::Wood, 1)]),
                        output: Inventory::new(),
                        bonus_points: 1,
                    };
                    self.queue_selected_table_conversion(offer, action_cause)?;
                } else {
                    self.queue_card_receipts(
                        source.card,
                        activation_event_id,
                        activation_event_id,
                        vec![(player, goods(&[(Good::Wood, 1)]))],
                        action_cause,
                    )?;
                }
            }
            ImmediateCardOption::BeggingLetterCard { .. } => {
                unreachable!("letter choice handled above")
            }
            ImmediateCardOption::AcceptSpinningMillFood { accept } => {
                self.resolve_spinning_mill_food(
                    player,
                    source_card,
                    activation_event_id,
                    action_cause,
                    accept,
                )?;
            }
            ImmediateCardOption::PlaceMail { good, space } => {
                let source = self
                    .state
                    .card_table
                    .successful_plays()
                    .find(|source| {
                        source.card == source_card
                            && source.owner == player
                            && source.event_id == activation_event_id
                    })
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("mail placement lost its card play".into())
                    })?;
                self.place_mail(source, good, space)?;
                self.queue_mail_placement(
                    source,
                    parent_event_id.expect("immediate choice parent"),
                    action_cause,
                );
            }
            ImmediateCardOption::FarmLawyerRecipient { player: recipient } => {
                if source_card != CardId::FarmLawyer
                    || self.farm_lawyer_recipient(player, activation_event_id)? != recipient
                {
                    return Err(RuleError::InvalidDecision(
                        "Farm Lawyer recipient changed".into(),
                    ));
                }
                let food = |seat: usize| {
                    self.state.players[seat]
                        .inventory
                        .get(&Good::Food)
                        .copied()
                        .unwrap_or(0)
                        .saturating_add(self.personal_supply_card_food(seat))
                };
                let difference = food(recipient).saturating_sub(food(player));
                if difference > 0 {
                    self.queue_card_receipts(
                        source_card,
                        activation_event_id,
                        activation_event_id,
                        vec![(player, goods(&[(Good::Food, difference)]))],
                        action_cause,
                    )?;
                }
            }
            ImmediateCardOption::SpittoonNeighbor { player: neighbor } => {
                let payer = self.spittoon_neighbor(player, activation_event_id)?;
                if source_card != CardId::Spittoon || payer != neighbor {
                    return Err(RuleError::InvalidDecision(
                        "invalid Spittoon neighbor".into(),
                    ));
                }
                let available = self.spittoon_food(neighbor);
                if available > 0 {
                    self.queue_card_receipts_from(
                        source_card,
                        activation_event_id,
                        activation_event_id,
                        [(
                            player,
                            goods(&[(Good::Food, available)]),
                            GoodsSource::PlayerStock { player: neighbor },
                        )],
                        action_cause,
                    )?;
                }
            }
            ImmediateCardOption::Cosmography { markers } => {
                if source_card != CardId::Cosmographer
                    || self
                        .stored_good_source(player, source_card)
                        .is_none_or(|source| source.event_id != activation_event_id)
                    || !self.state.card_table.effect_is_active(source_card)
                {
                    return Err(RuleError::InvalidDecision(
                        "Cosmographer placement source changed".into(),
                    ));
                }
                let farm = &mut self.state.players[player].farm;
                *farm = farm
                    .place_cosmography(markers)
                    .map_err(|err| RuleError::InvalidFarmPlan(err.to_string()))?;
            }
            ImmediateCardOption::ParlorRoom { cell } => {
                if source_card != CardId::Parlor {
                    return Err(RuleError::InvalidDecision(
                        "room conversion requires Parlor".into(),
                    ));
                }
                if let Some(cell) = cell {
                    let farm = &mut self.state.players[player].farm;
                    *farm = farm
                        .convert_room_to_stone(cell)
                        .map_err(|err| RuleError::InvalidFarmPlan(err.to_string()))?;
                }
            }
            ImmediateCardOption::MarkNeighborCell { owner, cell } => {
                if owner >= PLAYER_COUNT
                    || (owner + 1) % PLAYER_COUNT != player
                    || !self.state.card_table.successful_plays().any(|play| {
                        play.card == source_card
                            && play.owner == owner
                            && play.event_id == activation_event_id
                    })
                {
                    return Err(RuleError::InvalidDecision(
                        "neighbor does not own this farm choice".into(),
                    ));
                }
                let farm = &mut self.state.players[owner].farm;
                *farm = match source_card {
                    CardId::ParkBench => farm.place_card_site(farm::FarmSiteCard::ParkBench, cell),
                    CardId::PoppyField => farm.mark_poppy_field(cell),
                    _ => {
                        return Err(RuleError::InvalidDecision(
                            "card cannot mark a neighbor's farm".into(),
                        ));
                    }
                }
                .map_err(|err| RuleError::InvalidFarmPlan(err.to_string()))?;
            }
            ImmediateCardOption::FishPondSite { cell } => {
                self.state.players[player].farm = self.state.players[player]
                    .farm
                    .place_card_site(farm::FarmSiteCard::FishPond, cell)
                    .map_err(|e| RuleError::InvalidFarmPlan(e.to_string()))?;
            }
            ImmediateCardOption::DistributeVisitorFood { space } => {
                if source_card != CardId::Camembert
                    || !self.next_visitor_food_destinations().contains(&space)
                {
                    return Err(RuleError::InvalidDecision("invalid Camembert space".into()));
                }
                self.add_visitor_food(&space)?;
                let options = self.camembert_food_options(activation_event_id);
                if !options.is_empty() {
                    self.queue_immediate_card_choice(
                        player,
                        source_card,
                        activation_event_id,
                        options,
                        parent_event_id.expect("Camembert card action"),
                        action_cause,
                    );
                }
            }
            ImmediateCardOption::MarkIntersection { .. } => {
                if source_card != CardId::Musketeer
                    || !self.musketeer_marker_choices().contains(&option)
                {
                    return Err(RuleError::InvalidDecision(
                        "invalid Musketeer marker placement".into(),
                    ));
                }
            }
            ImmediateCardOption::MarkActionSpace { space } => {
                if source_card != CardId::Badger
                    || !self.badger_initial_spaces().any(|id| id == space)
                {
                    return Err(RuleError::InvalidDecision(
                        "invalid Badger marker placement".into(),
                    ));
                }
            }
            ImmediateCardOption::ReturnEmptyField { cell } => {
                if !self
                    .returnable_empty_fields(player, source_card)
                    .any(|field| field == cell)
                {
                    return Err(RuleError::InvalidFarmPlan(
                        "field cannot be returned".into(),
                    ));
                }
                let actor = &mut self.state.players[player];
                actor.farm = actor
                    .farm
                    .return_empty_field(cell)
                    .map_err(|error| RuleError::InvalidFarmPlan(error.to_string()))?;
                actor.card_crops.clear_removed_ditch_sites(&actor.farm);
                if source_card == CardId::AbandonedWillow {
                    self.queue_card_receipts(
                        source_card,
                        activation_event_id,
                        activation_event_id,
                        vec![(player, goods(&[(Good::Wood, 4)]))],
                        action_cause,
                    )?;
                }
            }
            ImmediateCardOption::BackDoorFamily { worker } => {
                self.start_back_door_placement(player, worker, activation_event_id)?
            }
            choice @ (ImmediateCardOption::CarriageBoardPlacement { .. }
            | ImmediateCardOption::CarriageCardPlacement { .. }) => {
                self.start_carriage_placement(player, source_card, activation_event_id, choice)?;
            }
            ImmediateCardOption::LeaveWildAnimals => {}
            ImmediateCardOption::TakeWildAnimal { space, animal } => {
                self.queue_card_receipts_from(
                    source_card,
                    activation_event_id,
                    activation_event_id,
                    [(
                        player,
                        goods(&[(animal.good(), 1)]),
                        GoodsSource::ActionSpace { space },
                    )],
                    action_cause,
                )?;
            }
            ImmediateCardOption::RaspberrySites { cells } => {
                let unused = self.state.players[player].farm.unused_cells();
                if cells.len() > 3
                    || cells.windows(2).any(|s| s[0] >= s[1])
                    || cells.iter().any(|cell| !unused.contains(cell))
                {
                    return Err(RuleError::InvalidDecision(
                        "invalid raspberry food sites".into(),
                    ));
                }
                if !cells.is_empty() {
                    self.state.players[player].raspberries = Some(RaspberryPatch {
                        activation_event_id,
                        cells,
                    });
                }
            }
            ImmediateCardOption::PlaceTulipFood { cell } => {
                if source_card != CardId::TulipField
                    || !self.state.card_table.successful_plays().any(|source| {
                        source.card == source_card
                            && source.owner == player
                            && source.event_id == activation_event_id
                    })
                {
                    return Err(RuleError::InvalidDecision(
                        "Tulip Field activation changed".into(),
                    ));
                }
                self.state.players[player]
                    .farm
                    .place_tulip_food(cell)
                    .map_err(|error| RuleError::InvalidFarmPlan(error.to_string()))?;
            }
            ImmediateCardOption::MedalCategory { .. } => {}
            ImmediateCardOption::WritingManiacSlot { round, position } => {
                if source_card != CardId::WritingManiac || round <= self.state.round {
                    return Err(RuleError::InvalidDecision(
                        "invalid Writing Maniac round".into(),
                    ));
                }
                let card = self
                    .state
                    .card_table
                    .hand(player)
                    .map_err(card_error)?
                    .iter()
                    .nth(position)
                    .copied()
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("Writing Maniac hand position changed".into())
                    })?;
                self.state
                    .card_table
                    .seal_writing_maniac_occupation(crate::card_table::WritingManiacOccupation {
                        owner: player,
                        source_event_id: activation_event_id,
                        round,
                        card,
                    })
                    .map_err(card_error)?;
                self.queue_writing_maniac_occupations(
                    player,
                    activation_event_id,
                    parent_event_id.expect("card action"),
                    action_cause,
                );
            }
            ImmediateCardOption::DebtCollectorRound { round } => {
                let source = self
                    .state
                    .card_table
                    .rule_source(player, CardId::DebtCollector)
                    .filter(|source| {
                        source_card == source.card()
                            && source.activation_event_id() == activation_event_id
                    })
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("Debt Collector lost its own play".into())
                    })?;
                if !(self.state.round.saturating_add(3)..=14).contains(&round)
                    || self.state.players[player]
                        .guest_workers
                        .iter()
                        .any(|guest| {
                            guest.timing
                                == (worker_availability::GuestPlacementTiming::PhaseAction {
                                    source,
                                })
                        })
                {
                    return Err(RuleError::InvalidDecision(
                        "Debt Collector round is unavailable".into(),
                    ));
                }
                self.state.players[player].guest_workers.push(GuestWorker {
                    timing: worker_availability::GuestPlacementTiming::PhaseAction { source },
                    use_decision: worker_availability::GuestUseDecision::Undecided,
                    round,
                    space: None,
                });
            }
            ImmediateCardOption::StrollerMaterial { .. } => {
                if source_card != CardId::Stroller
                    || !self
                        .state
                        .card_table
                        .physical_rule_source(player, source_card)
                        .is_some_and(|source| source.activation_event_id == activation_event_id)
                {
                    return Err(RuleError::InvalidDecision(
                        "Stroller stock lost its active play".into(),
                    ));
                }
                self.queue_stroller_stock(
                    player,
                    activation_event_id,
                    parent_event_id.expect("card action"),
                    action_cause,
                );
            }
            ImmediateCardOption::HarvestCropRotatorField { source } => {
                self.choose_crop_rotator_harvest(
                    player,
                    activation_event_id,
                    source,
                    action_cause,
                )?;
            }
            ImmediateCardOption::RetireFamily { worker } => {
                if source_card != CardId::Matchmaker {
                    return Err(RuleError::InvalidDecision(
                        "invalid retirement card source".into(),
                    ));
                }
                self.retire_matchmaker_family(player, worker, activation_event_id)?;
            }
            ImmediateCardOption::Receive { goods } => {
                if source_card == CardId::TenantFarmer {
                    let remaining: Vec<_> = choice
                        .options
                        .into_iter()
                        .filter(|option| {
                            option
                                != &(ImmediateCardOption::Receive {
                                    goods: goods.clone(),
                                })
                        })
                        .collect();
                    match remaining.as_slice() {
                        [ImmediateCardOption::Receive { goods: last }] => {
                            self.queue_card_receipts(
                                source_card,
                                activation_event_id,
                                activation_event_id,
                                vec![(player, last.clone())],
                                action_cause,
                            )?;
                        }
                        [_, _] => self.queue_immediate_card_choice(
                            player,
                            source_card,
                            activation_event_id,
                            remaining,
                            parent_event_id.expect("card action"),
                            action_cause,
                        ),
                        _ => {
                            return Err(RuleError::InvalidDecision(
                                "Tenant Farmer lost its unreceived animals".into(),
                            ));
                        }
                    }
                }
                self.queue_card_receipts(
                    source_card,
                    activation_event_id,
                    activation_event_id,
                    vec![(player, goods)],
                    action_cause,
                )?;
            }
            schedule @ (ImmediateCardOption::ScheduleGoods { .. }
            | ImmediateCardOption::ReserveStableDeliveries { .. }) => {
                let activation = self
                    .state
                    .card_table
                    .activation(source_card)
                    .filter(|a| {
                        a.event_id == activation_event_id
                            && self.state.card_table.effect_is_active(source_card)
                    })
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("schedule source activation changed".into())
                    })?;
                let created_round = activation.round;
                let receipts = match schedule {
                    ImmediateCardOption::ScheduleGoods { order } => order
                        .into_iter()
                        .enumerate()
                        .filter_map(|(offset, good)| {
                            let round = created_round + offset as u8 + 1;
                            (round <= 14).then(|| cards::ScheduledReceipt {
                                round,
                                goods: goods(&[(good, 1)]),
                                resolution: cards::ReservationResolution::Receive,
                            })
                        })
                        .collect(),
                    ImmediateCardOption::ReserveStableDeliveries { rounds } => {
                        if source_card != CardId::StableDeliveryman
                            || rounds.len()
                                > self.available_stable_pieces(
                                    player,
                                    &self.state.players[player].farm,
                                    None,
                                )
                        {
                            return Err(RuleError::InvalidDecision(
                                "stable pieces are unavailable".into(),
                            ));
                        }
                        rounds
                            .into_iter()
                            .map(|round| cards::ScheduledReceipt {
                                round,
                                goods: Inventory::new(),
                                resolution: cards::ReservationResolution::GrantAction {
                                    action: cards::stable_delivery_action(),
                                },
                            })
                            .collect()
                    }
                    _ => unreachable!("scheduled card choice"),
                };
                self.state
                    .card_table
                    .create_reservations(ReservationBatch {
                        owner: player,
                        source: source_card,
                        source_activation_event_id: activation_event_id,
                        cause_event_id: activation_event_id,
                        created_round,
                        receipts,
                        repeat: cards::ScheduleRepeat::OncePerSource,
                    })
                    .map_err(card_error)?;
            }
            ImmediateCardOption::ReserveFamily { rounds } => {
                let receipts = rounds
                    .into_iter()
                    .map(|round| cards::ScheduledReceipt {
                        round,
                        goods: Inventory::new(),
                        resolution: cards::family_planner_resolution(),
                    })
                    .collect();
                self.state
                    .card_table
                    .create_reservations(ReservationBatch {
                        owner: player,
                        source: source_card,
                        source_activation_event_id: activation_event_id,
                        cause_event_id: activation_event_id,
                        created_round: self.state.round,
                        receipts,
                        repeat: cards::ScheduleRepeat::OncePerSource,
                    })
                    .map_err(card_error)?;
            }
            ImmediateCardOption::DiscardBegging { amount } => {
                self.retire_begging(player, amount)?;
            }
        }
        self.refresh_lifecycle_state();
        Ok(())
    }

    fn schedule_family_pieces(
        &mut self,
        player: usize,
        source: CardId,
        activation_event_id: u64,
        rounds: impl IntoIterator<Item = u8>,
        resolution: cards::ReservationResolution,
    ) -> Result<(), RuleError> {
        let receipts: Vec<_> = rounds
            .into_iter()
            .map(|round| cards::ScheduledReceipt {
                round,
                goods: Inventory::new(),
                resolution: resolution.clone(),
            })
            .collect();
        if receipts.len() > self.free_family_pieces(player) as usize {
            return Err(RuleError::InvalidDecision(
                "not enough unused family pieces".into(),
            ));
        }
        self.state
            .card_table
            .create_reservations(ReservationBatch {
                owner: player,
                source,
                source_activation_event_id: activation_event_id,
                cause_event_id: activation_event_id,
                created_round: self.state.round,
                receipts,
                repeat: cards::ScheduleRepeat::OncePerSource,
            })
            .map_err(card_error)?;
        Ok(())
    }

    fn queue_mail_placement(
        &mut self,
        source: crate::card_table::CardPlayHistory,
        parent_event_id: u64,
        action_cause: Option<ActionUseCause>,
    ) {
        let options = self.mail_placements(source);
        if !options.is_empty() {
            self.queue_immediate_card_choice(
                source.owner,
                source.card,
                source.event_id,
                options,
                parent_event_id,
                action_cause,
            );
        }
    }
    pub(crate) fn card_only_space(&self, space: &str) -> bool {
        matches!(space, "major_or_minor" | "occupation" | "card_grant")
            || self.additional_space_occupation_fee(space).is_some()
    }
    pub(crate) fn supported_card(card: CardId) -> bool {
        CardId::IMPLEMENTED.contains(&card)
    }
    pub(crate) fn card_observation(&self, viewer: usize) -> CardObservation {
        CardObservation {
            writing_maniac_occupations: self
                .state
                .card_table
                .writing_maniac_occupations()
                .iter()
                .map(|entry| ScheduledOccupationObservation {
                    owner: entry.owner,
                    round: entry.round,
                    card: (entry.owner == viewer).then_some(entry.card),
                })
                .collect(),
            occupation_lease: self.state.card_table.occupation_lease(),
            meeting_occupations: self.state.card_table.meeting_occupations().to_vec(),
            mail_lots: self.live_mail().cloned().collect(),
            pawned_improvements: self
                .state
                .card_table
                .pawned_improvements()
                .iter()
                .copied()
                .collect(),
            marked_occupations: std::array::from_fn(|player| {
                self.state
                    .card_table
                    .marked_occupation_plays(player)
                    .count() as u32
            }),
            face_down_occupations: (0..PLAYER_COUNT)
                .flat_map(|player| {
                    self.state
                        .card_table
                        .owned(player)
                        .expect("known player")
                        .iter()
                        .copied()
                })
                .filter(|&card| !self.state.card_table.effect_is_active(card))
                .collect(),
            virtuous_hero_fences: self.state.virtuous_hero_fences.clone(),
            fence_markers: std::array::from_fn(|player| {
                self.state
                    .card_table
                    .fence_marker(player)
                    .map(str::to_owned)
            }),
            animal_states: self
                .state
                .card_animal_states
                .iter()
                .filter(|state| self.state.card_table.rule_source_live(state.source))
                .cloned()
                .collect(),
            major_supply: self
                .state
                .card_table
                .major_supply()
                .iter()
                .copied()
                .collect(),
            owned: std::array::from_fn(|player| {
                self.state
                    .card_table
                    .owned(player)
                    .expect("known player")
                    .iter()
                    .copied()
                    .collect()
            }),
            hand: self
                .state
                .card_table
                .hand(viewer)
                .expect("checked viewer")
                .iter()
                .copied()
                .collect(),
            hand_counts: std::array::from_fn(|player| {
                self.state
                    .card_table
                    .hand(player)
                    .expect("known player")
                    .len()
            }),
            hand_play_enabled: true,
            reservations: self.state.card_table.reservations().cloned().collect(),
            conversion_usage: self.state.conversion_usage.clone(),
            stocks: self.card_stock_observations(),
            major_food_markers: self.major_food_marker_observations(),
            price_markers: self.price_marker_observations(),
            stored_crops: self.stored_crop_observations(),
            stored_goods: self.stored_card_goods_observations(),
            unsupported_majors: vec![],
        }
    }
    pub(crate) fn occupation_fee(&self, player: usize, space: &str) -> Option<u32> {
        let additional_fee = self.additional_space_occupation_fee(space);
        if (additional_fee.is_some()
            || matches!(space, "occupation" | "p5_occupation_or_family_growth"))
            && self
                .state
                .card_table
                .rule_source(player, CardId::FarmSchoolGraduate)
                .is_some()
        {
            return None;
        }
        if additional_fee.is_some() {
            return additional_fee;
        }
        let count = self
            .state
            .card_table
            .occupation_count(player)
            .expect("known player");
        match space {
            "occupation" => Some(u32::from(count > 0)),
            "p5_occupation_or_family_growth" => Some(if count < 2 { 1 } else { 2 }),
            "card_grant" => self.state.pending.as_ref().and_then(|pending| {
                match pending.granted_action.as_ref() {
                    Some(cards::GrantedAction::PlayHandCard {
                        occupation_food_cost,
                        ..
                    })
                    | Some(cards::GrantedAction::PlayCard {
                        occupation_food_cost,
                        ..
                    }) => Some(*occupation_food_cost),
                    _ => None,
                }
            }),
            _ => None,
        }
    }
    fn minor_improvement_for_player(&self, player: usize, card: CardId) -> bool {
        if card == CardId::TrappistBeer {
            return false;
        }
        let owned: Vec<_> = self
            .state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .iter()
            .copied()
            .collect();
        cards::is_minor_improvement_for(card, &owned, self.card_farm_facts(player))
    }
    fn major_is_played_as_minor(&self, pending: &Pending, card: CardId) -> bool {
        use cards::{GrantedAction, ImprovementOpportunity};

        if cards::metadata(card).kind != cards::CardKind::MajorImprovement {
            return false;
        }
        if let Some(replacement) = pending.school_replacement {
            return replacement.opportunity == ImprovementOpportunity::Minor;
        }
        let major_only = match pending
            .granted_action
            .as_ref()
            .map(GrantedAction::base_action)
        {
            Some(
                GrantedAction::PlayMajorImprovement { .. } | GrantedAction::InvestorMajors { .. },
            ) => true,
            Some(GrantedAction::PlayImprovement { opportunity, .. }) => {
                matches!(opportunity, ImprovementOpportunity::Major { .. })
            }
            Some(
                GrantedAction::OriginalImprovementSequence {
                    opportunities,
                    index,
                }
                | GrantedAction::AdditionalImprovementSequence {
                    opportunities,
                    index,
                },
            ) => {
                matches!(
                    opportunities.get(*index),
                    Some(ImprovementOpportunity::Major { .. })
                )
            }
            _ => false,
        };
        !major_only && self.minor_improvement_for_player(pending.player, card)
    }

    fn card_kind_at(&self, player: usize, space: &str, card: CardId) -> bool {
        use cards::CardKind::*;
        if matches!(space, "occupation" | "p5_occupation_or_family_growth")
            || self.additional_space_occupation_fee(space).is_some()
        {
            return cards::metadata(card).kind == Occupation
                && self.occupation_fee(player, space).is_some();
        }
        match space {
            "major_or_minor" | "renovate_then_improvement" => matches!(
                cards::metadata(card).kind,
                MajorImprovement | MinorImprovement
            ),
            "starting_player" | "family_growth_then_minor" => {
                self.minor_improvement_for_player(player, card)
            }
            "card_grant" => matches!(
                cards::metadata(card).kind,
                Occupation | MinorImprovement | MajorImprovement
            ),
            _ => false,
        }
    }
    fn improvement_replacement_at(
        &self,
        player: usize,
        space: &str,
        index: usize,
    ) -> Option<(cards::OriginalImprovementPlan, cards::GrantedAction)> {
        let owned = self.state.card_table.rule_cards(player).ok()?;
        if !owned.contains(&CardId::TravelingSalesman) {
            return None;
        }
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::TravelingSalesman)?;
        let base = cards::base_improvement_opportunities(
            Some(space),
            None,
            owned.contains(&CardId::Businessman),
        );
        let (opportunities, first_len, replacement_start) =
            cards::replace_improvement_opportunity(&base, index)?;
        let action = cards::GrantedAction::AdditionalImprovementSequence {
            opportunities: opportunities[..first_len].to_vec(),
            index: 0,
        };
        Some((
            cards::OriginalImprovementPlan {
                source,
                businessman_source: (space == "starting_player")
                    .then(|| {
                        self.state
                            .card_table
                            .rule_source(player, CardId::Businessman)
                    })
                    .flatten(),
                opportunities,
                replacement_start,
            },
            action,
        ))
    }
    fn improvement_replacement_choices(&self, player: usize) -> Vec<Command> {
        let Some(pending) = self.state.pending.as_ref().filter(|pending| {
            pending.player == player
                && pending.stage == Stage::ActionChoice
                && pending.original_improvements.is_none()
                && pending.granted_action.is_none()
                && pending.completion.is_work_turn()
                && (pending.progress.may_minor()
                    || pending.progress.may_improve()
                    || pending.space == "major_or_minor")
        }) else {
            return vec![];
        };
        (0..2)
            .filter_map(|opportunity_index| {
                let (plan, action) =
                    self.improvement_replacement_at(player, &pending.space, opportunity_index)?;
                (!self.source_used_in_turn(plan.source.use_key(), Some(pending.work_turn_event_id))
                    && (!self.granted_card_choices(player, &action).is_empty()
                        || self.school_granted_choice(
                            player,
                            &action,
                            &self.state.players[player].inventory,
                        )))
                .then_some(Command::ChooseImprovementReplacement {
                    player,
                    opportunity_index,
                })
            })
            .collect()
    }
    pub(crate) fn choose_improvement_replacement(
        &mut self,
        player: usize,
        opportunity_index: usize,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if !self.state.lifecycle.is_empty() {
            return Err(RuleError::ResolutionPending);
        }
        if !self.improvement_replacement_choices(player).contains(
            &Command::ChooseImprovementReplacement {
                player,
                opportunity_index,
            },
        ) {
            return Err(RuleError::InvalidDecision(
                "replacement requires an unused owned source and an original action opportunity"
                    .into(),
            ));
        }
        let space = &self
            .state
            .pending
            .as_ref()
            .expect("checked original pending")
            .space;
        let (plan, action) = self
            .improvement_replacement_at(player, space, opportunity_index)
            .expect("checked replacement");
        let pending = self
            .state
            .pending
            .as_mut()
            .expect("checked original pending");
        pending.original_improvements = Some(plan);
        pending.granted_action = Some(action);
        Ok(())
    }
    fn original_improvement_plan(pending: &Pending) -> Option<&cards::OriginalImprovementPlan> {
        let current_player = pending.player;
        let mut current = Some(pending);
        while let Some(pending) = current {
            if let Some(plan) = pending.original_improvements.as_ref()
                && pending.player == current_player
            {
                return Some(plan);
            }
            current = pending.suspended_pending.as_deref();
        }
        None
    }
    pub(crate) fn original_improvement_plan_live(
        &self,
        player: usize,
        plan: &cards::OriginalImprovementPlan,
    ) -> bool {
        std::iter::once(plan.source)
            .chain(plan.businessman_source)
            .all(|source| source.user() == player && self.state.card_table.rule_source_live(source))
    }

    pub(crate) fn original_improvement_source_live(&self, pending: &Pending) -> bool {
        let mut completed_repeat_source = None;
        let mut current = Some(pending);
        while let Some(parent) = current {
            if parent
                .original_improvements
                .as_ref()
                .is_some_and(|plan| !self.original_improvement_plan_live(parent.player, plan))
            {
                return false;
            }
            if !self.granted_sequence_source_live(parent, completed_repeat_source) {
                return false;
            }
            if let Some(source) = self.completed_grant_repeat_source(parent) {
                completed_repeat_source = Some(source);
            }
            current = parent.suspended_pending.as_deref();
        }
        true
    }
    fn granted_sequence_source_live(
        &self,
        pending: &Pending,
        completed_repeat_source: Option<crate::occupation_sources::PhysicalRuleSource>,
    ) -> bool {
        let (opportunities, index) = match pending
            .granted_action
            .as_ref()
            .map(cards::GrantedAction::base_action)
        {
            Some(cards::GrantedAction::AdditionalImprovementSequence { .. }) => {
                return pending.original_improvements.is_some()
                    || match pending.completion {
                        PendingCompletion::TimingEffect { frame_id, key } => {
                            self.granted_timing_source_owned(pending.player, frame_id, key)
                        }
                        _ => false,
                    };
            }
            Some(cards::GrantedAction::OriginalImprovementSequence {
                opportunities,
                index,
            }) => (opportunities, index),
            _ => return true,
        };
        if !matches!(
            pending.completion,
            PendingCompletion::ImmediateCardEffect { .. }
        ) {
            return false;
        }
        let Some(parent) = pending.suspended_pending.as_ref() else {
            return false;
        };
        let Some((card, activation)) = parent.card_play.as_ref().and_then(|play| {
            (parent.player == pending.player
                && parent
                    .card_result
                    .as_ref()
                    .is_some_and(|result| result.card == play.card()))
            .then_some((play.card(), parent.card_event_id?))
        }) else {
            return false;
        };
        let source = crate::occupation_sources::PhysicalRuleSource {
            card,
            owner: pending.player,
            activation_event_id: activation,
        };
        // Merchant spends the completed slot, not the still-open next slot.
        (self.state.card_table.physical_rule_source(pending.player, card) == Some(source)
            || completed_repeat_source == Some(source))
            && cards::on_play(card, self.state.round).is_ok_and(|effects| {
                effects.iter().any(|effect| {
                    let cards::Effect::ImmediateAction { action, .. } = effect else {
                        return false;
                    };
                    matches!(action.base_action(),
                        cards::GrantedAction::OriginalImprovementSequence { opportunities: original, .. }
                        if original == opportunities && *index < opportunities.len())
                })
            })
    }

    fn successful_improvement_fact(
        &self,
        pending: &Pending,
    ) -> Option<cards::OriginalImprovementFact> {
        let (origin, plan, sequence_complete) = match pending
            .granted_action
            .as_ref()
            .map(cards::GrantedAction::base_action)
        {
            Some(cards::GrantedAction::OriginalImprovementSequence {
                opportunities,
                index,
            }) => {
                let parent = pending
                    .suspended_pending
                    .as_ref()
                    .expect("validated original card grant");
                // A successful child may already have discarded its granting occupation.
                let source = crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        card: parent
                            .card_play
                            .as_ref()
                            .expect("committed granting card")
                            .card(),
                        owner: parent.player,
                        activation_event_id: parent.card_event_id.expect("granting activation"),
                    },
                };
                (
                    cards::OriginalImprovementOrigin::ImmediateCardGrant,
                    cards::OriginalImprovementPlan {
                        source,
                        businessman_source: None,
                        opportunities: vec![
                            *opportunities.get(*index).expect("validated original slot"),
                        ],
                        replacement_start: 0,
                    },
                    true,
                )
            }
            _ => (
                cards::OriginalImprovementOrigin::ReplacementPlan,
                pending.original_improvements.as_ref()?.clone(),
                matches!(pending.granted_action.as_ref().map(cards::GrantedAction::base_action), Some(cards::GrantedAction::AdditionalImprovementSequence { opportunities, index }) if *index + 1 == opportunities.len()),
            ),
        };
        Some(cards::OriginalImprovementFact {
            origin,
            plan,
            sequence_complete,
            merchant_source: self
                .state
                .card_table
                .rule_source(pending.player, CardId::Merchant),
        })
    }
    fn investor_cost(&self, player: usize) -> Option<CostChoice> {
        let source = self
            .state
            .card_table
            .physical_rule_source(player, CardId::Investor)?;
        Some(CostChoice::Investor {
            source: crate::occupation_sources::RuleSource::Physical { source },
        })
    }

    fn validate_investor_cost(
        &self,
        pending: &Pending,
        cost: &CostChoice,
    ) -> Result<(), RuleError> {
        let valid = if let Some(cards::GrantedAction::InvestorMajors { purchased }) =
            pending.granted_action.as_ref()
        {
            *purchased <= 1
                && matches!(pending.completion, PendingCompletion::ImmediateCardEffect { .. })
                && pending.suspended_pending.as_ref().is_some_and(|parent| {
                    parent.player == pending.player
                        && parent.card_play.as_ref().is_some_and(|play| play.card() == CardId::Investor)
                        && self.investor_cost(pending.player).as_ref() == Some(cost)
                        && matches!(cost, CostChoice::Investor { source } if Some(source.activation_event_id()) == parent.card_event_id)
                })
        } else {
            !cost.uses_investor_price()
        };
        if !valid {
            return Err(RuleError::InvalidDecision(
                "Investor price requires its actual immediate major purchase".into(),
            ));
        }
        Ok(())
    }

    fn validate_granted_card_source(&self, pending: &Pending) -> Result<(), RuleError> {
        let action = pending
            .granted_action
            .as_ref()
            .map(cards::GrantedAction::base_action);
        let requires_live_source =
            matches!(action, Some(cards::GrantedAction::PlayImprovement { .. }))
                || (matches!(action, Some(cards::GrantedAction::PlayCard { .. }))
                    && self.job_seeker_keeps_occupation(pending));
        if requires_live_source
            && let PendingCompletion::TimingEffect { frame_id, key } = pending.completion
            && !self.granted_timing_source_owned(pending.player, frame_id, key)
        {
            return Err(RuleError::InvalidDecision(
                "card grant lost its live source".into(),
            ));
        }
        Ok(())
    }
    fn granted_card_context(
        &self,
        player: usize,
        action: &cards::GrantedAction,
        card: CardId,
    ) -> Option<(Option<u32>, Inventory)> {
        if self.state.card_table.meeting_occupations().contains(&card)
            && !matches!(
                action.base_action(),
                cards::GrantedAction::PlayCard {
                    allow_occupation: true,
                    ..
                }
            )
        {
            return None;
        }
        match action.base_action() {
            cards::GrantedAction::PlayGeodeMinor {
                activation_event_id,
                position,
            } => (self.geode_kept_minor(player, *activation_event_id, *position) == Some(card))
                .then_some((None, Inventory::new())),
            cards::GrantedAction::GovernorOccupations {
                cards: kept,
                activation_event_id,
                ..
            } => (kept.contains(&card) && self.governor_child_live(player, *activation_event_id))
                .then(|| (Some(0), Inventory::new())),
            cards::GrantedAction::PlayHandCard {
                card: bound,
                occupation_food_cost,
            } => (card == *bound && cards::metadata(card).kind == cards::CardKind::Occupation)
                .then(|| (Some(*occupation_food_cost), Inventory::new())),
            cards::GrantedAction::PlayCard {
                occupation_food_cost,
                allow_occupation,
                allow_minor,
            } => {
                let allowed = if cards::metadata(card).kind == cards::CardKind::Occupation {
                    *allow_occupation
                } else {
                    *allow_minor && self.minor_improvement_for_player(player, card)
                };
                allowed.then(|| (Some(*occupation_food_cost), Inventory::new()))
            }
            cards::GrantedAction::PlayImprovement {
                opportunity,
                required_printed_resource,
            } => {
                if required_printed_resource.is_some_and(|good| {
                    !cards::card(card)
                        .is_ok_and(|definition| definition.cost.contains_printed_resource(good))
                }) {
                    return None;
                }
                match opportunity {
                    cards::ImprovementOpportunity::Minor => self
                        .minor_improvement_for_player(player, card)
                        .then(|| (None, Inventory::new())),
                    cards::ImprovementOpportunity::Major { major_food_cost } => {
                        (cards::metadata(card).kind == cards::CardKind::MajorImprovement
                            || card == CardId::TrappistBeer)
                            .then(|| (None, goods(&[(Good::Food, *major_food_cost)])))
                    }
                    cards::ImprovementOpportunity::MajorOrMinor { major_food_cost } => {
                        match cards::metadata(card).kind {
                            cards::CardKind::MinorImprovement
                            | cards::CardKind::MajorImprovement
                                if self.minor_improvement_for_player(player, card) =>
                            {
                                Some((None, Inventory::new()))
                            }
                            cards::CardKind::MajorImprovement
                            | cards::CardKind::MinorImprovement => {
                                Some((None, goods(&[(Good::Food, *major_food_cost)])))
                            }
                            cards::CardKind::Occupation => None,
                        }
                    }
                }
            }
            cards::GrantedAction::SundaySchoolLessons { remaining } => (*remaining > 0
                && cards::metadata(card).kind == cards::CardKind::Occupation)
                .then(|| (Some(0), Inventory::new())),
            cards::GrantedAction::HeatwaveCooking => matches!(
                card,
                CardId::Fireplace2
                    | CardId::Fireplace3
                    | CardId::CookingHearth4
                    | CardId::CookingHearth5
            )
            .then(|| (None, Inventory::new())),
            cards::GrantedAction::InvestorMajors { purchased } => (cards::metadata(card).kind
                == cards::CardKind::MajorImprovement
                && (*purchased > 0
                    || self.state.card_table.may_discard_hand_cards(player)
                    || self.state.card_table.hand(player).ok()?.is_empty()))
            .then(|| (None, Inventory::new())),
            cards::GrantedAction::PlayMajorImprovement { major_food_cost } => {
                (cards::metadata(card).kind == cards::CardKind::MajorImprovement
                    || card == CardId::TrappistBeer)
                    .then(|| (None, goods(&[(Good::Food, *major_food_cost)])))
            }
            cards::GrantedAction::OriginalImprovementSequence {
                opportunities,
                index,
            }
            | cards::GrantedAction::AdditionalImprovementSequence {
                opportunities,
                index,
            } => match opportunities.get(*index)? {
                cards::ImprovementOpportunity::Minor => self
                    .minor_improvement_for_player(player, card)
                    .then(|| (None, Inventory::new())),
                cards::ImprovementOpportunity::Major { major_food_cost } => {
                    (cards::metadata(card).kind == cards::CardKind::MajorImprovement
                        || card == CardId::TrappistBeer)
                        .then(|| (None, goods(&[(Good::Food, *major_food_cost)])))
                }
                cards::ImprovementOpportunity::MajorOrMinor { major_food_cost } => self
                    .granted_card_context(
                        player,
                        &cards::GrantedAction::PlayImprovement {
                            opportunity: cards::ImprovementOpportunity::MajorOrMinor {
                                major_food_cost: *major_food_cost,
                            },
                            required_printed_resource: None,
                        },
                        card,
                    ),
            },
            _ => None,
        }
    }

    /// Project mandatory receipts available before this card's payment.
    /// This is only used to expose a provisional card choice; the real timing
    /// window resolves the same abilities and payment is validated afterwards.
    fn card_play_before_inventory(
        &self,
        player: usize,
        played_card: CardId,
        stock: &Inventory,
    ) -> Inventory {
        let mut inventory = stock.clone();
        let empty = Inventory::new();
        let owned: Vec<_> = self
            .state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .iter()
            .copied()
            .collect();
        for &source in &owned {
            let definition = cards::card(source).expect("owned card is supported");
            for (index, ability) in definition.abilities.iter().enumerate() {
                if ability.execution != crate::abilities::Execution::Mandatory {
                    continue;
                }
                let context = cards::TriggerContext {
                    target: Target::CardPlay,
                    boundary: Boundary::Before,
                    actor_is_owner: true,
                    owner_inventory: &inventory,
                    owner_farm: self.card_farm_facts(player),
                    action_space: None,
                    current_round_action_space: None,
                    card_facts: cards::TriggerFacts {
                        converted_animal_claims: None,
                        owner: player,
                        owner_cards: &owned,
                        owner_occupation_count: self
                            .state
                            .card_table
                            .occupation_count(player)
                            .expect("known player"),
                        ..cards::TriggerFacts::default()
                    },
                    played_card: Some(played_card),
                    conversion_source_card: None,
                    cause_is_action: true,
                    taken: &empty,
                    taken_from_action_space: &empty,
                    retained_from_action_space: None,
                    actual_conversion_input: &empty,
                    actual_conversion_output: &empty,
                    farm_change: cards::FarmChangeFacts::default(),
                    family_counts: cards::FamilyCountFacts::default(),
                    completed_action_branches: &[],
                    take_requested_goods: &[],
                    round: self.state.round,
                };
                if let Some(cards::Effect::Receive { goods, .. }) =
                    cards::trigger_effect(source, index, &context)
                        .expect("owned ability has a valid trigger")
                {
                    add_goods(&mut inventory, &goods);
                }
            }
        }
        add_goods(
            &mut inventory,
            &cards::card(played_card)
                .expect("supported played card")
                .self_before_payment_receipt,
        );
        inventory
    }
    fn shed_resource_funds_payment(stock: &Inventory, cost: &Inventory, resource: Good) -> bool {
        [Good::Wood, Good::Clay, Good::Reed, Good::Stone]
            .into_iter()
            .all(|good| {
                let current = stock.get(&good).copied().unwrap_or(0);
                current
                    .checked_add(u32::from(good == resource))
                    .is_some_and(|amount| amount >= cost.get(&good).copied().unwrap_or(0))
            })
    }
    fn village_school_card_quotes<'a>(
        &self,
        plan: &'a PreparedPlay,
        pending: Option<&Pending>,
    ) -> Vec<std::borrow::Cow<'a, PreparedPlay>> {
        use std::borrow::Cow;
        let mut quotes = vec![Cow::Borrowed(plan)];
        if self
            .village_school_source(plan.player(), pending, Some(plan.card()))
            .is_some()
        {
            for resource in crate::village_school::MATERIALS {
                let mut discounted = plan.clone();
                if discounted.apply_village_school_discount(resource).is_ok() {
                    quotes.push(Cow::Owned(discounted));
                }
            }
        }
        quotes
    }

    pub(crate) fn can_take_shed_resource(&self, player: usize, event: u64, resource: Good) -> bool {
        let Some(pending) = std::iter::successors(self.state.pending.as_ref(), |p| {
            p.suspended_pending.as_deref()
        })
        .find(|p| p.player == player && p.card_event_id == Some(event)) else {
            return false;
        };
        let Some(plan) = pending.card_play.as_ref() else {
            return false;
        };
        self.village_school_card_quotes(plan, Some(pending))
            .into_iter()
            .any(|plan| {
                let cost = &plan.quote().pay;
                let stock = self.project_branch_collector(
                    player,
                    &self.state.players[player].inventory,
                    crate::branch_collector::for_improvement(plan.card(), cost),
                );
                Self::shed_resource_funds_payment(&stock, cost, resource)
            })
    }

    fn validate_card_before_payment_stock(
        &self,
        plan: &PreparedPlay,
        before_card_play: &Inventory,
        farm: cards::FarmFacts,
        pending: Option<&Pending>,
    ) -> Result<(), RuleError> {
        let player = plan.player();
        if plan.card() == CardId::HashWithFries {
            self.require_permitted_conversion(
                player,
                &crate::hash_with_fries::ingredients(),
                &crate::hash_with_fries::meal(self.vegetable_food_reduction(player)),
            )?;
        }
        let storage_shed = self
            .state
            .card_table
            .rule_source(player, CardId::StorageShed)
            .is_some()
            && self.minor_improvement_for_player(player, plan.card());
        let mut error = RuleError::InsufficientGoods;
        for plan in self.village_school_card_quotes(plan, pending) {
            if plan
                .quote()
                .card_materials
                .iter()
                .any(|payment| !self.material_payment_valid(player, payment))
            {
                continue;
            }
            let willow = self.willow_stock(player, pending);
            let personal = crate::cut_willows::personal_card_quote(&plan, willow > 0);
            let willow_spent = u32::from(personal.quote().pay != plan.quote().pay);
            let payment = &personal.quote().pay;
            let stock = self.project_branch_collector(
                player,
                before_card_play,
                crate::branch_collector::for_improvement(plan.card(), &plan.quote().pay),
            );
            let validate = |stock: &Inventory| {
                self.state
                    .card_table
                    .validate_prepared_play_stock(&personal, stock, farm)
                    .map_err(card_error)?;
                let village_school = plan.card() == CardId::Hammer
                    && !plan.uses_village_school()
                    && self
                        .village_school_source(player, pending, Some(plan.card()))
                        .is_some();
                if !self.immediate_player_fees_affordable(
                    player,
                    plan.card(),
                    stock,
                    payment,
                    village_school,
                    willow.saturating_sub(willow_spent),
                ) {
                    return Err(RuleError::InsufficientGoods);
                }
                if plan.card() == CardId::JourneymanThatcher {
                    let mut after_play = stock.clone();
                    crate::farm_actions::pay_inventory(&mut after_play, payment)?;
                    if self
                        .granted_farm_choices_for_stock(
                            player,
                            &cards::GrantedAction::BuildRoomWithReedDiscount { discount: 1 },
                            &after_play,
                        )
                        .is_empty()
                    {
                        return Err(RuleError::InsufficientGoods);
                    }
                }
                Ok(())
            };
            if storage_shed {
                for resource in crate::village_school::MATERIALS {
                    if Self::shed_resource_funds_payment(&stock, payment, resource) {
                        let mut funded = stock.clone().into_owned();
                        *funded.entry(resource).or_default() += 1;
                        if validate(&funded).is_ok() {
                            return Ok(());
                        }
                    }
                }
            } else {
                match validate(&stock) {
                    Ok(()) => return Ok(()),
                    Err(rejected) => error = rejected,
                }
            }
        }
        Err(error)
    }
    pub(crate) fn card_choices(&self, player: usize) -> Vec<Command> {
        if let Some(pending) = self
            .state
            .pending
            .as_ref()
            .filter(|p| p.school_replacement.is_some())
        {
            return if self.school_source_live(pending)
                && self.original_improvement_source_live(pending)
            {
                let mut choices = self.granted_card_choices(player, &Self::school_card_action());
                if matches!(pending.granted_action.as_ref().map(cards::GrantedAction::base_action), Some(cards::GrantedAction::OriginalImprovementSequence { index, .. } | cards::GrantedAction::AdditionalImprovementSequence { index, .. }) if pending.space == "card_grant" || *index > 0)
                {
                    choices.push(Command::FinishAction { player });
                }
                choices
            } else {
                vec![]
            };
        }

        if let Some(pending) = self.state.pending.as_ref()
            && (pending.space == "card_grant" || pending.original_improvements.is_some())
            && let Some(action) = pending.granted_action.as_ref()
        {
            let mut choices = if self.original_improvement_source_live(pending)
                && self.governor_pending_live(pending)
            {
                self.granted_card_choices(player, action)
            } else {
                vec![]
            };
            if matches!(action.base_action(), cards::GrantedAction::OriginalImprovementSequence { index, .. } | cards::GrantedAction::AdditionalImprovementSequence { index, .. } if pending.space == "card_grant" || *index > 0)
            {
                choices.push(Command::FinishAction { player });
            }
            choices.extend(self.school_choices(player));
            return choices;
        }
        let space = self
            .state
            .pending
            .as_ref()
            .map_or("major_or_minor", |p| p.space.as_str());
        let mut choices = self.card_choices_at(player, space);
        choices.extend(self.improvement_replacement_choices(player));
        choices.extend(self.school_choices(player));
        choices
    }
    pub(crate) fn has_card_opportunity_at(&self, player: usize, space: &str) -> bool {
        !self.card_choices_at(player, space).is_empty()
            || (matches!(
                space,
                "starting_player"
                    | "family_growth_then_minor"
                    | "major_or_minor"
                    | "renovate_then_improvement"
            ) && self.has_school_occupation(player))
            || (0..2).any(|index| {
                self.improvement_replacement_at(player, space, index)
                    .is_some_and(|(_, action)| {
                        !self.granted_card_choices(player, &action).is_empty()
                    })
            })
            || self
                .next_visitor_projection(player, space)
                .is_some_and(|projected| projected.has_card_opportunity_at(player, space))
    }
    pub(crate) fn card_choices_at(&self, player: usize, space: &str) -> Vec<Command> {
        self.card_choices_at_with_fee(player, space, self.occupation_fee(player, space))
    }
    fn card_choices_at_with_fee(
        &self,
        player: usize,
        space: &str,
        occupation_food_cost: Option<u32>,
    ) -> Vec<Command> {
        let mut choices = vec![];
        if occupation_food_cost.is_some()
            && (matches!(space, "occupation" | "p5_occupation_or_family_growth")
                || self.additional_space_occupation_fee(space).is_some())
            && self.random_occupation_candidates(player).is_some()
        {
            choices.extend(
                self.random_occupation_cost_choices(player, occupation_food_cost.unwrap_or(0))
                    .into_iter()
                    .map(|cost| Command::ChooseRandomOccupation { player, cost }),
            );
        }
        for &card in self
            .state
            .card_table
            .major_supply()
            .iter()
            .chain(self.state.card_table.hand(player).expect("known player"))
            .chain(self.state.card_table.meeting_occupations())
        {
            choices.extend(self.card_choices_for_card(player, space, occupation_food_cost, card));
        }
        choices
    }

    pub(crate) fn card_choices_for_card(
        &self,
        player: usize,
        space: &str,
        occupation_food_cost: Option<u32>,
        card: CardId,
    ) -> Vec<Command> {
        if !Self::supported_card(card) || !self.card_kind_at(player, space, card) {
            return vec![];
        }
        let owned: Vec<_> = self
            .state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .iter()
            .copied()
            .collect();
        let mut available = self.state.players[player].inventory.clone();
        if self.additional_space_occupation_fee(space).is_some()
            && !self
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.player == player && pending.space == space)
        {
            let Ok(fee) = self.action_space_fee(player, space) else {
                return vec![];
            };
            if let Some(fee) = fee {
                crate::farm_actions::pay_inventory(&mut available, &fee.goods)
                    .expect("quoted action-space fee is affordable");
            }
        }
        let before_inventory = self.card_play_before_inventory(player, card, &available);
        let mut costs = self.card_cost_choices(player, card, &owned);
        if matches!(space, "major_or_minor" | "renovate_then_improvement") {
            self.extend_surrealist_choices(player, card, &before_inventory, &mut costs);
        }
        let costs = self.card_food_cost_choices(
            player,
            card,
            costs,
            occupation_food_cost,
            &Inventory::new(),
        );
        costs
            .into_iter()
            .filter(|cost| {
                let mut conditions =
                    self.card_play_conditions_for(player, card, occupation_food_cost);
                if card == CardId::Saxophone && self.state.pending.is_none() {
                    conditions.farm.saxophone_possible |=
                        self.saxophone_can_forecast_play(player, space);
                }
                self.state
                    .card_table
                    .plan_play_with_conditions_and_cost(
                        player,
                        card,
                        cost.clone(),
                        conditions,
                        Inventory::new(),
                        self.state.round,
                    )
                    .is_ok_and(|plan| {
                        self.validate_card_before_payment_stock(
                            &plan,
                            &before_inventory,
                            conditions.farm,
                            self.state.pending.as_ref(),
                        )
                        .is_ok()
                    })
            })
            .map(|cost| Command::ChooseCard { player, card, cost })
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn card_choices_for_card_at(
        &self,
        player: usize,
        space: &str,
        card: CardId,
    ) -> Vec<Command> {
        self.card_choices_for_card(player, space, self.occupation_fee(player, space), card)
    }
    pub(crate) fn granted_card_choices(
        &self,
        player: usize,
        action: &cards::GrantedAction,
    ) -> Vec<Command> {
        self.granted_card_choices_for_stock(player, action, &self.state.players[player].inventory)
    }
    fn granted_card_cost_choices(
        &self,
        player: usize,
        action: &cards::GrantedAction,
        card: CardId,
        owned: &[CardId],
    ) -> Vec<CostChoice> {
        if matches!(
            action.base_action(),
            cards::GrantedAction::InvestorMajors { .. }
        ) {
            return self.investor_cost(player).into_iter().collect();
        }
        if matches!(action.base_action(), cards::GrantedAction::HeatwaveCooking) {
            return if cards::ImprovementGroup::Fireplace.contains(card) {
                vec![CostChoice::Resources]
            } else {
                owned
                    .iter()
                    .copied()
                    .filter(|&id| cards::ImprovementGroup::Fireplace.contains(id))
                    .map(|card| CostChoice::ReturnImprovement { card })
                    .collect()
            };
        }
        self.card_cost_choices(player, card, owned)
    }

    fn grant_card_play_conditions(
        &self,
        player: usize,
        card: CardId,
        fee: Option<u32>,
        action: &cards::GrantedAction,
    ) -> CardPlayConditions {
        let mut conditions = self.card_play_conditions_for(player, card, fee);
        conditions.farm.heatwave_fireplace |=
            matches!(action.base_action(), cards::GrantedAction::HeatwaveCooking);
        conditions
    }

    pub(crate) fn granted_card_choices_for_stock(
        &self,
        player: usize,
        action: &cards::GrantedAction,
        stock: &Inventory,
    ) -> Vec<Command> {
        let owned: Vec<_> = self
            .state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .iter()
            .copied()
            .collect();
        let mut choices = vec![];
        if matches!(
            action.base_action(),
            cards::GrantedAction::PlayCard {
                allow_occupation: true,
                ..
            } | cards::GrantedAction::SundaySchoolLessons { .. }
        ) && self.random_occupation_candidates(player).is_some()
        {
            choices.extend(
                self.random_occupation_cost_choices(
                    player,
                    match action.base_action() {
                        cards::GrantedAction::PlayCard {
                            occupation_food_cost,
                            ..
                        } => *occupation_food_cost,
                        cards::GrantedAction::SundaySchoolLessons { .. } => 0,
                        _ => unreachable!("random occupation requires an occupation grant"),
                    },
                )
                .into_iter()
                .map(|cost| Command::ChooseRandomOccupation { player, cost }),
            );
        }
        for &card in self
            .state
            .card_table
            .major_supply()
            .iter()
            .chain(self.state.card_table.hand(player).expect("known player"))
            .chain(self.state.card_table.meeting_occupations())
        {
            if !Self::supported_card(card) {
                continue;
            }
            let Some((occupation_food_cost, contextual_play_cost)) =
                self.granted_card_context(player, action, card)
            else {
                continue;
            };
            let before_inventory = self.card_play_before_inventory(player, card, stock);
            let mut costs = self.granted_card_cost_choices(player, action, card, &owned);
            if crate::surrealist::grant_allows_major(action) {
                self.extend_surrealist_choices(player, card, &before_inventory, &mut costs);
            }
            for cost in self.card_food_cost_choices(
                player,
                card,
                costs,
                occupation_food_cost,
                &contextual_play_cost,
            ) {
                let conditions =
                    self.grant_card_play_conditions(player, card, occupation_food_cost, action);
                if self
                    .state
                    .card_table
                    .plan_play_with_conditions_and_cost(
                        player,
                        card,
                        cost.clone(),
                        conditions,
                        contextual_play_cost.clone(),
                        self.state.round,
                    )
                    .is_ok_and(|plan| {
                        self.validate_card_before_payment_stock(
                            &plan,
                            &before_inventory,
                            conditions.farm,
                            self.state.pending.as_ref(),
                        )
                        .is_ok()
                    })
                {
                    choices.push(Command::ChooseCard { player, card, cost });
                }
            }
        }
        choices
    }
    pub(crate) fn has_structural_granted_card_choice(
        &self,
        player: usize,
        action: &cards::GrantedAction,
    ) -> bool {
        let owned = self
            .state
            .card_table
            .rule_cards(player)
            .expect("known player");
        self.state
            .card_table
            .major_supply()
            .iter()
            .chain(self.state.card_table.hand(player).expect("known player"))
            .chain(self.state.card_table.meeting_occupations())
            .copied()
            .filter(|&card| Self::supported_card(card))
            .any(|card| {
                let Some((occupation_food_cost, contextual_play_cost)) =
                    self.granted_card_context(player, action, card)
                else {
                    return false;
                };
                let owned_cards: Vec<_> = owned.iter().copied().collect();
                let costs = self.card_food_cost_choices(
                    player,
                    card,
                    self.granted_card_cost_choices(player, action, card, &owned_cards),
                    occupation_food_cost,
                    &contextual_play_cost,
                );
                costs.into_iter().any(|cost| {
                    self.state
                        .card_table
                        .plan_play_with_conditions_and_cost(
                            player,
                            card,
                            cost,
                            self.grant_card_play_conditions(
                                player,
                                card,
                                occupation_food_cost,
                                action,
                            ),
                            contextual_play_cost.clone(),
                            self.state.round,
                        )
                        .is_ok()
                })
            })
    }
    pub(crate) fn choose_card(
        &mut self,
        player: usize,
        card: CardId,
        cost: CostChoice,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if self.occupation_replacement_waiting().is_some() {
            return self.choose_occupation_replacement(player, Some(card), cost);
        }
        if !Self::supported_card(card) {
            return Err(RuleError::UnsupportedAction(format!(
                "card {} is not enabled for play in Game",
                card.source_id()
            )));
        }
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
        if !self.state.lifecycle.is_empty()
            || pending.stage != Stage::ActionChoice
            || !(self.card_only_space(&pending.space)
                || pending.space == "p5_occupation_or_family_growth"
                || pending.progress.may_improve()
                || pending.progress.may_minor())
            || (pending.school_replacement.is_none()
                && pending.original_improvements.is_none()
                && !self.card_kind_at(player, &pending.space, card))
        {
            return Err(RuleError::InvalidDecision(
                "card kind does not match the current action or its completed main branch".into(),
            ));
        }
        if !self.school_source_live(&pending)
            || (pending.school_replacement.is_some()
                && cards::metadata(card).kind != cards::CardKind::Occupation)
        {
            return Err(RuleError::InvalidDecision(
                "Schoolhouse requires its active source and an occupation".into(),
            ));
        }
        if !self.original_improvement_source_live(&pending) || !self.governor_pending_live(&pending)
        {
            return Err(RuleError::InvalidDecision(
                "original improvement replacement lost its activation".into(),
            ));
        }
        self.validate_granted_card_source(&pending)?;
        self.validate_investor_cost(&pending, &cost)?;
        if pending.original_improvements.is_none()
            && matches!(
                pending
                    .granted_action
                    .as_ref()
                    .map(cards::GrantedAction::base_action),
                Some(cards::GrantedAction::AdditionalImprovementSequence { .. })
            )
        {
            let PendingCompletion::TimingEffect { frame_id, key } = pending.completion else {
                return Err(RuleError::InvalidDecision(
                    "improvement sequence requires a timing source".into(),
                ));
            };
            if !self.granted_timing_source_owned(player, frame_id, key) {
                return Err(RuleError::InvalidDecision(
                    "improvement sequence lost its source".into(),
                ));
            }
        }
        let granted_context = self
            .school_occupation_fee(&pending)
            .map(|fee| (Some(fee), Inventory::new()))
            .or_else(|| {
                pending
                    .granted_action
                    .as_ref()
                    .and_then(|action| self.granted_card_context(player, action, card))
            });
        if (pending.space == "card_grant" || pending.original_improvements.is_some())
            && pending.granted_action.is_some()
            && granted_context.is_none()
        {
            return Err(RuleError::InvalidDecision(
                "card kind is not allowed by the granted card action".into(),
            ));
        }
        let (occupation_food_cost, contextual_play_cost) = granted_context.unwrap_or_else(|| {
            (
                self.occupation_fee(player, &pending.space),
                Inventory::new(),
            )
        });
        if cost.uses_surrealist()
            && !pending.granted_action.as_ref().map_or_else(
                || {
                    matches!(
                        pending.space.as_str(),
                        "major_or_minor" | "renovate_then_improvement"
                    ) && pending.school_replacement.is_none()
                },
                crate::surrealist::grant_allows_major,
            )
        {
            return Err(RuleError::InvalidDecision(
                "Surrealist requires a major improvement opportunity".into(),
            ));
        }
        if let Some(action @ cards::GrantedAction::HeatwaveCooking) =
            pending.granted_action.as_ref()
            && !self
                .granted_card_cost_choices(
                    player,
                    action,
                    card,
                    &self
                        .state
                        .card_table
                        .rule_cards(player)
                        .map_err(card_error)?
                        .into_iter()
                        .collect::<Vec<_>>(),
                )
                .contains(&cost)
        {
            return Err(RuleError::InvalidDecision(
                "invalid Heatwave cooking improvement payment".into(),
            ));
        }
        self.validate_wood_carver_choice(player, &cost)?;
        pending.wood_carver_activation = cost
            .uses_wood_carver()
            .then(|| self.wood_carver_available(player))
            .flatten();
        let conditions = self.card_play_conditions_with_pending(
            player,
            card,
            occupation_food_cost,
            Some(&pending),
        );
        let prepared = self
            .state
            .card_table
            .plan_play_with_conditions_and_cost(
                player,
                card,
                cost,
                conditions,
                contextual_play_cost,
                self.state.round,
            )
            .map_err(card_error)?;
        for payment in prepared.quote().card_food_payments() {
            self.validate_card_food_payment(player, payment)?;
        }
        let before_inventory =
            self.card_play_before_inventory(player, card, &self.state.players[player].inventory);
        self.validate_card_before_payment_stock(
            &prepared,
            &before_inventory,
            conditions.farm,
            Some(&pending),
        )?;
        pending.card_event_id = Some(self.allocate_id()?);
        pending.card_payment_event_id = if !prepared.quote().has_payment() {
            None
        } else {
            Some(self.allocate_id()?)
        };
        pending.card_play = Some(prepared);
        pending.stage = Stage::CardBefore;
        self.state.pending = Some(pending);
        Ok(())
    }
    pub(crate) fn queue_self_before_payment_receipt(
        &mut self,
        pending: &Pending,
    ) -> Result<(), RuleError> {
        let card = pending.card_play.as_ref().expect("selected card").card();
        let goods = cards::card(card)
            .map_err(card_error)?
            .self_before_payment_receipt;
        if goods.is_empty() {
            return Ok(());
        }
        let source = SelfBeforePaymentSource {
            player: pending.player,
            card,
            card_play_event_id: pending.card_event_id.expect("selected card event"),
        };
        let operation = self.operation("goods-receive", Some(source.card_play_event_id))?;
        let bundle_id = self.allocate_id()?;
        let mut steps = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(source.player),
            rounds::LifecycleEffect::ReceiveSelfBeforePayment {
                source: source.clone(),
                bundle_id,
                goods: goods.clone(),
            },
        );
        for step in &mut steps {
            step.event.action_cause = pending.action_cause();
            step.event.subject = Some(LifecycleSubject::SelfBeforePaymentReceipt {
                source: source.clone(),
                bundle_id,
                goods: goods.clone(),
            });
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }
    pub(crate) fn validate_self_before_payment_receipt(
        &self,
        source: &SelfBeforePaymentSource,
        goods: &Inventory,
    ) -> Result<(), RuleError> {
        let invalid =
            || RuleError::InvalidDecision("self before-payment receipt source changed".into());
        let pending = self.state.pending.as_ref().ok_or_else(invalid)?;
        let before_payment = match pending.stage {
            Stage::CardPaymentBefore => pending.card_payment_event_id.is_some(),
            Stage::CardBody => pending.card_payment_event_id.is_none(),
            _ => false,
        };
        if pending.player != source.player
            || pending.card_event_id != Some(source.card_play_event_id)
            || !before_payment
            || pending
                .card_play
                .as_ref()
                .is_none_or(|play| play.card() != source.card)
            || self
                .card_contextual_cost_at_pending(pending, source.card)
                .is_none()
            || !self
                .state
                .card_table
                .hand(source.player)
                .map_err(card_error)?
                .contains(&source.card)
            || goods.is_empty()
            || cards::card(source.card)
                .map_err(card_error)?
                .self_before_payment_receipt
                != *goods
        {
            return Err(invalid());
        }
        Ok(())
    }
    fn card_contextual_cost_at_pending(
        &self,
        pending: &Pending,
        card: CardId,
    ) -> Option<Inventory> {
        if !self.governor_pending_live(pending) {
            return None;
        }
        if pending.school_replacement.is_some() {
            return (self.school_occupation_fee(pending).is_some()
                && cards::metadata(card).kind == cards::CardKind::Occupation)
                .then(Inventory::new);
        }
        if !self.original_improvement_source_live(pending)
            || (pending.original_improvements.is_none()
                && !self.card_kind_at(pending.player, &pending.space, card))
        {
            return None;
        }
        if let Some(action) = pending.granted_action.as_ref() {
            self.granted_card_context(pending.player, action, card)
                .map(|(_, cost)| cost)
        } else {
            Some(Inventory::new())
        }
    }
    pub(crate) fn advance_card(&mut self, pending: &mut Pending) -> Result<Stage, RuleError> {
        if pending.card_result.is_none() {
            self.validate_granted_card_source(pending)?;
            self.validate_investor_cost(
                pending,
                pending
                    .card_play
                    .as_ref()
                    .expect("selected card")
                    .cost_choice(),
            )?;
        }
        // A committed play can discard its permission source before cleanup.
        if pending.card_result.is_none()
            && (!self.original_improvement_source_live(pending)
                || !self.school_source_live(pending)
                || !self.governor_pending_live(pending))
        {
            return Err(RuleError::InvalidDecision(
                "original replacement source no longer owned".into(),
            ));
        }
        if matches!(pending.stage, Stage::CardPaymentBody | Stage::CardBody) {
            self.state
                .card_table
                .validate_resource_reduction_sources(
                    pending.card_play.as_ref().expect("selected card"),
                    self.card_farm_facts(pending.player),
                )
                .map_err(card_error)?;
            self.state
                .card_table
                .validate_occupation_fee_discount(
                    pending
                        .card_play
                        .as_ref()
                        .expect("selected card")
                        .cost_choice(),
                )
                .map_err(card_error)?;
        }
        match pending.stage {
            Stage::CardBefore => {
                if pending
                    .card_play
                    .as_ref()
                    .is_some_and(|plan| plan.card() != CardId::LoversTryst)
                {
                    self.claim_deferred_starting_player(pending);
                }
                self.queue_self_before_payment_receipt(pending)?;
                Ok(if pending.card_payment_event_id.is_some() {
                    Stage::CardPaymentBefore
                } else {
                    Stage::CardBody
                })
            }
            Stage::CardPaymentBefore => {
                let prior = pending.card_play.as_ref().expect("selected card");
                if cards::metadata(prior.card()).kind != cards::CardKind::Occupation
                    && self.branch_collector_active(pending.player)
                {
                    let Some(contextual_cost) =
                        self.card_contextual_cost_at_pending(pending, prior.card())
                    else {
                        Self::return_to_card_choice(pending);
                        return Ok(Stage::ActionChoice);
                    };
                    pending.card_play = Some(
                        self.state
                            .card_table
                            .plan_play_with_conditions_and_cost(
                                pending.player,
                                prior.card(),
                                prior.cost_choice().clone(),
                                self.card_play_conditions_for(
                                    pending.player,
                                    prior.card(),
                                    prior.occupation_food_cost(),
                                ),
                                contextual_cost,
                                self.state.round,
                            )
                            .map_err(card_error)?,
                    );
                }
                Ok(Stage::CardPaymentBody)
            }
            Stage::CardPaymentBody => {
                if pending.random_occupation.is_some() || pending.occupation_replacement.is_some() {
                    self.pay_forced_occupation(pending)?;
                    return Ok(Stage::CardPaymentAfter);
                }
                if pending
                    .card_play
                    .as_ref()
                    .expect("selected card")
                    .cost_choice()
                    .uses_wood_carver()
                    != pending.wood_carver_activation.is_some()
                {
                    return Err(RuleError::InvalidDecision(
                        "Wood Carver selection lost its source".into(),
                    ));
                }
                self.validate_selected_wood_carver(pending.player, pending.wood_carver_activation)?;
                let prior = pending.card_play.as_ref().expect("selected card");
                let branch_collector_used =
                    crate::branch_collector::for_improvement(prior.card(), &prior.quote().pay)
                        && self.branch_collector_paid_wood(pending.card_payment_event_id);
                let Some(contextual_cost) =
                    self.card_contextual_cost_at_pending(pending, prior.card())
                else {
                    if branch_collector_used {
                        return Err(RuleError::InvalidDecision(
                            "Branch Collector's improvement was interrupted".into(),
                        ));
                    }
                    Self::return_to_card_choice(pending);
                    return Ok(Stage::ActionChoice);
                };
                let discount =
                    self.village_school_discount(pending.player, pending.card_payment_event_id);
                let willow = self.paid_willow_wood(pending.player, pending.card_payment_event_id);
                // Recompute after before-effects. The receipt discounts the
                // finalized quote, before stock prerequisites are checked.
                let conditions = self.card_play_conditions_with_pending(
                    pending.player,
                    prior.card(),
                    prior.occupation_food_cost(),
                    Some(pending),
                );
                let prepared = self
                    .state
                    .card_table
                    .plan_play_with_conditions_and_cost(
                        pending.player,
                        prior.card(),
                        prior.cost_choice().clone(),
                        conditions,
                        contextual_cost,
                        self.state.round,
                    )
                    .and_then(|mut prepared| {
                        if let Some(resource) = discount {
                            prepared.apply_village_school_discount(resource)?;
                        }
                        self.state.card_table.validate_prepared_play_stock(
                            &crate::cut_willows::personal_card_quote(&prepared, willow),
                            &self.state.players[pending.player].inventory,
                            conditions.farm,
                        )?;
                        Ok(prepared)
                    });
                let prepared = match prepared {
                    Ok(prepared) => prepared,
                    Err(error) if discount.is_some() || willow || branch_collector_used => {
                        return Err(card_error(error));
                    }
                    Err(_) => {
                        Self::return_to_card_choice(pending);
                        return Ok(Stage::ActionChoice);
                    }
                };
                if branch_collector_used
                    && !crate::branch_collector::uses_clay_or_stone(&prepared.quote().pay)
                {
                    return Err(RuleError::InvalidDecision(
                        "improvement no longer pays for Branch Collector".into(),
                    ));
                }
                if prepared.card() == CardId::HashWithFries
                    && !self.conversion_permitted(
                        pending.player,
                        &crate::hash_with_fries::ingredients(),
                        &crate::hash_with_fries::meal(
                            self.vegetable_food_reduction(pending.player),
                        ),
                    )
                {
                    Self::return_to_card_choice(pending);
                    return Ok(Stage::ActionChoice);
                }
                for payment in prepared.quote().card_food_payments() {
                    self.pay_card_food(pending.player, payment)?;
                }
                let personal = self.personal_wood_payment(
                    pending.player,
                    pending.card_payment_event_id,
                    prepared.quote().pay.clone(),
                )?;
                for payment in &prepared.quote().card_materials {
                    self.pay_card_materials(pending.player, payment)?;
                }
                farm_actions::pay_inventory(
                    &mut self.state.players[pending.player].inventory,
                    &personal,
                )?;
                self.pay_meeting_post(
                    pending,
                    &prepared,
                    personal.get(&Good::Food).copied().unwrap_or(0),
                )?;
                for source in prepared.gold_weigher_sources().iter().rev() {
                    self.queue_card_receipts_from(
                        CardId::GoldWeigher,
                        source.activation_event_id(),
                        pending.card_payment_event_id.expect("paid improvement fee"),
                        [(
                            source.user(),
                            goods(&[(Good::Food, 1)]),
                            GoodsSource::PlayerStock {
                                player: pending.player,
                            },
                        )],
                        pending.action_cause(),
                    )?;
                }
                if animal_actions::has_animals(&prepared.quote().pay) {
                    self.invalidate_housing(pending.player);
                }
                pending.card_play = Some(prepared);
                Ok(Stage::CardPaymentAfter)
            }
            Stage::CardPaymentAfter => Ok(Stage::CardBody),
            Stage::CardBody => {
                self.validate_random_occupation(pending)?;
                if pending
                    .card_play
                    .as_ref()
                    .expect("selected card")
                    .cost_choice()
                    .uses_wood_carver()
                    != pending.wood_carver_activation.is_some()
                {
                    return Err(RuleError::InvalidDecision(
                        "Wood Carver selection lost its source".into(),
                    ));
                }
                self.validate_selected_wood_carver(pending.player, pending.wood_carver_activation)?;
                let prior = pending.card_play.as_ref().expect("selected card");
                let Some(contextual_cost) =
                    self.card_contextual_cost_at_pending(pending, prior.card())
                else {
                    if pending.card_payment_event_id.is_none() {
                        Self::return_to_card_choice(pending);
                        return Ok(Stage::ActionChoice);
                    }
                    return Err(RuleError::InvalidDecision(
                        "card opportunity changed after payment".into(),
                    ));
                };
                if pending.card_payment_event_id.is_some()
                    && contextual_cost != *prior.contextual_play_cost()
                {
                    return Err(RuleError::InvalidDecision(
                        "card contextual cost changed after payment".into(),
                    ));
                }
                if pending.card_payment_event_id.is_none() {
                    let prior = pending.card_play.as_ref().expect("selected card");
                    pending.card_play =
                        match self.state.card_table.prepare_play_with_conditions_and_cost(
                            pending.player,
                            prior.card(),
                            &self.state.players[pending.player].inventory,
                            prior.cost_choice().clone(),
                            self.card_play_conditions_with_pending(
                                pending.player,
                                prior.card(),
                                prior.occupation_food_cost(),
                                Some(pending),
                            ),
                            contextual_cost,
                            self.state.round,
                        ) {
                            Ok(prepared) if !prepared.quote().has_payment() => Some(prepared),
                            Ok(_) | Err(_) => {
                                Self::return_to_card_choice(pending);
                                return Ok(Stage::ActionChoice);
                            }
                        };
                }
                let play_timing = self.card_play_timing(pending);
                let prepared = pending.card_play.as_ref().expect("selected card");
                let farm = self
                    .card_play_conditions_with_pending(
                        pending.player,
                        prepared.card(),
                        None,
                        Some(pending),
                    )
                    .farm;
                let major_played_as_minor = self.major_is_played_as_minor(pending, prepared.card());
                let improvement_payment_sources = if self.records_improvement_payment_sources() {
                    self.state
                        .card_table
                        .improvements_used_for_payment(prepared, farm)
                        .map_err(card_error)?
                } else {
                    vec![]
                };
                let outcome = self
                    .state
                    .card_table
                    .commit_play_with_farm(
                        prepared.clone(),
                        pending.card_event_id.expect("card activation ID"),
                        farm,
                        play_timing,
                    )
                    .map_err(card_error)?;
                if let Some(activation) = pending.wood_carver_activation {
                    self.record_source_use(activation.use_key(), Some(pending.work_turn_event_id))?;
                }
                if matches!(
                    pending.granted_action.as_ref(),
                    Some(cards::GrantedAction::InvestorMajors { purchased: 0 })
                ) {
                    self.state
                        .card_table
                        .archive_hand(pending.player)
                        .map_err(card_error)?;
                }
                if outcome.quote.card == CardId::Almshouse {
                    self.track_begging_origins()?;
                }
                for &returned in &outcome.quote.return_cards {
                    self.clear_returned_improvement_grain(returned);
                    let actor = &mut self.state.players[pending.player];
                    actor.card_crops.remove(returned);
                    let site = match returned {
                        CardId::BackyardWell => Some(farm::FarmSiteCard::BackyardWell),
                        CardId::Bonfire => Some(farm::FarmSiteCard::Bonfire),
                        _ => None,
                    };
                    if let Some(site) = site.filter(|site| actor.farm.card_site(*site).is_some()) {
                        actor.farm = actor
                            .farm
                            .remove_card_site(site)
                            .map_err(|error| RuleError::InvalidFarmPlan(error.to_string()))?;
                    }
                }
                if outcome.quote.card == CardId::LandscapeDesign
                    || outcome
                        .quote
                        .return_cards
                        .contains(&CardId::LandscapeDesign)
                {
                    self.state.players[pending.player]
                        .farm
                        .set_independent_field_plowing(
                            outcome.quote.card == CardId::LandscapeDesign,
                        );
                }
                let wall_source = self
                    .state
                    .card_table
                    .rule_source(pending.player, CardId::SharedWall);
                self.state.players[pending.player]
                    .farm
                    .set_shared_wall_source(wall_source)
                    .map_err(|error| RuleError::InvalidFarmPlan(error.to_string()))?;

                if !self
                    .state
                    .card_table
                    .active_owned(pending.player)
                    .expect("known player")
                    .contains(&CardId::ReedHut)
                    && self.state.players[pending.player]
                        .reed_hut_resident
                        .as_ref()
                        .is_some_and(|resident| resident.space.is_none())
                {
                    self.state.players[pending.player].reed_hut_resident = None;
                }
                self.invalidate_housing(pending.player);
                let source_activation_event_id = pending.card_event_id.expect("card activation ID");
                if outcome.quote.card == CardId::PestExterminator {
                    self.place_round_card_fences(pending.player);
                }
                if outcome.quote.card == CardId::EastIndiaCompany {
                    self.initialize_east_india_company(
                        self.state
                            .card_table
                            .rule_source(pending.player, outcome.quote.card)
                            .expect("just played East India Company source"),
                    );
                }
                if outcome.quote.card == CardId::Contortionist {
                    self.initialize_contortionist(
                        self.state
                            .card_table
                            .rule_source(pending.player, outcome.quote.card)
                            .expect("played occupation"),
                    );
                }
                if outcome.quote.card == CardId::Veterinarian {
                    self.initialize_veterinarian(
                        self.state
                            .card_table
                            .rule_source(pending.player, outcome.quote.card)
                            .expect("just played Veterinarian source"),
                    );
                }
                self.queue_green_action_layout(
                    outcome.quote.card,
                    source_activation_event_id,
                    pending.player,
                )?;
                self.admit_round_start_card(
                    pending,
                    outcome.quote.card,
                    source_activation_event_id,
                )?;
                self.create_card_action_space(
                    pending.player,
                    outcome.quote.card,
                    source_activation_event_id,
                )?;
                if cards::metadata(outcome.quote.card).kind == cards::CardKind::Occupation {
                    self.collect_baking_powder_grain(
                        pending.player,
                        source_activation_event_id,
                        pending.action_cause(),
                    )?;
                }
                let qualifying_improvement_built = match outcome.quote.card {
                    CardId::KitchenMaid => self.state.card_table.successful_plays().any(|play| {
                        play.owner == pending.player
                            && cards::ImprovementGroup::CookingHearth.contains(play.card)
                    }),
                    CardId::WaterCarrier => self.state.card_table.has_been_played(CardId::Well),
                    _ => false,
                };
                if let Some(cards::Effect::CreateReservations {
                    source,
                    receipts,
                    repeat,
                }) = cards::initial_conditional_schedule(
                    outcome.quote.card,
                    self.state.round,
                    self.card_farm_facts(pending.player),
                    qualifying_improvement_built,
                )
                .map_err(card_error)?
                {
                    self.state
                        .card_table
                        .create_reservations(ReservationBatch {
                            owner: pending.player,
                            source,
                            source_activation_event_id,
                            cause_event_id: source_activation_event_id,
                            created_round: self.state.round,
                            receipts,
                            repeat,
                        })
                        .map_err(card_error)?;
                }
                self.queue_winter_room_discard(
                    pending.player,
                    source_activation_event_id,
                    pending.action_cause(),
                )?;
                // Every immediate effect inserts its lifecycle work at the
                // front. Visiting in reverse preserves the card's source order.
                for effect in outcome.immediate_effects.iter().rev() {
                    match *effect {
                        cards::Effect::OfferHarvestFeast { source } => {
                            self.queue_harvest_feast(
                                crate::card_table::CardPlayHistory {
                                    card: source,
                                    owner: pending.player,
                                    event_id: source_activation_event_id,
                                    round: self.state.round,
                                },
                                pending.action_cause(),
                            )?;
                        }
                        cards::Effect::Remodel { source } => {
                            self.queue_immediate_remodel(
                                crate::card_table::CardPlayHistory {
                                    card: source,
                                    owner: pending.player,
                                    event_id: source_activation_event_id,
                                    round: self.state.round,
                                },
                                pending.action_cause(),
                            )?;
                        }
                        cards::Effect::BuyImmediateAnimals { source } => {
                            self.queue_immediate_animal_purchase(
                                crate::card_table::CardPlayHistory {
                                    card: source,
                                    owner: pending.player,
                                    event_id: source_activation_event_id,
                                    round: self.state.round,
                                },
                                pending.action_cause(),
                            )?;
                        }
                        cards::Effect::MarkMajorFood { source } => {
                            self.queue_major_food_markers(
                                crate::card_table::CardPlayHistory {
                                    card: source,
                                    owner: pending.player,
                                    event_id: source_activation_event_id,
                                    round: self.state.round,
                                },
                                pending.action_cause(),
                            )?;
                        }
                        cards::Effect::PayFencedOpponents { source } => {
                            self.queue_fenced_opponent_payments(
                                crate::card_table::CardPlayHistory {
                                    card: source,
                                    owner: pending.player,
                                    event_id: source_activation_event_id,
                                    round: self.state.round,
                                },
                                pending,
                            )?;
                        }
                        cards::Effect::ChooseStoreGood { source, maximum } => {
                            self.queue_stored_good_deposit(
                                crate::card_table::CardPlayHistory {
                                    card: source,
                                    owner: pending.player,
                                    event_id: source_activation_event_id,
                                    round: self.state.round,
                                },
                                maximum,
                                pending.action_cause(),
                            )?;
                        }
                        cards::Effect::OfferTableConversion {
                            source,
                            ref input,
                            ref output,
                            bonus_points,
                        } => {
                            self.queue_table_conversion(
                                action_spaces::CardActionSpaceRef {
                                    card: source,
                                    owner: pending.player,
                                    activation_event_id: source_activation_event_id,
                                },
                                input.clone(),
                                output.clone(),
                                bonus_points,
                            )?;
                        }
                        cards::Effect::InspectFirstThreeRounds { source } => {
                            self.queue_private_round_inspection(
                                crate::occupation_sources::RuleSource::Physical {
                                    source: crate::occupation_sources::PhysicalRuleSource {
                                        card: source,
                                        owner: pending.player,
                                        activation_event_id: source_activation_event_id,
                                    },
                                },
                                source_activation_event_id,
                                pending.action_cause(),
                            )?;
                        }
                        cards::Effect::RevealDetectiveRound { source } => {
                            self.queue_detective_reveal(crate::action_spaces::CardActionSpaceRef {
                                card: source,
                                owner: pending.player,
                                activation_event_id: source_activation_event_id,
                            })?;
                        }
                        cards::Effect::ScheduleTowheadGrowth => self.schedule_towhead_growth(),
                        cards::Effect::RevealFutureRoundActions { source } => {
                            self.request_future_rounds(
                                crate::action_spaces::CardActionSpaceRef {
                                    card: source,
                                    owner: pending.player,
                                    activation_event_id: source_activation_event_id,
                                },
                                source_activation_event_id,
                                pending.action_cause(),
                            )?;
                        }
                        cards::Effect::OffspringGifts { source } => {
                            let receipts =
                                offspring::gifts(pending.player, self.completed_family_growths());
                            self.queue_card_receipts(
                                source,
                                source_activation_event_id,
                                source_activation_event_id,
                                receipts,
                                pending.action_cause(),
                            )?;
                        }
                        cards::Effect::HarvestGrainAndVegetableFields { source } => {
                            self.queue_crop_rotator_harvest(
                                crate::card_table::CardPlayHistory {
                                    card: source,
                                    owner: pending.player,
                                    event_id: source_activation_event_id,
                                    round: self.state.round,
                                },
                                pending.action_cause(),
                            )?;
                        }
                        cards::Effect::HarvestOwnerGrainFields { .. } => {
                            self.queue_early_grain(
                                pending.player,
                                &OperationRef {
                                    event_id: source_activation_event_id,
                                    parent_event_id: Some(pending.action_event_id),
                                    target: "card-play".into(),
                                },
                                pending.action_cause(),
                            )?;
                        }
                        cards::Effect::HarvestOwnerFieldAndBreeding { source } => {
                            self.queue_owner_field_and_breeding_harvest(
                                crate::card_table::CardPlayHistory {
                                    card: source,
                                    owner: pending.player,
                                    event_id: source_activation_event_id,
                                    round: self.state.round,
                                },
                            )?;
                        }
                        cards::Effect::DrawFieldMessengerCell => {
                            if !self.state.players[pending.player].farm.unused_cells().is_empty() {
                                let operation = self.operation("card-random-draw", Some(source_activation_event_id))?;
                                let mut step = rounds::LifecycleStep::new(
                                    self.state.phase,
                                    self.state.round,
                                    &operation,
                                    None,
                                    Some(pending.player),
                                    rounds::LifecycleEffect::DrawFieldMessengerCell,
                                );
                                step.event.action_cause = pending.action_cause();
                                self.state.lifecycle.push_front(step);
                            }
                        }
                        cards::Effect::DrawGeodeMinors => self.queue_hand_redraw(
                            pending.player, CardId::Geode, source_activation_event_id, pending.action_cause())?,
                        cards::Effect::PlaceIslandsFood => {
                            let actor = &mut self.state.players[pending.player];
                            actor.islands_food = IslandsFood::place(&actor.farm, source_activation_event_id);
                        }
                        cards::Effect::PlaceFrankiStones => self.queue_franki_stones(
                            pending.player, source_activation_event_id, pending.action_event_id, pending.action_cause(),
                        ),
                        cards::Effect::BeggingLetterExchange => self.queue_begging_letter(pending)?,
                        cards::Effect::OfferSpinningMillFood => self.offer_spinning_mill_food(pending),
                        cards::Effect::DrawSpielwieseOccupations => {
                            self.queue_spielwiese_draw(pending)?;
                        }
                        cards::Effect::SetUpMeetingPost => self.queue_meeting_contribution(None, source_activation_event_id, pending.action_event_id, pending.action_cause())?,
                        cards::Effect::DrawGovernorOccupations => {
                            self.queue_governor_draw(
                                pending.player,
                                source_activation_event_id,
                                pending.action_cause(),
                            )?;
                        }
                        cards::Effect::RemovePlayingFamily => {
                            self.queue_cypress_removal(pending, source_activation_event_id)?;
                        }
                        cards::Effect::ReturnPlayingFamily { source }
                        | cards::Effect::SendPlayingFamily { source } => {
                            let source = self.state.card_table.successful_plays()
                                .find(|play| play.card == source && play.owner == pending.player
                                    && play.event_id == source_activation_event_id)
                                .expect("actual play source");
                            self.queue_playing_family_return(source, pending)?;
                        }
                        cards::Effect::CreateReedHutResident { .. } => {
                            if self.free_family_pieces(pending.player) > 0 {
                                self.state.players[pending.player].reed_hut_resident = Some(ReedHutResident {
                                    activation_event_id: source_activation_event_id,
                                    space: None,
                                });
                            }
                        }
                        cards::Effect::ReserveAdult { source, round, food } => {
                            if self.free_family_pieces(pending.player) > 0 {
                                self.schedule_family_pieces(
                                    pending.player, source, source_activation_event_id, [round],
                                    cards::ReservationResolution::AdmitAdult { food },
                                )?;
                            }
                        }
                        cards::Effect::PlaceMail { source } => {
                            self.queue_mail_placement(crate::card_table::CardPlayHistory {
                                card: source, owner: pending.player, event_id: source_activation_event_id, round: self.state.round,
                            }, pending.action_event_id, pending.action_cause());
                        }
                        cards::Effect::CreateRoomResidentGuest { round, .. } => {
                            self.state.players[pending.player].guest_workers.push(GuestWorker {
                                timing: worker_availability::GuestPlacementTiming::RoomResident {
                                    activation_event_id: source_activation_event_id,
                                },
                                use_decision: worker_availability::GuestUseDecision::Accepted,
                                round,
                                space: None,
                            });
                        }
                        cards::Effect::ReserveOccupationFood { source, amount } => {
                            let source = self.state.card_table.physical_rule_source(pending.player, source)
                                .filter(|source| source.activation_event_id == source_activation_event_id)
                                .ok_or_else(|| RuleError::InvalidDecision("occupation Food lost its card activation".into()))?;
                            self.state.card_animal_states.push(crate::card_animals::CardAnimalState {
                                source: crate::occupation_sources::RuleSource::Physical { source },
                                holding: crate::card_animals::CardAnimalHolding::StoredGoods {
                                    goods: goods(&[(Good::Food, amount)]),
                                },
                            });
                        }
                        cards::Effect::ReserveConstructionMaterials { source, ref goods } => {
                            if source == CardId::Workaholic && self.housed_animal_count(pending.player) != 0 {
                                continue;
                            }
                            let source = self.state.card_table.physical_rule_source(pending.player, source)
                                .filter(|source| source.activation_event_id == source_activation_event_id)
                                .ok_or_else(|| RuleError::InvalidDecision("stored materials lost their play".into()))?;
                            self.state.card_animal_states.push(crate::card_animals::CardAnimalState {
                                source: crate::occupation_sources::RuleSource::Physical { source },
                                holding: crate::card_animals::CardAnimalHolding::StoredGoods { goods: goods.clone() },
                            });
                        }
                        cards::Effect::ReserveGuests { source, ref rounds } => {
                            let source = crate::occupation_sources::RuleSource::Physical {
                                source: crate::occupation_sources::PhysicalRuleSource {
                                    card: source,
                                    owner: pending.player,
                                    activation_event_id: source_activation_event_id,
                                },
                            };
                            self.state.players[pending.player].guest_workers.extend(
                                rounds.iter().copied().map(|round| GuestWorker {
                                    timing: worker_availability::GuestPlacementTiming::CardGranted { source },
                                    use_decision: worker_availability::GuestUseDecision::Accepted,
                                    round,
                                    space: None,
                                }),
                            );
                        }
                        cards::Effect::CreateGuest { round, timing, .. } => self.state.players
                            [pending.player]
                            .guest_workers
                            .push(GuestWorker {
                                timing,
                                use_decision: match timing {
                                    worker_availability::GuestPlacementTiming::Ordinary
                                    | worker_availability::GuestPlacementTiming::RoundGranted { .. }
                                    | worker_availability::GuestPlacementTiming::CardGranted { .. }
                                    | worker_availability::GuestPlacementTiming::PhaseAction { .. }
                                    | worker_availability::GuestPlacementTiming::Chef { .. }
                                    | worker_availability::GuestPlacementTiming::RoomResident { .. } => {
                                        worker_availability::GuestUseDecision::Accepted
                                    }
                                    worker_availability::GuestPlacementTiming::AfterOrdinaryPeople => {
                                        worker_availability::GuestUseDecision::Undecided
                                    }
                                },
                                round,
                                space: None,
                            }),
                        cards::Effect::PlaceBakingMarker { source } => {
                            let physical = crate::occupation_sources::PhysicalRuleSource {
                                card: source,
                                owner: pending.player,
                                activation_event_id: source_activation_event_id,
                            };
                            let operation = OperationRef {
                                event_id: source_activation_event_id,
                                parent_event_id: Some(pending.action_event_id),
                                target: "baking-marker-place".into(),
                            };
                            self.state.lifecycle.push_front(rounds::LifecycleStep::new(
                                self.state.phase,
                                self.state.round,
                                &operation,
                                None,
                                Some(pending.player),
                                rounds::LifecycleEffect::AwaitBakingMarker { source: physical },
                            ));
                        }
                        cards::Effect::PlaceFenceMarker { source } => {
                            let operation = OperationRef {
                                event_id: source_activation_event_id,
                                parent_event_id: Some(pending.action_event_id),
                                target: "fence-marker-place".into(),
                            };
                            self.state.lifecycle.push_front(rounds::LifecycleStep::new(
                                self.state.phase,
                                self.state.round,
                                &operation,
                                None,
                                Some(pending.player),
                                rounds::LifecycleEffect::AwaitFenceMarker {
                                    player: pending.player,
                                    source_card: source,
                                },
                            ));
                        }
                        cards::Effect::ImmediateAction {
                            source,
                            ref action,
                            optional,
                        } => {
                            if source == CardId::LoversTryst && !pending.action_use.starting_player_claim_deferred {
                                continue;
                            }
                            let operation = OperationRef {
                                event_id: pending.card_event_id.expect("card activation ID"),
                                parent_event_id: Some(pending.action_event_id),
                                target: "card-play".into(),
                            };
                            self.state.lifecycle.push_front(rounds::LifecycleStep::new(
                                self.state.phase,
                                self.state.round,
                                &operation,
                                None,
                                Some(pending.player),
                                rounds::LifecycleEffect::BeginImmediateGrantedAction {
                                    player: pending.player,
                                    activation_event_id: operation.event_id,
                                    action: action.clone(),
                                    optional,
                                },
                            ));
                        }
                        cards::Effect::RedrawMinorHand { source } | cards::Effect::RedrawOccupationHand { source } => {
                            self.queue_hand_redraw(
                                pending.player,
                                source,
                                source_activation_event_id,
                                pending.action_cause(),
                            )?;
                        }
                        cards::Effect::BakeOpportunity { source } => self.offer_oven_bake(
                            pending.player,
                            source,
                            OperationRef {
                                event_id: pending.card_event_id.expect("card operation ID"),
                                parent_event_id: Some(pending.action_event_id),
                                target: "card-play".into(),
                            },
                            pending.action_cause(),
                        )?,
                        cards::Effect::PlantCardCrop { source, crop } => {
                            let source = self.state.card_table.rule_source(pending.player, source)
                                .expect("newly acquired card field");
                            self.state.players[pending.player].card_crops.sow(source, 0, crop, 0)
                                .map_err(RuleError::InvalidDecision)?;
                        }
                        cards::Effect::Receive { source, ref goods } => {
                            self.queue_card_receipts(
                                source,
                                pending.card_event_id.expect("card activation ID"),
                                pending.card_event_id.expect("card activation ID"),
                                vec![(pending.player, goods.clone())],
                                pending.action_cause(),
                            )?;
                        }
                        cards::Effect::ReceiveAnimalOrAlternate { source, primary, alternate } => {
                            let inventory = &self.state.players[pending.player].inventory;
                            let animal = if inventory.get(&primary.good()).is_some_and(|&count| count > 0) {
                                alternate
                            } else {
                                primary
                            };
                            self.queue_card_receipts(source, source_activation_event_id, source_activation_event_id,
                                vec![(pending.player, goods(&[(animal.good(), 1)]))], pending.action_cause())?;
                        }
                        cards::Effect::ReceiveBegging { source, amount } => {
                            let source = crate::card_table::CardPlayHistory {
                                event_id: source_activation_event_id,
                                owner: pending.player,
                                card: source,
                                round: self.state.round,
                            };
                            let operation = self.operation("begging-receive", Some(source.event_id))?;
                            let mut step = rounds::LifecycleStep::new(
                                self.state.phase,
                                self.state.round,
                                &operation,
                                None,
                                Some(pending.player),
                                rounds::LifecycleEffect::ReceiveBegging { source, amount },
                            );
                            step.event.action_cause = pending.action_cause();
                            self.state.lifecycle.push_front(step);
                        }
                        cards::Effect::ChooseReceive {
                            source,
                            ref options,
                        } => self.queue_immediate_card_choice(
                            pending.player,
                            source,
                            pending.card_event_id.expect("card activation ID"),
                            options
                                .iter()
                                .cloned()
                                .map(|goods| ImmediateCardOption::Receive { goods })
                                .collect(),
                            pending.action_event_id,
                            pending.action_cause(),
                        ),
                        cards::Effect::PlaceChiselArrow => {
                            let options: Vec<_> = self.state.spaces.iter()
                                .filter(|s| self.scheduled_space_round(&s.id).is_some())
                                .map(|s| ImmediateCardOption::PlaceChiselArrow { space: s.id.clone() }).collect();
                            if !options.is_empty() {
                                self.queue_immediate_card_choice(pending.player, CardId::ChiselMaker, source_activation_event_id, options, pending.action_event_id, pending.action_cause());
                            }
                        }
                        cards::Effect::ChooseParlorRoom => {
                            let farm = &self.state.players[pending.player].farm;
                            let mut options: Vec<_> = farm.active_cells()
                                .filter(|&cell| matches!(farm.room_material(cell), Some(farm::HouseMaterial::Wood | farm::HouseMaterial::Clay)))
                                .map(|cell| ImmediateCardOption::ParlorRoom {cell: Some(cell)}).collect();
                            if !options.is_empty() {
                                options.push(ImmediateCardOption::ParlorRoom {cell: None});
                                self.queue_immediate_card_choice(pending.player, CardId::Parlor, source_activation_event_id, options, pending.action_event_id, pending.action_cause());
                            }
                        }
                        cards::Effect::StoreFutureFood => self.queue_future_food_choice(pending.player, source_activation_event_id, pending.action_event_id, pending.action_cause()),
                        cards::Effect::ChooseFarmLawyerRecipient => {
                            let options = (0..PLAYER_COUNT).filter(|&player| player != pending.player)
                                .map(|player| ImmediateCardOption::FarmLawyerRecipient { player }).collect();
                            self.queue_immediate_card_choice(pending.player, CardId::FarmLawyer,
                                source_activation_event_id, options, pending.action_event_id, pending.action_cause());
                        }
                        cards::Effect::ChooseSpittoonNeighbor => {
                            let options = crate::spittoon::neighbors(pending.player).map(|player| ImmediateCardOption::SpittoonNeighbor {player}).to_vec();
                            self.queue_immediate_card_choice(pending.player, CardId::Spittoon, source_activation_event_id, options, pending.action_event_id, pending.action_cause());
                        }
                        cards::Effect::ChooseUnusedCellByLeftNeighbor { source } => {
                            let owner = pending.player;
                            let farm = &self.state.players[owner].farm;
                            let cells = if source == CardId::PoppyField { farm.empty_cells() } else { farm.construction_empty_cells() };
                            let options = cells.into_iter()
                                .map(|cell| ImmediateCardOption::MarkNeighborCell { owner, cell })
                                .collect();
                            self.queue_immediate_card_choice(
                                (owner + 1) % PLAYER_COUNT, source, source_activation_event_id,
                                options, pending.action_event_id, pending.action_cause(),
                            );
                        }
                        cards::Effect::ChooseTenantAnimalReceiptOrder => self.queue_immediate_card_choice(
                            pending.player, CardId::TenantFarmer, source_activation_event_id,
                            [Good::Sheep, Good::Boar, Good::Cattle].into_iter()
                                .map(|animal| ImmediateCardOption::Receive { goods: goods(&[(animal, 1)]) })
                                .collect(),
                            pending.action_event_id, pending.action_cause(),
                        ),
                        cards::Effect::SetAsideWritingManiacOccupations => self.queue_writing_maniac_occupations(
                            pending.player, source_activation_event_id, pending.action_event_id, pending.action_cause(),
                        ),
                        cards::Effect::ChooseDebtCollectorRound => self.queue_immediate_card_choice(
                            pending.player, CardId::DebtCollector, source_activation_event_id,
                            (self.state.round.saturating_add(3)..=14)
                                .map(|round| ImmediateCardOption::DebtCollectorRound { round }).collect(),
                            pending.action_event_id, pending.action_cause(),
                        ),
                        cards::Effect::PrepareStrollerStock => self.queue_stroller_stock(
                            pending.player,
                            source_activation_event_id,
                            pending.action_event_id,
                            pending.action_cause(),
                        ),
                        cards::Effect::PlaceCosmography => {
                            let cells = self.state.players[pending.player].farm.empty_cells();
                            let choices = match cells.as_slice() {
                                [] => vec![],
                                &[only] => [
                                    farm::CosmographyMarkers { reed: Some(only), stone: None },
                                    farm::CosmographyMarkers { reed: None, stone: Some(only) },
                                ].to_vec(),
                                _ => cells.iter().flat_map(|&reed| {
                                    cells.iter().copied().filter(move |&stone| reed != stone)
                                        .map(move |stone| farm::CosmographyMarkers { reed: Some(reed), stone: Some(stone) })
                                }).collect(),
                            };
                            if !choices.is_empty() {
                                self.queue_immediate_card_choice(
                                    pending.player, CardId::Cosmographer, source_activation_event_id,
                                    choices.into_iter().map(|markers| ImmediateCardOption::Cosmography { markers }).collect(),
                                    pending.action_event_id, pending.action_cause(),
                                );
                            }
                        }
                        cards::Effect::PlaceFishPond => {
                            let options=self.state.players[pending.player].farm.construction_empty_cells().into_iter().map(|cell|ImmediateCardOption::FishPondSite{cell}).collect();
                            self.queue_immediate_card_choice(pending.player,CardId::FishPond,source_activation_event_id,options,pending.action_event_id,pending.action_cause());
                        }
                        cards::Effect::DistributeVisitorFood => {
                            let options = self.camembert_food_options(source_activation_event_id);
                            self.queue_immediate_card_choice(pending.player, CardId::Camembert,
                                source_activation_event_id, options, pending.action_event_id, pending.action_cause());
                        }
                        cards::Effect::PlaceParkCemeteryStones => {
                            let space = self.state.spaces.iter_mut().find(|space| space.id == "plow_field")
                                .ok_or_else(|| RuleError::UnknownSpace("plow_field".into()))?;
                            let stone = space.accumulation.entry(Good::Stone).or_default();
                            *stone = stone.checked_add(3).ok_or_else(|| RuleError::InvalidDecision("Park Cemetery stone overflow".into()))?;
                        }
                        cards::Effect::PlaceFiveRingsMarker => {
                            let material = cards::five_rings_material(prepared.cost_choice())
                                .ok_or_else(|| RuleError::InvalidDecision("Five Rings needs its material selection".into()))?;
                            let source = self.state.card_table.physical_rule_source(pending.player, CardId::FiveRings)
                                .filter(|source| source.activation_event_id == source_activation_event_id)
                                .ok_or_else(|| RuleError::InvalidDecision("Five Rings lost its card activation".into()))?;
                            self.state.card_animal_states.push(crate::card_animals::CardAnimalState {
                                source: crate::occupation_sources::RuleSource::Physical { source },
                                holding: crate::card_animals::CardAnimalHolding::DistinctMarkers { goods: [material].into() },
                            });
                        }
                        cards::Effect::PlaceMusketeerMarker => {
                            let options = self.musketeer_marker_choices();
                            self.queue_immediate_card_choice(pending.player, CardId::Musketeer,
                                source_activation_event_id, options, pending.action_event_id, pending.action_cause());
                        }
                        cards::Effect::PlaceBadgerMarker => {
                            let options = self.badger_initial_spaces()
                                .map(|space| ImmediateCardOption::MarkActionSpace { space: space.into() }).collect();
                            self.queue_immediate_card_choice(pending.player, CardId::Badger,
                                source_activation_event_id, options, pending.action_event_id, pending.action_cause());
                        }
                        cards::Effect::ReturnEmptyField => {
                            let source = outcome.quote.card;
                            let options = self.returnable_empty_fields(pending.player, source)
                                .map(|cell| ImmediateCardOption::ReturnEmptyField { cell }).collect();
                            self.queue_immediate_card_choice(pending.player, source, source_activation_event_id,
                                options, pending.action_event_id, pending.action_cause());
                        }
                        cards::Effect::DiscountNextFamilyFeeding => {
                            let round = self.state.round;
                            let started = self.state.lifecycle_trace.iter().rev()
                                .take_while(|e| e.round==round)
                                .any(|e| e.operation.target=="harvest" && e.boundary==Some(Boundary::Start));
                            self.state.players[pending.player].fruitcake_harvest = (round..=14)
                                .find(|&candidate| rounds::is_harvest_round(candidate) && (candidate!=round || !started));
                        }
                        cards::Effect::ChooseCarriagePlacement { source } => {
                            self.queue_carriage_placements(pending, source, source_activation_event_id);
                        }
                        cards::Effect::ReceiveUnusedImprovementWood { source } => {
                            let wood = self.unused_improvement_functions(pending.player, source);
                            if wood > 0 {
                                self.queue_card_receipts(source, source_activation_event_id, source_activation_event_id,
                                    vec![(pending.player, goods(&[(Good::Wood, wood)]))], pending.action_cause())?;
                            }
                        }
                        cards::Effect::PlaceBackDoorFamily => {
                            let options = self.back_door_people(pending.player).into_iter().map(|worker| ImmediateCardOption::BackDoorFamily {worker}).collect();
                            self.queue_immediate_card_choice(pending.player, CardId::BackDoor, source_activation_event_id, options, pending.action_event_id, pending.action_cause());
                        }
                        cards::Effect::PopulateWildAnimals => {
                            let options = self.populate_wild_animals(pending.player)?;
                            if !options.is_empty() {
                                self.queue_immediate_card_choice(pending.player, CardId::WildBreeding,
                                    source_activation_event_id, options, pending.action_event_id, pending.action_cause());
                            }
                        }
                        cards::Effect::ServeHashWithFries => {
                            self.queue_hash_with_fries(pending, source_activation_event_id)?;
                        }
                        cards::Effect::ChooseTulipField => {
                            let options = self.state.players[pending.player].farm.empty_fields()
                                .into_iter().map(|cell| ImmediateCardOption::PlaceTulipFood { cell }).collect();
                            self.queue_immediate_card_choice(pending.player, CardId::TulipField,
                                source_activation_event_id, options, pending.action_event_id, pending.action_cause());
                        }
                        cards::Effect::PlaceRaspberries { source } => self.queue_immediate_card_choice(
                            pending.player, source, pending.card_event_id.expect("card activation ID"),
                            crate::raspberries::site_choices(&self.state.players[pending.player].farm),
                            pending.action_event_id, pending.action_cause(),
                        ),
                        cards::Effect::ChooseImmediate {
                            source,
                            ref options,
                        } => self.queue_immediate_card_choice(
                            pending.player,
                            source,
                            pending.card_event_id.expect("card activation ID"),
                            options.clone(),
                            pending.action_event_id,
                            pending.action_cause(),
                        ),
                        cards::Effect::ReceiveOwnerAndOthersPerMatchingOwnedCard {
                            source,
                            ref matching_cards,
                            ref owner_goods,
                            ref other_goods,
                        } => {
                            let matching_count = u32::try_from(
                                (0..PLAYER_COUNT)
                                    .flat_map(|owner| {
                                        self.state
                                            .card_table
                                            .active_owned(owner)
                                            .expect("known player")
                                            .into_iter()
                                    })
                                    .filter(|card| matching_cards.contains(card))
                                    .count(),
                            )
                            .expect("a card count fits in u32");
                            if matching_count > 0 {
                                let scale = |goods: &Inventory| -> Result<Inventory, RuleError> {
                                    goods
                                        .iter()
                                        .map(|(&good, &amount)| {
                                            amount
                                                .checked_mul(matching_count)
                                                .map(|amount| (good, amount))
                                                .ok_or_else(|| {
                                                    RuleError::InvalidDecision(
                                                        "immediate receipt count overflow".into(),
                                                    )
                                                })
                                        })
                                        .collect()
                                };
                                let owner_goods = scale(owner_goods)?;
                                let other_goods = scale(other_goods)?;
                                let receipts = self.owner_and_others_receipts(
                                    pending.player,
                                    owner_goods,
                                    other_goods,
                                );
                                self.queue_card_receipts(
                                    source,
                                    pending.card_event_id.expect("card activation ID"),
                                    pending.card_event_id.expect("card activation ID"),
                                    receipts,
                                    pending.action_cause(),
                                )?;
                            }
                        }
                        cards::Effect::ReceiveByMatchingOwnedCards { source, ref groups } => {
                            let owned = self
                                .state
                                .card_table
                                .owned(pending.player)
                                .expect("known player");
                            let mut receipt = Inventory::new();
                            for group in groups {
                                let matching_count = u32::try_from(
                                    owned
                                        .iter()
                                        .filter(|card| group.matching_cards.contains(card))
                                        .count(),
                                )
                                .expect("a card count fits in u32");
                                for (&good, &amount) in &group.goods_per_card {
                                    let added =
                                        amount.checked_mul(matching_count).ok_or_else(|| {
                                            RuleError::InvalidDecision(
                                                "immediate receipt count overflow".into(),
                                            )
                                        })?;
                                    let current = receipt.get(&good).copied().unwrap_or(0_u32);
                                    receipt.insert(
                                        good,
                                        current.checked_add(added).ok_or_else(|| {
                                            RuleError::InvalidDecision(
                                                "immediate receipt count overflow".into(),
                                            )
                                        })?,
                                    );
                                }
                            }
                            receipt.retain(|_, amount| *amount > 0);
                            if !receipt.is_empty() {
                                self.queue_card_receipts(
                                    source,
                                    pending.card_event_id.expect("card activation ID"),
                                    pending.card_event_id.expect("card activation ID"),
                                    vec![(pending.player, receipt)],
                                    pending.action_cause(),
                                )?;
                            }
                        }
                        _ => {
                            return Err(RuleError::UnsupportedAction(
                                "immediate card effect".into(),
                            ));
                        }
                    }
                }
                if pending
                    .original_improvements
                    .as_ref()
                    .is_some_and(|plan| plan.businessman_source.is_some())
                    && !self.minor_improvement_for_player(pending.player, outcome.quote.card)
                    && !pending.school_replacement.is_some_and(|replacement| {
                        replacement.opportunity == cards::ImprovementOpportunity::Minor
                    })
                {
                    // A major bought in the replaced first slot does not earn
                    // Businessman's tail for the original or Merchant's repeat.
                    let plan = pending
                        .original_improvements
                        .as_mut()
                        .expect("checked plan");
                    plan.opportunities.truncate(1);
                    plan.businessman_source = None;
                }
                if let Some(plan) = Self::original_improvement_plan(pending)
                    && let Some(cards::GrantedAction::AdditionalImprovementSequence {
                        index, ..
                    }) = pending
                        .granted_action
                        .as_ref()
                        .map(cards::GrantedAction::base_action)
                    && *index >= plan.replacement_start
                    && !self.source_used_in_turn(
                        plan.source.use_key(),
                        Some(pending.work_turn_event_id),
                    )
                {
                    self.record_source_use(
                        plan.source.use_key(),
                        Some(pending.work_turn_event_id),
                    )?;
                }
                let bonus_points = cards::play_bonus_points(outcome.quote.card, self.state.round)
                    .map_err(card_error)?;
                let current_harvest_started =
                    matches!(outcome.quote.card, CardId::NoPotato | CardId::BarberShop)
                        && rounds::is_harvest_round(self.state.round)
                        && self
                            .state
                            .lifecycle_trace
                            .iter()
                            .rev()
                            .take_while(|event| event.round == self.state.round)
                            .any(|event| {
                                event.operation.target == "harvest"
                                    && event.boundary == Some(Boundary::Start)
                            });
                pending.card_result = Some(CardPlayResult {
                    disaster_rounds: (outcome.quote.card == CardId::YearOfDisaster)
                        .then(|| self.disaster_rounds())
                        .flatten(),
                    bonus_points: bonus_points - u32::from(current_harvest_started),
                    major_played_as_minor,
                    improvement_payment_sources,
                    original_improvements: self.successful_improvement_fact(pending),
                    card: outcome.quote.card,
                    returned_cards: outcome.quote.return_cards,
                    passed_to: None,
                    returned_to_own_hand: false,
                });
                Ok(
                    if !matches!(
                        outcome.play_disposition,
                        cards::PlayDisposition::Keep | cards::PlayDisposition::PassLeftAfterUse
                    ) && !passes_after_card_reactions(outcome.quote.card)
                        && !(outcome.play_disposition == cards::PlayDisposition::ReturnOwnHand
                            && self.job_seeker_keeps_occupation(pending))
                    {
                        Stage::CardDisposition
                    } else {
                        Stage::CardAfter
                    },
                )
            }
            Stage::CardDisposition => {
                self.claim_deferred_starting_player(pending);
                let result = pending.card_result.as_mut().expect("card body completed");
                match cards::card(result.card)
                    .map_err(card_error)?
                    .play_disposition
                {
                    cards::PlayDisposition::PassToChosenPlayerWithOccupationMarker => {
                        let activation = pending.card_event_id.expect("card activation ID");
                        let recipient = self.farm_lawyer_recipient(pending.player, activation)?;
                        result.passed_to = Some(
                            self.state
                                .card_table
                                .return_active_to_hand(
                                    pending.player,
                                    result.card,
                                    activation,
                                    cards::PlayDisposition::PassToChosenPlayerWithOccupationMarker,
                                    Some(recipient),
                                )
                                .map_err(card_error)?,
                        );
                    }
                    cards::PlayDisposition::PassToChosenNeighbor => {
                        let activation = pending.card_event_id.expect("card activation ID");
                        let recipient = self.spittoon_neighbor(pending.player, activation)?;
                        result.passed_to = Some(
                            self.state
                                .card_table
                                .return_active_to_hand(
                                    pending.player,
                                    result.card,
                                    activation,
                                    cards::PlayDisposition::PassToChosenNeighbor,
                                    Some(recipient),
                                )
                                .map_err(card_error)?,
                        );
                    }
                    cards::PlayDisposition::PassLeft => {
                        result.passed_to = Some(
                            self.state
                                .card_table
                                .pass_left(
                                    pending.player,
                                    result.card,
                                    pending.card_event_id.expect("card activation ID"),
                                )
                                .map_err(card_error)?,
                        );
                    }
                    cards::PlayDisposition::ReturnOwnHand => {
                        self.state
                            .card_table
                            .return_own_hand(
                                pending.player,
                                result.card,
                                pending.card_event_id.expect("card activation ID"),
                            )
                            .map_err(card_error)?;
                        result.returned_to_own_hand = true;
                    }
                    cards::PlayDisposition::Keep | cards::PlayDisposition::PassLeftAfterUse => {
                        unreachable!("cards kept after play have no disposition step")
                    }
                }
                let passed_after_reactions = passes_after_card_reactions(result.card);
                self.invalidate_housing(pending.player);
                if passed_after_reactions {
                    self.finish_card_action(pending)
                } else {
                    Ok(Stage::CardAfter)
                }
            }
            Stage::CardAfter => {
                if pending.card_result.as_ref().is_some_and(|result| {
                    passes_after_card_reactions(result.card) && result.passed_to.is_none()
                }) {
                    return Ok(Stage::CardDisposition);
                }
                self.finish_card_action(pending)
            }
            _ => Err(RuleError::DecisionRequired),
        }
    }

    fn finish_card_action(&mut self, pending: &mut Pending) -> Result<Stage, RuleError> {
        if self.state.players[pending.player].housing_pending {
            self.open_housing(
                pending.player,
                OperationRef {
                    event_id: pending.card_event_id.expect("card activation ID"),
                    parent_event_id: Some(pending.action_event_id),
                    target: "card-play".into(),
                },
                0,
                pending.action_cause(),
            );
        }
        if pending
            .granted_action
            .as_mut()
            .is_some_and(cards::GrantedAction::advance_granted_card_sequence)
        {
            Self::return_to_card_choice(pending);
            return Ok(Stage::ActionChoice);
        }
        Ok(if pending.completion.is_work_turn() {
            Stage::ActionUseAfter
        } else {
            Stage::Handoff
        })
    }

    fn farm_lawyer_recipient(&self, owner: usize, activation: u64) -> Result<usize, RuleError> {
        if self
            .state
            .card_table
            .physical_rule_source(owner, CardId::FarmLawyer)
            .is_none_or(|source| source.activation_event_id != activation)
        {
            return Err(RuleError::InvalidDecision(
                "Farm Lawyer source changed".into(),
            ));
        }
        self.state
            .lifecycle_trace
            .iter()
            .rev()
            .find_map(|event| match event.result {
                Some(LifecycleResult::ImmediateCardChoice {
                    source_card: CardId::FarmLawyer,
                    option: ImmediateCardOption::FarmLawyerRecipient { player },
                }) if event.operation.event_id == activation
                    && event.actor == Some(owner)
                    && player < PLAYER_COUNT
                    && player != owner =>
                {
                    Some(player)
                }
                _ => None,
            })
            .ok_or_else(|| RuleError::InvalidDecision("Farm Lawyer needs its chosen player".into()))
    }

    pub(crate) fn sunday_lessons_may_finish(&self, pending: &Pending) -> bool {
        match pending.granted_action.as_ref() {
            Some(action @ cards::GrantedAction::SundaySchoolLessons { .. }) => {
                self.granted_card_choices(pending.player, action).is_empty()
            }
            _ => false,
        }
    }

    fn return_to_card_choice(pending: &mut Pending) {
        pending.wood_carver_activation = None;
        pending.stage = Stage::ActionChoice;
        pending.card_play = None;
        pending.card_event_id = None;
        pending.card_payment_event_id = None;
        pending.card_result = None;
        pending.random_occupation = None;
        pending.occupation_replacement = None;
        pending.forced_occupation_payment = None;
        pending.school_replacement = None;
    }
    pub(crate) fn barbecue_maximum(
        &self,
        player: usize,
        opportunity: Option<u64>,
    ) -> Option<(u32, u64)> {
        let pending = self.state.pending.as_ref()?;
        let cards::GrantedAction::Barbecue { maximum_animals } = pending.granted_action.as_ref()?
        else {
            return None;
        };
        if pending.player != player
            || opportunity.is_some_and(|id| id != pending.action_event_id)
            || !matches!(
                pending.completion,
                PendingCompletion::ImmediateCardEffect { .. }
            )
            || !pending.suspended_pending.as_ref().is_some_and(|parent| {
                parent
                    .card_play
                    .as_ref()
                    .is_some_and(|play| play.card() == CardId::Barbecue)
                    && parent.card_event_id == pending.action_operation().parent_event_id
            })
        {
            return None;
        }
        Some((*maximum_animals, pending.action_event_id))
    }
    pub(crate) fn validate_barbecue_quantity(
        &self,
        player: usize,
        opportunity: Option<u64>,
        used: u32,
        units: u32,
    ) -> Result<(), RuleError> {
        let (maximum, _) = self.barbecue_maximum(player, opportunity).ok_or_else(|| {
            RuleError::InvalidDecision("Barbecue requires its printed play opportunity".into())
        })?;
        if used.checked_add(units).is_none_or(|total| total > maximum) {
            return Err(RuleError::InvalidDecision(
                "Barbecue exceeds the family count at play".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn card_conversion_quote(
        &self,
        player: usize,
        card: CardId,
        recipe_index: usize,
        units: u32,
    ) -> Result<(ConversionQuote, Target, Option<u64>), RuleError> {
        check_player(player)?;
        if !self.raw_conversion_allowed(player) {
            return Err(RuleError::InvalidDecision(
                "card conversion requires an open decision".into(),
            ));
        }
        let (target, opportunity_id) = self.card_conversion_period(player, card, recipe_index)?;
        let limit = cards::card(card).map_err(card_error)?.conversions[recipe_index].limit;
        let source = self.conversion_source(player, card, recipe_index)?;
        crate::baking::validate_oven_mode(
            source,
            recipe_index,
            opportunity_id,
            &self.state.conversion_usage,
        )?;
        let used_input = self.conversion_used_input(source, recipe_index, limit, opportunity_id);
        let (owner_cards, cards_in_play) = self.conversion_owned_cards(player)?;
        let available = self.conversion_input_stock(player);
        let quote = cards::quote_conversion_with_available_inventory(
            card,
            recipe_index,
            units,
            &ConversionContext {
                inventory: &self.state.players[player].inventory,
                forbid_animal_to_food: self.vegetarian_animal_food_forbidden(player),
                vegetable_food_reduction: self.vegetable_food_reduction(player),
                owner_cards: &owner_cards,
                cards_in_play: &cards_in_play,
                target,
                boundary: Boundary::During,
                breeding: self.resolving_breeding() && self.early_newborn_budget(player).is_none(),
                birth_settlement: self.resolving_birth_settlement()
                    && self.early_newborn_budget(player).is_none(),
                used_input,
            },
            &available,
        )
        .map_err(card_error)?;
        self.validate_early_newborn_conversion(player, &quote.input)?;
        if crate::animal_actions::has_animals(&quote.input)
            && self.early_newborn_budget(player).is_some()
            && quote.output.get(&Good::Food).copied().unwrap_or(0) == 0
        {
            return Err(RuleError::InvalidDecision(
                "newborn animals may only be cooked".into(),
            ));
        }
        if quote.limit.input_maximum().is_some() && opportunity_id.is_none() {
            return Err(RuleError::InvalidDecision(
                "conversion requires an open opportunity".into(),
            ));
        }
        if card == CardId::Barbecue {
            self.validate_barbecue_quantity(player, opportunity_id, used_input, units)?;
        }
        self.validate_forced_baking_conversion(player, target, opportunity_id, &quote.input)?;
        if self.forced_baking_remaining(player).is_none() {
            self.require_academy_conversion(
                player,
                &quote.input,
                &quote.output,
                &quote.deferred_output,
            )?;
        }
        self.quote_pieceworker_conversion(player, &quote.input)?;
        self.quote_action_advance_conversion(player, &quote.input, &quote.output)?;
        Ok((quote, target, opportunity_id))
    }
    pub(crate) fn card_conversion_period(
        &self,
        player: usize,
        card: CardId,
        recipe_index: usize,
    ) -> Result<(Target, Option<u64>), RuleError> {
        check_player(player)?;
        if !Self::supported_card(card)
            || !self
                .conversion_cards(player)
                .map_err(card_error)?
                .contains(&card)
        {
            return Err(RuleError::InvalidDecision(
                "the player must own an enabled conversion card".into(),
            ));
        }
        let recipe = cards::card(card)
            .map_err(card_error)?
            .conversions
            .get(recipe_index)
            .cloned()
            .ok_or_else(|| RuleError::InvalidDecision("unknown conversion recipe".into()))?;
        if recipe.trigger.target == Target::BreadBake && !self.marked_baking_permission_live() {
            return Err(RuleError::InvalidDecision(
                "marked baking source expired".into(),
            ));
        }
        let (target, opportunity_id) = match recipe.trigger.target {
            Target::Game if matches!(card, CardId::Politician | CardId::LemonTrader) => {
                (Target::Game, Some(self.state.round_context.round_id))
            }
            Target::CardPlay if card == CardId::Barbecue => (
                Target::CardPlay,
                self.barbecue_maximum(player, None).map(|(_, event)| event),
            ),
            Target::BreadBake => (
                Target::BreadBake,
                self.state
                    .baking
                    .as_ref()
                    .filter(|b| b.current.player == player)
                    .and_then(|b| b.current.operation.as_ref())
                    .map(|op| op.event_id),
            ),
            Target::Harvest => (
                Target::Harvest,
                match self.current_almanac_conversion_harvest() {
                    Some((owner, id)) => (player == owner).then_some(id),
                    None => matches!(self.state.phase, Phase::Harvest | Phase::Feeding)
                        .then_some(self.state.round_context.harvest_id)
                        .flatten(),
                },
            ),
            Target::HarvestFeeding => (Target::HarvestFeeding, self.feeding_opportunity_id()),
            _ => (Target::Game, None),
        };
        if matches!(target, Target::Harvest | Target::HarvestFeeding)
            && let Some(harvest_event_id) = self.state.round_context.harvest_id
            && !self.harvest_participates(
                player,
                &OperationRef {
                    event_id: harvest_event_id,
                    parent_event_id: Some(self.state.round_context.round_id),
                    target: "harvest".into(),
                },
            )
        {
            return Err(RuleError::InvalidDecision(
                "the player does not participate in this harvest".into(),
            ));
        }
        if target != Target::Game && opportunity_id.is_none() {
            return Err(RuleError::InvalidDecision(
                "conversion requires its matching open period".into(),
            ));
        }
        Ok((target, opportunity_id))
    }
    pub(crate) fn card_conversion_candidates(&self, player: usize) -> Vec<Command> {
        if !self.raw_conversion_allowed(player) {
            return vec![];
        }
        self.conversion_cards(player)
            .expect("known player")
            .iter()
            .flat_map(|&card| {
                (0..cards::card(card)
                    .expect("owned card has an executable definition")
                    .conversions
                    .len())
                    .flat_map(move |recipe_index| {
                        (1..=self.card_conversion_unit_bound(player, card, recipe_index))
                            .filter_map(move |units| {
                                self.card_conversion_quote(player, card, recipe_index, units)
                                    .ok()
                                    .map(|_| Command::ConvertCard {
                                        player,
                                        card,
                                        recipe_index,
                                        units,
                                    })
                            })
                    })
            })
            .collect()
    }
    pub(crate) fn card_conversion_unit_bound(
        &self,
        player: usize,
        card: CardId,
        recipe_index: usize,
    ) -> u32 {
        let Ok(definition) = cards::card(card) else {
            return 0;
        };
        let Some(recipe) = definition.conversions.get(recipe_index) else {
            return 0;
        };
        let inventory = self.conversion_input_stock(player);
        let input_bound = recipe
            .input_per_unit
            .iter()
            .filter(|(_, amount)| **amount > 0)
            .map(|(good, amount)| inventory.get(good).copied().unwrap_or(0) / amount)
            .min();
        match (input_bound, recipe.limit.input_maximum()) {
            (Some(bound), Some(maximum)) => bound.min(maximum),
            (Some(bound), None) if recipe.limit == Limit::None => bound,
            (None, Some(maximum)) => maximum,
            // Unlimited input-free conversions would create infinite actions.
            _ => 0,
        }
    }
    pub(crate) fn conversion_used_input(
        &self,
        source: crate::mooch::ConversionSource,
        recipe_index: usize,
        limit: Limit,
        opportunity_id: Option<u64>,
    ) -> u32 {
        let Some(scope) = ConversionUsageScope::for_recipe(recipe_index, limit) else {
            return 0;
        };
        self.state
            .conversion_usage
            .iter()
            .find(|usage| {
                usage.source.use_key() == source.use_key()
                    && usage.scope == scope
                    && Some(usage.opportunity_id) == opportunity_id
            })
            .map_or(0, |usage| usage.used_input)
    }
    pub(crate) fn record_conversion_usage(
        &mut self,
        source: crate::mooch::ConversionSource,
        recipe_index: usize,
        limit: Limit,
        opportunity_id: Option<u64>,
        units: u32,
    ) -> Result<(), RuleError> {
        let Some(scope) = ConversionUsageScope::for_recipe(recipe_index, limit) else {
            return Ok(());
        };
        let opportunity_id = opportunity_id
            .ok_or_else(|| RuleError::InvalidDecision("missing conversion opportunity".into()))?;
        if let Some(usage) = self.state.conversion_usage.iter_mut().find(|usage| {
            usage.source.use_key() == source.use_key()
                && usage.scope == scope
                && usage.opportunity_id == opportunity_id
        }) {
            usage.used_input = usage
                .used_input
                .checked_add(units)
                .ok_or_else(|| RuleError::InvalidDecision("conversion use overflow".into()))?;
        } else {
            self.state.conversion_usage.push(ConversionUsage {
                source,
                scope,
                opportunity_id,
                used_input: units,
            });
        }
        Ok(())
    }
    pub(crate) fn commit_card_conversion(
        &mut self,
        player: usize,
        source: crate::mooch::ConversionSource,
        recipe_index: usize,
        units: u32,
        target: Target,
        opportunity_id: Option<u64>,
    ) -> Result<ConversionQuote, RuleError> {
        if target == Target::BreadBake && !self.marked_baking_permission_live() {
            return Err(RuleError::InvalidDecision(
                "marked baking source expired".into(),
            ));
        }
        let card = source.card();
        self.validate_conversion_source(player, card, recipe_index, source)?;
        let limit = cards::card(card)
            .map_err(card_error)?
            .conversions
            .get(recipe_index)
            .ok_or_else(|| RuleError::InvalidDecision("unknown conversion recipe".into()))?
            .limit;
        if limit.input_maximum().is_some() && opportunity_id.is_none() {
            return Err(RuleError::InvalidDecision(
                "missing conversion opportunity".into(),
            ));
        }
        crate::baking::validate_oven_mode(
            source,
            recipe_index,
            opportunity_id,
            &self.state.conversion_usage,
        )?;
        let used_input = self.conversion_used_input(source, recipe_index, limit, opportunity_id);
        let (owner_cards, cards_in_play) = self.conversion_owned_cards(player)?;
        let available = self.conversion_input_stock(player);
        let quote = cards::quote_conversion_with_available_inventory(
            card,
            recipe_index,
            units,
            &ConversionContext {
                inventory: &self.state.players[player].inventory,
                forbid_animal_to_food: self.vegetarian_animal_food_forbidden(player),
                vegetable_food_reduction: self.vegetable_food_reduction(player),
                owner_cards: &owner_cards,
                cards_in_play: &cards_in_play,
                target,
                boundary: Boundary::During,
                breeding: self.resolving_breeding() && self.early_newborn_budget(player).is_none(),
                birth_settlement: self.resolving_birth_settlement()
                    && self.early_newborn_budget(player).is_none(),
                used_input,
            },
            &available,
        )
        .map_err(card_error)?;
        self.validate_early_newborn_conversion(player, &quote.input)?;
        if crate::animal_actions::has_animals(&quote.input)
            && self.early_newborn_budget(player).is_some()
            && quote.output.get(&Good::Food).copied().unwrap_or(0) == 0
        {
            return Err(RuleError::InvalidDecision(
                "newborn animals may only be cooked".into(),
            ));
        }
        self.validate_forced_baking_conversion(player, target, opportunity_id, &quote.input)?;
        if self.forced_baking_remaining(player).is_none() {
            self.require_academy_conversion(
                player,
                &quote.input,
                &quote.output,
                &quote.deferred_output,
            )?;
        }
        self.quote_pieceworker_conversion(player, &quote.input)?;
        self.quote_action_advance_conversion(player, &quote.input, &quote.output)?;
        self.record_pieceworker_conversion(player, &quote.input, &quote.output)?;
        // This inventory debit is the convert body, never a goods-pay operation.
        self.pay_with_fraudster_materials(player, &quote.input)?;
        add_goods(&mut self.state.players[player].inventory, &quote.output);
        self.record_conversion_usage(source, recipe_index, quote.limit, opportunity_id, units)?;
        Ok(quote)
    }

    pub(crate) fn conversion_owned_cards(
        &self,
        player: usize,
    ) -> Result<(Vec<CardId>, Vec<CardId>), RuleError> {
        let owner_cards = self.conversion_cards(player).map_err(card_error)?;
        let cards_in_play = (0..PLAYER_COUNT)
            .map(|owner| {
                self.state
                    .card_table
                    .active_owned(owner)
                    .map_err(card_error)
            })
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flat_map(|cards| cards.into_iter())
            .collect();
        Ok((owner_cards, cards_in_play))
    }
}
fn passes_after_card_reactions(card: CardId) -> bool {
    matches!(
        card,
        CardId::NoSonOfMan | CardId::Saxophone | CardId::WateringCan
    )
}

pub(crate) fn card_error(error: impl std::fmt::Display) -> RuleError {
    RuleError::InvalidDecision(format!("card: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::farm::{CellId, Crop, EdgeId, Farm, FarmPlan, Planting};
    use crate::rounds::LifecycleEffect;
    use crate::rule_actions::TimingContext;
    use crate::worker_availability::{GuestPlacementTiming, GuestUseDecision};
    use std::collections::{BTreeSet, VecDeque};

    #[test]
    fn z_earned_portrait_pays_actual_family_and_keeps_points_after_passing() {
        let mut game = fixture();
        let portrait = CardId::try_from(103317).unwrap();
        game.state.card_table =
            crate::card_table::CardTable::new([vec![portrait], vec![], vec![], vec![], vec![]])
                .unwrap();
        game.state.players[0].guest_workers.push(GuestWorker {
            timing: GuestPlacementTiming::Ordinary,
            use_decision: GuestUseDecision::Accepted,
            round: 1,
            space: None,
        });
        game.state.players[0].inventory.insert(Good::Food, 3);
        assert!(!game.card_choices_at(0, "starting_player").iter().any(
            |command| matches!(command, Command::ChooseCard { card, .. } if *card == portrait)
        ));
        game.state.players[0].inventory.insert(Good::Food, 4);
        assert!(game.card_choices_at(0, "starting_player").iter().any(
            |command| matches!(command, Command::ChooseCard { card, .. } if *card == portrait)
        ));
        acquire_at(
            &mut game,
            "starting_player",
            portrait,
            CostChoice::Resources,
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            0
        );
        assert!(!game.state.card_table.owned(0).unwrap().contains(&portrait));
        assert!(game.state.card_table.hand(1).unwrap().contains(&portrait));
        let bodies: Vec<_> = game
            .state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::CardBody)
            .filter_map(|event| event.card.as_ref())
            .filter(|fact| fact.card == portrait)
            .collect();
        assert_eq!(bodies.len(), 1);
        assert_eq!(
            serde_json::to_value(&bodies[0].result).unwrap()["bonus_points"],
            4
        );
        assert_eq!(
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0
            ),
            4
        );
        let saved = serde_json::to_string(&game).unwrap();
        let restored: Game = serde_json::from_str(&saved).unwrap();
        assert_eq!(
            crate::earned_points::earned_card_points(
                &restored.state.trace,
                &restored.state.lifecycle_trace,
                0
            ),
            4
        );
        assert_eq!(
            serde_json::to_value(&restored.state.trace).unwrap(),
            serde_json::to_value(&game.state.trace).unwrap()
        );
    }

    #[test]
    fn bottles_prices_the_current_family_through_the_normal_improvement_cost() {
        let mut game = fixture();
        let card = CardId::Bottles;
        game.state.card_table = crate::card_table::CardTable::new([
            vec![card, CardId::Bricklayer],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        direct_play(&mut game, 0, CardId::Bricklayer, CostChoice::Resources);
        game.state.players[0].workers.push(None);
        game.state.players[0].guest_workers.push(GuestWorker {
            timing: worker_availability::GuestPlacementTiming::Ordinary,
            use_decision: worker_availability::GuestUseDecision::Accepted,
            round: game.state.round,
            space: None,
        });
        game.state.players[0].inventory = goods(&[(Good::Food, 2), (Good::Clay, 2)]);
        assert!(
            game.card_choices_for_card_at(0, "major_or_minor", card)
                .is_empty()
        );
        game.state.players[0].inventory.insert(Good::Food, 3);
        acquire_at(&mut game, "major_or_minor", card, CostChoice::Resources);
        assert!(game.state.players[0].inventory.is_empty());
        assert_eq!(game.calculate_outcome().scores[0].cards, 4);
    }

    #[test]
    fn z_earned_portrait_counts_newborn_family_but_excludes_guests_and_independent_hut_resident() {
        for destination in [
            FamilyGrowthDestination::Supply,
            FamilyGrowthDestination::ReedHutResident,
        ] {
            let mut game = fixture();
            game.state.card_table = crate::card_table::CardTable::new([
                vec![CardId::ReedHut, CardId::Portrait],
                vec![],
                vec![],
                vec![],
                vec![],
            ])
            .unwrap();
            acquire_at(
                &mut game,
                "starting_player",
                CardId::ReedHut,
                CostChoice::Resources,
            );
            assert!(game.state.players[0].reed_hut_resident.is_some());
            game.state.players[0].workers.fill(None);
            game.state.current_player = Some(0);
            game.undo = None;
            crate::set_current_round_space_for_test(&mut game, "family_growth_without_room");
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: "family_growth_without_room".into(),
                },
            );
            run_until(&mut game, |game| {
                game.state.lifecycle.is_empty()
                    && game
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == Stage::FamilyGrowthChoice)
            });
            apply(
                &mut game,
                Command::ChooseFamilyGrowthDestination {
                    player: 0,
                    destination,
                },
            );
            run_until(&mut game, |game| {
                game.state.pending.is_none() && game.state.lifecycle.is_empty()
            });
            assert_eq!(game.state.players[0].workers.len(), 3);
            assert!(game.state.players[0].newborns.contains(&2));
            assert_eq!(
                game.state.players[0].reed_hut_resident.is_some(),
                destination == FamilyGrowthDestination::Supply
            );
            game.state.players[0].guest_workers.push(GuestWorker {
                timing: GuestPlacementTiming::Ordinary,
                use_decision: GuestUseDecision::Accepted,
                round: game.state.round,
                space: None,
            });
            game.state.players[0].inventory.insert(Good::Food, 6);
            game.state.current_player = Some(0);
            apply(
                &mut game,
                Command::PlaceGuest {
                    player: 0,
                    guest: 0,
                    space: "starting_player".into(),
                },
            );
            run_until(&mut game, |game| {
                game.state.lifecycle.is_empty()
                    && game
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            });
            game.state.players[0].inventory.insert(Good::Food, 5);
            assert!(
                game.card_choices_for_card_at(0, "starting_player", CardId::Portrait)
                    .is_empty()
            );
            game.state.players[0].inventory.insert(Good::Food, 6);
            let portrait = game
                .card_choices_for_card_at(0, "starting_player", CardId::Portrait)
                .into_iter()
                .next()
                .expect("three family members require six food");
            apply(&mut game, portrait);
            run_until(&mut game, |game| {
                game.state.pending.is_none() && game.state.lifecycle.is_empty()
            });
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0),
                0
            );
            assert!(
                game.state
                    .card_table
                    .hand(1)
                    .unwrap()
                    .contains(&CardId::Portrait)
            );
            assert_eq!(
                crate::earned_points::earned_card_points(
                    &game.state.trace,
                    &game.state.lifecycle_trace,
                    0,
                ),
                4
            );
        }
    }

    #[test]
    fn z_earned_designer_conversion_uses_real_goods_and_records_each_body_once() {
        let mut game = fixture();
        let designer = CardId::try_from(103333).unwrap();
        game.state.card_table =
            crate::card_table::CardTable::new([vec![designer], vec![], vec![], vec![], vec![]])
                .unwrap();
        direct_play(&mut game, 0, designer, CostChoice::Resources);
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: designer,
                recipe_index: 0,
                units: 2,
            },
        );
        run_until(&mut game, |game| game.state.lifecycle.is_empty());
        for good in [Good::Wood, Good::Clay, Good::Reed, Good::Stone] {
            assert_eq!(game.state.players[0].inventory[&good], 8);
        }
        assert_eq!(cards::card(designer).unwrap().conversions.len(), 1);
        assert_eq!(
            cards::card(designer).unwrap().conversions[0].input_per_unit,
            goods(&[
                (Good::Wood, 1),
                (Good::Clay, 1),
                (Good::Reed, 1),
                (Good::Stone, 1)
            ])
        );
        let mut incomplete = game.clone();
        incomplete.state.players[0].inventory.remove(&Good::Stone);
        let before = incomplete.clone();
        assert!(
            incomplete
                .apply(
                    "designer-incomplete-set",
                    Command::ConvertCard {
                        player: 0,
                        card: designer,
                        recipe_index: 0,
                        units: 1,
                    }
                )
                .is_err()
        );
        assert_eq!(incomplete, before);
        let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        assert_eq!(restored, game);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 4);
        let converted: Vec<_> = game.state.lifecycle_trace.iter()
            .filter(|event| event.boundary.is_none())
            .filter_map(|event| event.result.as_ref())
            .filter(|result| matches!(result, LifecycleResult::CardConversion { source_card, .. } if *source_card == designer))
            .collect();
        assert_eq!(converted.len(), 1);
        assert_eq!(
            serde_json::to_value(converted[0]).unwrap()["bonus_points"],
            2
        );
        assert_eq!(
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0
            ),
            2
        );
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .all(|event| !matches!(event.result, Some(LifecycleResult::AbilityReceipt { .. })))
        );
    }

    #[test]
    fn z_earned_points_above_i32_survive_final_score_and_save_restore() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Portrait, CardId::GameDesigner],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        direct_play(&mut game, 0, CardId::GameDesigner, CostChoice::Resources);
        let baseline = game.calculate_outcome().scores[0].clone();
        let units = i32::MAX as u32;
        for good in [Good::Wood, Good::Clay, Good::Reed, Good::Stone] {
            game.state.players[0].inventory.insert(good, units);
        }
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::GameDesigner,
                recipe_index: 0,
                units,
            },
        );
        for _ in 0..50 {
            if game.state.lifecycle.is_empty() {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        assert!(game.state.lifecycle.is_empty());
        assert_eq!(game.state.players[0].inventory[&Good::Food], units * 2);
        acquire_at(
            &mut game,
            "starting_player",
            CardId::Portrait,
            CostChoice::Resources,
        );
        let expected_points = i64::from(units) + 4;
        assert_eq!(
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                0,
            ),
            expected_points
        );
        let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        for branch in [&game, &restored] {
            let outcome = branch.calculate_outcome();
            assert_eq!(outcome.scores[0].cards, expected_points);
            assert_eq!(outcome.scores[0].total, baseline.total + expected_points);
            assert_eq!(outcome.winners, vec![0]);
        }
    }

    #[test]
    fn z_earned_designer_simultaneous_conversion_preserves_points_save_retry_and_undo() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::GameDesigner],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        direct_play(&mut game, 0, CardId::GameDesigner, CostChoice::Resources);
        direct_play(&mut game, 0, CardId::Fireplace2, CostChoice::Resources);
        let before = game.state.clone();
        let before_score = game.calculate_outcome().scores[0].cards;
        let command = Command::ConvertCardBatch {
            player: 0,
            selections: vec![
                CardConversionSelection {
                    card: CardId::GameDesigner,
                    recipe_index: 0,
                    units: 2,
                },
                CardConversionSelection {
                    card: CardId::Fireplace2,
                    recipe_index: 0,
                    units: 1,
                },
            ],
        };
        let receipt = game.apply("designer-batch", command.clone()).unwrap();
        let queued = game.clone();
        assert_eq!(
            game.apply("designer-batch", command.clone()).unwrap(),
            receipt
        );
        assert_eq!(game, queued);
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        assert_eq!(restored.apply("designer-batch", command).unwrap(), receipt);
        run_until(&mut game, |game| game.state.lifecycle.is_empty());
        run_until(&mut restored, |game| game.state.lifecycle.is_empty());
        assert_eq!(game, restored);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 6);
        assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 2);
        for good in [Good::Wood, Good::Clay, Good::Reed, Good::Stone] {
            assert_eq!(
                game.state.players[0].inventory[&good],
                before.players[0].inventory[&good] - 2
            );
        }
        let bodies: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none())
            .filter_map(|event| match event.result.as_ref() {
                Some(LifecycleResult::CardConversionBatch { contributions, .. }) => {
                    Some(contributions)
                }
                _ => None,
            })
            .collect();
        assert_eq!(bodies.len(), 1);
        assert_eq!(bodies[0].len(), 2);
        assert_eq!(bodies[0][0].card, CardId::GameDesigner);
        assert_eq!(bodies[0][0].bonus_points, 2);
        assert_eq!(bodies[0][1].bonus_points, 0);
        assert_eq!(game.calculate_outcome().scores[0].cards, before_score + 2);
        game.apply("designer-batch-undo", Command::Undo { player: 0 })
            .unwrap();
        assert_eq!(game.state, before);
        assert_eq!(game.calculate_outcome().scores[0].cards, before_score);
    }

    #[test]
    fn z_earned_ranch_points_survive_returning_the_card_for_madonna_statue() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Ranch, CardId::MadonnaStatue],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        let cells = game.state.players[0]
            .farm
            .unused_cells()
            .into_iter()
            .collect();
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells,
            })
            .unwrap()
            .0;
        acquire_at(
            &mut game,
            "starting_player",
            CardId::Ranch,
            CostChoice::Resources,
        );
        assert_eq!(game.state.players[0].inventory[&Good::Food], 26);
        assert_eq!(game.calculate_outcome().scores[0].cards, 13);
        let played_round = game.state.round;
        game.state.round = 14;
        assert_eq!(game.calculate_outcome().scores[0].cards, 13);
        game.state.round = played_round;
        direct_play(&mut game, 0, CardId::Fireplace2, CostChoice::Resources);
        game.state.current_player = Some(0);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "major_or_minor".into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
                && game.state.lifecycle.is_empty()
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::MadonnaStatue,
                cost: CostChoice::ReturnImprovements {
                    cards: vec![CardId::Ranch, CardId::Fireplace2],
                },
            },
        );
        run_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert!(
            !game
                .state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Ranch)
        );
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::MadonnaStatue)
        );
        assert_eq!(game.state.players[0].inventory[&Good::Food], 26);
        assert_eq!(game.calculate_outcome().scores[0].cards, 15);
        let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        assert_eq!(restored.calculate_outcome().scores[0].cards, 15);
    }

    #[test]
    fn z_earned_cube_cutter_requires_a_full_harvest_field_opportunity() {
        let cube = CardId::try_from(103335).unwrap();
        let definition = cards::card(cube).expect("Cube Cutter is implemented");
        assert!(definition.conversions.is_empty());
        assert_eq!(definition.abilities.len(), 1);
        assert_eq!(
            definition.abilities[0].trigger.target,
            cards::Target::HarvestField
        );
        assert_eq!(definition.abilities[0].trigger.boundary, Boundary::During);
        assert_eq!(
            definition.abilities[0].execution,
            crate::abilities::Execution::Optional
        );
    }

    #[test]
    fn conversion_usage_requires_qualified_source_and_current_scope() {
        let expected = ConversionUsage {
            source: crate::mooch::ConversionSource::Owned {
                source: crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        card: CardId::HandMill,
                        owner: 0,
                        activation_event_id: 1,
                    },
                },
            },
            scope: ConversionUsageScope::Recipe { recipe_index: 0 },
            opportunity_id: 7,
            used_input: 1,
        };
        let current = serde_json::to_value(&expected).unwrap();
        assert!(current.get("recipe_index").is_none());
        assert_eq!(
            serde_json::from_value::<ConversionUsage>(current.clone()).unwrap(),
            expected
        );
        let mut legacy = current.clone();
        legacy.as_object_mut().unwrap().remove("scope");
        legacy["recipe_index"] = serde_json::json!(0);
        assert!(serde_json::from_value::<ConversionUsage>(legacy.clone()).is_err());
        for mut invalid in [current.clone(), legacy.clone()] {
            invalid["unexpected"] = serde_json::json!(true);
            assert!(serde_json::from_value::<ConversionUsage>(invalid).is_err());
        }
        let mut both = current.clone();
        both["recipe_index"] = serde_json::json!(0);
        let mut missing = legacy.clone();
        missing.as_object_mut().unwrap().remove("recipe_index");
        let mut null_scope = current.clone();
        null_scope["scope"] = serde_json::Value::Null;
        let mut null_recipe = legacy;
        null_recipe["recipe_index"] = serde_json::Value::Null;
        let mut unknown_scope_field = current.clone();
        unknown_scope_field["scope"]["unexpected"] = serde_json::json!(true);
        let mut card_scope = current;
        card_scope["scope"] = serde_json::json!({"kind":"card"});
        assert_eq!(
            serde_json::from_value::<ConversionUsage>(card_scope.clone())
                .unwrap()
                .scope,
            ConversionUsageScope::Card
        );
        for field in ["recipe_index", "unexpected"] {
            let mut nested_extra = card_scope.clone();
            nested_extra["scope"][field] = serde_json::json!(0);
            assert!(serde_json::from_value::<ConversionUsage>(nested_extra).is_err());
        }
        card_scope["recipe_index"] = serde_json::json!(0);
        for invalid in [
            both,
            missing,
            null_scope,
            null_recipe,
            unknown_scope_field,
            card_scope,
        ] {
            assert!(serde_json::from_value::<ConversionUsage>(invalid).is_err());
        }
    }

    #[test]
    fn madonna_statue_normal_and_granted_choices_return_owned_improvements() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::MadonnaStatue, CardId::FishingRod, CardId::Spices],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        direct_play(&mut game, 0, CardId::Fireplace2, CostChoice::Resources);
        direct_play(&mut game, 0, CardId::FishingRod, CostChoice::Resources);
        let command = Command::ChooseCard {
            player: 0,
            card: CardId::MadonnaStatue,
            cost: CostChoice::ReturnImprovements {
                cards: vec![CardId::Fireplace2, CardId::FishingRod],
            },
        };
        assert!(
            game.card_choices_at(0, "starting_player")
                .contains(&command)
        );
        let granted = cards::GrantedAction::PlayCard {
            occupation_food_cost: 0,
            allow_occupation: false,
            allow_minor: true,
        };
        assert!(game.has_structural_granted_card_choice(0, &granted));
        assert!(game.granted_card_choices(0, &granted).contains(&command));
        let before_play = game.clone();
        acquire_at(
            &mut game,
            "starting_player",
            CardId::MadonnaStatue,
            match command {
                Command::ChooseCard { cost, .. } => cost,
                _ => unreachable!(),
            },
        );
        assert!(
            game.state
                .card_table
                .major_supply()
                .contains(&CardId::Fireplace2)
        );
        assert!(
            !game
                .state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::FishingRod)
        );
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::MadonnaStatue)
        );
        assert_eq!(game.state.players[0].inventory[&Good::Clay], 8);
        assert_eq!(game.state.players[0].inventory[&Good::Wood], 9);
        assert!(
            game.commit_card_conversion(
                0,
                crate::mooch::ConversionSource::Owned {
                    source: crate::occupation_sources::RuleSource::Physical {
                        source: crate::occupation_sources::PhysicalRuleSource {
                            card: CardId::Fireplace2,
                            owner: 0,
                            activation_event_id: 1
                        }
                    }
                },
                0,
                1,
                cards::Target::Game,
                None
            )
            .is_err()
        );
        assert!(
            game.state
                .trace
                .iter()
                .any(|event| event.card.as_ref().is_some_and(|fact| fact.card
                    == CardId::MadonnaStatue
                    && fact.return_cards == vec![CardId::Fireplace2, CardId::FishingRod]
                    && fact
                        .result
                        .as_ref()
                        .is_some_and(|result| result.returned_cards == fact.return_cards)))
        );
        let mut fishing_event = game
            .state
            .trace
            .iter()
            .find(|event| {
                event.boundary == Some(Boundary::After)
                    && event
                        .operation
                        .as_ref()
                        .is_some_and(|operation| operation.target == "action-use")
            })
            .unwrap()
            .clone();
        fishing_event.space = "fishing".into();
        let mut still_owned = before_play;
        still_owned
            .enter_timing(TimingContext::from_work(&fishing_event, 1, None).unwrap())
            .unwrap();
        assert!(
            still_owned
                .timing_observation()
                .unwrap()
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::FishingRod)
        );
        game.enter_timing(TimingContext::from_work(&fishing_event, 1, None).unwrap())
            .unwrap();
        assert!(game.timing_observation().is_none());
        enter_harvest(&mut game, 14);
        run_until(&mut game, |game| game.state.phase == Phase::GameComplete);
        assert_eq!(game.state.outcome.as_ref().unwrap().scores[0].cards, 2);
    }

    fn fixture() -> Game {
        let mut game = Game::new(9137, 0).unwrap();
        crate::schedule_round_space_for_test(&mut game, "major_or_minor");
        game.state.spaces.push(round_space("major_or_minor"));
        game.state.players[0].inventory = goods(&[
            (Good::Clay, 10),
            (Good::Stone, 10),
            (Good::Wood, 10),
            (Good::Reed, 10),
            (Good::Vegetable, 3),
        ]);
        game
    }

    #[test]
    fn pi_chisel_maker_first_visitor_spends_the_stone_then_the_arrow_pays_wood_to_its_latest_visitor()
     {
        let mut game = fixture();
        let space = "major_or_minor";
        let card = CardId::ChiselMaker;
        game.state.card_table = CardTable::new([
            vec![card],
            vec![CardId::HandMill],
            vec![CardId::Millstone],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[1].inventory.clear();
        assert!(!game.has_card_opportunity_at(1, space));
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        run_until(&mut game, |g| {
            g.legal_actions()
                .iter()
                .any(|cmd| matches!(cmd, Command::ChooseCard { card: c, .. } if *c == card))
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |g| {
            g.immediate_card_choice_observation().is_some()
        });
        let mark = |target: &str| Command::ChooseImmediateCardEffect {
            player: 0,
            source_card: card,
            option: ImmediateCardOption::PlaceChiselArrow {
                space: target.into(),
            },
        };
        assert!(!game.legal_actions().contains(&mark("fishing")));
        assert!(!game.legal_actions().contains(&mark("cattle")));
        apply(&mut game, mark(space));
        run_until(&mut game, |g| g.state.pending.is_none());
        assert!(game.has_card_opportunity_at(1, space));
        apply(
            &mut game,
            Command::Place {
                player: 1,
                worker: 0,
                space: space.into(),
            },
        );
        run_until(&mut game, |g| {
            g.legal_actions().contains(&Command::ChooseCard {
                player: 1,
                card: CardId::HandMill,
                cost: CostChoice::Resources,
            })
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 1,
                card: CardId::HandMill,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |g| g.state.pending.is_none());
        assert_eq!(game.state.players[1].inventory.get(&Good::Stone), None);
        assert!(
            game.state
                .card_table
                .owned(1)
                .unwrap()
                .contains(&CardId::HandMill)
        );
        let mut game: Game = serde_json::from_slice(&serde_json::to_vec(&game).unwrap()).unwrap();
        assert_eq!(game.live_chisel_arrow().unwrap().facing, Some(1));
        run_until(&mut game, |g| {
            g.state.round == 2 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
        });
        assert!(game.state.lifecycle_trace.iter().any(|event| event.round == 2 && event.actor == Some(1)
            && matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, goods: bundle, .. }) if source.card() == card && bundle == &goods(&[(Good::Wood, 1)]))));
        game.state.current_player = Some(2);
        game.state.players[2].inventory.clear();
        assert!(!game.has_card_opportunity_at(2, space));
        game.state.players[2].inventory.insert(Good::Stone, 1);
        apply(
            &mut game,
            Command::Place {
                player: 2,
                worker: 0,
                space: space.into(),
            },
        );
        run_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
                && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.live_chisel_arrow().unwrap().facing, Some(2));
        assert_eq!(game.state.players[2].inventory.get(&Good::Stone), Some(&1));
    }

    fn stale_improvement_source(game: &Game, card: CardId, reactivate: bool) -> Game {
        let mut stale = game.clone();
        let mut wire = serde_json::to_value(&stale.state.card_table).unwrap();
        let id = serde_json::to_value(card).unwrap();
        if reactivate {
            let activation = wire["activations"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|entry| entry["card"] == id)
                .unwrap();
            let old = activation["activation"]["event_id"].as_u64().unwrap();
            activation["activation"]["event_id"] = (old + 100_000).into();
            let mut history = wire["play_history"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["event_id"] == old)
                .unwrap()
                .clone();
            history["event_id"] = (old + 100_000).into();
            wire["play_history"].as_array_mut().unwrap().push(history);
        } else {
            wire["owned"][0]
                .as_array_mut()
                .unwrap()
                .retain(|owned| owned != &id);
            wire["hands"][0].as_array_mut().unwrap().push(id.clone());
            wire["activations"]
                .as_array_mut()
                .unwrap()
                .retain(|entry| entry["card"] != id);
        }
        stale.state.card_table = serde_json::from_value(wire).unwrap();
        stale
    }

    #[test]
    fn k_traveling_salesman_merchant_partial_original_decline_keeps_repeat() {
        let mut game = fixture();
        game.state.players[0].inventory.insert(Good::Food, 2);
        game.state.card_table = CardTable::new([
            vec![
                CardId::TravelingSalesman,
                CardId::Merchant,
                CardId::Spices,
                CardId::ClayRoof,
                CardId::FishingRod,
                CardId::NlCornSheaf,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [
            CardId::TravelingSalesman,
            CardId::Merchant,
            CardId::NlCornSheaf,
        ] {
            let prepared = game
                .state
                .card_table
                .prepare_play_with_conditions(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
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
        game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Food, 1)]);
        let mut zero = game.clone();
        zero.state.players[0].inventory.insert(Good::Clay, 2);
        zero.state.players[0].inventory.insert(Good::Reed, 1);
        crate::set_current_round_space_for_test(&mut zero, "renovate_then_improvement");
        apply(
            &mut zero,
            Command::Place {
                player: 0,
                worker: 0,
                space: "renovate_then_improvement".into(),
            },
        );
        run_until(&mut zero, |g| {
            g.state.lifecycle.is_empty()
                && g.state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        apply(
            &mut zero,
            Command::ChooseFarm {
                wood_substitution: None,
                construction_payment: None,
                decline_hedge_keeper: false,
                wood_carver: None,
                player: 0,
                plan: FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial,
                },
                room_costs: vec![],
                renovation_cost: None,
            },
        );
        let zero_replacement = Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 0,
        };
        run_until(&mut zero, |g| {
            g.state.lifecycle.is_empty() && g.legal_actions().contains(&zero_replacement)
        });
        apply(&mut zero, zero_replacement);
        apply(&mut zero, Command::FinishAction { player: 0 });
        run_until(&mut zero, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert!(zero.timing_observation().is_none());
        assert!(
            !zero
                .state
                .trace
                .iter()
                .any(|event| event.stage == Stage::CardAfter)
        );
        assert_eq!(zero.state.players[0].inventory.get(&Good::Food), Some(&1));
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "major_or_minor".into(),
            },
        );
        let replacement = Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 0,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&replacement));
        apply(&mut game, replacement);
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::Spices,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |g| {
            g.state.lifecycle.is_empty()
                && g.state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        let successes = game
            .state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::CardAfter)
            .count();
        assert_eq!(successes, 1);
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
        for source in [CardId::TravelingSalesman, CardId::Merchant] {
            for reactivate in [false, true] {
                let mut stale = stale_improvement_source(&game, source, reactivate);
                apply(&mut stale, Command::FinishAction { player: 0 });
                run_until(&mut stale, |g| {
                    g.state.pending.is_none() && g.state.lifecycle.is_empty()
                });
                assert!(stale.timing_observation().is_none());
                assert_eq!(stale.state.players[0].inventory.get(&Good::Food), Some(&1));
                assert_eq!(stale.state.players[0].inventory.get(&Good::Grain), Some(&1));
            }
        }
        apply(&mut game, Command::FinishAction { player: 0 });
        for _ in 0..100 {
            if game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Merchant)
            }) || (game.state.pending.is_none() && game.state.lifecycle.is_empty())
            {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        let timing = game.timing_observation().expect("declining the remaining original purchase retains Merchant after the actual first success");
        let merchant = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::Merchant)
            .expect("Merchant remains available");
        assert!(matches!(&merchant.effect, TimingEffect::GrantAction {
            action: cards::GrantedAction::AfterPayingSupply { payment, action }
        } if payment == &goods(&[(Good::Food, 1)]) && matches!(action.as_ref(),
            cards::GrantedAction::AdditionalImprovementSequence { opportunities, index: 0 }
                if opportunities == &vec![cards::ImprovementOpportunity::Minor; 2])));
        let key = merchant.key;
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
        for reactivate in [false, true] {
            let mut stale = stale_improvement_source(&game, CardId::Merchant, reactivate);
            let before = stale.clone();
            assert!(
                stale
                    .apply(
                        "stale-deferred-merchant-entry",
                        Command::ChooseEffect { player: 0, key }
                    )
                    .is_err()
            );
            assert_eq!(stale, before);
        }
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        for branch in [&mut game, &mut restored] {
            apply(branch, Command::ChooseEffect { player: 0, key });
            run_until(branch, |g| {
                g.state.lifecycle.front().is_some_and(|step| {
                    step.event.boundary.is_none()
                        && matches!(
                            step.effect,
                            crate::rounds::LifecycleEffect::PayAbility { .. }
                        )
                })
            });
            for reactivate in [false, true] {
                let mut stale = stale_improvement_source(branch, CardId::Merchant, reactivate);
                let before = stale.clone();
                assert!(
                    stale
                        .apply("stale-deferred-merchant-payment", Command::Advance)
                        .is_err()
                );
                assert_eq!(stale, before);
            }
            for card in [CardId::ClayRoof, CardId::FishingRod] {
                run_until(branch, |g| {
                    g.state.lifecycle.is_empty()
                        && g.state
                            .pending
                            .as_ref()
                            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
                });
                apply(
                    branch,
                    Command::ChooseCard {
                        player: 0,
                        card,
                        cost: CostChoice::Resources,
                    },
                );
            }
            run_until(branch, |g| {
                g.state.pending.is_none() && g.state.lifecycle.is_empty()
            });
        }
        assert_eq!(game.state, restored.state);
        assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&3));
        assert_eq!(
            game.state
                .trace
                .iter()
                .filter(|event| event.stage == Stage::CardAfter)
                .count(),
            3
        );
        assert!(game.timing_observation().is_none());
    }

    #[test]
    fn k_traveling_salesman_authority_suspended_tail_and_merchant_keep_their_sources() {
        fn accept(game: &mut Game, source: CardId) {
            run_until(game, |g| {
                g.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == source)
                })
            });
            let key = game
                .timing_observation()
                .unwrap()
                .choices
                .iter()
                .find(|choice| choice.source_card == source)
                .unwrap()
                .key;
            apply(game, Command::ChooseEffect { player: 0, key });
            run_until(game, |g| {
                g.state.lifecycle.is_empty()
                    && g.state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            });
        }
        fn choose(card: CardId) -> Command {
            Command::ChooseCard {
                player: 0,
                card,
                cost: CostChoice::Resources,
            }
        }
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            vec![
                CardId::TravelingSalesman,
                CardId::Businessman,
                CardId::Merchant,
                CardId::Spices,
                CardId::ClayRoof,
                CardId::FishingRod,
                CardId::BreadPaddle,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [
            CardId::TravelingSalesman,
            CardId::Businessman,
            CardId::Merchant,
        ] {
            let prepared = game
                .state
                .card_table
                .prepare_play_with_conditions(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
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
        game.state.players[0].inventory = goods(&[(Good::Wood, 5), (Good::Food, 1)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let replacement = Command::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 1,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&replacement));
        apply(&mut game, replacement);
        apply(&mut game, choose(CardId::Spices));
        accept(&mut game, CardId::Businessman);
        let salesman = game
            .state
            .card_table
            .activation(CardId::TravelingSalesman)
            .unwrap()
            .event_id;
        assert_eq!(
            game.source_uses(AbilityUseKey::Physical {
                activation_event_id: salesman
            }),
            0
        );
        for stage in [Stage::ActionChoice, Stage::CardPaymentBody, Stage::CardBody] {
            let mut checkpoint = game.clone();
            if stage != Stage::ActionChoice {
                apply(&mut checkpoint, choose(CardId::ClayRoof));
                run_until(&mut checkpoint, |g| {
                    g.state.lifecycle.is_empty()
                        && g.state
                            .pending
                            .as_ref()
                            .is_some_and(|pending| pending.stage == stage)
                });
            }
            for source in [CardId::TravelingSalesman, CardId::Businessman] {
                for reactivate in [false, true] {
                    let mut stale = stale_improvement_source(&checkpoint, source, reactivate);
                    let before = stale.clone();
                    let command = if stage == Stage::ActionChoice {
                        choose(CardId::ClayRoof)
                    } else {
                        Command::Advance
                    };
                    assert!(
                        stale.apply("stale-suspended-tail", command).is_err(),
                        "{source:?}, {stage:?}, reactivated={reactivate}"
                    );
                    assert_eq!(stale, before);
                }
            }
        }
        apply(&mut game, choose(CardId::ClayRoof));
        run_until(&mut game, |g| {
            g.state.lifecycle.is_empty()
                && g.state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        assert_eq!(
            game.source_uses(AbilityUseKey::Physical {
                activation_event_id: salesman
            }),
            1
        );
        apply(&mut game, choose(CardId::FishingRod));
        accept(&mut game, CardId::Merchant);
        apply(&mut game, choose(CardId::BreadPaddle));
        run_until(&mut game, |g| {
            g.state.lifecycle.is_empty()
                && g.state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::CardPaymentBody)
        });
        for source in [
            CardId::TravelingSalesman,
            CardId::Businessman,
            CardId::Merchant,
        ] {
            for reactivate in [false, true] {
                let mut stale = stale_improvement_source(&game, source, reactivate);
                let before = stale.clone();
                assert!(
                    stale
                        .apply("stale-merchant-parent", Command::Advance)
                        .is_err(),
                    "{source:?}, reactivated={reactivate}"
                );
                assert_eq!(stale, before);
            }
        }
    }

    #[test]
    fn k_perpetual_student_actual_scholar_and_puppeteer_grants_keep_their_source() {
        for source in [CardId::Scholar, CardId::Puppeteer] {
            let mut game = fixture();
            game.state.card_table = CardTable::new([
                vec![
                    source,
                    CardId::PerpetualStudent,
                    CardId::Cook,
                    CardId::Spices,
                ],
                vec![],
                vec![],
                vec![],
                vec![],
            ])
            .unwrap();
            setup_owned(&mut game, source);
            setup_owned(&mut game, CardId::PerpetualStudent);
            game.state.players[0].inventory.clear();
            let suspended = if source == CardId::Scholar {
                for _ in 0..2 {
                    game.state.players[0].farm = game.state.players[0]
                        .farm
                        .plan(FarmPlan::Renovate {
                            route: crate::farm::RenovationRoute::NextMaterial,
                        })
                        .unwrap()
                        .0;
                }
                let operation = game.operation("round", None).unwrap();
                game.enter_timing(TimingContext::round_start(operation, 1))
                    .unwrap();
                None
            } else {
                game.state.current_player = Some(1);
                apply(
                    &mut game,
                    Command::Place {
                        player: 1,
                        worker: 0,
                        space: "p5_build_room_or_traveling_players".into(),
                    },
                );
                run_until(&mut game, |game| {
                    game.state.lifecycle.is_empty()
                        && game
                            .state
                            .pending
                            .as_ref()
                            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
                });
                apply(&mut game, Command::ChooseTravelingPlayers { player: 1 });
                run_until(&mut game, |game| {
                    game.timing_observation().is_some_and(|timing| {
                        timing
                            .choices
                            .iter()
                            .any(|choice| choice.source_card == source)
                    })
                });
                game.state.pending.clone()
            };
            let key = game
                .timing_observation()
                .unwrap()
                .choices
                .iter()
                .find(|choice| choice.source_card == source)
                .unwrap()
                .key;
            apply(&mut game, Command::ChooseEffect { player: 0, key });
            assert_eq!(game.state.pending.as_ref().unwrap().space, "card_grant");
            assert_eq!(
                game.state
                    .pending
                    .as_ref()
                    .unwrap()
                    .suspended_pending
                    .as_deref(),
                suspended.as_ref()
            );
            let choices = game.legal_actions();
            let request = Command::ChooseRandomOccupation {
                player: 0,
                cost: cards::CostChoice::Resources,
            };
            assert!(choices.contains(&request));
            assert_eq!(
                choices.iter().any(|command| {
                    matches!(
                        command,
                        Command::ChooseCard {
                            card: CardId::Spices,
                            ..
                        }
                    )
                }),
                source == CardId::Scholar
            );
            let mut lost_source = game.clone();
            lost_source.state.timing_frames.clear();
            let before = lost_source.clone();
            assert!(
                lost_source
                    .apply("student-expired-grant", request.clone())
                    .is_err()
            );
            assert_eq!(lost_source, before);
            apply(&mut game, request);
            run_until(&mut game, |game| {
                game.state.lifecycle.front().is_some_and(|step| {
                    step.event.operation.target == "card-random-draw"
                        && step.event.boundary.is_none()
                })
            });
            let mut lost_source = game.clone();
            lost_source.state.timing_frames.clear();
            let before = lost_source.clone();
            assert!(
                lost_source
                    .apply("student-expired-draw", Command::Advance)
                    .is_err()
            );
            assert_eq!(lost_source, before);
            apply(&mut game, Command::Advance);
            run_until(&mut game, |game| {
                game.state.lifecycle.is_empty()
                    && game
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == Stage::CardPaymentBody)
            });
            assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
            let mut lost_source = game.clone();
            lost_source.state.timing_frames.clear();
            let before = lost_source.clone();
            assert!(
                lost_source
                    .apply("student-expired-payment", Command::Advance)
                    .is_err()
            );
            assert_eq!(lost_source, before);
            let restored: Game =
                serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
            assert_eq!(restored, game);
            run_until(&mut game, |game| {
                game.state.pending.is_none() && game.state.lifecycle.is_empty()
            });
            assert!(
                game.state
                    .card_table
                    .owned(0)
                    .unwrap()
                    .contains(&CardId::Cook)
            );
            assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
            assert_eq!(game.state.players[0].begging, 0);
            assert!(game.state.timing_frames.is_empty());
            if source == CardId::Puppeteer {
                assert_eq!(game.state.current_player, Some(2));
                assert_eq!(
                    game.state.players[1].workers[0].as_deref(),
                    Some("p5_build_room_or_traveling_players")
                );
            }
        }
    }

    fn apply(game: &mut Game, command: Command) {
        let id = format!("major-unit-{}", game.ledger.len());
        game.apply(&id, command).unwrap();
    }
    fn run_until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
        for _ in 0..500 {
            if condition(game) {
                return;
            }
            apply(game, game.recommend().expect("progress exists"));
        }
        panic!("did not reach requested state");
    }
    fn acquire_at(game: &mut Game, space: &str, card: CardId, cost: CostChoice) {
        apply(
            game,
            Command::Place {
                player: 0,
                worker: 0,
                space: space.into(),
            },
        );
        run_until(game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        apply(
            game,
            Command::ChooseCard {
                player: 0,
                card,
                cost,
            },
        );
        run_until(game, |game| game.state.pending.is_none());
    }
    fn acquire(game: &mut Game, card: CardId, cost: CostChoice) {
        acquire_at(game, "major_or_minor", card, cost);
    }

    #[test]
    fn sheep_ownership_update_reopens_housing_before_card_handoff() {
        let mut game = fixture();
        game.state.players[0].inventory.insert(Good::Sheep, 4);
        game.state.players[0].inventory.insert(Good::Boar, 1);
        let cell = CellId::new(4, 2).unwrap();
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Fence {
                edges: cell.edges().into_iter().collect(),
            })
            .unwrap()
            .0;
        game.state.card_table = crate::card_table::CardTable::new([
            vec![
                CardId::ShepherdsPipe,
                CardId::WoodenPath,
                CardId::MadonnaStatue,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [CardId::ShepherdsPipe, CardId::WoodenPath] {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
                    None,
                    1,
                )
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, activation)
                .unwrap();
        }
        game.state.players[0].housing = crate::livestock::recommend_housing(
            &game.effective_animal_capacities(0),
            &game.state.players[0].inventory,
        )
        .unwrap()
        .placements;
        let before = game.state.clone();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        run_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::MadonnaStatue,
                cost: CostChoice::ReturnImprovements {
                    cards: vec![CardId::ShepherdsPipe, CardId::WoodenPath],
                },
            },
        );
        run_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::CardBody)
        });
        apply(&mut game, Command::Advance);
        run_until(&mut game, |g| {
            g.housing_observation().is_some() || g.state.pending.is_none()
        });
        let housing = game
            .housing_observation()
            .expect("capacity loss must settle before handoff");
        assert_eq!(housing.cause.target, "card-play");
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 4);
        let owned = game.state.card_table.owned(0).unwrap();
        assert!(!owned.contains(&CardId::ShepherdsPipe));
        assert!(!owned.contains(&CardId::WoodenPath));
        assert!(owned.contains(&CardId::MadonnaStatue));
        assert!(game.state.trace.iter().any(|event| {
            event.card.as_ref().is_some_and(|fact| {
                fact.card == CardId::MadonnaStatue
                    && fact.return_cards == vec![CardId::ShepherdsPipe, CardId::WoodenPath]
            })
        }));
        assert!(housing.recommended.released.values().sum::<u32>() >= 2);
        let plan = housing.recommended;
        apply(&mut game, Command::ChooseHousing { player: 0, plan });
        run_until(&mut game, |g| g.state.pending.is_none());
        assert!(!game.state.players[0].housing_pending);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
    }
    #[test]
    fn wildlife_reserve_return_rehouses_owned_animals_before_handoff() {
        let mut game = fixture();
        game.state.players[0].inventory.insert(Good::Sheep, 1);
        game.state.players[0].inventory.insert(Good::Cattle, 1);
        game.state.players[0].inventory.insert(Good::Boar, 1);
        game.state.card_table = crate::card_table::CardTable::new([
            vec![
                CardId::PigCatcher,
                CardId::BerryPicker,
                CardId::WildlifeReserve,
                CardId::DrinkingTrough,
                CardId::MadonnaStatue,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [
            CardId::PigCatcher,
            CardId::BerryPicker,
            CardId::WildlifeReserve,
            CardId::DrinkingTrough,
        ] {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &game.state.players[0].inventory,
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
        game.state.players[0].housing = crate::livestock::recommend_housing(
            &game.effective_animal_capacities(0),
            &game.state.players[0].inventory,
        )
        .unwrap()
        .placements;
        let before = game.state.clone();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        run_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::MadonnaStatue,
                cost: CostChoice::ReturnImprovements {
                    cards: vec![CardId::WildlifeReserve, CardId::DrinkingTrough],
                },
            },
        );
        run_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::CardBody)
        });
        apply(&mut game, Command::Advance);
        run_until(&mut game, |g| {
            g.housing_observation().is_some() || g.state.pending.is_none()
        });
        let housing = game
            .housing_observation()
            .expect("capacity loss must settle before handoff");
        assert_eq!(housing.cause.target, "card-play");
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 1);
        let owned = game.state.card_table.owned(0).unwrap();
        assert!(!owned.contains(&CardId::WildlifeReserve));
        assert!(!owned.contains(&CardId::DrinkingTrough));
        assert!(owned.contains(&CardId::MadonnaStatue));
        assert!(game.state.trace.iter().any(|event| {
            event.card.as_ref().is_some_and(|fact| {
                fact.card == CardId::MadonnaStatue
                    && fact.return_cards == vec![CardId::DrinkingTrough, CardId::WildlifeReserve]
            })
        }));
        assert!(housing.recommended.released.values().sum::<u32>() == 2);
        let plan = housing.recommended;
        apply(&mut game, Command::ChooseHousing { player: 0, plan });
        run_until(&mut game, |g| g.state.pending.is_none());
        assert!(!game.state.players[0].housing_pending);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
    }
    #[test]
    fn yard_trough_return_reopens_mixed_card_housing_before_handoff() {
        let mut game = fixture();
        game.state.players[0].inventory.insert(Good::Sheep, 3);
        game.state.players[0].inventory.insert(Good::Boar, 1);
        game.state.card_table = crate::card_table::CardTable::new([
            vec![
                CardId::OrganicFarmer,
                CardId::AnimalYard,
                CardId::DrinkingTrough,
                CardId::ShepherdsPipe,
                CardId::MadonnaStatue,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [
            CardId::OrganicFarmer,
            CardId::AnimalYard,
            CardId::DrinkingTrough,
            CardId::ShepherdsPipe,
        ] {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &game.state.players[0].inventory,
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
        game.state.players[0].housing = crate::livestock::recommend_housing(
            &game.effective_animal_capacities(0),
            &game.state.players[0].inventory,
        )
        .unwrap()
        .placements;
        let before = game.state.clone();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        run_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::MadonnaStatue,
                cost: CostChoice::ReturnImprovements {
                    cards: vec![CardId::AnimalYard, CardId::DrinkingTrough],
                },
            },
        );
        run_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::CardBody)
        });
        apply(&mut game, Command::Advance);
        run_until(&mut game, |g| {
            g.housing_observation().is_some() || g.state.pending.is_none()
        });
        let housing = game
            .housing_observation()
            .expect("capacity loss must settle before handoff");
        assert_eq!(housing.cause.target, "card-play");
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 3);
        let owned = game.state.card_table.owned(0).unwrap();
        assert!(!owned.contains(&CardId::AnimalYard));
        assert!(!owned.contains(&CardId::DrinkingTrough));
        assert!(owned.contains(&CardId::ShepherdsPipe));
        assert!(owned.contains(&CardId::MadonnaStatue));
        assert!(game.state.trace.iter().any(|event| {
            event.card.as_ref().is_some_and(|fact| {
                fact.card == CardId::MadonnaStatue
                    && fact.return_cards == vec![CardId::AnimalYard, CardId::DrinkingTrough]
            })
        }));
        assert!(housing.recommended.released.values().sum::<u32>() == 3);
        let plan = housing.recommended;
        apply(&mut game, Command::ChooseHousing { player: 0, plan });
        run_until(&mut game, |g| g.state.pending.is_none());
        assert!(!game.state.players[0].housing_pending);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
    }
    #[test]
    fn gamma_home_garden_counts_the_renovation_immediately_preceding_its_play() {
        let mut game = fixture();
        game.state.round = 12;
        let garden = CardId::HomeGarden;
        game.state.card_table =
            CardTable::new([vec![garden], vec![], vec![], vec![], vec![]]).unwrap();
        let space = "renovate_then_improvement";
        crate::set_current_round_space_for_test(&mut game, space);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: space.into(),
            },
        );
        let is_renovation = |cmd: &Command| {
            matches!(
                cmd,
                Command::ChooseFarm {
                    plan: FarmPlan::Renovate { .. },
                    ..
                }
            )
        };
        run_until(&mut game, |g| g.legal_actions().iter().any(is_renovation));
        let renovate = game
            .legal_actions()
            .into_iter()
            .find(is_renovation)
            .unwrap();
        apply(&mut game, renovate);
        let play = Command::ChooseCard {
            player: 0,
            card: garden,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        crate::e_crop_tests::drive(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        let reserved = game
            .state
            .card_table
            .reservations()
            .map(|receipt| (receipt.round, receipt.goods.clone()))
            .collect::<Vec<_>>();
        assert_eq!(
            reserved,
            vec![
                (13, goods(&[(Good::Food, 1)])),
                (14, goods(&[(Good::Food, 1)]))
            ]
        );
    }

    #[test]
    fn epsilon_friendly_pastures_share_only_stabled_pastures_between_two_species() {
        let mut game = fixture();
        let card = CardId::FriendlyPastures;
        game.state.card_table = CardTable::new([
            vec![card, CardId::AnimalKeeper],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        direct_play(&mut game, 0, card, CostChoice::Resources);
        let a = c(2, 2);
        let b = c(3, 2);
        let farm = add_pasture(&add_pasture(&Farm::new(), &[a]), &[b]);
        game.state.players[0].farm = farm
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![a],
            })
            .unwrap()
            .0;
        let capacities = game.effective_animal_capacities(0);
        let pasture = |id| {
            capacities
                .iter()
                .find(|cap| cap.pen == farm::AnimalPen::Pasture { anchor: id })
                .unwrap()
        };
        assert!(pasture(a).fits([2, 2, 0]));
        assert!(!pasture(a).fits([1, 1, 1]));
        assert!(!pasture(a).fits([3, 2, 0]));
        assert!(!pasture(b).fits([1, 1, 0]));
        let owned = goods(&[(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 1)]);
        let housing =
            crate::livestock::recommend_housing(std::slice::from_ref(pasture(a)), &owned).unwrap();
        assert_eq!(housing.released.values().sum::<u32>(), 1);
        direct_play(&mut game, 0, CardId::AnimalKeeper, CostChoice::Resources);
        assert!(
            game.effective_animal_capacities(0)
                .iter()
                .find(|p| p.pen == pasture(a).pen)
                .unwrap()
                .fits([1, 1, 1])
        );
    }

    #[test]
    fn year_of_disaster_assesses_each_opponent_between_two_harvests() {
        let mut game = fixture();
        let card = CardId::YearOfDisaster;
        game.state.card_table = CardTable::new([
            vec![card, CardId::Tutor, CardId::Potter],
            vec![],
            vec![],
            vec![],
            vec![CardId::BountifulHarvest, CardId::Cook, CardId::Baker],
        ])
        .unwrap();
        for occupation in [CardId::Tutor, CardId::Potter] {
            activate_from_hand(&mut game, occupation);
        }
        acquire(&mut game, card, CostChoice::Resources);
        for (player, food) in [2, 2, 0, 1, 0].into_iter().enumerate() {
            game.state.players[player]
                .inventory
                .insert(Good::Food, food);
        }
        for other in [CardId::Cook, CardId::Baker, CardId::BountifulHarvest] {
            direct_play(&mut game, 4, other, CostChoice::Resources);
        }
        let stock = game
            .stored_good_source(4, CardId::BountifulHarvest)
            .unwrap();
        let deposit = game.operation("goods-transfer", None).unwrap();
        game.state.lifecycle_trace.push(LifecycleEvent {
            action_cause: None,
            operation: deposit,
            round: 1,
            actor: Some(4),
            boundary: None,
            subject: None,
            result: Some(LifecycleResult::StoredGoodChange {
                source: stock,
                good: Good::Food,
                amount: 1,
                change: stored_goods::StoredGoodChange::Deposit,
            }),
        });
        for (round, due) in [(4, false), (5, true), (7, true), (8, false)] {
            let mut branch = game.clone();
            branch.state.round = round;
            let event = LifecycleEvent {
                action_cause: None,
                operation: branch.operation("work-phase", None).unwrap(),
                boundary: Some(Boundary::Start),
                round,
                actor: None,
                subject: None,
                result: None,
            };
            branch
                .enter_timing(TimingContext::from_lifecycle(&event).unwrap())
                .unwrap();
            run_until(&mut branch, |g| {
                g.state.timing_frames.is_empty() && g.state.lifecycle.is_empty()
            });
            let food = |p: usize| {
                branch.state.players[p]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0)
            };
            let scores = |p| {
                crate::earned_points::earned_card_points(
                    &branch.state.trace,
                    &branch.state.lifecycle_trace,
                    p,
                )
            };
            assert_eq!(
                [food(0), food(1), food(2), food(3), food(4)],
                [2, 2 - u32::from(due), 0, 1 - u32::from(due), 0]
            );
            assert_eq!(
                [scores(0), scores(1), scores(2), scores(3), scores(4)],
                [0, 0, -i64::from(due), 0, 0]
            );
            assert_eq!(
                branch.stored_good_remaining(stock, Good::Food),
                1 - u32::from(due)
            );
        }
        game.state.round = 4;
        assert_eq!(game.disaster_rounds(), Some(5..=7));
        enter_harvest(&mut game, 4);
        assert_eq!(game.disaster_rounds(), Some(8..=9));
        game.state.round = 14;
        assert_eq!(game.disaster_rounds(), None);
    }

    #[test]
    fn parlor_preserves_house_type_and_excludes_its_room_from_both_renovations() {
        use farm::{HouseMaterial, RenovationRoute};
        let mut game = fixture();
        let card = CardId::Parlor;
        game.state.card_table = CardTable::new([
            vec![card, CardId::Tutor, CardId::Potter],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for occupation in [CardId::Tutor, CardId::Potter] {
            activate_from_hand(&mut game, occupation);
        }
        game.state.players[0].inventory.insert(Good::Food, 1);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |g| {
            g.immediate_card_choice_observation().is_some()
        });
        let choose = |cell| Command::ChooseImmediateCardEffect {
            player: 0,
            source_card: card,
            option: ImmediateCardOption::ParlorRoom { cell },
        };
        let mut decline = game.clone();
        apply(&mut decline, choose(None));
        assert_eq!(
            decline.state.players[0].farm.score(&Inventory::new()).rooms,
            0
        );
        let cell = c(0, 0);
        apply(&mut game, choose(Some(cell)));
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let farm = &restored.state.players[0].farm;
        assert_eq!(farm.room_material(cell), Some(HouseMaterial::Stone));
        assert_eq!(
            (farm.material(), farm.score(&Inventory::new()).rooms),
            (HouseMaterial::Wood, 2)
        );
        assert_eq!(
            farm.renovation_cost(RenovationRoute::DirectToStone)
                .unwrap(),
            goods(&[(Good::Stone, 1), (Good::Reed, 1)])
        );
        let (clay, first) = farm
            .plan(FarmPlan::Renovate {
                route: RenovationRoute::NextMaterial,
            })
            .unwrap();
        assert_eq!(first, goods(&[(Good::Clay, 1), (Good::Reed, 1)]));
        assert_eq!(
            (clay.material(), clay.score(&Inventory::new()).rooms),
            (HouseMaterial::Clay, 3)
        );
        let extended = clay
            .plan(FarmPlan::Build {
                rooms: vec![c(2, 0)],
                stables: vec![],
            })
            .unwrap()
            .0;
        assert_eq!(extended.room_material(c(2, 0)), Some(HouseMaterial::Clay));
        let (stone, second) = extended
            .plan(FarmPlan::Renovate {
                route: RenovationRoute::NextMaterial,
            })
            .unwrap();
        assert_eq!(second, goods(&[(Good::Stone, 2), (Good::Reed, 1)]));
        assert_eq!(
            (stone.material(), stone.score(&Inventory::new()).rooms),
            (HouseMaterial::Stone, 6)
        );
    }

    #[test]
    fn wooden_shoes_reveal_only_the_next_space_until_its_public_round() {
        let mut game = fixture();
        let card = CardId::WoodenShoes;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        let fences = game
            .round_order
            .iter()
            .position(|id| id == "fences")
            .unwrap();
        game.round_order.swap(1, fences);
        game.state.players[1].inventory.insert(Good::Wood, 5);
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "major_or_minor".into(),
            },
        );
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |g| {
            g.timing_observation()
                .is_some_and(|obs| obs.choices.iter().any(|c| c.source_card == card))
        });
        assert!(!game.state.spaces.iter().any(|space| space.id == "fences"));
        RulesRevision::V3
            .check_reconstructed_state(&mut game)
            .unwrap();
        let key = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|c| c.source_card == card)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        run_until(&mut game, |g| g.undo_barrier_warning().is_some());
        assert!(!game.state.spaces.iter().any(|space| space.id == "fences"));
        apply(&mut game, Command::Advance);
        assert!(game.undo.is_none());
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        let access = game.early_round_access("fences").unwrap();
        assert_eq!(
            (
                access.source.owner,
                access.source.card,
                access.opening_round
            ),
            (0, card, 2)
        );
        let visitor = Command::Place {
            player: 1,
            worker: 0,
            space: "fences".into(),
        };
        assert!(!game.legal_actions().contains(&visitor));
        let mut owner = game.clone();
        owner.state.current_player = Some(0);
        let early = Command::Place {
            player: 0,
            worker: 1,
            space: "fences".into(),
        };
        assert!(owner.legal_actions().contains(&early));
        apply(&mut owner, early);
        assert_eq!(
            owner.state.pending.as_ref().unwrap().early_round_permission,
            Some(access.source.physical_rule_source())
        );
        game.state.round = 2;
        assert!(game.early_round_access("fences").is_none());
        assert!(game.legal_actions().contains(&visitor));
        assert_eq!(
            game.state
                .spaces
                .iter()
                .filter(|space| space.id == "fences")
                .count(),
            1
        );
    }

    #[test]
    fn wooden_shoes_reveal_towheads_reserved_growth_and_both_owners_can_use_it() {
        let shoes = CardId::WoodenShoes;
        let towhead = CardId::Towhead;
        let growth = crate::future_rounds::NORMAL_GROWTH_SPACE;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![shoes], vec![towhead], vec![], vec![], vec![]]).unwrap();
        game.state.players[1].inventory.insert(Good::Food, 1);
        direct_play(&mut game, 1, towhead, CostChoice::Resources);
        game.schedule_towhead_growth();
        game.state.round = 5;
        game.offer_towhead_growth();
        for player in game.state.players.iter_mut().take(3) {
            player.farm = player
                .farm
                .plan(FarmPlan::Build {
                    rooms: vec![CellId::new(2, 0).unwrap()],
                    stables: vec![],
                })
                .unwrap()
                .0;
        }

        assert!(!game.round_card_is_revealed(growth));
        let play = Command::ChooseCard {
            player: 0,
            card: shoes,
            cost: CostChoice::Resources,
        };
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "major_or_minor".into(),
            },
        );
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |g| {
            g.timing_observation()
                .is_some_and(|obs| obs.choices.iter().any(|c| c.source_card == shoes))
        });
        assert_eq!(
            RulesRevision::V3.check_reconstructed_state(&mut game),
            Err(RuleError::IncompatibleLegacyCardRuling(shoes))
        );
        let key = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| choice.source_card == shoes)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });

        let saved = serde_json::to_vec(&game).unwrap();
        assert!(game.round_card_is_revealed(growth));
        assert_eq!(game.next_unexposed_round_space(), None);
        assert_eq!(
            game.state.spaces.iter().filter(|s| s.id == growth).count(),
            1
        );
        for (player, worker, source) in [(0, 1, Some(shoes)), (1, 0, Some(towhead)), (2, 0, None)] {
            let mut resumed: Game = serde_json::from_slice(&saved).unwrap();
            resumed.state.current_player = Some(player);
            let visit = Command::Place {
                player,
                worker,
                space: growth.into(),
            };
            assert_eq!(resumed.legal_actions().contains(&visit), source.is_some());
            if let Some(source) = source {
                apply(&mut resumed, visit);
                let permission = resumed
                    .state
                    .pending
                    .as_ref()
                    .unwrap()
                    .early_round_permission;
                assert_eq!(permission.map(|source| source.card()), Some(source));
            }
        }
    }

    #[test]
    fn minimum_wage_replaces_the_last_food_once_each_round_even_on_an_opponents_turn() {
        let mut game = fixture();
        let wage = CardId::MinimumWage;
        let passing = CardId::Spittoon;
        game.state.card_table = CardTable::new([
            vec![passing],
            vec![wage, CardId::GardenWood],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[1].inventory = goods(&[(Good::Food, 1)]);
        direct_play(&mut game, 1, wage, CostChoice::Resources);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card: passing,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |g| {
            g.immediate_card_choice_observation().is_some()
        });
        apply(
            &mut game,
            Command::ChooseImmediateCardEffect {
                player: 0,
                source_card: passing,
                option: ImmediateCardOption::SpittoonNeighbor { player: 1 },
            },
        );
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        let food = |g: &Game, p: usize| {
            g.state.players[p]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
        };
        assert_eq!((food(&game, 0), food(&game, 1)), (1, 1));
        assert_eq!(game.state.current_player, Some(1));
        apply(
            &mut game,
            Command::Place {
                player: 1,
                worker: 0,
                space: "major_or_minor".into(),
            },
        );
        let buy = Command::ChooseCard {
            player: 1,
            card: CardId::GardenWood,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&buy));
        apply(&mut game, buy);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(food(&game, 1), 0);
        game.state.round = 2;
        let start = game.operation("round", None).unwrap();
        game.state.lifecycle.push_back(rounds::LifecycleStep::new(
            Phase::RoundStart,
            2,
            &start,
            Some(Boundary::Start),
            None,
            rounds::LifecycleEffect::None,
        ));
        run_until(&mut game, |g| {
            g.state.lifecycle.is_empty() && g.state.timing_frames.is_empty()
        });
        assert_eq!(food(&game, 1), 1);
        assert_eq!(
            game.state
                .lifecycle_trace
                .iter()
                .filter(|e| e.boundary.is_none()
                    && matches!(
                        e.result,
                        Some(LifecycleResult::ImmediateCardReceipt {
                            card: CardId::MinimumWage,
                            ..
                        })
                    ))
                .count(),
            2
        );
    }

    #[test]
    fn spittoon_steals_available_food_and_passes_to_the_same_neighbor() {
        let card = CardId::Spittoon;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[1].inventory = goods(&[(Good::Food, 3)]);
        game.state.players[4].inventory = goods(&[(Good::Food, 1)]);
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        let mut harvest = game.clone();
        harvest.state.round = 4;
        assert!(!harvest.legal_actions().contains(&play));
        assert!(harvest.apply("harvest-spittoon", play.clone()).is_err());
        apply(&mut game, play);
        run_until(&mut game, |g| {
            g.immediate_card_choice_observation().is_some()
        });
        let choose = |player| Command::ChooseImmediateCardEffect {
            player: 0,
            source_card: card,
            option: ImmediateCardOption::SpittoonNeighbor { player },
        };
        assert!(!game.legal_actions().contains(&choose(2)));
        for (neighbor, paid, remaining) in [(1, 2, 1), (4, 1, 0), (4, 0, 0)] {
            let mut branch: Game =
                serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
            if paid == 0 {
                branch.state.players[neighbor].inventory.clear();
            }
            apply(&mut branch, choose(neighbor));
            run_until(&mut branch, |g| {
                g.state.pending.is_none() && g.state.lifecycle.is_empty()
            });
            assert!(
                branch
                    .state
                    .card_table
                    .hand(neighbor)
                    .unwrap()
                    .contains(&card)
            );
            assert_eq!(
                branch.state.players[0]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0),
                paid
            );
            assert_eq!(
                branch.state.players[neighbor]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0),
                remaining
            );
            assert_eq!(paid > 0, branch.state.lifecycle_trace.iter().any(|e| e.boundary.is_none() && matches!(&e.result,Some(LifecycleResult::ImmediateCardReceipt {card: CardId::Spittoon, from: GoodsSource::PlayerStock {player}, goods, .. }) if *player==neighbor && goods.get(&Good::Food)==Some(&paid))));
        }
    }

    #[test]
    fn poppy_field_passes_after_the_neighbor_marks_the_last_unused_cell() {
        let mut game = fixture();
        let card = CardId::PoppyField;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        let start = game.state.players[0].inventory.clone();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |game| game.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |game| {
            game.immediate_card_choice_observation().is_some()
        });
        let pending = game.immediate_card_choice_observation().unwrap();
        for good in [Good::Grain, Good::Vegetable] {
            assert_eq!(
                game.state.players[0].inventory[&good],
                start.get(&good).copied().unwrap_or(0) + 1
            );
        }
        assert_eq!(
            (pending.player, pending.source_card, pending.options.len()),
            (1, card, 13)
        );
        let target = c(2, 0);
        apply(
            &mut game,
            Command::ChooseImmediateCardEffect {
                player: 1,
                source_card: card,
                option: ImmediateCardOption::MarkNeighborCell {
                    owner: 0,
                    cell: target,
                },
            },
        );
        run_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert!(game.state.card_table.hand(1).unwrap().contains(&card));
        let farm = &game.state.players[0].farm;
        let farm: farm::Farm = serde_json::from_value(serde_json::to_value(farm).unwrap()).unwrap();
        assert_eq!(farm.poppy_fields(), &[target].into_iter().collect());
        assert_eq!(
            game.card_farm_facts_for_play(0, CardId::GardenWood)
                .unused_house_neighbors,
            3
        );
        assert!(!farm.legal_room_cells().contains(&target));
        assert!(farm.unused_cells().contains(&target));
        assert_eq!(farm.unused_cells().len(), 13);
        let plow = farm::FarmPlan::Plow {
            cells: vec![target],
            source: crate::PlowSource::Ordinary,
        };
        assert!(farm.plan(plow.clone()).is_err());
        assert!(
            farm.plan(farm::FarmPlan::Build {
                rooms: vec![],
                stables: vec![target]
            })
            .is_err()
        );
        assert!(
            farm.plan(farm::FarmPlan::Fence {
                edges: target.edges().to_vec()
            })
            .is_err()
        );
        assert!(
            farm.plan(farm::FarmPlan::Build {
                rooms: farm.empty_cells(),
                stables: vec![]
            })
            .is_err()
        );
        let rooms = farm.construction_empty_cells();
        let farm = farm
            .plan(farm::FarmPlan::Build {
                rooms,
                stables: vec![],
            })
            .unwrap()
            .0;
        assert_eq!(farm.construction_empty_cells(), [target]);
        let farm = farm.plan(plow).unwrap().0;
        assert!(farm.poppy_fields().is_empty());
        assert!(farm.unused_cells().is_empty());
    }

    #[test]
    fn park_bench_neighbor_selects_a_permanently_used_cell_on_the_owners_farm() {
        let mut game = fixture();
        let card = CardId::ParkBench;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |g| {
            g.immediate_card_choice_observation().is_some()
        });
        let cell = c(2, 0);
        let choose = |player, owner| Command::ChooseImmediateCardEffect {
            player,
            source_card: card,
            option: ImmediateCardOption::MarkNeighborCell { owner, cell },
        };
        let obs = game.immediate_card_choice_observation().unwrap();
        assert_eq!((obs.player, obs.options.len()), (1, 13));
        let before = game.clone();
        assert!(game.apply("owner-chooses", choose(0, 0)).is_err());
        assert!(game.apply("wrong-farm", choose(1, 1)).is_err());
        assert!(game == before);
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        for g in [&mut game, &mut restored] {
            apply(g, choose(1, 0));
            run_until(g, |g| {
                g.state.pending.is_none() && g.state.lifecycle.is_empty()
            });
            let farm = &g.state.players[0].farm;
            assert_eq!(farm.card_site(farm::FarmSiteCard::ParkBench), Some(cell));
            assert!(!farm.legal_room_cells().contains(&cell));
            assert_eq!(farm.unused_cells().len(), 12);
            assert!(g.state.players[1].farm.unused_cells().contains(&cell));
        }
        assert!(game == restored);
    }

    #[test]
    fn epsilon_fish_pond_stores_only_food_from_fishing_and_shares_it_with_fish_seller() {
        let mut game = fixture();
        let pond = CardId::FishPond;
        game.state.card_table = CardTable::new([
            vec![pond, CardId::FishSeller, CardId::Fisherman],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [CardId::FishSeller, CardId::Fisherman] {
            direct_play(&mut game, 0, card, CostChoice::Resources);
        }
        game.state.players[0].inventory.insert(Good::Food, 10);
        let base = game.calculate_outcome().scores[0].cards;
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card: pond,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        let cell = c(2, 0);
        let choose = Command::ChooseImmediateCardEffect {
            player: 0,
            source_card: pond,
            option: ImmediateCardOption::FishPondSite { cell },
        };
        run_until(&mut game, |g| g.legal_actions().contains(&choose));
        apply(&mut game, choose);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        let farm = &game.state.players[0].farm;
        assert!(!farm.unused_cells().contains(&cell));
        assert!(
            farm.plan(FarmPlan::Fence {
                edges: cell.edges().to_vec()
            })
            .is_err()
        );
        assert_eq!(game.calculate_outcome().scores[0].cards, base - 1);
        game.state
            .spaces
            .iter_mut()
            .find(|s| s.id == "fishing")
            .unwrap()
            .accumulation
            .insert(Good::Food, 4);
        game.state.current_player = Some(0);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "fishing".into(),
            },
        );
        let choice = |g: &Game, card| {
            g.timing_observation()
                .and_then(|t| t.choices.into_iter().find(|c| c.source_card == card))
        };
        run_until(&mut game, |g| choice(g, pond).is_some());
        let offered = choice(&game, pond).unwrap();
        assert!(
            matches!(offered.effect,crate::rule_actions::TimingEffect::StoreSupplyGood{amount,..} if amount.get()==4)
        );
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key: offered.key,
                option: crate::rule_actions::EffectOption::StoreSupplyGood {
                    amount: std::num::NonZeroU32::new(3).unwrap(),
                },
            },
        );
        run_until(&mut game, |g| choice(g, CardId::FishSeller).is_some());
        assert!(matches!(
            choice(&game, CardId::FishSeller).unwrap().effect,
            crate::rule_actions::TimingEffect::BuyFishingItems { budget: 1 }
        ));
        assert_eq!(game.calculate_outcome().scores[0].cards, base + 1);
        let stores = game.stored_card_goods_observations();
        assert!(
            stores
                .iter()
                .any(|s| s.source.card == pond && s.goods == goods(&[(Good::Food, 3)]))
        );
    }

    #[test]
    fn nl_wa_governor_general_doubles_a_printed_penalty_without_doubling_earned_points() {
        let mut game = fixture();
        let rules = [
            CardId::GovernorGeneral,
            CardId::IdealLandscape,
            CardId::CastIronOven,
        ];
        let reward = CardId::NoPotato;
        game.state.card_table = CardTable::new([
            rules.into_iter().chain([reward]).collect(),
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Clay, 3)]);
        for card in rules {
            direct_play(&mut game, 0, card, CostChoice::Resources);
        }
        assert_eq!(game.calculate_outcome().scores[0].cards, 0);
        game.state.players[0].begging = 2;
        acquire_at(&mut game, "starting_player", reward, CostChoice::Resources);
        assert_eq!(game.calculate_outcome().scores[0].cards, 6);
    }

    #[test]
    fn nl_wa_park_bench_credits_only_the_islands_owner_after_the_left_neighbor_marks_the_site() {
        let mut game = fixture();
        let islands = CardId::IslandsOfPeace;
        let bench = CardId::ParkBench;
        game.state.card_table =
            CardTable::new([vec![islands, bench], vec![], vec![], vec![], vec![]]).unwrap();
        let actor = &mut game.state.players[0];
        actor.farm = actor
            .farm
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![c(2, 0), c(2, 1)],
            })
            .unwrap()
            .0;
        actor.inventory = goods(&[(Good::Food, 1), (Good::Wood, 1)]);
        acquire_at(&mut game, "starting_player", islands, CostChoice::Resources);
        let actor = &mut game.state.players[0];
        actor.farm = actor
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![c(0, 1), c(1, 1), c(0, 2)],
                stables: vec![],
            })
            .unwrap()
            .0;
        let last = c(1, 2);
        let neighbor_food = game.state.players[1].inventory.get(&Good::Food).copied();
        game.state.current_player = Some(0);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "major_or_minor".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card: bench,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |game| game.legal_actions().contains(&play));
        apply(&mut game, play);
        let mark = Command::ChooseImmediateCardEffect {
            player: 1,
            source_card: bench,
            option: ImmediateCardOption::MarkNeighborCell {
                owner: 0,
                cell: last,
            },
        };
        run_until(&mut game, |game| game.legal_actions().contains(&mark));
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
        apply(&mut game, mark);
        run_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
        assert_eq!(
            game.state.players[1].inventory.get(&Good::Food).copied(),
            neighbor_food
        );
        assert!(!game.state.players[0].farm.unused_cells().contains(&last));
    }

    #[test]
    fn nl_wa_no_son_of_man_resumes_after_a_nested_dancer_and_spy_placement() {
        let mut game = fixture();
        let card = CardId::NoSonOfMan;
        let dancer = CardId::DancerAndSpy;
        game.state.card_table =
            CardTable::new([vec![card, dancer], vec![], vec![], vec![], vec![]]).unwrap();
        direct_play(&mut game, 0, dancer, CostChoice::Resources);
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![c(2, 0)],
                stables: vec![],
            })
            .unwrap()
            .0;
        game.state.players[0].workers.push(None);
        game.state.current_player = Some(4);
        apply(
            &mut game,
            Command::Place {
                player: 4,
                worker: 0,
                space: "day_laborer".into(),
            },
        );
        run_until(&mut game, |game| game.state.pending.is_none());
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |game| game.legal_actions().contains(&play));
        apply(&mut game, play);
        let choice = |game: &Game, source| {
            game.timing_observation()?
                .choices
                .into_iter()
                .find(|choice| choice.source_card == source)
        };
        run_until(&mut game, |game| choice(game, card).is_some());
        let key = choice(&game, card).unwrap().key;
        let theater = "p5_build_room_or_traveling_players";
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key,
                option: crate::rule_actions::EffectOption::GrantAction {
                    action: cards::GrantedAction::PlacePersonOnBoard {
                        worker: WorkerRef::Family { index: 1 },
                        space: theater.into(),
                    },
                },
            },
        );
        let traveling_players = Command::ChooseTravelingPlayers { player: 0 };
        run_until(&mut game, |game| {
            game.legal_actions().contains(&traveling_players)
        });
        apply(&mut game, traveling_players);
        run_until(&mut game, |game| choice(game, dancer).is_some());
        let key = choice(&game, dancer).unwrap().key;
        let replacement = Command::ChooseEffectOption {
            player: 0,
            key,
            option: crate::rule_actions::EffectOption::MoveToTravelingPlayers {
                choice: crate::TravelingPlayersMovement {
                    from: "day_laborer".into(),
                    replacement: Some(WorkerRef::Family { index: 2 }),
                },
            },
        };
        assert!(game.legal_actions().contains(&replacement));
        apply(&mut game, replacement);
        run_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.current_player, Some(1));
        assert_eq!(
            game.state.players[0].workers[2].as_deref(),
            Some("day_laborer")
        );
        assert_eq!(game.state.players[4].workers[0].as_deref(), Some(theater));
        assert!(game.state.card_table.hand(1).unwrap().contains(&card));
    }

    #[test]
    fn wa_grey_matter_counts_an_unused_oven_but_not_a_cooked_fireplace_or_spent_discount() {
        let mut game = fixture();
        let grey = CardId::GreyMatter;
        let tray = CardId::BakingTray;
        let fireplace = CardId::Fireplace2;
        game.state.card_table =
            CardTable::new([vec![grey, tray], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[
            (Good::Wood, 1),
            (Good::Clay, 4),
            (Good::Stone, 1),
            (Good::Vegetable, 1),
        ]);
        direct_play(&mut game, 0, tray, CostChoice::Resources);
        direct_play(&mut game, 0, fireplace, CostChoice::Resources);
        acquire_at(
            &mut game,
            "major_or_minor",
            CardId::ClayOven,
            CostChoice::ResourceReduction {
                goods: goods(&[(Good::Clay, 1)]),
                base: Box::new(CostChoice::Resources),
            },
        );
        game.state.current_player = Some(0);
        let recipe = cards::card(fireplace)
            .unwrap()
            .conversions
            .iter()
            .position(|recipe| recipe.input_per_unit.contains_key(&Good::Vegetable))
            .unwrap();
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: fireplace,
                recipe_index: recipe,
                units: 1,
            },
        );
        run_until(&mut game, |game| game.state.lifecycle.is_empty());
        assert_eq!(game.unused_improvement_functions(0, grey), 1);

        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card: grey,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |game| game.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |game| game.state.pending.is_none());
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Food, 2), (Good::Wood, 1)])
        );
        assert!(game.state.card_table.hand(1).unwrap().contains(&grey));
    }

    #[test]
    fn wa_pilgrimage_site_pays_grain_to_the_owner_or_supply_before_a_visit_counts() {
        let mut game = fixture();
        let site = CardId::PilgrimageSite;
        let place = |player, worker| Command::Place {
            player,
            worker,
            space: crate::action_spaces::PILGRIMAGE_SITE_SPACE.into(),
        };
        game.state.card_table = CardTable::new([
            vec![site, CardId::CastIronOven],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Clay, 5), (Good::Grain, 1)]);
        direct_play(&mut game, 0, CardId::CastIronOven, CostChoice::Resources);
        assert!(
            game.card_choices_for_card_at(0, "starting_player", site)
                .is_empty()
        );
        direct_play(&mut game, 0, CardId::Fireplace2, CostChoice::Resources);
        acquire_at(&mut game, "starting_player", site, CostChoice::Resources);
        assert_eq!(game.state.current_player, Some(1));
        assert!(!game.legal_actions().contains(&place(1, 0)));

        let mut owner_visit = game.clone();
        owner_visit.state.current_player = Some(0);
        apply(&mut owner_visit, place(0, 1));
        run_until(&mut owner_visit, |game| game.state.pending.is_none());
        let reward = goods(&[(Good::Vegetable, 1), (Good::Stone, 1)]);
        assert_eq!(owner_visit.state.players[0].inventory, reward);
        assert_eq!(owner_visit.calculate_outcome().scores[0].cards, 4);
        assert!(owner_visit.state.lifecycle_trace.iter().any(|event| matches!(&event.result,
            Some(LifecycleResult::Payment { goods: paid }) if paid == &goods(&[(Good::Grain, 1)])
        )));

        game.state.players[1].inventory = goods(&[(Good::Grain, 1)]);
        apply(&mut game, place(1, 0));
        run_until(&mut game, |game| game.state.pending.is_none());
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Grain, 2)]));
        assert_eq!(game.state.players[1].inventory, reward);
        assert_eq!(game.calculate_outcome().scores[1].cards, 1);
        game.state.card_table.discard_owned_card(0, site);
        assert_eq!(game.calculate_outcome().scores[1].cards, 1);
    }

    #[test]
    fn wa_la_grace_fountain_schedules_one_food_per_owned_sheep_through_the_last_round() {
        let mut game = fixture();
        game.state.round = 12;
        let fountain = CardId::LaGraceFountain;
        let tinsmith = CardId::Tinsmith;
        game.state.card_table =
            CardTable::new([vec![fountain, tinsmith], vec![], vec![], vec![], vec![]]).unwrap();
        let actor = &mut game.state.players[0];
        actor.inventory = goods(&[(Good::Stone, 2), (Good::Sheep, 3), (Good::Clay, 2)]);
        let first = c(4, 0).edges();
        let second = c(4, 1).edges();
        actor.farm = actor
            .farm
            .plan(FarmPlan::Fence {
                edges: first
                    .into_iter()
                    .chain(second)
                    .filter(|edge| !first.contains(edge) || !second.contains(edge))
                    .collect(),
            })
            .unwrap()
            .0;
        actor.housing.push(crate::farm::AnimalPlacement {
            pen: crate::farm::AnimalPen::Pasture { anchor: c(4, 0) },
            animal: crate::farm::Animal::Sheep,
            count: 3,
        });
        direct_play(&mut game, 0, tinsmith, CostChoice::Resources);
        acquire_at(
            &mut game,
            "starting_player",
            fountain,
            CostChoice::Resources,
        );
        let due = game
            .state
            .card_table
            .reservations()
            .filter(|r| r.source == fountain)
            .map(|r| {
                assert_eq!(r.goods, goods(&[(Good::Food, 1)]));
                r.round
            })
            .collect::<Vec<_>>();
        assert_eq!(due, [13, 14]);
        game.state.current_player = Some(0);
        assert!(game.card_conversion_quote(0, tinsmith, 0, 1).is_err());
        assert_eq!(
            game.card_conversion_quote(0, tinsmith, 1, 1)
                .unwrap()
                .0
                .output,
            goods(&[(Good::Food, 3)])
        );
    }

    #[test]
    fn wa_no_potato_counts_begging_and_reduces_each_vegetable_for_the_rest_of_the_game() {
        let mut game = fixture();
        game.state.round = 4;
        let source = CardId::NoPotato;
        let vegetarian = CardId::Vegetarian;
        let fireplace = CardId::Fireplace2;
        game.state.card_table = CardTable::new([
            vec![source, vegetarian, CardId::Woodcutter],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Clay, 2), (Good::Vegetable, 3)]);
        for card in [vegetarian, CardId::Woodcutter, fireplace] {
            direct_play(&mut game, 0, card, CostChoice::Resources);
        }
        game.state.players[0].begging = 1;
        assert!(
            game.card_choices_for_card_at(0, "starting_player", source)
                .is_empty()
        );
        game.state.players[0].begging = 2;
        acquire_at(&mut game, "starting_player", source, CostChoice::Resources);
        let baseline = i64::from(cards::card(fireplace).unwrap().printed_points);
        assert_eq!(game.calculate_outcome().scores[0].cards, baseline + 6);
        game.state.card_table.discard_owned_card(0, source);
        assert_eq!(game.calculate_outcome().scores[0].cards, baseline + 6);

        game.state.current_player = Some(0);
        apply(
            &mut game,
            Command::ConvertRaw {
                player: 0,
                good: Good::Vegetable,
                amount: 1,
            },
        );
        run_until(&mut game, |game| game.state.lifecycle.is_empty());
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Vegetable, 2), (Good::Food, 1)])
        );
        let recipe_index = cards::card(fireplace)
            .unwrap()
            .conversions
            .iter()
            .position(|recipe| recipe.input_per_unit.contains_key(&Good::Vegetable))
            .unwrap();
        let (quote, _, _) = game
            .card_conversion_quote(0, fireplace, recipe_index, 2)
            .unwrap();
        assert_eq!(quote.output, goods(&[(Good::Food, 2)]));
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: fireplace,
                recipe_index,
                units: 2,
            },
        );
        run_until(&mut game, |game| game.state.lifecycle.is_empty());
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 5)]));
    }

    #[test]
    fn wa_no_son_of_man_finishes_the_extra_board_or_card_placement_before_passing() {
        let mut game = fixture();
        let source = CardId::NoSonOfMan;
        let singers = CardId::FamilySingers;
        game.state.card_table =
            CardTable::new([vec![source, singers], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory.clear();
        direct_play(&mut game, 0, singers, CostChoice::Resources);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card: source,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |game| game.legal_actions().contains(&play));
        apply(&mut game, play);
        let placement = |game: &Game| {
            game.timing_observation()?
                .choices
                .into_iter()
                .find(|choice| choice.source_card == source)
        };
        run_until(&mut game, |game| placement(game).is_some());
        let key = placement(&game).unwrap().key;
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Wood, 1)]));
        assert!(!game.state.card_table.hand(1).unwrap().contains(&source));

        let worker = WorkerRef::Family { index: 1 };
        for (destination, on_card) in [
            (
                cards::GrantedAction::PlacePersonOnBoard {
                    worker,
                    space: "day_laborer".into(),
                },
                false,
            ),
            (
                cards::GrantedAction::PlacePersonOnCard {
                    worker,
                    card: singers,
                },
                true,
            ),
        ] {
            let mut branch = game.clone();
            let command = Command::ChooseEffectOption {
                player: 0,
                key,
                option: crate::rule_actions::EffectOption::GrantAction {
                    action: destination,
                },
            };
            assert!(branch.legal_actions().contains(&command));
            apply(&mut branch, command);
            let mut restored: Game =
                serde_json::from_slice(&serde_json::to_vec(&branch).unwrap()).unwrap();
            run_until(&mut branch, |game| {
                game.state.pending.is_none() && game.state.lifecycle.is_empty()
            });
            run_until(&mut restored, |game| {
                game.state.pending.is_none() && game.state.lifecycle.is_empty()
            });
            assert_eq!(restored, branch);
            assert_eq!(branch.state.current_player, Some(1));
            assert!(branch.state.card_table.hand(1).unwrap().contains(&source));
            if on_card {
                assert_eq!(branch.person_on_card(0, worker).unwrap().card, singers);
                assert_eq!(branch.calculate_outcome().scores[0].cards, 1);
            } else {
                assert_eq!(
                    branch.state.players[0].workers[1].as_deref(),
                    Some("day_laborer")
                );
                assert_eq!(
                    branch.state.players[0].inventory,
                    goods(&[(Good::Food, 2), (Good::Wood, 1)])
                );
            }
        }
    }

    #[test]
    fn wa_cat_tongue_uses_a_fishing_guest_before_the_original_growth_turn_resumes() {
        let mut game = fixture();
        let source = CardId::CatTongue;
        game.state.card_table =
            CardTable::new([vec![source], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
        direct_play(&mut game, 0, source, CostChoice::Resources);
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![c(2, 0)],
                stables: vec![],
            })
            .unwrap()
            .0;
        let growth = "family_growth_then_minor";
        crate::set_current_round_space_for_test(&mut game, growth);
        let fishing = game
            .state
            .spaces
            .iter_mut()
            .find(|space| space.id == "fishing")
            .unwrap();
        fishing.accumulation = goods(&[(Good::Food, 3)]);
        let place = Command::Place {
            player: 0,
            worker: 0,
            space: growth.into(),
        };
        let mut occupied = game.clone();
        occupied.state.players[1].workers[0] = Some("fishing".into());
        apply(&mut occupied, place.clone());
        run_until(&mut occupied, |game| game.state.pending.is_none());
        assert!(occupied.state.players[0].guest_workers.is_empty());

        apply(&mut game, place);
        let fishing_choice = |game: &Game| {
            game.timing_observation()?
                .choices
                .into_iter()
                .find(|choice| choice.source_card == source)
        };
        run_until(&mut game, |game| fishing_choice(game).is_some());
        let key = fishing_choice(&game).unwrap().key;
        assert_eq!(game.state.players[0].workers.len(), 3);
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        let mut restored: Game =
            serde_json::from_slice(&serde_json::to_vec(&game).unwrap()).unwrap();
        run_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        run_until(&mut restored, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(restored, game);
        assert_eq!(
            game.state.players[0].guest_workers[0].space.as_deref(),
            Some("fishing")
        );
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 3)]));
        assert_eq!(game.state.players[0].workers[1], None);
        assert_eq!(game.state.current_player, Some(1));
    }

    #[test]
    fn wa_ideal_landscape_prints_a_penalty_and_scores_only_its_exact_farm() {
        let mut game = fixture();
        let card = CardId::IdealLandscape;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        assert_eq!(game.calculate_outcome().scores[0].cards, -1);
        assert!(game.state.card_table.pawnable_improvements(0).is_empty());

        let mut farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![c(2, 0), c(3, 0)],
                stables: vec![],
            })
            .unwrap()
            .0;
        for cell in [c(4, 0), c(4, 1), c(4, 2), c(3, 2), c(3, 1)] {
            farm = farm
                .plan(FarmPlan::Plow {
                    source: PlowSource::Ordinary,
                    cells: vec![cell],
                })
                .unwrap()
                .0;
        }
        let mut edges: BTreeSet<_> = (0..3)
            .flat_map(|x| {
                let [first, second] = [c(x, 1).edges(), c(x, 2).edges()];
                first
                    .into_iter()
                    .chain(second)
                    .filter(move |edge| !first.contains(edge) || !second.contains(edge))
            })
            .collect();
        game.state.players[0].farm = farm
            .plan(FarmPlan::Fence {
                edges: edges.iter().copied().collect(),
            })
            .unwrap()
            .0;
        assert_eq!(game.calculate_outcome().scores[0].cards, -1);

        let separator = c(2, 1)
            .edges()
            .into_iter()
            .find(|edge| c(2, 2).edges().contains(edge))
            .unwrap();
        edges.insert(separator);
        game.state.players[0].farm = farm
            .plan(FarmPlan::Fence {
                edges: edges.into_iter().collect(),
            })
            .unwrap()
            .0;
        assert_eq!(game.calculate_outcome().scores[0].cards, 3);
    }

    #[test]
    fn wa_cast_iron_oven_converts_one_grain_after_an_occupation_and_during_a_bake() {
        let mut game = fixture();
        crate::set_current_round_space_for_test(&mut game, "sow_and_bake");
        let oven = CardId::CastIronOven;
        let occupation = CardId::Woodcutter;
        game.state.card_table =
            CardTable::new([vec![oven, occupation], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Clay, 3), (Good::Grain, 3)]);
        direct_play(&mut game, 0, oven, CostChoice::Resources);
        assert_eq!(game.calculate_outcome().scores[0].cards, 2);

        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card: occupation,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |game| game.legal_actions().contains(&play));
        apply(&mut game, play);
        let oven_choice = |game: &Game| {
            game.timing_observation()?
                .choices
                .into_iter()
                .find(|choice| choice.source_card == oven)
        };
        run_until(&mut game, |game| oven_choice(game).is_some());
        let key = oven_choice(&game).unwrap().key;
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        run_until(&mut game, |game| game.state.pending.is_none());
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Grain, 2), (Good::Food, 4)])
        );

        game.state.current_player = Some(0);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "sow_and_bake".into(),
            },
        );
        let bake = Command::BeginBake {
            player: 0,
            card: oven,
            recipe_index: 0,
            units: 1,
        };
        run_until(&mut game, |game| game.legal_actions().contains(&bake));
        assert!(!game.legal_actions().contains(&Command::BeginBake {
            player: 0,
            card: oven,
            recipe_index: 0,
            units: 2,
        }));
        apply(&mut game, bake);
        run_until(&mut game, |game| game.state.pending.is_none());
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Grain, 1), (Good::Food, 8)])
        );
    }

    #[test]
    fn wa_islands_of_peace_pays_once_when_all_four_marked_cells_become_used() {
        let card = CardId::IslandsOfPeace;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        let actor = &mut game.state.players[0];
        actor.farm = actor
            .farm
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![c(2, 0), c(2, 1)],
            })
            .unwrap()
            .0;
        actor.inventory = goods(&[(Good::Food, 1)]);
        let square = vec![c(0, 1), c(1, 1), c(0, 2), c(1, 2)];
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        assert!(
            game.state.players[0]
                .islands_food
                .as_ref()
                .unwrap()
                .junctions
                .contains(&square[0])
        );
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
        game.state.players[0].inventory = goods(&[(Good::Wood, 20), (Good::Reed, 8)]);
        game.state.current_player = Some(0);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "build_rooms_or_stables".into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseFarm {
                player: 0,
                plan: FarmPlan::Build {
                    rooms: square.clone(),
                    stables: vec![],
                },
                room_costs: vec![cards::RoomCostChoice::Ordinary; 4],
                renovation_cost: None,
                wood_substitution: None,
                wood_carver: None,
                decline_hedge_keeper: false,
                construction_payment: None,
            },
        );
        run_until(&mut game, |game| {
            game.state.players[0].farm.room_count() == 5
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
        assert!(
            game.state.players[0]
                .islands_food
                .as_ref()
                .unwrap()
                .junctions
                .contains(&square[0])
        );
        run_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
        assert!(
            game.state.players[0]
                .islands_food
                .as_ref()
                .is_none_or(|food| !food.junctions.contains(&square[0]))
        );
    }

    #[test]
    fn wa_franki_pile_marks_unused_sites_and_each_completed_room_funds_the_next() {
        let card = CardId::FrankiPile;
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            vec![card, CardId::Woodcutter, CardId::ClayWorker, CardId::Spars],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for occupation in [CardId::Woodcutter, CardId::ClayWorker] {
            direct_play(&mut game, 0, occupation, CostChoice::Resources);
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
        let first = c(2, 0);
        let second = c(3, 0);
        let before = game.state.players[0].farm.unused_cells();
        begin_immediate_farm_play(&mut game, card);
        run_until(&mut game, |game| {
            game.immediate_card_choice_observation().is_some()
        });
        for option in [
            ImmediateCardOption::FrankiStone { cell: first },
            ImmediateCardOption::FrankiStone { cell: second },
            ImmediateCardOption::FinishFrankiStones,
        ] {
            apply(
                &mut game,
                Command::ChooseImmediateCardEffect {
                    player: 0,
                    source_card: card,
                    option,
                },
            );
        }
        run_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        let farm = &game.state.players[0].farm;
        assert_eq!(farm.unused_cells(), before);
        assert!(!farm.legal_field_cells().contains(&first));
        assert!(!farm.legal_stable_cells().contains(&first));
        assert!(
            farm.plan(FarmPlan::Fence {
                edges: first.edges().to_vec()
            })
            .is_err()
        );
        game.state.current_player = Some(0);
        game.state.players[0].inventory = goods(&[(Good::Stone, 7), (Good::Reed, 4)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "build_rooms_or_stables".into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        let discount = cards::RoomCostChoice::Ordinary.with_franki_discount(Good::Stone);
        let build = |rooms: Vec<_>| Command::ChooseFarm {
            player: 0,
            room_costs: vec![discount; rooms.len()],
            plan: FarmPlan::Build {
                rooms,
                stables: vec![],
            },
            renovation_cost: None,
            wood_substitution: None,
            wood_carver: None,
            decline_hedge_keeper: false,
            construction_payment: None,
        };
        let mut with_spars = game.clone();
        direct_play(&mut with_spars, 0, CardId::Spars, CostChoice::Resources);
        with_spars.state.players[0].inventory = goods(&[(Good::Stone, 4)]);
        let baseline = with_spars.calculate_outcome().scores[0].cards;
        let mut combined = build(vec![first]);
        if let Command::ChooseFarm { room_costs, .. } = &mut combined {
            let cards::RoomCostChoice::Franki { substitutions, .. } = &mut room_costs[0] else {
                unreachable!()
            };
            substitutions.spars = Some(cards::SparsReed::Two);
        }
        assert!(with_spars.legal_actions().contains(&combined));
        apply(&mut with_spars, combined);
        run_until(&mut with_spars, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(with_spars.calculate_outcome().scores[0].cards, baseline - 1);
        assert_eq!(
            with_spars.state.players[0].inventory,
            goods(&[(Good::Stone, 1)])
        );

        assert!(game.apply("franki-unmarked", build(vec![c(1, 1)])).is_err());
        let plan = build(vec![first, second]);
        assert!(game.legal_actions().contains(&plan));
        apply(&mut game, plan);
        run_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Stone, 1)]));
        assert_eq!(game.state.players[0].farm.room_count(), 4);
        assert!(game.state.players[0].farm.purpose_markers().is_empty());
    }

    #[test]
    fn wa_bowler_hat_collects_personal_food_before_fishing_and_refills_at_return_home() {
        let card = CardId::BowlerHat;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        direct_play(&mut game, 0, card, CostChoice::Resources);
        game.state.current_player = Some(1);
        game.state.players[1].inventory.remove(&Good::Food);
        let fish = Command::Place {
            player: 1,
            worker: 0,
            space: "fishing".into(),
        };
        assert!(!game.legal_actions().contains(&fish));
        assert!(game.apply("bowler-hat-unfunded", fish.clone()).is_err());
        game.state.players[1].inventory.insert(Good::Food, 1);
        apply(&mut game, fish);
        run_until(&mut game, |game| {
            game.state.players[0].inventory.get(&Good::Food) == Some(&1)
        });
        assert_eq!(game.state.players[1].inventory.get(&Good::Food), None);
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
        assert_eq!(pile(&game), 1);
        run_until(&mut game, |game| game.state.pending.is_none());
        assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&1));
        assert_eq!(pile(&game), 0);
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |game| pile(game) == 2);
        assert_eq!(game.state.phase, Phase::ReturnHome);
    }

    #[test]
    fn wa_steam_engine_offers_baking_only_after_a_last_persons_accumulation_action() {
        let card = CardId::SteamEngine;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        direct_play(&mut game, 0, card, CostChoice::Resources);
        direct_play(&mut game, 0, CardId::Fireplace2, CostChoice::Resources);
        game.state.players[0].inventory.insert(Good::Grain, 1);
        let place = |space: &str| Command::Place {
            player: 0,
            worker: 0,
            space: space.into(),
        };
        let steam_opportunity = |game: &Game| {
            game.timing_observation().and_then(|window| {
                window
                    .choices
                    .into_iter()
                    .find(|choice| choice.source_card == card)
            })
        };
        for (space, last) in [("forest", false), ("grain_seeds", true)] {
            let mut branch = game.clone();
            if last {
                branch.state.players[0].workers[1] = Some("day_laborer".into());
            }
            apply(&mut branch, place(space));
            run_until(&mut branch, |game| {
                game.state.pending.is_none() || steam_opportunity(game).is_some()
            });
            assert!(steam_opportunity(&branch).is_none());
        }
        game.state.players[0].workers[1] = Some("day_laborer".into());
        apply(&mut game, place("forest"));
        run_until(&mut game, |game| steam_opportunity(game).is_some());
        let choice = steam_opportunity(&game).unwrap();
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: choice.key,
            },
        );
        let bake = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(
                    command,
                    Command::BeginBake {
                        player: 0,
                        card: CardId::Fireplace2,
                        units: 1,
                        ..
                    }
                )
            })
            .expect("actual fireplace baking choice");
        apply(&mut game, bake);
        run_until(&mut game, |game| {
            game.baking_observation()
                .is_some_and(|bake| bake.baked_grain == 1)
        });
        apply(&mut game, Command::FinishBake { player: 0 });
        run_until(&mut game, |game| game.state.pending.is_none());
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), None);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    }

    #[test]
    fn wa_comic_shop_grants_its_foreign_last_family_visitor_two_rounds_of_paired_turns() {
        let card = CardId::ComicShop;
        let shop = crate::action_spaces::COMIC_SHOP_SPACE;
        let mut game = fixture();
        game.state.round = 8;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Clay, 1)]);
        assert!(
            game.state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
                    None,
                    7
                )
                .is_err()
        );
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        let place = |worker, space: &str| Command::Place {
            player: 1,
            worker,
            space: space.into(),
        };
        assert!(!game.legal_actions().contains(&place(0, shop)));
        assert!(
            game.apply("comic-shop-family-at-home", place(0, shop))
                .is_err()
        );
        apply(&mut game, place(0, "day_laborer"));
        run_until(&mut game, |game| game.state.pending.is_none());
        game.state.current_player = Some(1);
        assert!(game.legal_actions().contains(&place(1, shop)));
        apply(&mut game, place(1, shop));
        run_until(&mut game, |game| game.state.pending.is_none());
        let pass = game.state.round_context.comic_shop_visits[0];
        assert_eq!((pass.source.owner, pass.user), (0, 1));
        assert!(!pass.active(8));
        assert!(pass.active(9) && pass.active(10));
        assert!(!pass.active(11));

        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |game| {
            game.state.round == 9
                && game.state.phase == Phase::Work
                && game.state.lifecycle.is_empty()
        });
        game.state.current_player = Some(1);
        apply(&mut game, place(0, "forest"));
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::Handoff)
        });
        let second = place(1, "grain_seeds");
        assert!(game.legal_actions().contains(&second));
        apply(&mut game, second);
        let mut restored: Game =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        run_until(&mut restored, |game| game.state.pending.is_none());
        assert_eq!(
            restored.state.players[1].workers[1].as_deref(),
            Some("grain_seeds")
        );
        assert_eq!(restored.state.current_player, Some(2));
        assert_eq!(restored.state.round_context.comic_shop_visits, vec![pass]);
    }

    #[test]
    fn wa_beer_parlor_gains_grain_and_checks_the_entire_family_before_worker_return() {
        let card = CardId::BeerParlor;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Clay, 2)]);
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Grain, 1)]));

        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        game.state.players[0].workers[1] = Some("occupation".into());
        game.state.players[0].guest_workers.push(GuestWorker {
            round: game.state.round,
            space: Some("fishing".into()),
            use_decision: worker_availability::GuestUseDecision::Accepted,
            timing: worker_availability::GuestPlacementTiming::Ordinary,
        });
        let offered = |game: &Game| {
            game.timing_observation().is_some_and(|window| {
                window
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == card)
            })
        };
        for incompatible in [None, Some("fishing".into())] {
            let mut branch = game.clone();
            branch.state.players[0].workers[1] = incompatible;
            run_until(&mut branch, |game| {
                offered(game)
                    || game.state.lifecycle.front().is_some_and(|step| {
                        matches!(step.effect, rounds::LifecycleEffect::ReturnWorker { .. })
                    })
            });
            assert!(!offered(&branch));
        }
        run_until(&mut game, offered);
        let window = game.timing_observation().unwrap();
        assert_eq!(window.operation.target, "return-home-phase");
        assert_eq!(window.boundary, Boundary::Start);
        let key = window
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        run_until(&mut game, |game| {
            game.state.players[0].inventory.get(&Good::Food) == Some(&3)
        });
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 3)]));
        assert_eq!(
            game.state.players[0].workers[0].as_deref(),
            Some("starting_player")
        );
    }

    #[test]
    fn fr_ground_pickaxe_plow_adds_fields_and_places_wood_for_the_next_visitor() {
        use crate::ploughs::PickaxeSlot;
        let card = CardId::GroundPickaxePlow;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 3)]);
        setup_owned(&mut game, card);
        let hidden = game.pickaxe_neighbors("plow_and_sow");
        assert!(
            hidden.iter().any(
                |slot| matches!(slot, PickaxeSlot::Round { round } if *round > game.state.round)
            )
        );
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "plow_field".into(),
            },
        );
        run_until(&mut game, |g| {
            g.legal_actions().iter().any(|action| {
                matches!(
                    action,
                    Command::ChooseFarm {
                        plan: FarmPlan::Plow { .. },
                        ..
                    }
                )
            })
        });
        let base = game
            .legal_actions()
            .into_iter()
            .find(|action| {
                matches!(
                    action,
                    Command::ChooseFarm {
                        plan: FarmPlan::Plow { .. },
                        ..
                    }
                )
            })
            .unwrap();
        apply(&mut game, base);
        let option = |g: &Game| {
            g.legal_actions().into_iter().find(|action| {
            matches!(action, Command::ChooseEffectOption { option: EffectOption::GroundPickaxeSlots { slots }, .. }
                if matches!(slots.as_slice(), [PickaxeSlot::Fixed { .. }]))
        })
        };
        run_until(&mut game, |g| option(g).is_some());
        let option = option(&game).unwrap();
        let Command::ChooseEffectOption {
            option: EffectOption::GroundPickaxeSlots { slots },
            ..
        } = &option
        else {
            unreachable!()
        };
        let [PickaxeSlot::Fixed { space }] = slots.as_slice() else {
            unreachable!()
        };
        let space = space.clone();
        apply(&mut game, option);
        run_until(&mut game, |g| {
            g.legal_actions().iter().any(|action| {
                matches!(
                    action,
                    Command::ChooseFarm {
                        plan: FarmPlan::Plow { .. },
                        ..
                    }
                )
            })
        });
        let extra = game
            .legal_actions()
            .into_iter()
            .find(|action| {
                matches!(
                    action,
                    Command::ChooseFarm {
                        plan: FarmPlan::Plow { .. },
                        ..
                    }
                )
            })
            .unwrap();
        apply(&mut game, extra);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].farm.fields().len(), 2);
        assert_eq!(game.state.players[0].inventory[&Good::Wood], 1);
        let visit = Command::Place {
            player: 1,
            worker: 0,
            space: space.clone(),
        };
        apply(&mut game, visit);
        run_until(&mut game, |g| g.state.ground_pickaxe_wood.is_empty());
        assert!(game.state.lifecycle_trace.iter().any(|event| {
            event.actor == Some(1) && matches!(&event.result,
                Some(LifecycleResult::GroundPickaxeWood { space: actual, wood: 1 }) if actual == &space)
        }));
    }

    #[test]
    fn fr_hay_rake_accepts_the_third_placed_person_and_keeps_prior_occupants() {
        let mut game = fixture();
        let card = CardId::HayRake;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 1)]);
        game.state.players[1].workers[0] = Some("plow_field".into());
        game.state.players[0].guest_workers.push(GuestWorker {
            round: 1,
            space: None,
            use_decision: worker_availability::GuestUseDecision::Accepted,
            timing: worker_availability::GuestPlacementTiming::Ordinary,
        });
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        assert!(game.hay_rake_access(0, "plow_field").is_some());
        assert!(
            game.placement_permission(0, WorkerRef::Guest { index: 0 }, "plow_field")
                .is_err()
        );
        run_until(&mut game, |g| {
            g.state.current_player == Some(0) && g.state.lifecycle.is_empty()
        });
        let second = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 0, worker: 1, space } if space != "plow_field")).unwrap();
        apply(&mut game, second);
        run_until(&mut game, |g| {
            g.state.current_player == Some(0)
                && g.state.pending.is_none()
                && g.state.lifecycle.is_empty()
        });
        let play = Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "plow_field".into(),
        };
        assert!(game.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |g| g.state.pending.is_none());
        assert_eq!(game.state.players[0].farm.fields().len(), 1);
        assert_eq!(game.space_occupants("plow_field").len(), 2);
    }

    #[test]
    fn fr_hammock_needs_four_physical_rooms_and_adds_only_family_capacity() {
        let mut game = fixture();
        let card = CardId::Hammock;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Sheep, 1)]);
        assert!(
            game.card_choices_for_card_at(0, "starting_player", card)
                .is_empty()
        );
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![CellId::new(2, 0).unwrap(), CellId::new(3, 0).unwrap()],
                stables: vec![],
            })
            .unwrap()
            .0;
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        assert!(game.state.players[0].inventory.is_empty());
        assert_eq!(game.state.players[0].farm.room_count(), 4);
        assert_eq!(game.family_room_capacity_in_home(0), 5);
    }

    #[test]
    fn fr_grotto_sells_one_piece_each_round_and_houses_only_after_the_final_receipt() {
        let mut game = fixture();
        let card = CardId::Grotto;
        game.state.card_table = CardTable::new([
            vec![card, CardId::Woodcutter, CardId::Fisherman],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        setup_owned(&mut game, CardId::Woodcutter);
        setup_owned(&mut game, CardId::Fisherman);
        game.state.players[0].inventory = goods(&[(Good::Food, 30)]);
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        let activation = game.state.card_table.activation(card).unwrap().event_id;
        let offer = |game: &Game, index| {
            game.legal_actions().into_iter().find(|command| {
                matches!(command, Command::ChooseEffect {
                player: 0, key: BoundaryKey::Ability { instance_id, ability_index }
            } if *instance_id == activation && *ability_index == index)
            })
        };
        for (index, round) in [(1, 1), (0, 2), (1, 3), (0, 4), (0, 5)] {
            assert_eq!(game.family_room_capacity_in_home(0), 2);
            game.state.phase = Phase::WorkPhaseComplete;
            game.state.current_player = None;
            run_until(&mut game, |g| offer(g, index).is_some());
            let choice = offer(&game, index).unwrap();
            apply(&mut game, choice);
            assert_eq!(game.family_room_capacity_in_home(0), 2);
            run_until(&mut game, |g| {
                g.state.round == round + 1
                    && g.state.phase == Phase::Work
                    && g.state.lifecycle.is_empty()
            });
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&Good::Clay)
                    .copied()
                    .unwrap_or(0),
                u32::from(round / 2) + u32::from(round == 5)
            );
            assert_eq!(
                game.state.players[0].inventory[&Good::Stone],
                if round < 3 { 1 } else { 2 }
            );
        }
        assert_eq!(game.family_room_capacity_in_home(0), 3);
        assert_eq!(game.vacant_family_rooms(0), 1);
        let stock = game
            .card_stock_observations()
            .into_iter()
            .find(|state| state.card == card)
            .unwrap();
        assert!(stock.goods.is_empty());
    }

    #[test]
    fn fr_grain_mill_oven_discards_for_an_actual_oven_without_becoming_a_baking_source() {
        let card = CardId::GrainMillOven;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory =
            goods(&[(Good::Grain, 1), (Good::Clay, 1), (Good::Stone, 1)]);
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        assert!(cards::ImprovementGroup::Oven.contains(card));
        assert!(!cards::has_bread_icon(card));
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Grain, 1)]));
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |g| {
            g.state.round == 2 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
        });
        acquire_at(
            &mut game,
            "starting_player",
            CardId::ClayOven,
            CostChoice::ReturnImprovement { card },
        );
        let owned = game.state.card_table.owned(0).unwrap();
        assert!(owned.contains(&CardId::ClayOven));
        assert!(!owned.contains(&card));
        assert!(
            game.state.trace.iter().any(|event| event
                .card
                .as_ref()
                .is_some_and(|play| play.card == CardId::ClayOven
                    && play.return_cards == vec![card]
                    && play.payment.is_empty()))
        );
    }

    #[test]
    fn fr_golden_rose_reduces_actual_minor_and_occupation_food_prices() {
        let mut game = fixture();
        let (rose, occupation, minor) = (CardId::GoldenRose, CardId::Woodcutter, CardId::Guest);
        game.state.card_table = CardTable::new([
            vec![rose, occupation, minor],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        let field = CellId::new(2, 0).unwrap();
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                cells: vec![field],
                source: crate::PlowSource::Ordinary,
            })
            .unwrap()
            .0
            .plan(FarmPlan::Sow {
                plantings: vec![Planting {
                    site: field.into(),
                    crop: crate::farm::Crop::Grain,
                }],
            })
            .unwrap()
            .0;
        acquire_at(&mut game, "starting_player", rose, CostChoice::Resources);
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |g| {
            g.state.round == 2 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
        });
        let discount = |maximum| CostChoice::GoldenRose {
            maximum: std::num::NonZeroU32::new(maximum).unwrap(),
            base: Box::new(CostChoice::Resources),
        };
        let before = game.state.players[0].inventory.clone();
        acquire_at(&mut game, "starting_player", minor, discount(2));
        assert_eq!(game.state.players[0].inventory, before);
        let plan = game
            .state
            .card_table
            .plan_play_with_conditions(
                0,
                occupation,
                discount(1),
                game.card_play_conditions(0, Some(2)),
                game.state.round,
            )
            .unwrap();
        assert_eq!(plan.quote().pay, goods(&[(Good::Food, 1)]));
        assert!(
            game.state
                .card_table
                .plan_play_with_conditions(
                    0,
                    CardId::Well,
                    discount(2),
                    game.card_play_conditions(0, None),
                    game.state.round
                )
                .is_err()
        );
    }

    #[test]
    fn fr_goblet_plays_the_actual_well_as_a_minor_and_doubles_its_reservations() {
        let card = CardId::Goblet;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Stone, 3)]);
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |g| {
            g.state.round == 2 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
        });
        acquire_at(
            &mut game,
            "starting_player",
            CardId::Well,
            CostChoice::Resources,
        );
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Well)
        );
        let due: Vec<_> = game
            .state
            .card_table
            .reservations()
            .filter(|r| r.source == CardId::Well)
            .map(|r| (r.round, r.goods[&Good::Food]))
            .collect();
        assert_eq!(due, [(3, 2), (4, 2), (5, 2), (6, 2), (7, 2)]);
    }

    #[test]
    fn fr_flat_hill_renovates_a_wood_house_to_clay_for_free() {
        let card = CardId::FlatHill;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        let cells = [(2, 0), (2, 1), (3, 0), (3, 1)].map(|(x, y)| CellId::new(x, y).unwrap());
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                cells: cells.to_vec(),
                source: crate::PlowSource::Ordinary,
            })
            .unwrap()
            .0
            .plan(FarmPlan::Sow {
                plantings: cells
                    .into_iter()
                    .map(|cell| Planting {
                        site: cell.into(),
                        crop: crate::farm::Crop::Grain,
                    })
                    .collect(),
            })
            .unwrap()
            .0;
        game.state.players[0].inventory.clear();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        let is_renovation = |command: &Command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Renovate {
                        route: farm::RenovationRoute::NextMaterial
                    },
                    ..
                }
            )
        };
        run_until(&mut game, |g| g.legal_actions().iter().any(is_renovation));
        let renovate = game
            .legal_actions()
            .into_iter()
            .find(is_renovation)
            .unwrap();
        apply(&mut game, renovate);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(
            game.state.players[0].farm.material(),
            farm::HouseMaterial::Clay
        );
        assert_eq!(game.state.players[0].inventory.get(&Good::Clay), None);
        assert_eq!(game.state.players[0].inventory.get(&Good::Reed), None);
    }

    #[test]
    fn fr_five_rings_stores_the_chosen_material_and_discounts_only_improvements() {
        let card = CardId::FiveRings;
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            vec![card, CardId::Millstone],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Stone, 1)]);
        acquire_at(
            &mut game,
            "starting_player",
            card,
            CostChoice::ResourceAlternative {
                goods: goods(&[(Good::Stone, 1)]),
            },
        );
        assert_eq!(
            game.card_farm_facts(0).five_rings_material,
            Some(Good::Stone)
        );
        assert_eq!(game.state.players[0].inventory.get(&Good::Stone), None);
        let stock = Inventory::new();
        let cost = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                CardId::Millstone,
                &stock,
                CostChoice::Resources,
                game.card_play_conditions(0, None),
                game.state.round,
            )
            .unwrap();
        assert!(cost.quote().pay.is_empty());
        let well = game
            .state
            .card_table
            .plan_play_with_conditions(
                0,
                CardId::Well,
                CostChoice::Resources,
                game.card_play_conditions(0, None),
                game.state.round,
            )
            .unwrap();
        assert_eq!(
            well.quote().pay,
            goods(&[(Good::Wood, 1), (Good::Stone, 2)])
        );
    }

    #[test]
    fn fr_trees_for_the_citizens_is_free_with_joinery_and_counts_its_printed_wood() {
        let mut game = fixture();
        let card = CardId::TreesForTheCitizens;
        game.state.card_table = CardTable::new([
            vec![card, CardId::Woodcutter],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        setup_owned(&mut game, CardId::Woodcutter);
        setup_owned(&mut game, CardId::Joinery);
        game.state.players[0].inventory.clear();
        let before = game.calculate_outcome().scores[0].cards;
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        assert!(game.state.players[0].inventory.is_empty());
        assert_eq!(game.calculate_outcome().scores[0].cards - before, 2);
    }

    #[test]
    fn fr_stone_reconstruction_charges_the_renovation_without_spending_a_placement() {
        use crate::farm::{HouseMaterial, RenovationRoute};
        let mut game = fixture();
        let card = CardId::StoneHouseReconstruction;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Stone, 3), (Good::Reed, 1)]);
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Renovate {
                route: RenovationRoute::NextMaterial,
            })
            .unwrap()
            .0;
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        let workers = game.state.players[0].workers.clone();
        let choice = game.during_ability_choices().into_iter().next().unwrap();
        apply(&mut game, choice);
        let plan = game
            .legal_actions()
            .into_iter()
            .find(|action| {
                matches!(
                    action,
                    Command::ChooseFarm {
                        plan: FarmPlan::Renovate {
                            route: RenovationRoute::NextMaterial
                        },
                        ..
                    }
                )
            })
            .unwrap();
        apply(&mut game, plan);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Stone);
        assert_eq!(game.state.players[0].workers, workers);
        assert!(game.state.players[0].inventory.is_empty());
    }

    #[test]
    fn fr_card_player_rotates_at_the_round_boundary_and_settles_each_actual_receipt_once() {
        let card = CardId::CardPlayer;
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            vec![card, CardId::WoodCollector],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        direct_play(&mut game, 0, CardId::WoodCollector, CostChoice::Resources);
        game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
        acquire_at(&mut game, "occupation", card, CostChoice::Resources);
        let visit = |game: &mut Game, worker| {
            game.state.current_player = Some(0);
            apply(
                game,
                Command::Place {
                    player: 0,
                    worker,
                    space: "p5_reed_stone_wood".into(),
                },
            );
            run_until(game, |g| g.state.pending.is_none());
        };
        visit(&mut game, 1);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Reed, 1), (Good::Wood, 2)])
        );
        let action = game
            .state
            .trace
            .iter()
            .rev()
            .find_map(|entry| entry.action_use.as_ref())
            .unwrap();
        assert_eq!(action.received, goods(&[(Good::Reed, 1), (Good::Wood, 2)]));
        assert_eq!(action.taken.get(&Good::Stone), Some(&1));

        run_until(&mut game, |g| {
            g.state.round == 2
                && g.state.phase == Phase::Work
                && g.state.lifecycle.is_empty()
                && g.state.timing_frames.is_empty()
        });
        assert_eq!(game.state.players[0].inventory[&Good::Wood], 2);
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .any(|event| event.round == 2
                    && matches!(
                        event.result,
                        Some(LifecycleResult::CardPlayerReturn {
                            good: Good::Wood,
                            ..
                        })
                    ))
        );
        let original = game.state.players[0].inventory.clone();
        visit(&mut game, 0);
        let mut expected = original;
        add_goods(&mut expected, &goods(&[(Good::Reed, 1), (Good::Stone, 1)]));
        assert_eq!(game.state.players[0].inventory, expected);
        let clay = game
            .state
            .spaces
            .iter()
            .find(|s| s.id == "clay_pit")
            .unwrap()
            .accumulation
            .get(&Good::Clay)
            .copied()
            .unwrap_or(0);
        assert!(clay > 0);
        game.state.current_player = Some(0);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "clay_pit".into(),
            },
        );
        run_until(&mut game, |g| g.state.pending.is_none());
        assert_eq!(game.state.players[0].inventory[&Good::Clay], clay + 1);
    }

    #[test]
    fn fr_card_player_chains_other_card_receipts_but_preserves_conversion_outputs() {
        let card = CardId::CardPlayer;
        let seller = CardId::ResourceSeller;
        let kiln = CardId::ClayFirer;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card, seller, kiln], vec![], vec![], vec![], vec![]]).unwrap();
        for occupation in [card, seller, kiln] {
            setup_owned(&mut game, occupation);
        }
        game.state.players[0].inventory = goods(&[(Good::Clay, 2)]);
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: kiln,
                recipe_index: 0,
                units: 1,
            },
        );
        run_until(&mut game, |g| {
            g.state.lifecycle.is_empty() && g.state.timing_frames.is_empty()
        });
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Stone, 1)]));

        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "forest".into(),
            },
        );
        run_until(&mut game, |g| {
            g.state.pending.is_none()
                && g.state.lifecycle.is_empty()
                && g.state.timing_frames.is_empty()
        });
        assert_eq!(game.state.players[0].inventory[&Good::Wood], 6);
        let extras: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| {
                event.boundary.is_none()
                    && matches!(&event.result, Some(LifecycleResult::ImmediateCardReceipt {
                card: CardId::CardPlayer, goods: received, from: GoodsSource::GeneralStock, ..
            }) if *received == goods(&[(Good::Wood, 1)]))
            })
            .collect();
        assert_eq!(extras.len(), 2);
        assert!(extras.iter().any(|extra| game.state.lifecycle_trace.iter().any(|parent| {
            Some(parent.operation.event_id) == extra.operation.parent_event_id
                && matches!(&parent.result, Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == seller)
        })));
    }

    #[test]
    fn fr_convict_holds_one_extra_family_member_home_but_keeps_their_feeding_and_score() {
        let card = CardId::ConvictNumber24601;
        let honeymoon = CardId::Honeymoon;
        let mut game = fixture();
        game.state.round = 13;
        game.state.card_table =
            CardTable::new([vec![card, honeymoon], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory.insert(Good::Food, 2);
        direct_play(&mut game, 0, honeymoon, CostChoice::Resources);
        acquire_at(&mut game, "occupation", card, CostChoice::Resources);
        assert!(game.worker_availability(0, 1).unwrap().is_available());
        assert_eq!(game.calculate_outcome().scores[0].cards, 5 + 4);

        game.state.round = 14;
        game.state.players[0].workers = vec![None; 4];
        game.state.current_player = Some(0);
        let place = |index| Command::Place {
            player: 0,
            worker: index,
            space: "forest".into(),
        };
        assert!(game.legal_actions().contains(&place(3)));
        apply(&mut game, place(3));
        run_until(&mut game, |g| g.state.pending.is_none());
        for index in 0..3 {
            assert!(!game.worker_availability(0, index).unwrap().is_available());
            assert!(game.state.players[0].workers[index].is_none());
        }
        assert_eq!(game.feeding_required(0), 8);
        assert_eq!(game.calculate_outcome().scores[0].family, 12);
        assert_eq!(game.calculate_outcome().scores[0].cards, 9);
    }

    #[test]
    fn fr_country_doctor_checks_three_live_planted_fields_and_releases_one_room_requirement() {
        let card = CardId::CountryDoctor;
        let card_field = CardId::Acreage;
        let space = "family_growth_then_minor";
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card, card_field], vec![], vec![], vec![], vec![]]).unwrap();
        setup_owned(&mut game, card);
        setup_owned(&mut game, card_field);
        game.state.round = 5;
        crate::set_current_round_space_for_test(&mut game, space);
        let fields = [(2, 0), (2, 1), (3, 1)].map(|(x, y)| CellId::new(x, y).unwrap());
        for cell in fields {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells: vec![cell],
                })
                .unwrap()
                .0;
        }
        let empty = game.state.players[0].farm.clone();
        let plant = |crops: &[Crop]| {
            empty
                .plan(FarmPlan::Sow {
                    plantings: fields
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
        };
        let place = Command::Place {
            player: 0,
            worker: 0,
            space: space.into(),
        };
        game.state.players[0].farm = plant(&[Crop::Grain, Crop::Vegetable]);
        assert!(!game.legal_actions().contains(&place));
        let mut with_card_field = game.clone();
        let field_source = game.state.card_table.rule_source(0, card_field).unwrap();
        with_card_field.state.players[0]
            .card_crops
            .sow(field_source, 0, Crop::Grain, 0)
            .unwrap();
        assert!(with_card_field.legal_actions().contains(&place));
        game.state.players[0].farm = plant(&[Crop::Grain, Crop::Vegetable, Crop::Grain]);
        assert!(game.legal_actions().contains(&place));
        let mut with_room = game.clone();
        with_room.state.players[0].farm = with_room.state.players[0]
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![CellId::new(0, 1).unwrap()],
                stables: vec![],
            })
            .unwrap()
            .0;
        let ordinary = Command::ChooseFamilyGrowthDestination {
            player: 0,
            destination: FamilyGrowthDestination::Supply,
        };
        let doctor = Command::ChooseFamilyGrowthDestination {
            player: 0,
            destination: FamilyGrowthDestination::CountryDoctor { reed_hut: false },
        };
        apply(&mut with_room, place.clone());
        run_until(&mut with_room, |g| g.legal_actions().contains(&ordinary));
        assert!(with_room.legal_actions().contains(&doctor));
        apply(&mut with_room, ordinary);
        run_until(&mut with_room, |g| g.state.pending.is_none());
        let source = game.state.card_table.rule_source(0, card).unwrap();
        assert_eq!(with_room.source_uses(source.use_key()), 0);
        apply(&mut game, place);
        run_until(&mut game, |g| g.state.pending.is_none());
        assert_eq!(game.state.players[0].family_count(), 3);
        assert_eq!(game.state.players[0].farm.room_count(), 2);
        assert_eq!(game.source_uses(source.use_key()), 1);
        assert!(
            game.state
                .trace
                .iter()
                .any(|entry| entry.family.as_ref().is_some_and(|fact| {
                    matches!(fact.origin, FamilyGrowthOrigin::ActionSpace) && !fact.requires_room
                }))
        );
        assert!(!game.can_grow_family_with_person(
            0,
            "p5_occupation_or_family_growth",
            WorkerRef::Family { index: 1 }
        ));
    }

    #[test]
    fn fr_agrarian_sends_its_real_food_to_the_first_visitor_or_refunds_before_plowing() {
        let card = CardId::Agrarian;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        setup_owned(&mut game, card);
        game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
        game.state.starting_player = 1;
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |g| {
            g.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == card)
            })
        });
        let timing = game.timing_observation().unwrap();
        let coin = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap();
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key: coin.key,
                option: EffectOption::ActionSpace {
                    space: "plow_field".into(),
                },
            },
        );
        run_until(&mut game, |g| {
            g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.round, 2);
        assert!(game.state.players[0].inventory.is_empty());
        let observed = game.observe(1).unwrap();
        assert!(
            observed
                .spaces
                .iter()
                .any(|space| space.id == "plow_field" && space.agrarian_food == Some(1))
        );
        let mut visited = game.clone();
        let food_before = visited.state.players[1].inventory[&Good::Food];
        visited.add_visitor_food("plow_field").unwrap();
        apply(
            &mut visited,
            Command::Place {
                player: 1,
                worker: 0,
                space: "plow_field".into(),
            },
        );
        run_until(&mut visited, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(visited.state.players[1].farm.fields().len(), 1);
        assert_eq!(
            visited.state.players[1].inventory[&Good::Food],
            food_before + 2
        );
        assert_eq!(visited.agrarian_food_on_field(), 0);
        visited.state.phase = Phase::WorkPhaseComplete;
        visited.state.current_player = None;
        run_until(&mut visited, |g| g.state.round == 3);
        assert!(visited.state.players[0].inventory.is_empty());
        assert!(visited.state.players[0].farm.fields().is_empty());

        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |g| {
            g.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == card)
            })
        });
        assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
        assert_eq!(game.state.round, 2);
        let timing = game.timing_observation().unwrap();
        let plow = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap();
        assert!(
            matches!(&plow.effect, TimingEffect::GrantAction { action: cards::GrantedAction::Plow { maximum_fields: 1, cost } } if cost.is_empty())
        );
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: plow.key,
            },
        );
        run_until(&mut game, |g| g.state.round == 3);
        assert_eq!(game.state.players[0].farm.fields().len(), 1);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
        assert_eq!(game.agrarian_food_on_field(), 0);
    }

    #[test]
    fn fr_cabbage_lover_counts_each_converted_vegetable_and_caps_score_at_five() {
        let card = CardId::CabbageLover;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory =
            goods(&[(Good::Clay, 6), (Good::Vegetable, 5), (Good::Grain, 1)]);
        acquire_at(&mut game, "occupation", card, CostChoice::Resources);
        assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 6);
        game.state.current_player = Some(0);
        apply(
            &mut game,
            Command::ConvertRaw {
                player: 0,
                good: Good::Grain,
                amount: 1,
            },
        );
        run_until(&mut game, |g| {
            g.state.lifecycle.is_empty() || g.timing_observation().is_some()
        });
        assert!(game.timing_observation().is_none());
        apply(
            &mut game,
            Command::ConvertRaw {
                player: 0,
                good: Good::Vegetable,
                amount: 6,
            },
        );
        run_until(&mut game, |g| {
            g.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == card)
            })
        });
        let timing = game.timing_observation().unwrap();
        let deposit = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap();
        assert_eq!(
            deposit.effect,
            TimingEffect::StoreConversionGoods {
                good: Good::Clay,
                maximum: 6
            }
        );
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key: deposit.key,
                option: EffectOption::StoreConversionGoods { amount: 6 },
            },
        );
        run_until(&mut game, |g| g.state.lifecycle.is_empty());
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 7)]));
        let holding = &game
            .state
            .card_animal_states
            .iter()
            .find(|state| state.source.card() == card)
            .unwrap()
            .holding;
        assert_eq!(
            *holding,
            crate::card_animals::CardAnimalHolding::StoredGoods {
                goods: goods(&[(Good::Clay, 6)])
            }
        );
        assert_eq!(game.calculate_outcome().scores[0].cards, 5);
    }

    #[test]
    fn fr_boatswain_plants_one_supply_grain_on_each_empty_physical_field_without_sowing() {
        let card = CardId::Boatswain;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card, CardId::Acreage], vec![], vec![], vec![], vec![]]).unwrap();
        setup_owned(&mut game, card);
        setup_owned(&mut game, CardId::Acreage);
        let cells = [(2, 0), (2, 1), (3, 1)].map(|(x, y)| CellId::new(x, y).unwrap());
        for cell in cells {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells: vec![cell],
                })
                .unwrap()
                .0;
        }
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cells[2].into(),
                    crop: Crop::Vegetable,
                }],
            })
            .unwrap()
            .0;
        game.state.players[0].inventory = Inventory::new();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "fishing".into(),
            },
        );
        run_until(&mut game, |g| {
            g.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == card)
            })
        });
        let offer = game.timing_observation().unwrap();
        assert!(
            matches!(&offer.choices[0].effect, TimingEffect::PlantSupplyGrain { fields } if fields == &cells[..2])
        );
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: offer.choices[0].key,
            },
        );
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        let actor = &game.state.players[0];
        assert!(!actor.inventory.contains_key(&Good::Grain));
        assert_eq!(actor.farm.planted_field_count(Crop::Grain), 2);
        assert_eq!(actor.farm.planted_field_count(Crop::Vegetable), 1);
        assert_eq!(game.harvest_sources(0).len(), 3);
        for cell in &cells[..2] {
            let [stack] = actor.farm.field_stacks(*cell) else {
                panic!("one stack on the field")
            };
            assert_eq!((stack.crop, stack.count), (Crop::Grain, 1));
        }
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .any(|event| event.boundary.is_none()
                    && matches!(
            &event.result, Some(LifecycleResult::CropPlacement { source, stacks, amount: 1, .. })
                if source.card() == card && stacks.len() == 2))
        );
        assert!(game.state.trace.iter().all(|entry| {
            entry
                .operation
                .as_ref()
                .is_none_or(|operation| operation.target != "sow")
        }));
    }

    #[test]
    fn fr_unicycle_driver_spends_real_fences_and_shares_the_work_end_movement_window() {
        use crate::board_layout::RoadChoice;
        let card = CardId::UnicycleDriver;
        let watchman = CardId::PondWatchman;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card, watchman], vec![], vec![], vec![], vec![]]).unwrap();
        setup_owned(&mut game, card);
        setup_owned(&mut game, watchman);
        game.state.players[0].inventory = goods(&[(Good::Stone, 2), (Good::Food, 1)]);
        let road = |first: &str, second: &str| RoadChoice {
            first: first.into(),
            second: second.into(),
        };
        let fishing_road = road("fishing", "reed_bank");
        let forest_road = road("clay_pit", "forest");
        for (round, selected) in [(2, &fishing_road), (3, &forest_road)] {
            game.state.phase = Phase::WorkPhaseComplete;
            game.state.current_player = None;
            let find_choice = |game: &Game, wanted: &RoadChoice| {
                game.legal_actions().into_iter().find(|action| matches!(action,
                    Command::ChooseEffectOption { player: 0, option: crate::rule_actions::EffectOption::BuildUnicycleRoad { road }, .. }
                        if road == wanted))
            };
            run_until(&mut game, |g| find_choice(g, selected).is_some());
            assert!(find_choice(&game, &road("forest", "reed_bank")).is_none());
            if round == 3 {
                assert!(find_choice(&game, &fishing_road).is_none());
            }
            let build = find_choice(&game, selected).unwrap();
            apply(&mut game, build);
            run_until(&mut game, |g| {
                g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
            });
            assert_eq!(game.state.round, round);
            assert_eq!(game.available_fence_pieces(0, None), 16 - u32::from(round));
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&Good::Stone)
                    .copied()
                    .unwrap_or(0),
                3 - u32::from(round)
            );
            assert!(
                game.observe(1)
                    .unwrap()
                    .unicycle_roads
                    .iter()
                    .any(|entry| entry.owner == 0 && entry.road == *selected)
            );
        }
        for player in &mut game.state.players[1..] {
            player.workers.fill(Some("p5_wood_4".into()));
        }
        for (worker, space) in [(0, "fishing"), (1, "day_laborer")] {
            let place = Command::Place {
                player: 0,
                worker,
                space: space.into(),
            };
            run_until(&mut game, |g| g.legal_actions().contains(&place));
            apply(&mut game, place);
        }
        run_until(&mut game, |g| {
            g.active_work_movement_window().is_some() && g.state.pending.is_none()
        });
        for sequence in [
            [(card, "reed_bank"), (watchman, "forest")],
            [(watchman, "forest"), (card, "clay_pit")],
        ] {
            let mut branch = game.clone();
            let mut from = "fishing";
            for (source, space) in sequence {
                let move_person = Command::MoveFamily {
                    player: 0,
                    worker: 0,
                    source,
                    space: space.into(),
                };
                assert!(branch.legal_actions().contains(&move_person));
                apply(&mut branch, move_person);
                run_until(&mut branch, |g| {
                    g.state.pending.is_none() && g.state.lifecycle.is_empty()
                });
                assert!(branch.state.trace.iter().any(|entry| {
                    entry.stage == Stage::WorkerMoveBody
                        && entry
                            .action_use
                            .as_ref()
                            .and_then(|use_fact| use_fact.movement.as_ref())
                            .is_some_and(|fact| {
                                fact.source.card() == source
                                    && fact.from == from
                                    && fact.to == space
                            })
                }));
                assert_eq!(branch.state.players[0].workers[0].as_deref(), Some(space));
                assert!(branch.space_occupants(from).is_empty());
                from = space;
            }
            assert!(branch.work_movement_actions().is_empty());
        }
    }

    #[test]
    fn fr_musketeer_counts_distinct_family_occupied_spaces_at_the_marked_intersection() {
        let card = CardId::Musketeer;
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            vec![card],
            vec![CardId::JackOfAllTrades],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        run_until(&mut game, |g| {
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
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |g| {
            g.immediate_card_choice_observation().is_some()
        });
        let mark = |column, row| Command::ChooseImmediateCardEffect {
            player: 0,
            source_card: card,
            option: ImmediateCardOption::MarkIntersection {
                intersection: board_layout::ActionIntersection { column, row },
            },
        };
        assert!(!game.legal_actions().contains(&mark(3, 1)));
        assert!(!game.legal_actions().contains(&mark(6, 2)));
        apply(&mut game, mark(3, 4));
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        for (additional_spaces, expected) in [
            (vec!["grain_seeds"], None),
            (vec!["reed_bank", "reed_bank"], Some(Good::Sheep)),
            (vec!["reed_bank", "plow_field"], Some(Good::Boar)),
            (
                vec!["reed_bank", "plow_field", "clay_pit"],
                Some(Good::Cattle),
            ),
        ] {
            let mut branch = game.clone();
            branch.state.phase = Phase::WorkPhaseComplete;
            branch.state.current_player = None;
            branch.state.players[0].workers.truncate(1);
            branch.state.players[0].workers.extend(
                additional_spaces
                    .into_iter()
                    .map(|space| Some(space.into())),
            );
            branch.state.players[0].guest_workers.push(GuestWorker {
                round: 1,
                space: Some("reed_bank".into()),
                use_decision: worker_availability::GuestUseDecision::Accepted,
                timing: worker_availability::GuestPlacementTiming::Ordinary,
            });
            // Inspect the actual rule receipt before returning home and the next round's stock.
            run_until(&mut branch, |g| g.state.round == 2);
            let received: Vec<_> = branch
                .state
                .lifecycle_trace
                .iter()
                .filter_map(|event| {
                    if event.boundary.is_some() {
                        return None;
                    }
                    match &event.result {
                        Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                            if source.card() == card =>
                        {
                            Some(goods.clone())
                        }
                        _ => None,
                    }
                })
                .collect();
            assert_eq!(
                received,
                expected
                    .map(|animal| goods(&[(animal, 1)]))
                    .into_iter()
                    .collect::<Vec<_>>()
            );
        }

        for (player, worker, space) in [
            (1, 0, "reed_bank"),
            (2, 0, "forest"),
            (3, 0, "fishing"),
            (4, 0, "clay_pit"),
            (0, 1, "grain_seeds"),
            (1, 1, "plow_field"),
            (2, 1, "p5_wood_4"),
            (3, 1, "p5_clay_3"),
            (4, 1, "day_laborer"),
        ] {
            apply(
                &mut game,
                Command::Place {
                    player,
                    worker,
                    space: space.into(),
                },
            );
            run_until(&mut game, |g| {
                g.state.pending.is_none() && g.state.lifecycle.is_empty()
            });
        }
        assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
        let jack = CardId::JackOfAllTrades;
        let plan = game
            .state
            .card_table
            .prepare_play(
                1,
                jack,
                &game.state.players[1].inventory,
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(plan, event).unwrap();
        game.state.players[1].inventory = goods(&[(Good::Food, 1)]);
        let borrow = game
            .legal_actions_for(1)
            .unwrap()
            .into_iter()
            .find(|command| {
                matches!(
                    command,
                    Command::ChooseEffectOption {
                        option: EffectOption::BorrowOccupation {
                            owner: 0,
                            card: CardId::Musketeer
                        },
                        ..
                    }
                )
            })
            .expect("Musketeer is available to borrow at the end of work");
        apply(&mut game, borrow);
        run_until(&mut game, |g| {
            g.timing_observation().is_some_and(|timing| {
                timing.player == 1
                    && timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == card)
            })
        });
        assert_eq!(
            RulesRevision::V3.check_reconstructed_state(&mut game),
            Err(RuleError::IncompatibleLegacyCardRuling(card))
        );
        run_until(&mut game, |g| g.state.round == 2);
        let rewards: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter_map(|event| match &event.result {
                Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                    if event.boundary.is_none() && source.card() == card =>
                {
                    Some((source.source.user(), goods.clone()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(rewards, [(1, goods(&[(Good::Sheep, 1)]))]);
    }

    #[test]
    fn fr_kitchen_table_saves_an_opportunity_without_grain_then_returns_food_for_real_baking() {
        let card = CardId::KitchenTable;
        let oven = CardId::ClayOven;
        let mut game = fixture();
        crate::set_current_round_space_for_test(&mut game, "sow_and_bake");
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        setup_owned(&mut game, card);
        setup_owned(&mut game, oven);
        game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
        assert!(!cards::has_bread_icon(card));
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "sow_and_bake".into(),
            },
        );
        let store = Command::ChooseImmediateCardEffect {
            player: 0,
            source_card: card,
            option: ImmediateCardOption::StoreKitchenTableFood,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&store));
        apply(&mut game, store.clone());
        let finish = Command::FinishAction { player: 0 };
        run_until(&mut game, |g| g.legal_actions().contains(&finish));
        apply(&mut game, finish);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        let source = game.stored_good_source(0, card).unwrap();
        assert_eq!(game.stored_good_remaining(source, Good::Food), 1);
        assert!(game.state.players[0].inventory.is_empty());
        assert!(game.during_ability_choices().is_empty());
        game.state.players[0].inventory = goods(&[(Good::Grain, 1)]);
        let redeem = game.during_ability_choices().into_iter().next().unwrap();
        apply(&mut game, redeem);
        let bake = Command::BeginBake {
            player: 0,
            card: oven,
            recipe_index: 0,
            units: 1,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&bake));
        assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
        assert!(!game.legal_actions().contains(&store));
        assert!(
            !game
                .legal_actions()
                .contains(&Command::FinishBake { player: 0 })
        );
        apply(&mut game, bake);
        let finish = Command::FinishBake { player: 0 };
        run_until(&mut game, |g| g.legal_actions().contains(&finish));
        apply(&mut game, finish);
        run_until(&mut game, |g| g.state.lifecycle.is_empty());
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 6)]));
        assert_eq!(game.stored_good_remaining(source, Good::Food), 0);
    }

    #[test]
    fn fr_sunday_school_keeps_one_family_home_then_plays_two_free_occupations() {
        let card = CardId::SundaySchool;
        let jobs = [CardId::Fisherman, CardId::Woodcutter];
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            jobs.into_iter().chain([card]).collect(),
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        assert!(game.state.card_table.hand(1).unwrap().contains(&card));
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |g| {
            g.state.round == 2 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
        });
        let place = Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        };
        apply(&mut game, place);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert!(matches!(game.worker_availability(0, 1).unwrap(),
            worker_availability::WorkerAvailability::CardRestricted { source } if source.card == card));
        assert_eq!(game.state.players[0].family_count(), 2);
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        let lessons = |g: &Game| {
            g.timing_observation().and_then(|window| {
                window
                    .choices
                    .into_iter()
                    .find(|choice| choice.source_card == card)
            })
        };
        run_until(&mut game, |g| lessons(g).is_some());
        let start = lessons(&game).unwrap();
        assert_eq!(start.execution, crate::abilities::Execution::Mandatory);
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: start.key,
            },
        );
        for job in jobs {
            let play = Command::ChooseCard {
                player: 0,
                card: job,
                cost: CostChoice::Resources,
            };
            run_until(&mut game, |g| g.legal_actions().contains(&play));
            assert!(
                !game
                    .legal_actions()
                    .contains(&Command::FinishAction { player: 0 })
            );
            apply(&mut game, play);
        }
        run_until(&mut game, |g| {
            g.state.round == 3 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
        assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
        assert!(game.worker_availability(0, 1).unwrap().is_available());
    }

    #[test]
    fn fr_park_cemetery_offers_one_stone_to_a_visitor_before_the_actual_plow() {
        let card = CardId::ParkCemetery;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![CardId::StoneBuyer], vec![], vec![], vec![]]).unwrap();
        game.state.players[1].inventory = goods(&[(Good::Food, 1)]);
        direct_play(&mut game, 1, CardId::StoneBuyer, CostChoice::Resources);
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        assert_eq!(game.park_cemetery_stone(), 3);
        assert!(!game.park_cemetery_can_discard(0));
        for round in 2..=4 {
            game.state.phase = Phase::WorkPhaseComplete;
            game.state.current_player = None;
            run_until(&mut game, |g| {
                g.state.round == round
                    && g.state.phase == Phase::Work
                    && g.state.lifecycle.is_empty()
            });
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: "plow_field".into(),
                },
            );
            let take = Command::ChooseImmediateCardEffect {
                player: 0,
                source_card: card,
                option: ImmediateCardOption::ParkCemeteryStone { take: true },
            };
            run_until(&mut game, |g| g.legal_actions().contains(&take));
            apply(&mut game, take);
            if round == 2 {
                let buyer = |g: &Game| {
                    g.timing_observation().and_then(|window| {
                        window
                            .choices
                            .into_iter()
                            .find(|choice| choice.source_card == CardId::StoneBuyer)
                    })
                };
                // The named Buyer sees the ordinary unreceived one-Stone bundle.
                run_until(&mut game, |g| buyer(g).is_some());
                let buy = buyer(&game).unwrap();
                apply(
                    &mut game,
                    Command::ChooseEffect {
                        player: 1,
                        key: buy.key,
                    },
                );
            }
            let plow = |g: &Game| {
                g.legal_actions().into_iter().find(|action| {
                    matches!(
                        action,
                        Command::ChooseFarm {
                            plan: FarmPlan::Plow { .. },
                            ..
                        }
                    )
                })
            };
            run_until(&mut game, |g| plow(g).is_some());
            let plan = plow(&game).unwrap();
            apply(&mut game, plan);
            run_until(&mut game, |g| {
                g.state.pending.is_none() && g.state.lifecycle.is_empty()
            });
            assert_eq!(game.park_cemetery_stone(), u32::from(4 - round));
        }
        assert_eq!(game.state.players[1].inventory[&Good::Stone], 1);
        assert!(game.park_cemetery_can_discard(0));
        let grant = game.during_ability_choices().into_iter().next().unwrap();
        apply(&mut game, grant);
        let plow = |g: &Game| {
            g.legal_actions().into_iter().find(|action| {
                matches!(
                    action,
                    Command::ChooseFarm {
                        plan: FarmPlan::Plow { .. },
                        ..
                    }
                )
            })
        };
        run_until(&mut game, |g| plow(g).is_some());
        let plan = plow(&game).unwrap();
        apply(&mut game, plan);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert!(!game.state.card_table.owned(0).unwrap().contains(&card));
        assert_eq!(game.state.players[0].farm.fields().len(), 4);
    }

    #[test]
    fn fr_winter_deadwood_pays_for_a_point_or_receives_wood_then_passes() {
        for keep in [false, true] {
            let mut game = fixture();
            let card = CardId::WinterDeadwood;
            game.state.card_table =
                CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
            game.state.players[0].inventory = goods(&[(Good::Wood, u32::from(keep))]);
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: "starting_player".into(),
                },
            );
            let play = Command::ChooseCard {
                player: 0,
                card,
                cost: CostChoice::Resources,
            };
            run_until(&mut game, |g| g.legal_actions().contains(&play));
            apply(&mut game, play);
            let select = Command::ChooseImmediateCardEffect {
                player: 0,
                source_card: card,
                option: ImmediateCardOption::WinterDeadwood { keep },
            };
            run_until(&mut game, |g| g.legal_actions().contains(&select));
            if !keep {
                assert!(
                    !game
                        .legal_actions()
                        .contains(&Command::ChooseImmediateCardEffect {
                            player: 0,
                            source_card: card,
                            option: ImmediateCardOption::WinterDeadwood { keep: true },
                        })
                );
            }
            apply(&mut game, select);
            run_until(&mut game, |g| {
                g.state.pending.is_none() && g.state.lifecycle.is_empty()
            });
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&Good::Wood)
                    .copied()
                    .unwrap_or(0),
                u32::from(!keep)
            );
            assert_eq!(game.calculate_outcome().scores[0].cards, i64::from(keep));
            assert_eq!(
                game.state.card_table.owned(0).unwrap().contains(&card),
                keep
            );
            assert_eq!(
                game.state.card_table.hand(1).unwrap().contains(&card),
                !keep
            );
        }
    }

    #[test]
    fn fr_tuileries_garden_receives_a_real_seed_then_sows_that_crop() {
        let mut game = fixture();
        let card = CardId::TuileriesGarden;
        let occupations = [
            CardId::MarketWoman,
            CardId::Fisherman,
            CardId::Woodcutter,
            CardId::Bricklayer,
        ];
        game.state.card_table = CardTable::new([
            occupations.into_iter().chain([card]).collect(),
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for occupation in occupations {
            setup_owned(&mut game, occupation);
        }
        game.state.players[0].inventory.clear();
        game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Stone, 3)]);
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |g| {
            g.state.round == 2 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
        });
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "plow_field".into(),
            },
        );
        let field = |g: &Game| {
            g.legal_actions().into_iter().find(|action| {
                matches!(
                    action,
                    Command::ChooseFarm {
                        plan: FarmPlan::Plow { .. },
                        ..
                    }
                )
            })
        };
        run_until(&mut game, |g| field(g).is_some());
        let plow = field(&game).unwrap();
        apply(&mut game, plow);
        let vegetable = |g: &Game| {
            g.legal_actions().into_iter().find(|action| matches!(action,
            Command::ChooseEffectOption { option: EffectOption::Receive { goods: seed }, .. }
            if seed == &goods(&[(Good::Vegetable, 1)])
        ))
        };
        run_until(&mut game, |g| vegetable(g).is_some());
        let receive = vegetable(&game).unwrap();
        apply(&mut game, receive);
        let sow = |g: &Game| {
            g.legal_actions().into_iter().find(|action| {
                matches!(action,
                    Command::ChooseFarm { plan: FarmPlan::Sow { plantings }, .. }
                    if plantings.len() == 1 && plantings[0].crop == farm::Crop::Vegetable
                )
            })
        };
        run_until(&mut game, |g| sow(g).is_some());
        assert!(
            !game
                .legal_actions()
                .contains(&Command::FinishAction { player: 0 })
        );
        let plant = sow(&game).unwrap();
        apply(&mut game, plant);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].farm.crops()[&Good::Vegetable], 2);
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Grain, 2)]));
    }

    #[test]
    fn fr_wood_saw_requires_strictly_larger_foreign_families_and_grants_real_paid_rooms() {
        let mut game = fixture();
        let card = CardId::WoodSaw;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 11), (Good::Reed, 4)]);
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        assert!(game.during_ability_choices().is_empty());
        for player in &mut game.state.players[1..] {
            player.workers.push(None);
        }
        let offer = game.during_ability_choices().into_iter().next().unwrap();
        let workers = game.state.players[0].workers.clone();
        let current = game.state.current_player;
        apply(&mut game, offer);
        let plan = |g: &Game| {
            g.legal_actions().into_iter().find(|action| {
                matches!(action,
                    Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, .. }
                    if rooms.len() == 2 && stables.is_empty()
                )
            })
        };
        run_until(&mut game, |g| plan(g).is_some());
        let build = plan(&game).unwrap();
        apply(&mut game, build);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].farm.room_count(), 4);
        assert_eq!(game.state.players[0].workers, workers);
        assert_eq!(game.state.current_player, current);
        assert!(game.state.players[0].inventory.is_empty());
    }

    #[test]
    fn fr_timetable_pays_one_improvement_material_and_keeps_the_other_stock() {
        let mut game = fixture();
        let card = CardId::Timetable;
        let paid = CardId::BakingTray;
        game.state.card_table =
            CardTable::new([vec![card, paid], vec![], vec![], vec![], vec![]]).unwrap();
        setup_owned(&mut game, CardId::Fireplace2);
        game.state.players[0].inventory.clear();
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        let source = game.state.card_table.rule_source(0, card).unwrap();
        assert_eq!(game.stored_materials(source).unwrap().len(), 4);
        assert!(
            game.card_choices_for_card_at(0, "major_or_minor", CardId::Fireplace3)
                .is_empty()
        );
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |g| {
            g.state.round == 2 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
        });
        acquire_at(
            &mut game,
            "starting_player",
            paid,
            CostChoice::CardMaterials {
                source,
                goods: goods(&[(Good::Wood, 1)]),
                base: Box::new(CostChoice::Resources),
            },
        );
        assert!(game.state.players[0].inventory.is_empty());
        assert_eq!(
            game.stored_materials(source).unwrap(),
            &goods(&[(Good::Clay, 1), (Good::Reed, 1), (Good::Stone, 1)])
        );
    }

    #[test]
    fn fr_port_le_havre_exchanges_clay_only_after_actual_baking() {
        let mut game = fixture();
        let card = CardId::ThePortLeHavre;
        let oven = CardId::ClayOven;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        crate::set_current_round_space_for_test(&mut game, "sow_and_bake");
        setup_owned(&mut game, oven);
        direct_play(&mut game, 0, card, CostChoice::Resources);
        game.state.players[0].inventory = goods(&[(Good::Clay, 3), (Good::Grain, 1)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "sow_and_bake".into(),
            },
        );
        let begin = Command::BeginBake {
            player: 0,
            card: oven,
            recipe_index: 0,
            units: 1,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&begin));
        apply(&mut game, begin);
        let finish = Command::FinishBake { player: 0 };
        run_until(&mut game, |g| g.legal_actions().contains(&finish));
        apply(&mut game, finish);
        let select = |g: &Game| {
            g.legal_actions().into_iter().find(|action| matches!(action,
            Command::ChooseEffectOption { option: EffectOption::ConversionOutput { goods: result }, .. }
            if result == &goods(&[(Good::Stone, 2)])
        ))
        };
        run_until(&mut game, |g| select(g).is_some());
        let exchange = select(&game).unwrap();
        apply(&mut game, exchange);
        run_until(&mut game, |g| {
            g.state.players[0].inventory.get(&Good::Stone) == Some(&2)
        });
        assert_eq!(game.state.players[0].inventory[&Good::Clay], 1);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 5);
    }

    #[test]
    fn fr_rock_pyramid_offers_one_or_two_fields_from_the_actual_room_payment() {
        let card = CardId::RockPyramid;
        for free in [false, true] {
            let mut game = fixture();
            game.state.card_table = CardTable::new([
                vec![card, CardId::StoneHouseExtension],
                vec![],
                vec![],
                vec![],
                vec![],
            ])
            .unwrap();
            setup_owned(&mut game, card);
            for _ in 0..2 {
                game.state.players[0].farm = game.state.players[0]
                    .farm
                    .plan(FarmPlan::Renovate {
                        route: farm::RenovationRoute::NextMaterial,
                    })
                    .unwrap()
                    .0;
            }
            game.state.players[0].inventory = goods(&[(Good::Stone, 5), (Good::Reed, 2)]);
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: if free {
                        "starting_player"
                    } else {
                        "build_rooms_or_stables"
                    }
                    .into(),
                },
            );
            if free {
                let extension = Command::ChooseCard {
                    player: 0,
                    card: CardId::StoneHouseExtension,
                    cost: CostChoice::Resources,
                };
                run_until(&mut game, |g| g.legal_actions().contains(&extension));
                apply(&mut game, extension);
            }
            let room = |g: &Game| {
                g.legal_actions().into_iter().find(|action| {
                    matches!(action,
                Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, .. }
                if rooms.len() == 1 && stables.is_empty())
                })
            };
            run_until(&mut game, |g| room(g).is_some());
            let build = room(&game).unwrap();
            apply(&mut game, build);
            let grant = |g: &Game| {
                g.timing_observation().and_then(|observation| {
                    observation
                        .choices
                        .into_iter()
                        .find(|choice| choice.source_card == card)
                })
            };
            run_until(&mut game, |g| grant(g).is_some());
            let choice = grant(&game).unwrap();
            assert!(matches!(choice.effect, TimingEffect::GrantAction {
                action: cards::GrantedAction::Plow { maximum_fields, .. }
            } if maximum_fields == if free { 1 } else { 2 }));
            apply(&mut game, Command::FinishTiming { player: 0 });
            run_until(&mut game, |g| {
                g.state.pending.is_none() && g.state.lifecycle.is_empty()
            });
            assert_eq!(game.state.players[0].farm.room_count(), 3);
        }
    }

    #[test]
    fn fr_peasants_boutique_returns_the_workshop_and_replaces_its_reed_bonus() {
        let mut game = fixture();
        let card = CardId::PeasantsBoutique;
        let workshop = CardId::BasketmakersWorkshop;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        setup_owned(&mut game, workshop);
        acquire_at(
            &mut game,
            "starting_player",
            card,
            CostChoice::ReturnImprovement { card: workshop },
        );
        assert!(game.state.card_table.major_supply().contains(&workshop));
        game.state.players[0].inventory = goods(&[(Good::Reed, 4)]);
        assert_eq!(game.calculate_outcome().scores[0].cards, 6);
        game.state.players[0].inventory = goods(&[(Good::Stone, 3), (Good::Reed, 8)]);
        setup_owned(&mut game, workshop);
        game.state.players[0].inventory = goods(&[(Good::Reed, 4)]);
        assert_eq!(game.calculate_outcome().scores[0].cards, 8);
        let d = cards::card(card).unwrap();
        assert_eq!(d.conversions[0].trigger.target, cards::Target::Harvest);
        assert_eq!(d.conversions[0].input_per_unit, goods(&[(Good::Reed, 1)]));
        assert_eq!(d.conversions[0].output_per_unit, goods(&[(Good::Food, 4)]));
    }

    #[test]
    fn fr_straw_thatched_hut_composes_a_clay_room_base_with_bricklayer() {
        use crate::farm::{HouseMaterial, RenovationRoute};
        let mut game = fixture();
        let card = CardId::StrawThatchedHut;
        game.state.card_table = CardTable::new([
            vec![card, CardId::Bricklayer],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        let cells = [CellId::new(0, 1).unwrap(), CellId::new(1, 1).unwrap()];
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Renovate {
                route: RenovationRoute::NextMaterial,
            })
            .unwrap()
            .0
            .plan(FarmPlan::Plow {
                cells: cells.to_vec(),
                source: crate::PlowSource::Ordinary,
            })
            .unwrap()
            .0;
        setup_owned(&mut game, CardId::Bricklayer);
        game.state.players[0].inventory = goods(&[(Good::Grain, 1), (Good::Food, 1)]);
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |g| {
            g.state.round == 2 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
        });
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "build_rooms_or_stables".into(),
            },
        );
        let choice = |g: &Game| {
            g.legal_actions().into_iter().find(|action| matches!(action,
            Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, room_costs, .. }
            if rooms.len() == 1 && stables.is_empty() && room_costs == &[cards::RoomCostChoice::Card { card }]))
        };
        run_until(&mut game, |g| choice(g).is_some());
        let build = choice(&game).unwrap();
        apply(&mut game, build);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
        assert_eq!(game.state.players[0].farm.room_count(), 3);
        assert!(game.state.players[0].inventory.is_empty());
    }

    #[test]
    fn fr_threshing_machine_plow_uses_exact_interior_geometry_once() {
        let card = CardId::ThreshingMachinePlow;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 1)]);
        setup_owned(&mut game, card);
        let center = [1, 2, 3].map(|x| CellId::new(x, 1).unwrap());
        let plan = FarmPlan::Plow {
            source: crate::PlowSource::Card { card },
            cells: center.to_vec(),
        };
        assert_eq!(
            game.upgraded_plow_plans(0, "plow_field"),
            std::slice::from_ref(&plan)
        );
        assert!(game.upgraded_plow_plans(0, "plow_and_sow").is_empty());
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "plow_field".into(),
            },
        );
        let choice = Command::ChooseFarm {
            player: 0,
            plan,
            room_costs: vec![],
            renovation_cost: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            construction_payment: None,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&choice));
        apply(&mut game, choice);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert!(
            center
                .into_iter()
                .all(|cell| game.state.players[0].farm.fields().contains(&cell))
        );
        assert!(game.upgraded_plow_plans(0, "plow_field").is_empty());
    }

    #[test]
    fn fr_march_returns_two_different_animals_and_plows_exactly_two_fields() {
        let mut game = fixture();
        let card = CardId::March;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Sheep, 1), (Good::Boar, 1)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        let grant = |g: &Game| {
            g.legal_actions().into_iter().find(|action| matches!(action,
            Command::ChooseEffectOption { option: EffectOption::GrantAction { action: cards::GrantedAction::PlowExactly { fields: 2, cost } }, .. }
            if cost == &goods(&[(Good::Sheep, 1), (Good::Boar, 1)])
        ))
        };
        run_until(&mut game, |g| grant(g).is_some());
        let choose = grant(&game).unwrap();
        apply(&mut game, choose);
        let fields = |g: &Game| {
            g.legal_actions()
                .into_iter()
                .filter(|action| {
                    matches!(
                        action,
                        Command::ChooseFarm {
                            plan: FarmPlan::Plow { .. },
                            ..
                        }
                    )
                })
                .collect::<Vec<_>>()
        };
        run_until(&mut game, |g| !fields(g).is_empty());
        let plans = fields(&game);
        assert!(plans.iter().all(|action| matches!(action, Command::ChooseFarm { plan: FarmPlan::Plow { cells, .. }, .. } if cells.len() == 2)));
        apply(&mut game, plans.into_iter().next().unwrap());
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert!(game.state.players[0].inventory.is_empty());
        assert_eq!(game.state.players[0].farm.fields().len(), 2);
    }

    #[test]
    fn fr_watering_can_feeds_plantings_then_passes_left() {
        use crate::farm::Crop;
        let mut game = fixture();
        let card = CardId::WateringCan;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
        let cells = [2, 3, 4].map(|x| CellId::new(x, 0).unwrap());
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                cells: cells.to_vec(),
                source: crate::PlowSource::Ordinary,
            })
            .unwrap()
            .0
            .plan(FarmPlan::Sow {
                plantings: [
                    Planting {
                        site: cells[0].into(),
                        crop: Crop::Grain,
                    },
                    Planting {
                        site: cells[1].into(),
                        crop: Crop::Vegetable,
                    },
                ]
                .to_vec(),
            })
            .unwrap()
            .0;
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        let farm = &game.state.players[0].farm;
        assert_eq!(farm.field_stacks(cells[0])[0].count, 4);
        assert_eq!(farm.field_stacks(cells[1])[0].count, 3);
        assert!(farm.field_stacks(cells[2]).is_empty());
        assert!(game.state.players[0].inventory.is_empty());
        assert!(game.state.card_table.hand(1).unwrap().contains(&card));
        assert!(!game.state.card_table.owned(0).unwrap().contains(&card));
    }

    #[test]
    fn fr_sofa_scores_its_final_physical_room_threshold_once() {
        let mut game = fixture();
        let card = CardId::Sofa;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Reed, 1)]);
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        assert_eq!(game.calculate_outcome().scores[0].cards, 4);
        for (x, expected) in [(2, 2), (3, 0)] {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Build {
                    rooms: vec![CellId::new(x, 0).unwrap()],
                    stables: vec![],
                })
                .unwrap()
                .0;
            assert_eq!(game.calculate_outcome().scores[0].cards, expected);
        }
    }

    #[test]
    fn fr_lighthouse_requires_exactly_two_stone_rooms_and_remains_after_extension() {
        let mut game = fixture();
        let card = CardId::Lighthouse;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Stone, 2), (Good::Wood, 1)]);
        assert!(
            game.card_choices_for_card_at(0, "starting_player", card)
                .is_empty()
        );
        for _ in 0..2 {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial,
                })
                .unwrap()
                .0;
        }
        let extension = game.state.players[0]
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![CellId::new(2, 0).unwrap()],
                stables: vec![],
            })
            .unwrap()
            .0;
        let mut larger = game.clone();
        larger.state.players[0].farm = extension.clone();
        assert!(
            larger
                .card_choices_for_card_at(0, "starting_player", card)
                .is_empty()
        );
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        assert_eq!(game.family_room_capacity_in_home(0), 3);
        game.state.players[0].farm = extension;
        assert_eq!(game.family_room_capacity_in_home(0), 4);
    }

    #[test]
    fn fr_kids_corner_accepts_mixed_livestock_and_preserves_explicit_house_limits() {
        use crate::farm::AnimalPen;
        let mut game = fixture();
        let card = CardId::KidsCorner;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Reed, 1)]);
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        assert!(game.state.players[0].inventory.is_empty());
        let farm = &game.state.players[0].farm;
        let house = |owned: &[CardId]| {
            cards::animal_capacities(farm, owned)
                .unwrap()
                .into_iter()
                .find(|capacity| capacity.pen == AnimalPen::House {})
                .unwrap()
        };
        assert!(house(&[card]).fits([1, 1, 0]));
        assert!(!house(&[card]).fits([1, 1, 1]));
        assert!(house(&[CardId::AnimalTamer, card]).fits([1, 1, 1]));
        assert!(!house(&[card, CardId::HouseGoat]).fits([1, 0, 0]));
        assert!(house(&[CardId::Sheepdog, card]).fits([2, 0, 0]));
        assert!(!house(&[CardId::Sheepdog, card]).fits([1, 1, 0]));
    }

    #[test]
    fn fr_heatwave_builds_or_exchanges_only_a_real_cooking_major_then_passes_left() {
        for old_fireplace in [false, true] {
            let mut game = fixture();
            let card = CardId::Heatwave;
            game.state.card_table =
                CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Renovate {
                    route: farm::RenovationRoute::NextMaterial,
                })
                .unwrap()
                .0;
            if old_fireplace {
                setup_owned(&mut game, CardId::Fireplace2);
            }
            game.state.players[0].inventory = goods(&[(Good::Stone, 1)]);
            let purchase = if old_fireplace {
                CardId::CookingHearth4
            } else {
                CardId::Fireplace2
            };
            let cost = if old_fireplace {
                CostChoice::ReturnImprovement {
                    card: CardId::Fireplace2,
                }
            } else {
                CostChoice::Resources
            };
            assert!(
                !game
                    .card_choices_for_card_at(0, "major_or_minor", purchase)
                    .iter()
                    .any(|command| matches!(
                        command,
                        Command::ChooseCard {
                            cost: CostChoice::Resources,
                            ..
                        }
                    ))
            );
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: "starting_player".into(),
                },
            );
            let play = Command::ChooseCard {
                player: 0,
                card,
                cost: CostChoice::Resources,
            };
            run_until(&mut game, |g| g.legal_actions().contains(&play));
            apply(&mut game, play);
            let build = Command::ChooseCard {
                player: 0,
                card: purchase,
                cost,
            };
            run_until(&mut game, |g| g.legal_actions().contains(&build));
            apply(&mut game, build);
            run_until(&mut game, |g| {
                g.state.pending.is_none() && g.state.lifecycle.is_empty()
            });
            assert!(game.state.players[0].inventory.is_empty());
            assert!(game.state.card_table.owned(0).unwrap().contains(&purchase));
            assert!(game.state.card_table.hand(1).unwrap().contains(&card));
            if old_fireplace {
                assert!(
                    game.state
                        .card_table
                        .major_supply()
                        .contains(&CardId::Fireplace2)
                );
            }
        }
    }

    #[test]
    fn fr_homework_grants_two_optional_occupations_while_preserving_a_printed_fee() {
        let mut game = fixture();
        let card = CardId::Homework;
        let jobs = [CardId::Tutor, CardId::Chief];
        game.state.card_table = CardTable::new([
            jobs.into_iter().chain([card]).collect(),
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Reed, 2), (Good::Food, 4)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        for job in jobs {
            let choice = Command::ChooseCard {
                player: 0,
                card: job,
                cost: CostChoice::Resources,
            };
            run_until(&mut game, |g| g.legal_actions().contains(&choice));
            assert!(
                game.legal_actions()
                    .contains(&Command::FinishAction { player: 0 })
            );
            apply(&mut game, choice);
        }
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert!(game.state.players[0].inventory.is_empty());
        assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
    }

    #[test]
    fn fr_evening_prayer_finishes_each_paid_occupation_before_the_next_offer() {
        let card = CardId::EveningPrayer;
        let jobs = [CardId::Tutor, CardId::Woodcutter];
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            jobs.into_iter().chain([card]).collect(),
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                cells: vec![CellId::new(0, 1).unwrap(), CellId::new(1, 1).unwrap()],
                source: crate::PlowSource::Ordinary,
            })
            .unwrap()
            .0;
        game.state.players[0].inventory = goods(&[(Good::Food, 4)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        let food = game.state.players[0].inventory[&Good::Food];
        apply(&mut game, play);
        for job in jobs {
            let choice = Command::ChooseCard {
                player: 0,
                card: job,
                cost: CostChoice::Resources,
            };
            run_until(&mut game, |g| g.legal_actions().contains(&choice));
            assert!(
                !game
                    .legal_actions()
                    .contains(&Command::FinishAction { player: 0 })
            );
            apply(&mut game, choice);
        }
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].inventory[&Good::Food], food - 2);
        assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
        assert_eq!(game.state.current_player, Some(1));
    }

    #[test]
    fn fr_encircling_wall_optionally_fences_exactly_one_cell_without_wood() {
        let card = CardId::EncirclingWall;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Stone, 4)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        let is_fence = |cmd: &Command| matches!(cmd, Command::ChooseFarm { plan: FarmPlan::Fence { edges }, .. } if edges.len() == 4);
        run_until(&mut game, |g| g.legal_actions().iter().any(is_fence));
        assert!(
            game.legal_actions()
                .contains(&Command::FinishAction { player: 0 })
        );
        let fence = game.legal_actions().into_iter().find(is_fence).unwrap();
        apply(&mut game, fence);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].farm.pastures().len(), 1);
        assert_eq!(game.state.players[0].farm.pastures()[0].cells.len(), 1);
        assert_eq!(game.state.players[0].inventory.get(&Good::Stone), None);
        assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
        assert_eq!(game.calculate_outcome().scores[0].cards, 2);
    }

    #[test]
    fn fr_chocolade_food_pays_only_occupation_charges() {
        let card = CardId::Chocolade;
        let occupation = CardId::Woodcutter;
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            vec![card, occupation, CardId::Tutor],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory.insert(Good::Clay, 2);
        direct_play(&mut game, 0, CardId::Fireplace2, CostChoice::Resources);
        direct_play(&mut game, 0, CardId::Tutor, CostChoice::Resources);
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        let source = game.state.card_table.rule_source(0, card).unwrap();
        assert_eq!(
            game.stored_materials(source),
            Some(&goods(&[(Good::Food, 4)]))
        );
        game.state.players[0].inventory.remove(&Good::Food);
        game.state.current_player = Some(0);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "occupation".into(),
            },
        );
        let choose = Command::ChooseCard {
            player: 0,
            card: occupation,
            cost: CostChoice::OccupationCardFood {
                budget: cards::CardFoodBudget {
                    source,
                    maximum: std::num::NonZeroU32::MIN,
                },
                base: Box::new(CostChoice::Resources),
            },
        };
        run_until(&mut game, |g| g.legal_actions().contains(&choose));
        apply(&mut game, choose);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(
            game.stored_materials(source),
            Some(&goods(&[(Good::Food, 3)]))
        );
        assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&occupation)
        );
    }

    #[test]
    fn fr_chameleon_exchanges_sheep_and_houses_at_most_one_boar_with_sheep() {
        use crate::farm::{Animal, AnimalPen, AnimalPlacement};
        let card = CardId::Chameleon;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        let left = CellId::new(3, 1).unwrap();
        let right = CellId::new(4, 1).unwrap();
        let mut edges = BTreeSet::new();
        for edge in [left.edges(), right.edges()].into_iter().flatten() {
            if !edges.insert(edge) {
                edges.remove(&edge);
            }
        }
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Fence {
                edges: edges.into_iter().collect(),
            })
            .unwrap()
            .0;
        game.state.players[0].inventory = goods(&[(Good::Sheep, 4)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |g| g.housing_observation().is_some());
        let capacities = cards::animal_capacities(&game.state.players[0].farm, &[card]).unwrap();
        let pen = AnimalPen::Pasture { anchor: left };
        let pasture = capacities
            .iter()
            .find(|capacity| capacity.pen == pen)
            .unwrap();
        assert!(pasture.fits([3, 1, 0]));
        assert!(pasture.fits([0, 4, 0]));
        assert!(!pasture.fits([1, 2, 0]));
        assert!(!pasture.fits([2, 0, 1]));
        assert!(!pasture.fits([4, 1, 0]));
        let fit = crate::livestock::recommend_housing(
            std::slice::from_ref(pasture),
            &goods(&[(Good::Sheep, 3), (Good::Boar, 2)]),
        )
        .unwrap();
        assert_eq!(fit.released.get(&Good::Boar), Some(&1));
        apply(
            &mut game,
            Command::ChooseHousing {
                player: 0,
                plan: crate::livestock::HousingPlan {
                    placements: vec![
                        AnimalPlacement {
                            pen,
                            animal: Animal::Sheep,
                            count: 3,
                        },
                        AnimalPlacement {
                            pen,
                            animal: Animal::Boar,
                            count: 1,
                        },
                    ],
                    released: Inventory::new(),
                },
            },
        );
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&3));
        assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&1));
    }

    #[test]
    fn fr_camembert_funds_three_distinct_spaces_including_an_occupied_one() {
        let card = CardId::Camembert;
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            vec![card, CardId::Tutor, CardId::Woodcutter],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for occupation in [CardId::Tutor, CardId::Woodcutter] {
            direct_play(&mut game, 0, occupation, CostChoice::Resources);
        }
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |g| {
            g.immediate_card_choice_observation().is_some()
        });
        let place_token = |space: &str| Command::ChooseImmediateCardEffect {
            player: 0,
            source_card: card,
            option: ImmediateCardOption::DistributeVisitorFood {
                space: space.into(),
            },
        };
        assert!(!game.space_occupants("starting_player").is_empty());
        apply(&mut game, place_token("starting_player"));
        assert!(
            !game
                .legal_actions()
                .contains(&place_token("starting_player"))
        );
        apply(&mut game, place_token("fishing"));
        apply(&mut game, place_token("day_laborer"));
        assert!(game.immediate_card_choice_observation().is_none());
        assert_eq!(game.state.next_visitor_food.len(), 3);
        run_until(&mut game, |g| g.state.pending.is_none());
        let food = game.state.players[1]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        apply(
            &mut game,
            Command::Place {
                player: 1,
                worker: 0,
                space: "day_laborer".into(),
            },
        );
        run_until(&mut game, |g| g.state.pending.is_none());
        assert_eq!(game.state.players[1].inventory[&Good::Food], food + 3);
        assert!(!game.state.next_visitor_food.contains_key("day_laborer"));
        assert_eq!(game.state.next_visitor_food["starting_player"], 1);
    }

    #[test]
    fn fr_barber_shop_scores_each_remaining_harvest_when_built() {
        let card = CardId::BarberShop;
        let mut game = fixture();
        game.state.round = 7;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 3), (Good::Reed, 1)]);
        acquire_at(&mut game, "starting_player", card, CostChoice::Resources);
        assert_eq!(game.calculate_outcome().scores[0].cards, 5);
        assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
        assert!(!game.state.players[0].inventory.contains_key(&Good::Reed));
    }

    #[test]
    fn fr_badger_moves_on_reveal_and_feeds_the_foreign_visitor() {
        let card = CardId::Badger;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory.insert(Good::Clay, 1);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |g| {
            g.immediate_card_choice_observation().is_some()
        });
        apply(
            &mut game,
            Command::ChooseImmediateCardEffect {
                player: 0,
                source_card: card,
                option: ImmediateCardOption::MarkActionSpace {
                    space: "forest".into(),
                },
            },
        );
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |g| g.timing_observation().is_some());
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "round-start-phase");
        let choice = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap();
        assert_eq!(choice.execution, crate::abilities::Execution::Mandatory);
        let move_to = |space: &str| Command::ChooseEffectOption {
            player: 0,
            key: choice.key,
            option: crate::rule_actions::EffectOption::ActionSpace {
                space: space.into(),
            },
        };
        assert!(!game.legal_actions().contains(&move_to("fishing")));
        assert!(game.legal_actions().contains(&move_to("clay_pit")));
        apply(&mut game, move_to("clay_pit"));
        run_until(&mut game, |g| g.state.lifecycle.is_empty());
        game.state.current_player = Some(1);
        let before = game.state.players[1]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        apply(
            &mut game,
            Command::Place {
                player: 1,
                worker: 0,
                space: "clay_pit".into(),
            },
        );
        run_until(&mut game, |g| g.state.pending.is_none());
        assert_eq!(game.state.players[1].inventory[&Good::Food], before + 1);
    }

    #[test]
    fn fr_abandoned_willow_returns_only_a_legal_empty_field_and_passes_after_receipt() {
        let card = CardId::AbandonedWillow;
        let mut game = fixture();
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        let cells = [
            CellId::new(0, 1).unwrap(),
            CellId::new(1, 1).unwrap(),
            CellId::new(2, 1).unwrap(),
        ];
        let farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                cells: cells.to_vec(),
                source: crate::PlowSource::Ordinary,
            })
            .unwrap()
            .0;
        game.state.players[0].farm = farm
            .plan(FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cells[0].into(),
                    crop: Crop::Grain,
                }],
            })
            .unwrap()
            .0;
        let wood = game.state.players[0]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |g| {
            g.immediate_card_choice_observation().is_some()
        });
        let decision = |cell| Command::ChooseImmediateCardEffect {
            player: 0,
            source_card: card,
            option: ImmediateCardOption::ReturnEmptyField { cell },
        };
        assert!(!game.legal_actions().contains(&decision(cells[0])));
        assert!(!game.legal_actions().contains(&decision(cells[1])));
        apply(&mut game, decision(cells[2]));
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert!(
            game.state.players[0]
                .farm
                .unused_cells()
                .contains(&cells[2])
        );
        assert_eq!(game.state.players[0].inventory[&Good::Wood], wood + 4);
        assert!(game.state.card_table.hand(1).unwrap().contains(&card));
    }

    #[test]
    fn epsilon_pig_wallow_can_fence_the_returned_field_and_triggers_fence_building() {
        let card = CardId::PigWallow;
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            vec![card, CardId::HedgeMaster, CardId::Ditch],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        direct_play(&mut game, 0, CardId::HedgeMaster, CostChoice::Resources);
        assert!(
            game.card_choices_for_card_at(0, "starting_player", card)
                .is_empty()
        );
        let field = c(2, 1);
        let neighbor = c(3, 1);
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![field, neighbor],
            })
            .unwrap()
            .0;
        game.state.players[0].workers.push(None);
        let conditions = game.card_play_conditions_for(0, CardId::Ditch, None);
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                CardId::Ditch,
                &goods(&[(Good::Food, 2)]),
                CostChoice::Resources,
                conditions,
                game.state.round,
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
        let ditch = game.state.card_table.rule_source(0, CardId::Ditch).unwrap();
        game.state.players[0]
            .card_crops
            .sow(
                ditch,
                field.edges()[1].into(),
                crate::farm::Crop::Vegetable,
                0,
            )
            .unwrap();
        game.state.players[0].inventory.remove(&Good::Wood);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        let give = Command::ChooseImmediateCardEffect {
            player: 0,
            source_card: card,
            option: ImmediateCardOption::ReturnEmptyField { cell: field },
        };
        run_until(&mut game, |g| g.legal_actions().contains(&give));
        apply(&mut game, give);
        let fence = |cmd: &Command| matches!(cmd,Command::ChooseFarm{plan:FarmPlan::Fence{edges},..} if edges.len()==4 && field.edges().iter().all(|e|edges.contains(e)));
        run_until(&mut game, |g| g.legal_actions().iter().any(fence));
        let build = game.legal_actions().into_iter().find(fence).unwrap();
        apply(&mut game, build);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].farm.fields(), vec![neighbor]);
        assert_eq!(game.state.players[0].card_crops.vegetable_count(), 0);
        assert!(game.state.players[0].farm.is_pasture_cell(field));
        assert!(game.state.card_table.hand(1).unwrap().contains(&card));
        assert!(game.state.lifecycle_trace.iter().any(|e|matches!(&e.result,Some(LifecycleResult::AbilityPoints{source,bonus_points:1}) if source.card()==CardId::HedgeMaster)));
    }

    #[test]
    fn epsilon_fruitcake_reduces_each_family_members_next_harvest_meal_once() {
        let mut game = fixture();
        let cake = CardId::Fruitcake;
        game.state.card_table = CardTable::new([
            vec![cake, CardId::Tutor, CardId::Woodcutter],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [CardId::Tutor, CardId::Woodcutter] {
            direct_play(&mut game, 0, card, CostChoice::Resources);
        }
        game.state.players[0].inventory.insert(Good::Grain, 1);
        acquire_at(&mut game, "starting_player", cake, CostChoice::Resources);
        game.state.players[0].workers.push(None);
        game.state.players[0].newborns.insert(2);
        enter_harvest(&mut game, 4);
        let meals = |g: &Game| {
            g.individual_feeding_requirements(0)
                .into_iter()
                .map(|m| m.food)
                .collect::<Vec<_>>()
        };
        assert_eq!(meals(&game), [1, 1, 0]);
        apply(&mut game, Command::Feed { player: 0, food: 0 });
        run_until(&mut game, |g| g.state.players[0].newborns.is_empty());
        enter_harvest(&mut game, 7);
        assert_eq!(meals(&game), [2, 2, 2]);
    }

    #[test]
    fn epsilon_clockwork_man_counts_for_tutor_without_triggering_patron() {
        let mut game = fixture();
        let man = CardId::ClockworkMan;
        game.state.card_table = CardTable::new([
            vec![man, CardId::Tutor, CardId::Patron],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [CardId::Tutor, CardId::Patron] {
            direct_play(&mut game, 0, card, CostChoice::Resources);
        }
        assert!(
            game.card_choices_for_card_at(0, "occupation", man)
                .is_empty()
        );
        let before = game.calculate_outcome().scores[0].cards;
        let food = game.state.players[0].inventory.get(&Good::Food).copied();
        acquire_at(&mut game, "starting_player", man, CostChoice::Resources);
        assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 3);
        assert_eq!(game.calculate_outcome().scores[0].cards, before + 2);
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Food).copied(),
            food
        );
    }

    #[test]
    fn fr_dove_hunter_uses_one_animal_per_feeding_and_supplies_pelts() {
        use crate::rule_actions::{EffectOption, TimingChoice};

        let mut game = fixture();
        let card = CardId::DoveHunter;
        let pelts = CardId::Pelts;
        let sources = [card, CardId::Woodcutter, CardId::ClayMixer, pelts];
        game.state.card_table =
            CardTable::new([sources.to_vec(), vec![], vec![], vec![], vec![]]).unwrap();
        for source in sources {
            direct_play(&mut game, 0, source, CostChoice::Resources);
        }
        game.state.players[0].inventory = goods(&[(Good::Sheep, 1), (Good::Cattle, 1)]);
        let cook = |recipe_index| Command::ConvertCard {
            player: 0,
            card,
            recipe_index,
            units: 1,
        };
        assert!(!game.legal_actions().contains(&cook(0)));
        enter_harvest(&mut game, 4);
        assert!(game.legal_actions().contains(&cook(0)));
        assert!(game.legal_actions().contains(&cook(1)));
        let pelt_receipt = |game: &Game| -> Option<TimingChoice> {
            game.timing_observation()?
                .choices
                .into_iter()
                .find(|choice| choice.source_card == pelts)
        };

        apply(&mut game, cook(1));
        run_until(&mut game, |game| pelt_receipt(game).is_some());
        let key = pelt_receipt(&game).unwrap().key;
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Sheep, 1), (Good::Food, 6)])
        );
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key,
                option: EffectOption::StoreConversionGoods { amount: 1 },
            },
        );
        run_until(&mut game, |game| game.feeding_observation().is_some());
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Sheep, 1), (Good::Food, 5)])
        );
        assert!(!game.legal_actions().contains(&cook(0)));
    }

    #[test]
    fn epsilon_brazier_uses_one_food_conversion_across_all_ingredients_per_feeding() {
        let mut game = fixture();
        let card = CardId::Brazier;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        direct_play(&mut game, 0, card, CostChoice::Resources);
        game.state.players[0].inventory.insert(Good::Boar, 1);
        let cook = |recipe_index| Command::ConvertCard {
            player: 0,
            card,
            recipe_index,
            units: 1,
        };
        assert!(!game.legal_actions().contains(&cook(0)));
        enter_harvest(&mut game, 4);
        run_until(&mut game, |g| g.legal_actions().contains(&cook(0)));
        assert!(game.legal_actions().contains(&cook(2)));
        let before = game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        apply(&mut game, cook(0));
        run_until(&mut game, |g| g.feeding_observation().is_some());
        assert_eq!(game.state.players[0].inventory[&Good::Food], before + 3);
        assert!(!game.legal_actions().contains(&cook(2)));
    }

    #[test]
    fn gamma_back_door_uses_a_second_person_on_the_revealed_occupied_growth_space() {
        let mut game = fixture();
        let door = CardId::BackDoor;
        let extra = CardId::CornSheaf;
        game.state.card_table =
            CardTable::new([vec![door, extra], vec![], vec![], vec![], vec![]]).unwrap();
        let target = "family_growth_then_minor";
        let actor = &mut game.state.players[0];
        actor.farm = actor
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![CellId::new(2, 0).unwrap()],
                stables: vec![],
            })
            .unwrap()
            .0;
        assert!(
            game.card_choices_for_card_at(0, "starting_player", door)
                .is_empty()
        );
        game.state.round = game.scheduled_space_round(target).unwrap();
        for space in &game.round_order[..usize::from(game.state.round)] {
            if !game.state.spaces.iter().any(|s| s.id == *space) {
                game.state.spaces.push(round_space(space));
            }
        }
        game.state.players[1].workers[0] = Some(target.into());
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card: door,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        let mut no_worker = game.clone();
        no_worker.state.players[0].workers[1] = Some("forest".into());
        assert!(!no_worker.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |g| {
            g.immediate_card_choice_observation().is_some()
        });
        let option = ImmediateCardOption::BackDoorFamily {
            worker: WorkerRef::Family { index: 1 },
        };
        assert_eq!(
            game.immediate_card_choice_observation()
                .unwrap()
                .options
                .as_slice(),
            std::slice::from_ref(&option)
        );
        apply(
            &mut game,
            Command::ChooseImmediateCardEffect {
                player: 0,
                source_card: door,
                option,
            },
        );
        let minor = Command::ChooseCard {
            player: 0,
            card: extra,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&minor));
        assert_eq!(game.state.players[0].workers.len(), 3);
        assert_eq!(game.state.players[0].workers[1].as_deref(), Some(target));
        assert_eq!(game.state.players[1].workers[0].as_deref(), Some(target));
        apply(&mut game, minor);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.current_player, Some(1));
        assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
        assert!(
            [door, extra]
                .iter()
                .all(|c| game.state.card_table.hand(1).unwrap().contains(c))
        );
    }

    #[test]
    fn gamma_wild_breeding_takes_one_added_animal_only_if_it_can_be_housed() {
        use crate::farm::Animal;
        let mut game = fixture();
        let card = CardId::WildBreeding;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.round = 11;
        for space in &game.round_order[..11] {
            if !game.state.spaces.iter().any(|s| s.id == *space) {
                game.state.spaces.push(round_space(space));
            }
        }
        for (space, good, count) in [
            ("sheep", Good::Sheep, 2),
            ("wild_boar", Good::Boar, 3),
            ("cattle", Good::Cattle, 1),
        ] {
            game.state
                .spaces
                .iter_mut()
                .find(|s| s.id == space)
                .unwrap()
                .accumulation
                .insert(good, count);
        }
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        let count = |g: &Game, space: &str, good| {
            g.state
                .spaces
                .iter()
                .find(|s| s.id == space)
                .unwrap()
                .accumulation[&good]
        };
        let mut full = game.clone();
        full.state.players[0].inventory.insert(Good::Cattle, 1);
        full.state.players[0].housing = crate::livestock::recommend_housing(
            &full.effective_animal_capacities(0),
            &full.state.players[0].inventory,
        )
        .unwrap()
        .placements;
        apply(&mut full, play.clone());
        run_until(&mut full, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert!(!full.state.lifecycle_trace.iter().any(|e| matches!(e.result,Some(LifecycleResult::ImmediateCardChoice{source_card,..}) if source_card==card)));
        assert_eq!(count(&full, "sheep", Good::Sheep), 3);
        assert_eq!(count(&full, "wild_boar", Good::Boar), 4);
        apply(&mut game, play);
        run_until(&mut game, |g| {
            g.immediate_card_choice_observation().is_some()
        });
        let option = ImmediateCardOption::TakeWildAnimal {
            space: "wild_boar".into(),
            animal: Animal::Boar,
        };
        let options = game.immediate_card_choice_observation().unwrap().options;
        assert_eq!(options.len(), 3);
        assert!(options.contains(&ImmediateCardOption::LeaveWildAnimals));
        apply(
            &mut game,
            Command::ChooseImmediateCardEffect {
                player: 0,
                source_card: card,
                option,
            },
        );
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(count(&game, "sheep", Good::Sheep), 3);
        assert_eq!(count(&game, "wild_boar", Good::Boar), 3);
        assert_eq!(count(&game, "cattle", Good::Cattle), 1);
        assert_eq!(game.state.players[0].inventory[&Good::Boar], 1);
        assert!(game.state.card_table.hand(1).unwrap().contains(&card));
        assert!(game.state.lifecycle_trace.iter().any(|e| matches!(&e.result,Some(LifecycleResult::ImmediateCardReceipt{card:source, from: GoodsSource::ActionSpace{space}, ..}) if *source==card && space=="wild_boar")));
    }

    #[test]
    fn gamma_raspberries_pay_only_for_marked_cells_as_they_are_used() {
        let mut game = fixture();
        let berries = CardId::Raspberries;
        game.state.card_table = CardTable::new([
            vec![berries, CardId::Woodcutter, CardId::Bricklayer],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [CardId::Woodcutter, CardId::Bricklayer] {
            direct_play(&mut game, 0, card, CostChoice::Resources);
        }
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card: berries,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |g| {
            g.immediate_card_choice_observation().is_some()
        });
        let used = CellId::new(2, 0).unwrap();
        let spare = CellId::new(3, 0).unwrap();
        let choose = |cells| Command::ChooseImmediateCardEffect {
            player: 0,
            source_card: berries,
            option: ImmediateCardOption::RaspberrySites { cells },
        };
        assert!(game.legal_actions().contains(&choose(vec![])));
        apply(&mut game, choose(vec![used, spare]));
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        let before = game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        assert!(game.state.players[0].farm.empty_cells().contains(&used));
        game.state.current_player = Some(0);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "plow_field".into(),
            },
        );
        let target = |cmd: &Command| matches!(cmd, Command::ChooseFarm {plan:FarmPlan::Plow {cells,..},..} if cells.as_slice()==[used]);
        run_until(&mut game, |g| g.legal_actions().iter().any(target));
        let plow = game.legal_actions().into_iter().find(target).unwrap();
        let transition = game.apply("berry-field", plow.clone()).unwrap();
        assert_eq!(game.apply("berry-field", plow).unwrap(), transition);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        let actor = &game.state.players[0];
        assert_eq!(actor.inventory.get(&Good::Food), Some(&(before + 1)));
        assert_eq!(actor.raspberries.as_ref().unwrap().cells, [spare]);
    }

    #[test]
    fn gamma_gold_medal_rewards_a_tie_on_points_even_with_different_animal_counts() {
        let mut game = fixture();
        let medal = CardId::GoldMedal;
        game.state.card_table =
            CardTable::new([vec![medal], vec![], vec![], vec![], vec![]]).unwrap();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card: medal,
            cost: CostChoice::Resources,
        };
        run_until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        run_until(&mut game, |g| {
            g.immediate_card_choice_observation().is_some()
        });
        assert_eq!(
            game.immediate_card_choice_observation()
                .unwrap()
                .options
                .len(),
            8
        );
        apply(
            &mut game,
            Command::ChooseImmediateCardEffect {
                player: 0,
                source_card: medal,
                option: ImmediateCardOption::MedalCategory {
                    category: MedalCategory::Boar,
                },
            },
        );
        game.state.players[1].inventory.insert(Good::Boar, 1);
        game.state.players[2].inventory.insert(Good::Boar, 2);
        let bonuses = |g: &Game| {
            g.calculate_outcome()
                .scores
                .iter()
                .map(|p| p.cards)
                .collect::<Vec<_>>()
        };
        assert_eq!(bonuses(&game), vec![0, 2, 2, 0, 0]);
        game.state.players[3].inventory.insert(Good::Boar, 3);
        assert_eq!(bonuses(&game), vec![0, 0, 0, 2, 0]);
    }

    #[test]
    fn gamma_honeymoon_allows_any_family_member_to_act_until_two_are_left_at_home() {
        let mut game = fixture();
        let card = CardId::Honeymoon;
        game.state.players[0].inventory.insert(Good::Food, 2);
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        direct_play(&mut game, 0, card, CostChoice::Resources);
        game.state.players[0].workers.push(None);
        game.state.round = 14;
        let can_place = |g: &Game, index| {
            g.person_availability(0, WorkerRef::Family { index })
                .unwrap()
                .is_available()
        };
        assert!((0..3).all(|index| can_place(&game, index)));
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 2,
                space: "forest".into(),
            },
        );
        run_until(&mut game, |g| g.state.pending.is_none());
        assert!(game.state.players[0].workers[2].is_some());
        assert!(!can_place(&game, 0) && !can_place(&game, 1));
        assert!(
            game.state.players[0].workers[..2]
                .iter()
                .all(Option::is_none)
        );
        assert_eq!(game.calculate_outcome().scores[0].cards, 5);
    }

    #[test]
    fn nl_distant_princess_rewards_the_last_actual_fifth_admission() {
        let mut game = fixture();
        let princess = CardId::DistantPrincess;
        game.state.card_table =
            CardTable::new([vec![princess], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.round = 6;
        let wood = game.state.players[0].inventory[&Good::Wood];
        acquire_at(&mut game, "occupation", princess, CostChoice::Resources);
        assert_eq!(game.state.players[0].inventory[&Good::Wood], wood + 3);
        assert_eq!(game.calculate_outcome().scores[0].cards, 0);

        game.state.round = 13;
        let space = "family_growth_without_room";
        crate::set_current_round_space_for_test(&mut game, space);
        game.state.players[1].workers.resize(4, None);
        apply(
            &mut game,
            Command::Place {
                player: 1,
                worker: 0,
                space: space.into(),
            },
        );
        run_until(&mut game, |game| game.state.pending.is_none());
        assert_eq!(game.state.players[1].workers.len(), 5);
        assert_eq!(game.calculate_outcome().scores[1].cards, 2);

        game.state.players[2].workers.resize(5, None);
        let operation = game.operation("family-growth", None).unwrap();
        game.state.lifecycle_trace.push(LifecycleEvent {
            action_cause: None,
            operation,
            boundary: None,
            round: 13,
            actor: Some(2),
            subject: None,
            result: Some(LifecycleResult::FamilyGrowth {
                fact: crate::rounds::FamilyGrowthFact {
                    before_count: 4,
                    after_count: 5,
                    newborn_workers: vec![],
                    reed_hut_admission: None,
                    origin: crate::rounds::FamilyGrowthOrigin::CardEffect {
                        source: CardId::Lover,
                    },
                    requires_room: true,
                },
                prior_work_trace_len: game.state.trace.len(),
            }),
        });
        let scores = game.calculate_outcome().scores;
        assert_eq!(
            (scores[0].cards, scores[1].cards, scores[2].cards),
            (0, 0, 2)
        );
    }

    #[test]
    fn nl_freedom_fighter_requires_two_food_and_expires_at_the_next_full_harvest() {
        let mut game = fixture();
        let card = CardId::FreedomFighter;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
        assert!(
            game.card_choices_for_card_at(0, "occupation", card)
                .is_empty()
        );
        game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
        acquire_at(&mut game, "occupation", card, CostChoice::Resources);
        assert!(game.state.players[0].inventory.is_empty());
        game.state.players[1].workers[0] = Some("day_laborer".into());
        let worker = WorkerRef::Family { index: 1 };
        assert!(game.placement_permission(0, worker, "occupation").is_err());
        let source = game.state.card_table.rule_source(0, card).unwrap();
        assert_eq!(
            game.placement_permission(0, worker, "day_laborer").unwrap(),
            Some(crate::stored_goods::PlacementPermission::SourceAccess(
                source
            ))
        );
        let mut active = game.clone();
        active.state.current_player = Some(0);
        apply(
            &mut active,
            Command::Place {
                player: 0,
                worker: 1,
                space: "day_laborer".into(),
            },
        );
        run_until(&mut active, |game| game.state.pending.is_none());
        assert_eq!(
            active.state.players[0].workers[1].as_deref(),
            Some("day_laborer")
        );

        enter_harvest(&mut game, 4);
        game.state.players[1].workers[0] = Some("day_laborer".into());
        assert!(game.placement_permission(0, worker, "day_laborer").is_err());
    }

    #[test]
    fn nl_kitchen_maid_schedules_food_first_after_the_owners_hearth() {
        let mut game = fixture();
        let maid = CardId::KitchenMaid;
        let hearth = CardId::CookingHearth4;
        game.state.round = 8;
        game.state.card_table =
            CardTable::new([vec![maid], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[1].inventory = goods(&[(Good::Clay, 5)]);
        direct_play(&mut game, 1, CardId::CookingHearth5, CostChoice::Resources);
        let collect = |game: &Game| {
            game.state
                .card_table
                .reservations()
                .map(|reservation| (reservation.round, reservation.goods.clone()))
                .collect::<Vec<_>>()
        };
        let expected = vec![
            (10, goods(&[(Good::Food, 1)])),
            (12, goods(&[(Good::Grain, 1)])),
            (14, goods(&[(Good::Food, 1)])),
        ];

        let mut foreign = game.clone();
        acquire_at(&mut foreign, "occupation", maid, CostChoice::Resources);
        assert!(collect(&foreign).is_empty());

        let mut prior = game.clone();
        direct_play(&mut prior, 0, hearth, CostChoice::Resources);
        acquire_at(&mut prior, "occupation", maid, CostChoice::Resources);
        assert_eq!(collect(&prior), expected);

        activate_from_hand(&mut game, maid);
        acquire_at(&mut game, "major_or_minor", hearth, CostChoice::Resources);
        assert_eq!(collect(&game), expected);
    }

    #[test]
    fn nl_farmers_daughter_schedules_evens_on_clay_renovation_or_earlier_stone_house() {
        let mut game = fixture();
        let daughter = CardId::FarmersDaughter;
        game.state.round = 10;
        game.state.card_table =
            CardTable::new([vec![daughter], vec![], vec![], vec![], vec![]]).unwrap();
        let collect = |game: &Game| {
            game.state
                .card_table
                .reservations()
                .map(|reservation| (reservation.round, reservation.goods.clone()))
                .collect::<Vec<_>>()
        };
        let expected = vec![
            (12, goods(&[(Good::Grain, 1)])),
            (14, goods(&[(Good::Grain, 1)])),
        ];
        let mut stone = game.clone();
        for _ in 0..2 {
            stone.state.players[0].farm = stone.state.players[0]
                .farm
                .plan(FarmPlan::Renovate {
                    route: farm::RenovationRoute::NextMaterial,
                })
                .unwrap()
                .0;
        }
        acquire_at(&mut stone, "occupation", daughter, CostChoice::Resources);
        assert_eq!(collect(&stone), expected);

        activate_from_hand(&mut game, daughter);
        assert!(collect(&game).is_empty());
        let space = "renovate_then_improvement";
        crate::set_current_round_space_for_test(&mut game, space);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: space.into(),
            },
        );
        let is_renovation = |command: &Command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Renovate { .. },
                    ..
                }
            )
        };
        run_until(&mut game, |game| {
            game.legal_actions().iter().any(is_renovation)
        });
        let renovate = game
            .legal_actions()
            .into_iter()
            .find(is_renovation)
            .unwrap();
        apply(&mut game, renovate);
        run_until(&mut game, |game| game.state.pending.is_none());
        assert_eq!(collect(&game), expected);
    }

    #[test]
    fn gamma_silo_girl_reserves_the_remaining_calendar_when_played_in_a_stone_house() {
        let mut game = fixture();
        let girl = CardId::SiloGirl;
        game.state.round = 11;
        game.state.card_table =
            CardTable::new([vec![girl], vec![], vec![], vec![], vec![]]).unwrap();
        for _ in 0..2 {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Renovate {
                    route: farm::RenovationRoute::NextMaterial,
                })
                .unwrap()
                .0;
        }
        acquire_at(&mut game, "occupation", girl, CostChoice::Resources);
        let receipts = game
            .state
            .card_table
            .reservations()
            .map(|r| (r.round, r.goods.clone()))
            .collect::<Vec<_>>();
        assert_eq!(
            receipts,
            vec![
                (12, goods(&[(Good::Grain, 1)])),
                (13, goods(&[(Good::Vegetable, 1)])),
                (14, goods(&[(Good::Grain, 1)]))
            ]
        );
    }

    #[test]
    fn gamma_glassblowers_shop_returns_pottery_and_scores_the_clay_bonus_once() {
        let mut game = fixture();
        let shop = CardId::GlassblowersShop;
        game.state.card_table =
            CardTable::new([vec![shop], vec![], vec![], vec![], vec![]]).unwrap();
        assert!(
            game.card_choices_for_card_at(0, "starting_player", shop)
                .is_empty()
        );
        direct_play(&mut game, 0, CardId::Pottery, CostChoice::Resources);
        direct_play(
            &mut game,
            0,
            shop,
            CostChoice::ReturnImprovement {
                card: CardId::Pottery,
            },
        );
        assert!(
            game.state
                .card_table
                .major_supply()
                .contains(&CardId::Pottery)
        );
        direct_play(&mut game, 0, CardId::Pottery, CostChoice::Resources);
        for (clay, points) in [(1, 5), (2, 6), (4, 7), (5, 8), (7, 8)] {
            game.state.players[0].inventory.insert(Good::Clay, clay);
            assert_eq!(game.calculate_outcome().scores[0].cards, points);
        }
        for (source, food) in [(shop, 3), (CardId::Pottery, 2)] {
            let definition = cards::card(source).unwrap();
            let [recipe] = definition.conversions.as_slice() else {
                panic!("one workshop recipe");
            };
            assert_eq!(recipe.output_per_unit, goods(&[(Good::Food, food)]));
        }
    }

    #[test]
    fn gamma_kindling_opens_only_major_fireplaces_and_hearths_at_the_discounted_price() {
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            vec![CardId::Kindling, CardId::SimpleFireplace],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        setup_owned(&mut game, CardId::Kindling);
        game.state.players[0].inventory = goods(&[(Good::Clay, 1)]);
        let offers = |g: &Game, card| {
            !g.card_choices_for_card_at(0, "starting_player", card)
                .is_empty()
        };
        assert!(offers(&game, CardId::Fireplace2));
        assert!(!offers(&game, CardId::Fireplace3));
        direct_play(&mut game, 0, CardId::Fireplace2, CostChoice::Resources);
        assert!(game.state.players[0].inventory.is_empty());
        assert!(!offers(&game, CardId::SimpleFireplace));
        assert!(offers(&game, CardId::CookingHearth5));
        assert!(!offers(&game, CardId::ClayOven));
    }

    #[test]
    fn oven_minor_normal_and_granted_choices_use_owned_permissions() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::BakingTray, CardId::Ceramics],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        assert!(
            game.card_choices_for_card_at(0, "starting_player", CardId::ClayOven)
                .is_empty()
        );
        setup_owned(&mut game, CardId::BakingTray);
        for space in ["starting_player", "family_growth_then_minor"] {
            let choices = game.card_choices_for_card_at(0, space, CardId::ClayOven);
            assert_eq!(choices.len(), 2, "{space}");
        }
        let minor = cards::GrantedAction::PlayCard {
            occupation_food_cost: 0,
            allow_occupation: false,
            allow_minor: true,
        };
        assert!(
            game.granted_card_choices(0, &minor)
                .iter()
                .any(|c| matches!(
                    c,
                    Command::ChooseCard {
                        card: CardId::ClayOven,
                        ..
                    }
                ))
        );
        assert!(game.has_structural_granted_card_choice(0, &minor));
        let neither = cards::GrantedAction::PlayCard {
            occupation_food_cost: 0,
            allow_occupation: false,
            allow_minor: false,
        };
        assert!(game.granted_card_choices(0, &neither).is_empty());
        direct_play(
            &mut game,
            0,
            CardId::ClayOven,
            CostChoice::ResourceReduction {
                base: Box::new(CostChoice::Resources),
                goods: crate::goods(&[(Good::Clay, 1)]),
            },
        );
        setup_owned(&mut game, CardId::Ceramics);
        game.state.players[0].inventory.clear();
        let extra = cards::GrantedAction::PlayImprovement {
            opportunity: cards::ImprovementOpportunity::MajorOrMinor { major_food_cost: 2 },
            required_printed_resource: None,
        };
        assert!(
            game.granted_card_choices(0, &extra)
                .iter()
                .any(|c| matches!(
                    c,
                    Command::ChooseCard {
                        card: CardId::Pottery,
                        ..
                    }
                ))
        );
    }

    #[test]
    fn oven_minor_purchase_keeps_major_identity_baking_and_minor_reaction() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::BakingTray, CardId::NlCornSheaf, CardId::Stonecutter],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory.insert(Good::Food, 1);
        game.state.players[0].inventory.insert(Good::Grain, 1);
        for card in [CardId::BakingTray, CardId::NlCornSheaf, CardId::Stonecutter] {
            setup_owned(&mut game, card);
        }
        let before = game.state.clone();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        run_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        let unchanged = game.clone();
        assert!(
            game.apply(
                "invalid-oven-resource",
                Command::ChooseCard {
                    player: 0,
                    card: CardId::ClayOven,
                    cost: CostChoice::ResourceReduction {
                        base: Box::new(CostChoice::Resources),
                        goods: crate::goods(&[(Good::Food, 1)])
                    }
                }
            )
            .is_err()
        );
        assert_eq!(game, unchanged);
        let choice = CostChoice::ResourceReduction {
            base: Box::new(CostChoice::Resources),
            goods: crate::goods(&[(Good::Clay, 1)]),
        };
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::ClayOven,
                cost: choice.clone(),
            },
        );
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        assert_eq!(
            restored
                .state
                .pending
                .as_ref()
                .unwrap()
                .card_play
                .as_ref()
                .unwrap()
                .cost_choice(),
            &choice
        );
        run_until(&mut restored, |g| g.baking_observation().is_some());
        assert_eq!(
            restored.baking_observation().unwrap().source,
            crate::baking::BakingSource::Card {
                card: CardId::ClayOven
            }
        );
        apply(
            &mut restored,
            Command::BeginBake {
                player: 0,
                card: CardId::ClayOven,
                recipe_index: 0,
                units: 1,
            },
        );
        run_until(&mut restored, |g| {
            g.baking_observation().is_some_and(|b| b.baked_grain == 1)
        });
        apply(&mut restored, Command::FinishBake { player: 0 });
        run_until(&mut restored, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(
            restored.state.players[0].inventory.get(&Good::Clay),
            Some(&(before.players[0].inventory[&Good::Clay] - 2))
        );
        assert_eq!(
            restored.state.players[0].inventory[&Good::Stone],
            before.players[0].inventory[&Good::Stone]
        );
        assert_eq!(restored.state.players[0].inventory[&Good::Food], 5);
        assert_eq!(
            restored.state.players[0].inventory[&Good::Grain],
            1,
            "NL CornSheaf reacts to permitted minor oven play"
        );
        assert!(
            !restored
                .state
                .card_table
                .major_supply()
                .contains(&CardId::ClayOven)
        );
        assert_eq!(
            cards::metadata(CardId::ClayOven).kind,
            cards::CardKind::MajorImprovement
        );
        for fact in restored
            .state
            .trace
            .iter()
            .filter_map(|e| e.card.as_ref())
            .filter(|f| f.card == CardId::ClayOven)
        {
            assert_eq!(fact.payment, goods(&[(Good::Clay, 2)]));
        }
        assert!(restored.record().commands.iter().any(|e| matches!(&e.command, RecordDecision::ChooseCard { card: CardId::ClayOven, cost, .. } if serde_json::to_value(cost).unwrap() == serde_json::to_value(&choice).unwrap())));
        apply(&mut restored, Command::Undo { player: 0 });
        assert_eq!(restored.state, before);
    }

    #[test]
    fn oven_minor_ceramics_receipt_and_free_pottery_use_normal_minor_action() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Ceramics],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        setup_owned(&mut game, CardId::ClayOven);
        game.state.players[0].inventory = goods(&[(Good::Clay, 1)]);
        acquire_at(
            &mut game,
            "starting_player",
            CardId::Ceramics,
            CostChoice::Resources,
        );
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 2)]));
        game.state.players[0].workers[0] = None;
        game.state.current_player = Some(0);
        game.state.players[0].inventory.clear();
        acquire_at(
            &mut game,
            "starting_player",
            CardId::Pottery,
            CostChoice::Resources,
        );
        assert!(game.state.players[0].inventory.is_empty());
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Pottery)
        );
        assert!(
            !game
                .state
                .card_table
                .major_supply()
                .contains(&CardId::Pottery)
        );
    }

    #[test]
    fn oven_minor_actual_granted_card_and_improvement_actions_complete() {
        let mut scholar = fixture();
        scholar.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::BakingTray, CardId::Scholar],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        setup_owned(&mut scholar, CardId::BakingTray);
        setup_owned(&mut scholar, CardId::Scholar);
        for _ in 0..2 {
            scholar.state.players[0].farm = scholar.state.players[0]
                .farm
                .plan(FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial,
                })
                .unwrap()
                .0;
        }
        scholar.state.players[0].inventory = goods(&[(Good::Clay, 2), (Good::Stone, 1)]);
        let operation = scholar.operation("round", None).unwrap();
        scholar
            .enter_timing(TimingContext::round_start(operation, 1))
            .unwrap();
        let choice = scholar.timing_observation().unwrap().choices[0].clone();
        apply(
            &mut scholar,
            Command::ChooseEffect {
                player: 0,
                key: choice.key,
            },
        );
        assert_eq!(scholar.state.pending.as_ref().unwrap().space, "card_grant");
        apply(
            &mut scholar,
            Command::ChooseCard {
                player: 0,
                card: CardId::ClayOven,
                cost: CostChoice::ResourceReduction {
                    base: Box::new(CostChoice::Resources),
                    goods: crate::goods(&[(Good::Clay, 1)]),
                },
            },
        );
        run_until(&mut scholar, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert!(scholar.state.players[0].inventory.is_empty());
        assert!(
            scholar
                .state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::ClayOven)
        );
        assert!(scholar.state.timing_frames.is_empty());

        let mut courtesan = fixture();
        courtesan.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Ceramics, CardId::HighClassCourtesan],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [
            CardId::HighClassCourtesan,
            CardId::ClayOven,
            CardId::Ceramics,
        ] {
            setup_owned(&mut courtesan, card);
        }
        courtesan.state.players[0].inventory.clear();
        apply(
            &mut courtesan,
            Command::Place {
                player: 0,
                worker: 0,
                space: "day_laborer".into(),
            },
        );
        run_until(&mut courtesan, |g| {
            g.timing_observation()
                .is_some_and(|o| !o.choices.is_empty())
        });
        let choice = courtesan
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|c| c.source_card == CardId::HighClassCourtesan)
            .unwrap()
            .clone();
        apply(
            &mut courtesan,
            Command::ChooseEffect {
                player: 0,
                key: choice.key,
            },
        );
        apply(
            &mut courtesan,
            Command::ChooseCard {
                player: 0,
                card: CardId::Pottery,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut courtesan, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(
            courtesan.state.players[0].inventory,
            goods(&[(Good::Food, 2)])
        );
        assert!(
            courtesan
                .state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Pottery)
        );
        assert!(courtesan.state.timing_frames.is_empty());
    }

    #[test]
    fn oven_minor_lost_free_permission_reopens_choice_without_an_unpaid_purchase() {
        for space in ["starting_player", "major_or_minor"] {
            let mut game = fixture();
            game.state.card_table = crate::card_table::CardTable::new([
                vec![CardId::Ceramics],
                vec![],
                vec![],
                vec![],
                vec![],
            ])
            .unwrap();
            setup_owned(&mut game, CardId::ClayOven);
            setup_owned(&mut game, CardId::Ceramics);
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: space.into(),
                },
            );
            run_until(&mut game, |g| {
                g.state
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.stage == Stage::ActionChoice)
            });
            apply(
                &mut game,
                Command::ChooseCard {
                    player: 0,
                    card: CardId::Pottery,
                    cost: CostChoice::Resources,
                },
            );
            run_until(&mut game, |g| {
                g.state
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.stage == Stage::CardBody)
            });
            assert!(
                game.state
                    .pending
                    .as_ref()
                    .unwrap()
                    .card_payment_event_id
                    .is_none()
            );
            // Current ownership changed while the planned play was suspended.
            game.state.card_table = crate::card_table::CardTable::default();
            let stock = game.state.players[0].inventory.clone();
            apply(&mut game, Command::Advance);
            assert_eq!(
                game.state.pending.as_ref().unwrap().stage,
                Stage::ActionChoice
            );
            assert_eq!(game.state.players[0].inventory, stock);
            assert!(
                game.state
                    .card_table
                    .major_supply()
                    .contains(&CardId::Pottery)
            );
            assert!(
                !game
                    .state
                    .card_table
                    .owned(0)
                    .unwrap()
                    .contains(&CardId::Pottery)
            );
        }
    }

    #[test]
    fn z_barbecue_mixed_animals_share_actual_family_limit_and_pass_after_effect() {
        let card = CardId::try_from(103318).unwrap();
        let mut game = fixture();
        game.state.card_table =
            crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                .unwrap();
        game.state.players[0].inventory =
            goods(&[(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 1)]);
        // The round-one board source is real; early revealed spaces stay guarded.
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        run_until(&mut game, |g| {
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
                cost: CostChoice::Resources,
            },
        );
        await_immediate_farm_choice(&mut game);
        assert!(game.state.card_table.owned(0).unwrap().contains(&card));
        let select = |recipe_index| crate::CardConversionSelection {
            card,
            recipe_index,
            units: 1,
        };
        let before = game.clone();
        assert!(
            game.apply(
                "barbecue-over-family",
                Command::ConvertCardBatch {
                    player: 0,
                    selections: vec![select(0), select(1), select(2)]
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        let mut boar_rate = before.clone();
        boar_rate
            .apply(
                "barbecue-sheep-boar",
                Command::ConvertCardBatch {
                    player: 0,
                    selections: vec![select(0), select(1)],
                },
            )
            .unwrap();
        run_until(&mut boar_rate, |g| g.state.lifecycle.is_empty());
        assert_eq!(
            boar_rate.state.players[0].inventory.get(&Good::Food),
            Some(&7)
        );
        let command = Command::ConvertCardBatch {
            player: 0,
            selections: vec![select(0), select(2)],
        };
        let mut restored: Game =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        restored.apply("barbecue-mixed", command.clone()).unwrap();
        let retry = restored.clone();
        restored.apply("barbecue-mixed", command).unwrap();
        assert_eq!(restored, retry);
        run_until(&mut restored, |g| g.state.lifecycle.is_empty());
        assert_eq!(
            restored.state.players[0].inventory,
            goods(&[(Good::Boar, 1), (Good::Food, 8)])
        );
        assert!(
            restored
                .card_conversion_candidates(0)
                .iter()
                .all(|c| !matches!(c, Command::ConvertCard { card: c, .. } if *c == card))
        );
        apply(&mut restored, Command::FinishAction { player: 0 });
        run_until(&mut restored, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert!(restored.state.card_table.hand(1).unwrap().contains(&card));
        assert!(restored.card_conversion_quote(0, card, 0, 1).is_err());
        apply(&mut restored, Command::Undo { player: 0 });
        assert!(restored.state.card_table.hand(0).unwrap().contains(&card));
        assert_eq!(
            restored.state.players[0].inventory,
            goods(&[(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 1)])
        );
    }

    fn immediate_farm_fixture(card: CardId) -> Game {
        let mut game = fixture();
        game.state.card_table =
            crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                .unwrap();
        game.state.players[0].inventory = match card {
            CardId::MiniPasture => goods(&[(Good::Food, 2)]),
            CardId::Field => goods(&[(Good::Food, 1)]),
            CardId::Stable => goods(&[(Good::Wood, 1)]),
            CardId::StoneHouseExtension => goods(&[(Good::Stone, 3), (Good::Reed, 1)]),
            CardId::ChangingPlans => Inventory::new(),
            _ => unreachable!(),
        };
        if card == CardId::StoneHouseExtension {
            for _ in 0..2 {
                game.state.players[0].farm = game.state.players[0]
                    .farm
                    .plan(FarmPlan::Renovate {
                        route: crate::farm::RenovationRoute::NextMaterial,
                    })
                    .unwrap()
                    .0;
            }
        }
        game
    }

    fn begin_immediate_farm_play(game: &mut Game, card: CardId) {
        apply(
            game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        run_until(game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        apply(
            game,
            Command::ChooseCard {
                player: 0,
                card,
                cost: CostChoice::Resources,
            },
        );
    }

    fn await_immediate_farm_choice(game: &mut Game) {
        run_until(game, |game| {
            game.state.pending.as_ref().is_some_and(|pending| {
                pending.space == "farm_grant" && pending.stage == Stage::ActionChoice
            })
        });
    }

    #[test]
    fn ram_requires_feeding_and_breeds_without_becoming_movable_stock() {
        let mut game = fixture();
        let card = CardId::Ram;
        game.state.card_table =
            crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Food, 2), (Good::Sheep, 2)]);
        let cell = CellId::new(2, 0).unwrap();
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Fence {
                edges: cell.edges().to_vec(),
            })
            .unwrap()
            .0;
        game.state.players[0].housing = crate::livestock::recommend_housing(
            &game.effective_animal_capacities(0),
            &game.state.players[0].inventory,
        )
        .unwrap()
        .placements;
        begin_immediate_farm_play(&mut game, card);
        run_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 1);
        assert_eq!(game.conversion_input_stock(0)[&Good::Sheep], 1);
        assert_eq!(
            game.additional_scoring_animals(0),
            goods(&[(Good::Sheep, 1)])
        );
        assert_eq!(game.calculate_outcome().scores[0].cards, 1);
        for feed_ram in [false, true] {
            let mut branch = game.clone();
            branch.state.round = 4;
            branch.state.phase = Phase::WorkPhaseComplete;
            branch.state.current_player = None;
            run_until(&mut branch, |game| {
                game.timing_observation().is_some_and(|window| {
                    window
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == card)
                })
            });
            let choice = branch
                .timing_observation()
                .unwrap()
                .choices
                .into_iter()
                .find(|choice| choice.source_card == card)
                .unwrap();
            let command = if feed_ram {
                Command::ChooseEffect {
                    player: 0,
                    key: choice.key,
                }
            } else {
                Command::FinishTiming { player: 0 }
            };
            apply(&mut branch, command);
            run_until(&mut branch, |game| {
                game.feeding_observation()
                    .is_some_and(|feed| feed.player == 0)
            });
            assert_eq!(
                branch.state.players[0].inventory[&Good::Food],
                if feed_ram { 1 } else { 2 }
            );
            apply(&mut branch, Command::Feed { player: 0, food: 0 });
            run_until(&mut branch, |game| {
                game.state.lifecycle_trace.iter().any(|event| {
                    event.actor == Some(0)
                        && event.operation.target == "family-feed"
                        && event.boundary == Some(Boundary::After)
                })
            });
            assert_eq!(branch.state.card_table.effect_is_active(card), feed_ram);
            assert_eq!(
                branch.calculate_outcome().scores[0].cards,
                i64::from(feed_ram)
            );
        }
        game.state.round = 6;
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |game| {
            game.breeding_observation()
                .is_some_and(|breeding| breeding.player == 0)
        });
        assert_eq!(
            game.breeding_observation().unwrap().parents[&Good::Sheep],
            2
        );
        let birth = game.legal_actions().into_iter().find(|command| {
            matches!(command, Command::ChooseBreeding { offspring, .. } if offspring.get(&Good::Sheep) == Some(&1))
        }).expect("Ram adds a breeding parent at the end of round six");
        apply(&mut game, birth);
        run_until(&mut game, |game| {
            game.state.players[0].inventory[&Good::Sheep] == 2
        });
    }

    #[test]
    fn bee_keeper_free_stable_scores_when_fenced_and_feeds_only_while_present() {
        let mut game = fixture();
        let card = CardId::BeeKeeper;
        game.state.card_table =
            crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                .unwrap();
        game.state.players[0].inventory.clear();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        run_until(&mut game, |game| {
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
                cost: CostChoice::Resources,
            },
        );
        await_immediate_farm_choice(&mut game);
        let cell = CellId::new(2, 0).unwrap();
        let choice = Command::ChooseFarm {
            player: 0,
            plan: FarmPlan::Build {
                rooms: vec![],
                stables: vec![cell],
            },
            construction_payment: None,
            wood_substitution: None,
            wood_carver: None,
            decline_hedge_keeper: false,
            renovation_cost: None,
            room_costs: vec![],
        };
        assert!(game.legal_actions().contains(&choice));
        apply(&mut game, choice);
        run_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        let farm = &game.state.players[0].farm;
        let source = game.state.card_table.physical_rule_source(0, card).unwrap();
        assert!(farm.has_bee_stable(source));
        assert_eq!(farm.used_stable_pieces(), 1);
        assert_eq!(farm.animal_capacities().len(), 1);
        let (fenced, _) = farm
            .plan(FarmPlan::Fence {
                edges: cell.edges().to_vec(),
            })
            .unwrap();
        assert_eq!(fenced.pastures()[0].capacity, 2);
        assert_eq!(fenced.score(&Inventory::new()).fenced_stables, 1);
        let (changed, _) = fenced
            .plan(FarmPlan::ReplaceStablesWithFields {
                stables: vec![cell],
                cells: vec![CellId::new(3, 0).unwrap()],
            })
            .unwrap();
        assert!(!changed.has_bee_stable(source));
        let check = |mut game: Game, farm: Farm, expected: Inventory| {
            game.state.players[0].farm = farm;
            enter_harvest(&mut game, 4);
            assert_eq!(game.state.players[0].inventory, expected);
        };
        check(game.clone(), fenced, goods(&[(Good::Food, 1)]));
        check(game, changed, Inventory::new());
    }

    #[test]
    fn changing_plans_returns_stables_plows_under_normal_rules_and_passes() {
        let card = CardId::ChangingPlans;
        let mut game = immediate_farm_fixture(card);
        game.state.card_table = crate::card_table::CardTable::new([
            vec![card, CardId::HillFarmer],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        let occupation = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::HillFarmer,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(occupation, activation)
            .unwrap();
        assert!(
            game.state
                .card_table
                .prepare_play_with_conditions(
                    0,
                    card,
                    &Inventory::new(),
                    CostChoice::Resources,
                    game.card_play_conditions(0, None),
                    1,
                )
                .is_err()
        );
        let vacated = CellId::new(2, 0).unwrap();
        let field = CellId::new(3, 0).unwrap();
        let pasture = CellId::new(4, 2).unwrap();
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![vacated, pasture],
            })
            .unwrap()
            .0
            .plan(FarmPlan::Fence {
                edges: pasture.edges().to_vec(),
            })
            .unwrap()
            .0;
        begin_immediate_farm_play(&mut game, card);
        await_immediate_farm_choice(&mut game);
        let choose = |cells| Command::ChooseFarm {
            decline_hedge_keeper: false,
            construction_payment: None,
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![],
            player: 0,
            plan: FarmPlan::ReplaceStablesWithFields {
                stables: vec![vacated, pasture],
                cells,
            },
        };
        assert!(
            !game
                .legal_actions()
                .contains(&Command::FinishAction { player: 0 })
        );
        for (id, cells) in [
            ("fenced", vec![vacated, pasture]),
            ("unpaired", vec![vacated]),
        ] {
            let snapshot = game.clone();
            assert!(game.apply(id, choose(cells)).is_err());
            assert!(game == snapshot);
        }
        let valid = choose(vec![vacated, field]);
        assert!(game.legal_actions().contains(&valid));
        apply(&mut game, valid);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        let player = &game.state.players[0];
        assert_eq!(player.farm.fields(), vec![vacated, field]);
        assert!(player.farm.stables().is_empty());
        assert!(player.farm.is_pasture_cell(pasture));
        assert_eq!(player.inventory, goods(&[(Good::Food, 2)]));
        assert!(game.state.card_table.hand(1).unwrap().contains(&card));
        let plow = game
            .state
            .trace
            .iter()
            .position(|event| {
                event.stage == Stage::FarmAfter
                    && event
                        .operation
                        .as_ref()
                        .is_some_and(|operation| operation.target == "field-plow")
            })
            .unwrap();
        let pass = game
            .state
            .trace
            .iter()
            .position(|event| event.stage == Stage::CardDisposition)
            .unwrap();
        assert!(plow < pass);
    }

    #[test]
    fn immediate_farm_cards_pay_printed_cost_and_complete_one_free_operation_before_passing() {
        for (card, target, plan, fields, stables, rooms) in [
            (
                CardId::MiniPasture,
                "fence-build",
                FarmPlan::Fence {
                    edges: CellId::new(2, 0)
                        .unwrap()
                        .edges()
                        .into_iter()
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect(),
                },
                0,
                0,
                2,
            ),
            (
                CardId::Field,
                "field-plow",
                FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells: vec![CellId::new(2, 0).unwrap()],
                },
                1,
                0,
                2,
            ),
            (
                CardId::Stable,
                "stable-build",
                FarmPlan::Build {
                    rooms: vec![],
                    stables: vec![CellId::new(2, 0).unwrap()],
                },
                0,
                1,
                2,
            ),
            (
                CardId::StoneHouseExtension,
                "room-build",
                FarmPlan::Build {
                    rooms: vec![CellId::new(2, 0).unwrap()],
                    stables: vec![],
                },
                0,
                0,
                3,
            ),
        ] {
            let mut game = immediate_farm_fixture(card);
            begin_immediate_farm_play(&mut game, card);
            await_immediate_farm_choice(&mut game);
            assert!(game.state.players[0].inventory.is_empty());
            assert!(!game.state.card_table.hand(1).unwrap().contains(&card));
            let child = game.state.pending.as_ref().unwrap();
            let parent = child
                .suspended_pending
                .as_ref()
                .expect("card play stays suspended");
            assert_eq!(child.work_turn_event_id, parent.work_turn_event_id);
            let granted_action = child.action_operation();
            assert_ne!(granted_action.event_id, parent.card_event_id.unwrap());
            assert_eq!(granted_action.parent_event_id, parent.card_event_id);
            assert_eq!(parent.stage, Stage::CardDisposition);
            let work_turn_id = parent.work_turn_event_id;
            assert!(game.legal_actions().contains(&Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                room_costs: match &plan.clone() {
                    crate::farm::FarmPlan::Build { rooms, .. } =>
                        vec![crate::cards::RoomCostChoice::Ordinary; rooms.len()],
                    _ => vec![],
                },
                player: 0,
                plan: plan.clone()
            }));
            apply(
                &mut game,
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
            );
            run_until(&mut game, |game| game.state.pending.is_none());
            if card == CardId::MiniPasture {
                assert_eq!(game.state.players[0].farm.fences().len(), 4);
            }
            assert_eq!(game.state.players[0].farm.fields().len(), fields);
            assert_eq!(game.state.players[0].farm.stables().len(), stables);
            assert_eq!(game.state.players[0].farm.room_count(), rooms);
            assert!(game.state.players[0].inventory.is_empty());
            assert!(game.state.card_table.hand(1).unwrap().contains(&card));
            assert_eq!(game.state.current_player, Some(1));
            let completed = game
                .state
                .trace
                .iter()
                .find(|event| {
                    event.boundary == Some(Boundary::After)
                        && event
                            .operation
                            .as_ref()
                            .is_some_and(|operation| operation.target == target)
                })
                .unwrap();
            assert_eq!(completed.work_turn.event_id, work_turn_id);
            assert!(completed.farm.as_ref().unwrap().cost.is_empty());
            let parent_id = completed
                .operation
                .as_ref()
                .unwrap()
                .parent_event_id
                .unwrap();
            if card == CardId::StoneHouseExtension {
                let extension = game
                    .state
                    .trace
                    .iter()
                    .find(|event| {
                        event
                            .operation
                            .as_ref()
                            .is_some_and(|operation| operation.event_id == parent_id)
                    })
                    .unwrap();
                assert_eq!(
                    extension.operation.as_ref().unwrap().parent_event_id,
                    Some(granted_action.event_id)
                );
            } else {
                assert_eq!(parent_id, granted_action.event_id);
            }
            let farm_after = game
                .state
                .trace
                .iter()
                .position(|event| event == completed)
                .unwrap();
            let disposition = game
                .state
                .trace
                .iter()
                .position(|event| event.stage == Stage::CardDisposition)
                .unwrap();
            assert!(farm_after < disposition);
            assert_eq!(
                game.state
                    .trace
                    .iter()
                    .filter(|event| event.stage == Stage::ActionUseAfter)
                    .count(),
                1
            );
        }
    }

    #[test]
    fn immediate_farm_field_can_decline_but_stable_and_stone_require_a_legal_build() {
        for card in [CardId::Field, CardId::Stable, CardId::StoneHouseExtension] {
            let mut game = immediate_farm_fixture(card);
            begin_immediate_farm_play(&mut game, card);
            await_immediate_farm_choice(&mut game);
            let decline = Command::FinishAction { player: 0 };
            if card == CardId::Field {
                assert!(game.legal_actions().contains(&decline));
                apply(&mut game, decline);
                run_until(&mut game, |game| game.state.pending.is_none());
                assert!(game.state.players[0].farm.fields().is_empty());
                assert!(game.state.card_table.hand(1).unwrap().contains(&card));
            } else {
                assert!(!game.legal_actions().contains(&decline));
                let before = game.clone();
                assert!(game.apply("mandatory-decline", decline).is_err());
                assert_eq!(game, before);
            }
        }
    }

    #[test]
    fn immediate_farm_cards_without_legal_candidates_skip_and_pass() {
        for card in [
            CardId::MiniPasture,
            CardId::Field,
            CardId::Stable,
            CardId::StoneHouseExtension,
        ] {
            let mut game = immediate_farm_fixture(card);
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells: CellId::all().skip(2).collect(),
                })
                .unwrap()
                .0;
            let before = game.state.players[0].farm.clone();
            begin_immediate_farm_play(&mut game, card);
            run_until(&mut game, |game| game.state.pending.is_none());
            assert_eq!(game.state.players[0].farm, before);
            assert!(game.state.players[0].inventory.is_empty());
            assert!(game.state.card_table.hand(1).unwrap().contains(&card));
            assert!(
                !game
                    .state
                    .trace
                    .iter()
                    .any(|event| event.space == "farm_grant")
            );
        }
        for clay_house in [false, true] {
            let mut game = immediate_farm_fixture(CardId::StoneHouseExtension);
            game.state.players[0].farm = Farm::new();
            if clay_house {
                game.state.players[0].farm = game.state.players[0]
                    .farm
                    .plan(FarmPlan::Renovate {
                        route: crate::farm::RenovationRoute::NextMaterial,
                    })
                    .unwrap()
                    .0;
            }
            begin_immediate_farm_play(&mut game, CardId::StoneHouseExtension);
            run_until(&mut game, |game| game.state.pending.is_none());
            assert_eq!(game.state.players[0].farm.room_count(), 2);
            assert!(game.state.players[0].inventory.is_empty());
            assert!(
                game.state
                    .card_table
                    .hand(1)
                    .unwrap()
                    .contains(&CardId::StoneHouseExtension)
            );
        }
    }

    #[test]
    fn fence_contracts_mini_shared_edges_reach_piece_limit_before_passing() {
        let mut game = immediate_farm_fixture(CardId::MiniPasture);
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::MiniPasture, CardId::HedgeKeeper],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        activate_from_hand(&mut game, CardId::HedgeKeeper);
        assert!(cards::fence_payment(5, 3, 3, None, false).cost.is_empty());
        let existing: BTreeSet<_> = [(2, 1), (3, 1), (2, 2), (3, 2)]
            .into_iter()
            .flat_map(|(x, y)| CellId::new(x, y).unwrap().edges())
            .collect();
        assert_eq!(existing.len(), 12);
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Fence {
                edges: existing.iter().copied().collect(),
            })
            .unwrap()
            .0;
        begin_immediate_farm_play(&mut game, CardId::MiniPasture);
        await_immediate_farm_choice(&mut game);
        let too_many: BTreeSet<_> = [(4, 1), (4, 2)]
            .into_iter()
            .flat_map(|(x, y)| CellId::new(x, y).unwrap().edges())
            .filter(|edge| !existing.contains(edge))
            .collect();
        assert_eq!(too_many.len(), 5);
        let before = game.clone();
        assert!(
            game.apply(
                "mini-over-piece-limit",
                Command::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    renovation_cost: None,
                    player: 0,
                    room_costs: vec![],
                    plan: FarmPlan::Fence {
                        edges: too_many.into_iter().collect()
                    },
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        let new_edges: Vec<_> = CellId::new(4, 2)
            .unwrap()
            .edges()
            .into_iter()
            .filter(|edge| !existing.contains(edge))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        assert_eq!(new_edges.len(), 3);
        let choice = Command::ChooseFarm {
            decline_hedge_keeper: false,
            construction_payment: None,
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            room_costs: vec![],
            plan: FarmPlan::Fence { edges: new_edges },
        };
        assert!(game.legal_actions().contains(&choice));
        assert!(
            !game
                .state
                .card_table
                .hand(1)
                .unwrap()
                .contains(&CardId::MiniPasture)
        );
        apply(&mut game, choice);
        run_until(&mut game, |game| game.state.pending.is_none());
        assert_eq!(game.state.players[0].farm.fences().len(), 15);
        assert_eq!(game.state.players[0].farm.pastures().len(), 5);
        assert!(existing.is_subset(game.state.players[0].farm.fences()));
        assert!(game.state.players[0].inventory.is_empty());
        let fact = game
            .state
            .trace
            .iter()
            .find(|event| event.stage == Stage::FarmAfter)
            .unwrap()
            .farm
            .as_ref()
            .unwrap();
        assert!(fact.cost.is_empty());
        assert_eq!(fact.result.as_ref().unwrap().before.fences().len(), 12);
        assert_eq!(fact.result.as_ref().unwrap().after.fences().len(), 15);
        assert!(
            game.state
                .card_table
                .hand(1)
                .unwrap()
                .contains(&CardId::MiniPasture)
        );
        assert!(
            game.granted_farm_choices(0, &cards::GrantedAction::FenceSingleSpace)
                .is_empty()
        );
    }

    #[test]
    fn fence_contracts_mini_hedge_emits_one_stablehand_reaction_before_passing() {
        let mut game = immediate_farm_fixture(CardId::MiniPasture);
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::MiniPasture, CardId::HedgeKeeper, CardId::Stableman],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        activate_from_hand(&mut game, CardId::HedgeKeeper);
        activate_from_hand(&mut game, CardId::Stableman);
        begin_immediate_farm_play(&mut game, CardId::MiniPasture);
        await_immediate_farm_choice(&mut game);
        let edges: BTreeSet<_> = [CellId::new(4, 2).unwrap(), CellId::new(3, 2).unwrap()]
            .into_iter()
            .flat_map(|cell| cell.edges())
            .collect();
        let unchanged = game.clone();
        let invalid_edges: BTreeSet<_> = [
            CellId::new(4, 2).unwrap(),
            CellId::new(3, 2).unwrap(),
            CellId::new(2, 2).unwrap(),
        ]
        .into_iter()
        .flat_map(|cell| cell.edges())
        .collect();
        assert!(
            game.apply(
                "too-many-mini-fences",
                Command::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    renovation_cost: None,
                    player: 0,
                    plan: FarmPlan::Fence {
                        edges: invalid_edges.into_iter().collect()
                    },
                    room_costs: vec![]
                }
            )
            .is_err()
        );
        assert_eq!(game, unchanged);
        apply(
            &mut game,
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                player: 0,
                plan: FarmPlan::Fence {
                    edges: edges.into_iter().collect(),
                },
                room_costs: vec![],
            },
        );
        run_until(&mut game, |game| game.timing_observation().is_some());
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "fence-build");
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::Stableman);
        let key = timing.choices[0].key;
        assert!(
            !game
                .state
                .card_table
                .hand(1)
                .unwrap()
                .contains(&CardId::MiniPasture)
        );
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        run_until(&mut game, |game| {
            game.state.pending.as_ref().is_some_and(|pending| {
                pending.granted_action.as_ref().is_some_and(|action| {
                    matches!(
                        action.base_action(),
                        cards::GrantedAction::BuildStable { .. }
                    )
                })
            })
        });
        let stable=game.legal_actions().into_iter().find(|command|matches!(command,Command::ChooseFarm { plan:FarmPlan::Build { rooms,stables },.. } if rooms.is_empty()&&stables.len()==1)).unwrap();
        apply(&mut game, stable);
        run_until(&mut game, |game| game.state.pending.is_none());
        assert_eq!(game.state.players[0].farm.fences().len(), 7);
        assert_eq!(game.state.players[0].farm.stables().len(), 1);
        assert!(
            game.state
                .card_table
                .hand(1)
                .unwrap()
                .contains(&CardId::MiniPasture)
        );
        assert_eq!(
            game.state
                .trace
                .iter()
                .filter(|event| event.stage == Stage::FarmAfter
                    && event
                        .operation
                        .as_ref()
                        .is_some_and(|op| op.target == "stable-build"))
                .count(),
            1
        );
    }

    #[test]
    fn immediate_farm_queued_and_pending_grants_restore_retry_and_undo() {
        let mut game = immediate_farm_fixture(CardId::Field);
        let before = game.state.clone();
        begin_immediate_farm_play(&mut game, CardId::Field);
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::CardBody)
        });
        apply(&mut game, Command::Advance);
        assert_eq!(
            game.state.pending.as_ref().unwrap().stage,
            Stage::CardDisposition
        );
        assert!(!game.state.lifecycle.is_empty());
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        assert_eq!(restored, game);
        await_immediate_farm_choice(&mut restored);
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&restored).unwrap()).unwrap();
        let invalid = Command::ChooseFarm {
            decline_hedge_keeper: false,
            construction_payment: None,
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![],
            player: 0,
            plan: FarmPlan::Build {
                rooms: vec![],
                stables: vec![CellId::new(2, 0).unwrap()],
            },
        };
        let unchanged = restored.clone();
        assert!(restored.apply("invalid-immediate-plan", invalid).is_err());
        assert_eq!(restored, unchanged);
        let command = Command::ChooseFarm {
            decline_hedge_keeper: false,
            construction_payment: None,
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![],
            player: 0,
            plan: FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![CellId::new(2, 0).unwrap()],
            },
        };
        let first = restored.apply("immediate-plow", command.clone()).unwrap();
        let after = restored.clone();
        assert_eq!(restored.apply("immediate-plow", command).unwrap(), first);
        assert_eq!(restored, after);
        run_until(&mut restored, |game| game.state.pending.is_none());
        assert_eq!(restored.state.players[0].farm.fields().len(), 1);
        apply(&mut restored, Command::Undo { player: 0 });
        assert_eq!(restored.state, before);
        assert!(restored.record().commands.is_empty());
    }

    #[test]
    fn immediate_farm_nested_timing_grant_resumes_and_preserves_card_disposition() {
        let mut game = immediate_farm_fixture(CardId::Stable);
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Stable, CardId::RacingStableManager],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        activate_from_hand(&mut game, CardId::RacingStableManager);
        game.state.players[0].inventory.insert(Good::Food, 1);
        let before = game.state.clone();
        begin_immediate_farm_play(&mut game, CardId::Stable);
        await_immediate_farm_choice(&mut game);
        apply(
            &mut game,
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
                    stables: vec![CellId::new(2, 0).unwrap()],
                },
            },
        );
        run_until(&mut game, |game| game.timing_observation().is_some());
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "stable-build");
        let choice = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::RacingStableManager)
            .unwrap();
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: choice.key,
            },
        );
        assert!(
            game.state
                .pending
                .as_ref()
                .unwrap()
                .suspended_pending
                .as_ref()
                .unwrap()
                .suspended_pending
                .is_some()
        );
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        assert!(
            !restored
                .state
                .card_table
                .hand(1)
                .unwrap()
                .contains(&CardId::Stable)
        );
        apply(
            &mut restored,
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                room_costs: vec![],
                player: 0,
                plan: FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells: vec![CellId::new(3, 0).unwrap()],
                },
            },
        );
        run_until(&mut restored, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(restored.state.players[0].farm.stables().len(), 1);
        assert_eq!(restored.state.players[0].farm.fields().len(), 1);
        assert!(restored.state.players[0].inventory.is_empty());
        assert!(
            restored
                .state
                .card_table
                .hand(1)
                .unwrap()
                .contains(&CardId::Stable)
        );
        assert!(restored.state.timing_frames.is_empty());
        apply(&mut restored, Command::Undo { player: 0 });
        assert_eq!(restored.state, before);
    }

    #[test]
    fn immediate_farm_card_inside_timing_card_grant_returns_to_original_frame() {
        let mut game = immediate_farm_fixture(CardId::Field);
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Field, CardId::Scholar],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        activate_from_hand(&mut game, CardId::Scholar);
        for _ in 0..2 {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial,
                })
                .unwrap()
                .0;
        }
        let operation = game.operation("round", None).unwrap();
        game.enter_timing(TimingContext::round_start(operation, 1))
            .unwrap();
        let choice = game.timing_observation().unwrap().choices[0].clone();
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: choice.key,
            },
        );
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::Field,
                cost: CostChoice::Resources,
            },
        );
        await_immediate_farm_choice(&mut game);
        apply(&mut game, Command::FinishAction { player: 0 });
        run_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert!(game.state.timing_frames.is_empty());
        assert!(game.state.players[0].farm.fields().is_empty());
        assert!(
            game.state
                .card_table
                .hand(1)
                .unwrap()
                .contains(&CardId::Field)
        );
        assert!(
            !game
                .state
                .trace
                .iter()
                .any(|event| event.stage == Stage::ActionUseAfter)
        );
    }
    fn offered_costs(game: &Game, player: usize, card: CardId) -> Vec<CostChoice> {
        game.card_choices_at(player, "starting_player")
            .into_iter()
            .filter_map(|command| match command {
                Command::ChooseCard {
                    card: offered,
                    cost,
                    ..
                } if offered == card => Some(cost),
                _ => None,
            })
            .collect()
    }
    fn setup_owned(game: &mut Game, card: CardId) {
        let definition = cards::card(card).unwrap();
        if definition.kind != cards::CardKind::MajorImprovement
            && !game.state.card_table.hand(0).unwrap().contains(&card)
        {
            let mut hands = std::array::from_fn(|_| vec![]);
            hands[0].push(card);
            game.state.card_table = crate::card_table::CardTable::new(hands).unwrap();
        }
        let occupation_food_cost = (definition.kind == cards::CardKind::Occupation).then_some(0);
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                occupation_food_cost,
                1,
            )
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &prepared.quote().pay)
            .unwrap();
        let activation_id = game.allocate_id().unwrap();
        let outcome = game
            .state
            .card_table
            .commit_play(prepared, activation_id)
            .unwrap();
        assert!(
            outcome.reservation_ids.is_empty(),
            "setup helper is not a reservation event"
        );
    }
    fn direct_play(game: &mut Game, player: usize, card: CardId, cost: CostChoice) {
        let definition = cards::card(card).unwrap();
        let occupation_food_cost = (definition.kind == cards::CardKind::Occupation).then_some(0);
        let prepared = game
            .state
            .card_table
            .prepare_play(
                player,
                card,
                &game.state.players[player].inventory,
                cost,
                occupation_food_cost,
                game.state.round,
            )
            .unwrap();
        farm_actions::pay_inventory(
            &mut game.state.players[player].inventory,
            &prepared.quote().pay,
        )
        .unwrap();
        let activation_id = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation_id)
            .unwrap();
    }
    fn activate_from_hand(game: &mut Game, card: CardId) {
        let definition = cards::card(card).unwrap();
        let occupation_food_cost = (definition.kind == cards::CardKind::Occupation).then_some(0);
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                occupation_food_cost,
                game.state.round,
            )
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &prepared.quote().pay)
            .unwrap();
        let activation_id = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation_id)
            .unwrap();
    }
    fn enter_harvest(game: &mut Game, round: u8) {
        game.state.round = round;
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        game.state.lifecycle.clear();
        run_until(game, |game| {
            game.feeding_observation()
                .is_some_and(|feeding| feeding.player == 0)
        });
    }
    fn c(x: u8, y: u8) -> CellId {
        CellId::new(x, y).unwrap()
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
    fn add_pasture(farm: &Farm, cells: &[CellId]) -> Farm {
        let edges = boundary(cells)
            .into_iter()
            .filter(|edge| !farm.fences().contains(edge))
            .collect();
        farm.plan(FarmPlan::Fence { edges }).unwrap().0
    }
    fn farm_with_pastures(count: usize) -> Farm {
        let mut farm = Farm::new();
        for cell in [c(2, 2), c(3, 2), c(4, 2)].into_iter().take(count) {
            farm = add_pasture(&farm, &[cell]);
        }
        farm
    }
    fn farm_with_planted_fields() -> Farm {
        let (farm, _) = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![c(3, 2), c(4, 2)],
            })
            .unwrap();
        farm.plan(FarmPlan::Sow {
            plantings: vec![
                Planting {
                    site: (c(3, 2)).into(),
                    crop: Crop::Grain,
                },
                Planting {
                    site: (c(4, 2)).into(),
                    crop: Crop::Vegetable,
                },
            ],
        })
        .unwrap()
        .0
    }
    #[test]
    fn pi_field_shelter_houses_one_real_child_who_only_works_on_the_four_printed_spaces() {
        let mut game = fixture();
        let shelter = CardId::ShelterInTheField;
        game.state.card_table =
            CardTable::new([vec![shelter], vec![], vec![], vec![], vec![]]).unwrap();
        let cost = CostChoice::ResourceAlternative {
            goods: goods(&[(Good::Clay, 3), (Good::Reed, 1)]),
        };
        assert!(
            game.card_choices_for_card_at(0, "major_or_minor", shelter)
                .is_empty()
        );
        game.state.players[0].farm = farm_with_planted_fields();
        acquire(&mut game, shelter, cost);
        assert_eq!(game.state.players[0].family_count(), 2);
        assert_eq!(game.vacant_family_rooms(0), 1);
        game.state.current_player = Some(0);
        game.state.round = 5;
        crate::set_current_round_space_for_test(&mut game, "family_growth_then_minor");
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "family_growth_then_minor".into(),
            },
        );
        run_until(&mut game, |g| {
            g.state.players[0].field_shelter_resident.is_some()
        });
        assert_eq!(game.state.players[0].field_shelter_resident, Some(2));
        assert!(game.state.players[0].newborns.contains(&2));
        assert_eq!(game.state.players[0].family_count(), 3);
        assert_eq!(game.vacant_family_rooms(0), 0);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        let mut game: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        let farm = &game.state.players[0].farm;
        let room = farm.legal_room_cells()[0];
        game.state.players[0].farm = farm
            .plan(FarmPlan::Build {
                rooms: vec![room],
                stables: vec![],
            })
            .unwrap()
            .0;
        assert_eq!(game.vacant_family_rooms(0), 1);
        assert_eq!(game.state.players[0].field_shelter_resident, Some(2));
        let worker = WorkerRef::Family { index: 2 };
        game.state.current_player = Some(0);
        game.state.players[0].newborns.remove(&2);
        game.state.players[0].workers[2] = None;
        for (seat, space) in [
            (1, "grain_seeds"),
            (2, "vegetable"),
            (3, "plow_field"),
            (4, "sow_and_bake"),
        ] {
            if !game.state.spaces.iter().any(|action| action.id == space) {
                game.state.spaces.push(round_space(space));
            }
            game.state.players[seat].workers[0] = Some(space.into());
        }
        assert!(!game.has_work_turn_opportunity(0));
        assert!(!game.card_person_eligible(0, worker, CardId::GoldenEarring));
        assert!(game.placement_permission(0, worker, "forest").is_err());
        game.state.players[1].workers[0] = None;
        let collect = Command::Place {
            player: 0,
            worker: 2,
            space: "grain_seeds".into(),
        };
        assert!(game.legal_actions().contains(&collect));
        let grain = game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0);
        apply(&mut game, collect);
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Grain),
            Some(&(grain + 1))
        );
    }

    #[test]
    fn fr_reformer_houses_one_animal_per_physical_occupation_even_when_academic_counts_twice() {
        use crate::farm::{Animal, AnimalPen, AnimalPlacement};
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            vec![CardId::Academic, CardId::Reformer],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        setup_owned(&mut game, CardId::Academic);
        game.state.players[0].inventory.insert(Good::Food, 1);
        acquire_at(
            &mut game,
            "occupation",
            CardId::Reformer,
            CostChoice::Resources,
        );
        game.state.current_player = Some(0);
        let animals = [Animal::Sheep, Animal::Boar, Animal::Cattle];
        for animal in animals {
            game.state.players[0].inventory.insert(animal.good(), 1);
        }
        game.invalidate_housing(0);
        let pen0 = AnimalPen::PlayedOccupation { position: 0 };
        let pen1 = AnimalPen::PlayedOccupation { position: 1 };
        let pens = [AnimalPen::House {}, pen0, pen1];
        assert_eq!(
            game.effective_animal_capacities(0)
                .iter()
                .map(|cap| cap.pen)
                .collect::<Vec<_>>(),
            pens
        );
        let plan = crate::livestock::HousingPlan {
            placements: pens
                .into_iter()
                .zip(animals)
                .map(|(pen, animal)| AnimalPlacement {
                    pen,
                    animal,
                    count: 1,
                })
                .collect(),
            released: Inventory::new(),
        };
        apply(&mut game, Command::ChooseHousing { player: 0, plan });
        run_until(&mut game, |g| !g.state.players[0].housing_pending);
        assert_eq!(game.state.players[0].housing.len(), 3);
        game.state
            .card_table
            .discard_owned_card(0, CardId::Academic);
        game.invalidate_housing(0);
        assert!(game.state.players[0].housing_pending);
        assert_eq!(
            game.effective_animal_capacities(0)
                .iter()
                .map(|cap| cap.pen)
                .collect::<Vec<_>>(),
            [AnimalPen::House {}, pen1]
        );
    }

    #[test]
    fn each_of_the_ten_majors_activates_through_staged_card_play() {
        for card in CardId::ALL
            .into_iter()
            .filter(|&card| cards::metadata(card).kind == cards::CardKind::MajorImprovement)
        {
            let mut game = fixture();
            assert_eq!(
                game.state
                    .spaces
                    .iter()
                    .find(|space| space.id == "major_or_minor")
                    .unwrap()
                    .implementation,
                ImplementationStatus::Partial {
                    supported_branch: "ten_majors_and_supported_minors".into(),
                    unsupported_branches: vec!["remaining_minors".into()]
                }
            );
            let initial = game.state.players[0].inventory.clone();
            let quote = cards::quote_play(
                card,
                &cards::PlayContext {
                    inventory: &initial,
                    owned_cards: &[],
                    occupations: 0,
                    other_player_occupations: &[],
                    farm: cards::FarmFacts::default(),
                    occupation_food_cost: None,
                    round: 1,
                },
                CostChoice::Resources,
            )
            .unwrap();
            acquire(&mut game, card, CostChoice::Resources);
            assert!(game.state.card_table.owned(0).unwrap().contains(&card));
            assert!(!game.state.card_table.major_supply().contains(&card));
            for (good, cost) in quote.pay {
                assert_eq!(
                    game.state.players[0]
                        .inventory
                        .get(&good)
                        .copied()
                        .unwrap_or(0),
                    initial[&good] - cost
                );
            }
            assert_eq!(
                game.state
                    .trace
                    .iter()
                    .filter(|entry| entry
                        .operation
                        .as_ref()
                        .is_some_and(|op| op.target == "card-play")
                        && entry.boundary == Some(Boundary::After))
                    .count(),
                1
            );
        }
    }

    #[test]
    fn end_score_provider_play_uses_normal_card_receipt_lifecycle() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Reeve],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory.insert(Good::Food, 10);
        let wood_before = game.state.players[0]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0);

        acquire_at(
            &mut game,
            "occupation",
            CardId::Reeve,
            CostChoice::Resources,
        );

        assert_eq!(
            game.state.players[0].inventory[&Good::Wood],
            wood_before + 4
        );
        assert!(game.state.lifecycle_trace.iter().any(|event| {
            matches!(
                &event.result,
                Some(LifecycleResult::ImmediateCardReceipt {
                    card,
                    goods: received,
                    ..
                })
                    if *card == CardId::Reeve
                        && received == &goods(&[(Good::Wood, 4)])
            )
        }));
    }

    #[test]
    fn priest_card_body_checks_the_resolved_two_room_clay_house() {
        for (extra_room, receives_goods) in [(false, true), (true, false)] {
            let mut game = fixture();
            game.state.card_table = crate::card_table::CardTable::new([
                vec![CardId::Priest],
                vec![],
                vec![],
                vec![],
                vec![],
            ])
            .unwrap();
            let (clay_house, _) = Farm::new()
                .plan(FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial,
                })
                .unwrap();
            game.state.players[0].farm = if extra_room {
                clay_house
                    .plan(FarmPlan::Build {
                        rooms: vec![c(2, 0)],
                        stables: vec![],
                    })
                    .unwrap()
                    .0
            } else {
                clay_house
            };
            game.state.players[0].inventory.insert(Good::Food, 10);
            let before = game.state.players[0].inventory.clone();

            acquire_at(
                &mut game,
                "occupation",
                CardId::Priest,
                CostChoice::Resources,
            );

            let receipt = goods(&[(Good::Clay, 4), (Good::Reed, 3), (Good::Stone, 2)]);
            assert_eq!(
                game.state.lifecycle_trace.iter().any(|event| {
                    matches!(
                        &event.result,
                        Some(LifecycleResult::ImmediateCardReceipt { card, goods, .. })
                            if *card == CardId::Priest && goods == &receipt
                    )
                }),
                receives_goods
            );
            for (&good, &amount) in &receipt {
                assert_eq!(
                    game.state.players[0].inventory[&good],
                    before[&good] + if receives_goods { amount } else { 0 }
                );
            }
        }
    }

    #[test]
    fn nl_investor_discards_once_and_buys_at_most_two_majors_for_one_food_each() {
        let card = CardId::Investor;
        let private_hand = [CardId::Woodcutter, CardId::Field];
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            [vec![card], private_hand.to_vec()].concat(),
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Food, 3)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card,
                cost: CostChoice::Resources,
            },
        );
        let choosing_major = |game: &Game, index| {
            game.state.pending.as_ref().is_some_and(|pending| pending.stage == Stage::ActionChoice
                && matches!(pending.granted_action, Some(cards::GrantedAction::InvestorMajors { purchased }) if purchased == index))
        };
        run_until(&mut game, |game| choosing_major(game, 0));
        let mut decline = game.clone();
        apply(&mut decline, Command::FinishAction { player: 0 });
        run_until(&mut decline, |game| game.state.pending.is_none());
        assert_eq!(
            decline.state.card_table.hand(0).unwrap(),
            &private_hand.into()
        );
        assert_eq!(
            decline.state.players[0].inventory,
            goods(&[(Good::Food, 3)])
        );

        let buy = |game: &Game, major| {
            game.legal_actions().into_iter().find(|choice|
            matches!(choice, Command::ChooseCard { card, cost: CostChoice::Investor { .. }, .. } if *card == major)
        ).expect("Investor major option")
        };
        let first = buy(&game, CardId::Well);
        let recorded = game
            .record_decision(&first)
            .unwrap()
            .expect("recorded purchase");
        assert_eq!(recorded.resolve(&game).unwrap(), first);
        apply(&mut game, first);
        run_until(&mut game, |game| choosing_major(game, 1));
        assert!(game.state.card_table.hand(0).unwrap().is_empty());
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 2)]));
        assert!(
            game.state
                .card_table
                .reservations()
                .any(|reservation| reservation.source == CardId::Well)
        );

        let second = buy(&game, CardId::Joinery);
        apply(&mut game, second);
        run_until(&mut game, |game| game.state.pending.is_none());
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .is_superset(&[card, CardId::Well, CardId::Joinery].into())
        );
    }

    #[test]
    fn nl_field_messenger_draws_once_and_fences_only_that_cell_for_free() {
        let mut game = fixture();
        let card = CardId::FieldMessenger;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory.remove(&Good::Wood);
        let unused = game.state.players[0].farm.unused_cells();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card,
                cost: CostChoice::Resources,
            },
        );
        await_immediate_farm_choice(&mut game);
        let drawn = game
            .state
            .lifecycle_trace
            .iter()
            .filter_map(|event| match event.result {
                Some(LifecycleResult::FieldMessengerCell { cell }) => Some(cell),
                _ => None,
            })
            .collect::<Vec<_>>();
        let [cell] = drawn.as_slice() else {
            panic!("exactly one public draw")
        };
        assert!(unused.contains(cell));
        assert!(game.undo.is_none());

        let mut restored: Game =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        let other = unused.iter().copied().find(|other| other != cell).unwrap();
        let invalid = Command::ChooseFarm {
            player: 0,
            plan: FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![other],
            },
            room_costs: vec![],
            renovation_cost: None,
            wood_substitution: None,
            wood_carver: None,
            decline_hedge_keeper: false,
            construction_payment: None,
        };
        assert!(
            restored
                .apply("field-messenger-wrong-cell", invalid)
                .is_err()
        );
        let choices = restored.legal_actions();
        assert_eq!(
            choices
                .iter()
                .filter(|command| matches!(command, Command::ChooseFarm { .. }))
                .count(),
            3
        );
        assert!(choices.contains(&Command::FinishAction { player: 0 }));
        let fence = choices
            .into_iter()
            .find(|command| {
                matches!(
                    command,
                    Command::ChooseFarm {
                        plan: FarmPlan::Fence { .. },
                        ..
                    }
                )
            })
            .expect("free pasture is a legal choice");
        apply(&mut restored, fence);
        run_until(&mut restored, |game| game.state.pending.is_none());
        assert_eq!(
            restored.state.players[0].farm.pastures()[0].cells,
            [*cell].into()
        );
        assert_eq!(restored.state.players[0].inventory.get(&Good::Wood), None);
    }

    #[test]
    fn chief_additional_cost_is_paid_by_the_normal_occupation_action() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Chief],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory.insert(Good::Food, 10);
        let food_before = game.state.players[0].inventory[&Good::Food];

        acquire_at(
            &mut game,
            "occupation",
            CardId::Chief,
            CostChoice::Resources,
        );

        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            food_before - 2
        );
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Chief)
        );
    }
    #[test]
    fn flagon_reacts_to_another_players_well_with_separate_recipient_bundles() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![],
            vec![CardId::Flagon],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[1].inventory.insert(Good::Clay, 1);
        direct_play(&mut game, 1, CardId::Flagon, CostChoice::Resources);
        let food_before: Vec<_> = game
            .state
            .players
            .iter()
            .map(|player| player.inventory.get(&Good::Food).copied().unwrap_or(0))
            .collect();

        acquire(&mut game, CardId::Well, CostChoice::Resources);

        for (player, &before) in food_before.iter().enumerate() {
            let added = if player == 1 { 4 } else { 1 };
            assert_eq!(
                game.state.players[player]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0),
                before + added
            );
        }
        let receipts: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none())
            .filter_map(|event| match &event.result {
                Some(LifecycleResult::AbilityReceipt {
                    bundle_id,
                    source,
                    goods,
                    ..
                }) if source.card() == CardId::Flagon => {
                    Some((event.actor, *bundle_id, goods.clone()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(receipts.len(), PLAYER_COUNT);
        assert_eq!(
            receipts.iter().map(|receipt| receipt.0).collect::<Vec<_>>(),
            vec![Some(1), Some(0), Some(2), Some(3), Some(4)]
        );
        assert_eq!(
            receipts
                .iter()
                .map(|receipt| receipt.1)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            PLAYER_COUNT
        );
    }
    #[test]
    fn flagon_immediate_receipt_requires_a_well_and_counts_both_rebuilt_cards() {
        let mut no_well = fixture();
        no_well.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Flagon],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        let food_before: Vec<_> = no_well
            .state
            .players
            .iter()
            .map(|player| player.inventory.get(&Good::Food).copied().unwrap_or(0))
            .collect();
        acquire(&mut no_well, CardId::Flagon, CostChoice::Resources);
        assert_eq!(
            no_well
                .state
                .players
                .iter()
                .map(|player| player.inventory.get(&Good::Food).copied().unwrap_or(0))
                .collect::<Vec<_>>(),
            food_before
        );
        assert!(!no_well.state.lifecycle_trace.iter().any(|event| {
            matches!(
                event.result,
                Some(LifecycleResult::ImmediateCardReceipt {
                    card: CardId::Flagon,
                    ..
                })
            )
        }));

        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::VillageWell, CardId::Flagon],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        direct_play(&mut game, 0, CardId::Well, CostChoice::Resources);
        direct_play(
            &mut game,
            0,
            CardId::VillageWell,
            CostChoice::ReturnImprovement { card: CardId::Well },
        );
        direct_play(&mut game, 0, CardId::Well, CostChoice::Resources);
        let food_before: Vec<_> = game
            .state
            .players
            .iter()
            .map(|player| player.inventory.get(&Good::Food).copied().unwrap_or(0))
            .collect();

        acquire(&mut game, CardId::Flagon, CostChoice::Resources);

        for (player, &before) in food_before.iter().enumerate() {
            let added = if player == 0 { 8 } else { 2 };
            assert_eq!(
                game.state.players[player]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0),
                before + added
            );
        }
        let receipts: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none())
            .filter_map(|event| match &event.result {
                Some(LifecycleResult::ImmediateCardReceipt { card, goods, .. })
                    if *card == CardId::Flagon =>
                {
                    Some((event.actor, goods.clone()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(receipts.len(), PLAYER_COUNT);
        assert_eq!(receipts[0], (Some(0), goods(&[(Good::Food, 8)])));
        assert!(
            receipts[1..]
                .iter()
                .all(|receipt| receipt.1 == goods(&[(Good::Food, 2)]))
        );
    }
    #[test]
    fn guildmaster_reacts_after_a_matching_card_and_uses_one_immediate_bundle() {
        let mut triggered = fixture();
        triggered.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Guildmaster],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        direct_play(
            &mut triggered,
            0,
            CardId::Guildmaster,
            CostChoice::Resources,
        );
        let wood_before = triggered.state.players[0]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0);
        acquire(&mut triggered, CardId::Joinery, CostChoice::Resources);
        assert_eq!(
            triggered.state.players[0]
                .inventory
                .get(&Good::Wood)
                .copied()
                .unwrap_or(0),
            wood_before - 2 + 4
        );
        assert!(triggered.state.lifecycle_trace.iter().any(|event| {
            matches!(
                &event.result,
                Some(LifecycleResult::AbilityReceipt {
                    source,
                    goods: received,
                    ..
                })
                    if source.card() == CardId::Guildmaster
                        && received == &goods(&[(Good::Wood, 4)])
            )
        }));

        let mut immediate = fixture();
        immediate.state.card_table = crate::card_table::CardTable::new([
            vec![
                CardId::Sawmill,
                CardId::Cabinetmaker,
                CardId::Potter,
                CardId::Basketmaker,
                CardId::Guildmaster,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [
            CardId::Joinery,
            CardId::Sawmill,
            CardId::Joinery,
            CardId::Pottery,
            CardId::BasketmakersWorkshop,
            CardId::Cabinetmaker,
            CardId::Potter,
            CardId::Basketmaker,
        ] {
            let cost = if card == CardId::Sawmill {
                CostChoice::ReturnImprovement {
                    card: CardId::Joinery,
                }
            } else {
                CostChoice::Resources
            };
            direct_play(&mut immediate, 0, card, cost);
        }
        immediate.state.players[0].inventory.insert(Good::Food, 10);
        let before = immediate.state.players[0].inventory.clone();
        acquire_at(
            &mut immediate,
            "occupation",
            CardId::Guildmaster,
            CostChoice::Resources,
        );
        assert_eq!(
            immediate.state.players[0].inventory[&Good::Wood],
            before[&Good::Wood] + 6
        );
        assert_eq!(
            immediate.state.players[0].inventory[&Good::Clay],
            before[&Good::Clay] + 4
        );
        assert_eq!(
            immediate.state.players[0].inventory[&Good::Reed],
            before[&Good::Reed] + 4
        );
        let receipts: Vec<_> = immediate
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none())
            .filter_map(|event| match &event.result {
                Some(LifecycleResult::ImmediateCardReceipt { card, goods, .. })
                    if *card == CardId::Guildmaster =>
                {
                    Some(goods.clone())
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            receipts,
            vec![goods(&[(Good::Wood, 6), (Good::Clay, 4), (Good::Reed, 4),])]
        );
    }
    #[test]
    fn charcoal_burner_reacts_to_the_completed_play_of_a_bread_icon_improvement() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new(std::array::from_fn(|player| {
            if player == 1 {
                vec![CardId::CharcoalBurner]
            } else {
                vec![]
            }
        }))
        .unwrap();
        let prepared = game
            .state
            .card_table
            .prepare_play(
                1,
                CardId::CharcoalBurner,
                &game.state.players[1].inventory,
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let activation_id = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation_id)
            .unwrap();
        let wood_before = game.state.players[1]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0);
        let food_before = game.state.players[1]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);

        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "major_or_minor".into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::CookingHearth4,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |game| game.timing_observation().is_some());

        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "card-play");
        assert_eq!(timing.boundary, Boundary::After);
        assert_eq!(timing.player, 1);
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::CharcoalBurner);
        assert_eq!(
            timing.choices[0].effect,
            TimingEffect::Receive {
                goods: goods(&[(Good::Food, 1), (Good::Wood, 1)])
            }
        );
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 1,
                key: timing.choices[0].key,
            },
        );
        run_until(&mut game, |game| game.state.pending.is_none());

        assert_eq!(
            game.state.players[1].inventory[&Good::Wood],
            wood_before + 1
        );
        assert_eq!(
            game.state.players[1].inventory[&Good::Food],
            food_before + 1
        );
    }
    #[test]
    fn z_dance_zero_food_receives_before_fee_and_returns_before_card_after() {
        let dance = CardId::try_from(103334).unwrap();
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![dance, CardId::Tanner],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        activate_from_hand(&mut game, CardId::Tanner);
        game.state.players[0].inventory = Inventory::new();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        run_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        assert!(game.card_choices(0).contains(&Command::ChooseCard {
            player: 0,
            card: dance,
            cost: CostChoice::Resources
        }));
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: dance,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::CardPaymentBody)
                && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&4));
        assert!(game.state.card_table.hand(0).unwrap().contains(&dance));
        apply(&mut game, Command::Advance);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
        run_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::CardAfter)
        });
        assert!(game.state.card_table.hand(0).unwrap().contains(&dance));
        assert!(!game.state.card_table.owned(0).unwrap().contains(&dance));
        assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 1);
    }

    #[test]
    fn z_dance_writing_desk_reuses_the_same_hand_card_and_receives_twice() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![
                CardId::DanceInstructor,
                CardId::Tanner,
                CardId::BasinMaker,
                CardId::WritingDesk,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [CardId::Tanner, CardId::BasinMaker, CardId::WritingDesk] {
            activate_from_hand(&mut game, card);
        }
        game.state.players[0].inventory = Inventory::new();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        run_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::DanceInstructor,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |g| {
            g.timing_observation().is_some_and(|o| {
                o.choices
                    .iter()
                    .any(|c| c.source_card == CardId::WritingDesk)
            })
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
        assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
        assert!(
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::DanceInstructor)
        );
        let key = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|c| c.source_card == CardId::WritingDesk)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        run_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.space == "card_grant" && p.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::DanceInstructor,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&5));
        assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
        assert_eq!(
            game.state.card_table.hand(0).unwrap(),
            &[CardId::DanceInstructor].into_iter().collect()
        );
        assert_eq!(
            game.state
                .trace
                .iter()
                .filter(|e| e.boundary == Some(Boundary::After)
                    && e.card
                        .as_ref()
                        .is_some_and(|fact| fact.card == CardId::DanceInstructor
                            && fact
                                .result
                                .as_ref()
                                .is_some_and(|result| result.returned_to_own_hand)))
                .count(),
            2
        );
    }

    #[test]
    fn z_dance_normal_e_z_deal_receipt_source_save_retry_undo_and_public_record() {
        let seed = (0..300)
            .find(|&seed| {
                crate::setup::deal_cards_from_pool(seed, &[Deck::E, Deck::Z], None)
                    .unwrap()
                    .hands[0]
                    .contains(&CardId::DanceInstructor)
            })
            .unwrap();
        let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::Z]).unwrap();
        let before = game.state.clone();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        run_until(&mut game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::DanceInstructor,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |g| {
            g.state.lifecycle.front().is_some_and(|step| {
                step.event.boundary.is_none()
                    && matches!(
                        step.effect,
                        rounds::LifecycleEffect::ReceiveSelfBeforePayment { .. }
                    )
            })
        });
        let serialized = serde_json::to_value(&game).unwrap();
        let mut restored: Game = serde_json::from_value(serialized).unwrap();
        restored.validate().unwrap();
        let mut wrong_source = game.clone();
        wrong_source.state.pending.as_mut().unwrap().card_event_id = Some(u64::MAX);
        let wrong_before = wrong_source.clone();
        assert!(
            wrong_source
                .apply("dance-wrong-source", Command::Advance)
                .is_err()
        );
        assert_eq!(wrong_source, wrong_before);
        let mut after_payment = game.clone();
        after_payment
            .state
            .pending
            .as_mut()
            .unwrap()
            .card_payment_event_id = Some(u64::MAX);
        let after_payment_before = after_payment.clone();
        assert!(
            after_payment
                .apply("dance-after-payment-source", Command::Advance)
                .is_err()
        );
        assert_eq!(after_payment, after_payment_before);
        let accepted = game.apply("dance-receipt-body", Command::Advance).unwrap();
        assert_eq!(
            game.apply("dance-receipt-body", Command::Advance).unwrap(),
            accepted
        );
        assert_eq!(
            restored
                .apply("dance-receipt-body", Command::Advance)
                .unwrap(),
            accepted
        );
        run_until(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        run_until(&mut restored, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        game.validate().unwrap();
        assert_eq!(game, restored);
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            before.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                + 4
        );
        assert!(
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::DanceInstructor)
        );
        assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 0);
        assert_eq!(game.record().replay().unwrap().game().state, game.state);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
    }

    #[test]
    fn occupation_before_receipts_are_offered_and_pay_for_the_play() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![
                CardId::Patron,
                CardId::StorehouseClerk,
                CardId::Weaver,
                CardId::Bookshelf,
                CardId::Outrider,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [
            CardId::Patron,
            CardId::StorehouseClerk,
            CardId::Weaver,
            CardId::Bookshelf,
        ] {
            activate_from_hand(&mut game, card);
        }
        game.state.players[0].inventory.insert(Good::Food, 0);

        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        assert!(game.card_choices(0).contains(&Command::ChooseCard {
            player: 0,
            card: CardId::Outrider,
            cost: CostChoice::Resources,
        }));
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::Outrider,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |game| game.timing_observation().is_some());

        for expected in [CardId::Bookshelf, CardId::Patron] {
            let timing = game.timing_observation().unwrap();
            assert_eq!(timing.operation.target, "card-play");
            assert_eq!(timing.boundary, Boundary::Before);
            assert_eq!(timing.player, 0);
            assert_eq!(
                timing.choices.len(),
                2 - usize::from(expected == CardId::Patron)
            );
            let choice = timing
                .choices
                .iter()
                .find(|choice| choice.source_card == expected)
                .unwrap();
            apply(
                &mut game,
                Command::ChooseEffect {
                    player: 0,
                    key: choice.key,
                },
            );
            run_until(&mut game, |game| {
                game.timing_observation().is_some() || game.state.pending.is_none()
            });
        }
        run_until(&mut game, |game| game.state.pending.is_none());
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Outrider)
        );
        assert_eq!(game.state.players[0].inventory[&Good::Food], 4);
    }

    #[test]
    fn fr_lemon_trader_uses_two_exchanges_across_both_crops_with_distinct_vegetable_outputs() {
        let mut game = fixture();
        let card = CardId::LemonTrader;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        direct_play(&mut game, 0, card, CostChoice::Resources);
        game.state.players[0].inventory = goods(&[(Good::Grain, 2), (Good::Vegetable, 2)]);

        let definition = cards::card(card).unwrap();
        let exchange = |in_good, expected: Inventory| {
            let recipe_index = definition
                .conversions
                .iter()
                .position(|recipe| {
                    recipe.input_per_unit == goods(&[(in_good, 1)])
                        && recipe.output_per_unit == expected
                })
                .unwrap();
            Command::ConvertCard {
                player: 0,
                card,
                recipe_index,
                units: 1,
            }
        };
        assert_eq!(
            definition
                .conversions
                .iter()
                .filter(|recipe| {
                    recipe.input_per_unit.contains_key(&Good::Vegetable)
                        && recipe.output_per_unit.len() == 2
                        && recipe
                            .output_per_unit
                            .values()
                            .all(|&quantity| quantity == 1)
                })
                .count(),
            6
        );
        let grain_exchange = exchange(Good::Grain, goods(&[(Good::Wood, 1)]));
        let vegetable_exchange =
            exchange(Good::Vegetable, goods(&[(Good::Clay, 1), (Good::Stone, 1)]));
        for command in [grain_exchange.clone(), vegetable_exchange.clone()] {
            assert!(game.legal_actions().contains(&command));
            apply(&mut game, command);
            run_until(&mut game, |game| game.state.lifecycle.is_empty());
        }
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[
                (Good::Grain, 1),
                (Good::Vegetable, 1),
                (Good::Wood, 1),
                (Good::Clay, 1),
                (Good::Stone, 1),
            ])
        );
        assert!(!game.legal_actions().contains(&grain_exchange));
        assert!(!game.legal_actions().contains(&vegetable_exchange));
    }

    #[test]
    fn politician_shares_one_round_budget_between_directions() {
        let mut game = fixture();
        let card = CardId::Politician;
        assert!(matches!(cards::on_play(card, 1).unwrap().as_slice(),
            [cards::Effect::Receive { goods: granted, .. }] if *granted == goods(&[(Good::Stone, 1)])
        ));
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory = goods(&[(Good::Stone, 1)]);
        activate_from_hand(&mut game, card);
        let exchange = |recipe_index| Command::ConvertCard {
            player: 0,
            card,
            recipe_index,
            units: 1,
        };
        for recipe in [1, 0] {
            apply(&mut game, exchange(recipe));
            run_until(&mut game, |game| game.state.lifecycle.is_empty());
        }
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Stone, 1)]));
        assert!(!game.legal_actions().contains(&exchange(1)));
        assert!(
            game.apply("third-politician-exchange", exchange(1))
                .is_err()
        );

        game.state.round += 1;
        game.state.round_context.round_id = game.allocate_id().unwrap();
        assert!(game.legal_actions().contains(&exchange(1)));
        apply(&mut game, exchange(1));
        run_until(&mut game, |game| game.state.lifecycle.is_empty());
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Reed, 1)]));
    }

    #[test]
    fn mailman_delivers_four_distinct_lots_and_funds_the_buyers_action() {
        let mut game = fixture();
        let card = CardId::Mailman;
        game.state.card_table =
            CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
        game.state.players[0].inventory.insert(Good::Food, 3);
        game.state.players[1].inventory = goods(&[(Good::Food, 1), (Good::Stone, 3)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        run_until(&mut game, |game| {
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
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |game| {
            game.immediate_card_choice_observation().is_some()
        });
        for (good, space) in [
            (Good::Wood, "major_or_minor"),
            (Good::Clay, "forest"),
            (Good::Reed, "fishing"),
            (Good::Stone, "day_laborer"),
        ] {
            let command = |space: &str| Command::ChooseImmediateCardEffect {
                player: 0,
                source_card: card,
                option: ImmediateCardOption::PlaceMail {
                    good,
                    space: space.into(),
                },
            };
            if good != Good::Wood {
                assert!(!game.legal_actions().contains(&command("major_or_minor")));
            }
            apply(&mut game, command(space));
        }
        run_until(&mut game, |game| game.state.pending.is_none());
        assert_eq!(game.card_observation(1).mail_lots.len(), 4);
        let owner_food = game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        let place = Command::Place {
            player: 1,
            worker: 0,
            space: "major_or_minor".into(),
        };
        let mut decline = game.clone();
        decline.state.players[1].inventory.insert(Good::Wood, 1);
        apply(&mut decline, place.clone());
        run_until(&mut decline, |game| game.timing_observation().is_some());
        apply(&mut decline, Command::FinishTiming { player: 1 });
        assert_eq!(decline.card_observation(1).mail_lots.len(), 4);
        assert_eq!(decline.state.players[1].inventory[&Good::Food], 1);

        assert!(game.legal_actions().contains(&place));
        apply(&mut game, place);
        run_until(&mut game, |game| game.timing_observation().is_some());
        let offer = game.timing_observation().unwrap();
        assert_eq!(offer.boundary, Boundary::Before);
        assert_eq!(offer.player, 1);
        assert!(matches!(
            offer.choices[0].effect,
            TimingEffect::BuyMail { .. }
        ));
        assert!(
            !game
                .legal_actions()
                .contains(&Command::FinishTiming { player: 1 })
        );
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 1,
                key: offer.choices[0].key,
            },
        );
        run_until(&mut game, |game| game.state.lifecycle.is_empty());
        assert_eq!(game.state.players[0].inventory[&Good::Food], owner_food + 1);
        assert_eq!(game.state.players[1].inventory.get(&Good::Food), None);
        assert_eq!(game.state.players[1].inventory[&Good::Wood], 2);
        assert_eq!(game.card_observation(0).mail_lots.len(), 3);

        apply(
            &mut game,
            Command::ChooseCard {
                player: 1,
                card: CardId::Well,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |game| game.state.pending.is_none());
        assert_eq!(game.state.players[1].inventory, goods(&[(Good::Wood, 1)]));
    }

    #[test]
    fn remodeler_requotes_normal_renovation_and_preserves_clay_starters_fixed_payment() {
        let card = CardId::Remodeler;
        let stable = farm::CellId::new(2, 0).unwrap();
        let choice = crate::remodeling::RemodelChoice {
            stable,
            room: stable,
        };
        for (clay_starter, village_school) in [(false, false), (true, false), (false, true)] {
            let mut game = fixture();
            let mut hand = vec![card];
            if clay_starter {
                hand.push(CardId::ClayStarter);
            }
            if village_school {
                hand.extend([CardId::VillageSchool, CardId::Spices]);
            }
            game.state.card_table = CardTable::new([hand, vec![], vec![], vec![], vec![]]).unwrap();
            activate_from_hand(&mut game, card);
            if village_school {
                activate_from_hand(&mut game, CardId::VillageSchool);
            }
            game.state.players[0].farm = Farm::new()
                .plan(farm::FarmPlan::Build {
                    rooms: vec![],
                    stables: vec![stable],
                })
                .unwrap()
                .0;
            game.state.players[0].inventory = if clay_starter {
                goods(&[(Good::Food, 3)])
            } else if village_school {
                goods(&[(Good::Clay, 2), (Good::Reed, 1)])
            } else {
                goods(&[(Good::Clay, 3), (Good::Reed, 1)])
            };
            let space = if clay_starter {
                "occupation"
            } else {
                "renovate_then_improvement"
            };
            if !clay_starter {
                crate::schedule_round_space_for_test(&mut game, space);
                game.state.spaces.push(round_space(space));
            }
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: space.into(),
                },
            );
            run_until(&mut game, |game| {
                game.state
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.stage == Stage::ActionChoice)
            });
            if clay_starter {
                apply(
                    &mut game,
                    Command::ChooseCard {
                        player: 0,
                        card: CardId::ClayStarter,
                        cost: CostChoice::Resources,
                    },
                );
                run_until(&mut game, |game| {
                    game.state.pending.as_ref().is_some_and(|p| {
                        p.stage == Stage::ActionChoice
                            && matches!(
                                p.granted_action,
                                Some(cards::GrantedAction::RenovateAtFixedCost { .. })
                            )
                    })
                });
            }
            let renovate = game
                .legal_actions()
                .into_iter()
                .find(|command| {
                    matches!(
                        command,
                        Command::ChooseFarm {
                            plan: farm::FarmPlan::Renovate { .. },
                            ..
                        }
                    )
                })
                .unwrap();
            if !clay_starter && !village_school {
                let mut unaffordable = game.clone();
                unaffordable.state.players[0]
                    .inventory
                    .insert(Good::Clay, 2);
                apply(&mut unaffordable, renovate.clone());
                run_until(&mut unaffordable, |game| {
                    game.state.players[0].farm.material() == farm::HouseMaterial::Clay
                });
                assert!(
                    unaffordable.state.players[0]
                        .farm
                        .stables()
                        .contains(&stable)
                );
            }

            let food_before = game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0);
            apply(&mut game, renovate);
            run_until(&mut game, |game| game.timing_observation().is_some());
            let timing = game.timing_observation().unwrap();
            assert_eq!(timing.operation.target, "house-renovate");
            assert_eq!(timing.boundary, Boundary::Before);
            apply(
                &mut game,
                Command::ChooseEffectOption {
                    player: 0,
                    key: timing.choices[0].key,
                    option: EffectOption::RemodelBeforeRenovation { choice },
                },
            );
            if village_school {
                run_until(&mut game, |game| game.timing_observation().is_some());
                let timing = game.timing_observation().unwrap();
                assert_eq!(timing.operation.target, "goods-pay");
                let school = timing
                    .choices
                    .iter()
                    .find(|choice| choice.source_card == CardId::VillageSchool)
                    .unwrap();
                apply(
                    &mut game,
                    Command::ChooseEffectOption {
                        player: 0,
                        key: school.key,
                        option: EffectOption::VillageSchoolDiscount {
                            position: 0,
                            resource: Good::Clay,
                        },
                    },
                );
            }
            run_until(&mut game, |game| {
                game.state.players[0].farm.material() == farm::HouseMaterial::Clay
            });
            assert_eq!(game.state.players[0].farm.room_count(), 3);
            assert!(game.state.players[0].farm.stables().is_empty());
            let expected = if clay_starter {
                goods(&[(Good::Food, food_before - 1)])
            } else {
                Inventory::new()
            };
            assert_eq!(game.state.players[0].inventory, expected);
        }
    }

    #[test]
    fn livestock_keeper_live_stock_selects_the_play_receipt() {
        let card = CardId::LivestockKeeper;
        for (boar, received) in [(0, Good::Boar), (1, Good::Cattle)] {
            let mut game = fixture();
            game.state.card_table =
                CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
            game.state.players[0].inventory = goods(&[(Good::Food, 3), (Good::Boar, boar)]);
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: "occupation".into(),
                },
            );
            run_until(&mut game, |game| {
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
                    cost: CostChoice::Resources,
                },
            );
            run_until(&mut game, |game| {
                game.state.players[0].inventory.get(&received) == Some(&1)
            });
            assert_eq!(game.state.players[0].inventory[&received], 1);
            assert_eq!(game.state.players[0].inventory[&Good::Boar], 1);
        }
    }

    #[test]
    fn bargaining_baker_and_village_school_fund_the_same_oven_and_bake() {
        let card = CardId::BargainingBaker;
        let mut game = fixture();
        let school = CardId::VillageSchool;
        game.state.card_table = CardTable::new([
            vec![card, school, CardId::Spices],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        activate_from_hand(&mut game, card);
        activate_from_hand(&mut game, school);
        game.state.players[0].inventory = goods(&[(Good::Clay, 2)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "major_or_minor".into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        let oven = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(
                    command,
                    Command::ChooseCard {
                        card: CardId::ClayOven,
                        cost: CostChoice::ResourceReduction { goods: reduced, .. },
                        ..
                    } if reduced == &goods(&[(Good::Clay, 1)])
                )
            })
            .expect("the chosen discount buys the Clay Oven");
        apply(&mut game, oven);
        run_until(&mut game, |game| game.timing_observation().is_some());
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.boundary, Boundary::Before);
        assert_eq!(timing.choices[0].source_card, card);
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: timing.choices[0].key,
            },
        );
        run_until(&mut game, |game| game.timing_observation().is_some());
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "goods-pay");
        assert_eq!(timing.choices[0].source_card, school);
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key: timing.choices[0].key,
                option: EffectOption::VillageSchoolDiscount {
                    position: 0,
                    resource: Good::Stone,
                },
            },
        );
        run_until(&mut game, |game| game.baking_observation().is_some());
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Grain, 1)]));
        assert!(game.legal_actions().iter().any(|command| matches!(
            command,
            Command::BeginBake {
                card: CardId::ClayOven,
                units: 1,
                ..
            }
        )));
    }

    #[test]
    fn branch_collector_funds_the_discounted_improvement_payment() {
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            vec![
                CardId::BranchCollector,
                CardId::Bricklayer,
                CardId::Flagon,
                CardId::VillageSchool,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        activate_from_hand(&mut game, CardId::BranchCollector);
        activate_from_hand(&mut game, CardId::Bricklayer);
        game.state.players[0].inventory = goods(&[(Good::Stone, 3)]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "major_or_minor".into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        let play = |card| Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        let mut discounted = game.clone();
        apply(&mut discounted, play(CardId::Flagon));
        run_until(&mut discounted, |game| game.state.pending.is_none());
        assert_eq!(
            discounted.state.players[0].inventory,
            goods(&[(Good::Stone, 3)])
        );

        let mut combined = game.clone();
        combined.state.players[0].inventory = goods(&[(Good::Stone, 1), (Good::Reed, 1)]);
        activate_from_hand(&mut combined, CardId::VillageSchool);
        combined.state.players[0].inventory = goods(&[(Good::Stone, 2)]);
        assert!(combined.legal_actions().contains(&play(CardId::Well)));
        apply(&mut combined, play(CardId::Well));
        run_until(&mut combined, |game| game.timing_observation().is_some());
        let timing = combined.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "goods-pay");
        let school = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::VillageSchool)
            .expect("Village School can reduce the payment while preserving its stone cost");
        apply(
            &mut combined,
            Command::ChooseEffectOption {
                player: 0,
                key: school.key,
                option: EffectOption::VillageSchoolDiscount {
                    position: 0,
                    resource: Good::Stone,
                },
            },
        );
        resolve_branch_collector_receipt(&mut combined);
        run_until(&mut combined, |game| game.state.pending.is_none());
        assert!(combined.state.players[0].inventory.is_empty());
        assert!(combined.state.card_table.hand(0).unwrap().is_empty());
        assert!(
            combined
                .state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Well)
        );

        assert!(game.legal_actions().contains(&play(CardId::Well)));
        apply(&mut game, play(CardId::Well));
        resolve_branch_collector_receipt(&mut game);
        let mut undone = game.clone();
        apply(&mut undone, Command::Undo { player: 0 });
        assert_eq!(
            undone.state.players[0].inventory,
            goods(&[(Good::Stone, 3)])
        );
        run_until(&mut game, |game| game.state.pending.is_none());
        assert!(game.state.players[0].inventory.is_empty());
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Well)
        );
    }

    fn resolve_branch_collector_receipt(game: &mut Game) {
        run_until(game, |game| game.timing_observation().is_some());
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.boundary, Boundary::Before);
        assert_eq!(timing.operation.target, "goods-pay");
        assert_eq!(timing.choices[0].source_card, CardId::BranchCollector);
        let wood = game.state.players[0]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0);
        apply(
            game,
            Command::ChooseEffect {
                player: 0,
                key: timing.choices[0].key,
            },
        );
        run_until(game, |game| game.state.lifecycle.is_empty());
        assert_eq!(game.state.players[0].inventory[&Good::Wood], wood + 1);
    }

    #[test]
    fn delta_storage_shed_funds_one_missing_resource_for_a_minor_improvement() {
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            vec![CardId::StorageShed, CardId::Flagon, CardId::Crib],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![farm::CellId::new(4, 2).unwrap()],
            })
            .unwrap()
            .0;
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                CardId::StorageShed,
                &Inventory::new(),
                CostChoice::Resources,
                game.card_play_conditions_for(0, CardId::StorageShed, None),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        let farm = game.card_farm_facts_for_play(0, CardId::StorageShed);
        game.state
            .card_table
            .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
            .unwrap();
        game.state.players[0].inventory.clear();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        run_until(&mut game, |game| {
            game.legal_actions().iter().any(|cmd| {
                matches!(
                    cmd,
                    Command::ChooseCard {
                        card: CardId::Flagon,
                        ..
                    }
                )
            })
        });
        let play = |card| Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        assert!(!game.legal_actions().contains(&play(CardId::Crib)));
        apply(&mut game, play(CardId::Flagon));
        run_until(&mut game, |game| game.timing_observation().is_some());
        let timing = game.timing_observation().unwrap();
        let choice = timing
            .choices
            .iter()
            .find(|item| item.source_card == CardId::StorageShed)
            .unwrap();
        let options = |good| Command::ChooseEffectOption {
            player: 0,
            key: choice.key,
            option: crate::rule_actions::EffectOption::Receive {
                goods: goods(&[(good, 1)]),
            },
        };
        assert!(game.apply("unfunded-minor", options(Good::Stone)).is_err());
        apply(&mut game, options(Good::Clay));
        run_until(&mut game, |game| game.state.pending.is_none());
        assert!(
            game.state
                .card_table
                .active_owned(0)
                .unwrap()
                .contains(&CardId::Flagon)
        );
        assert!(!game.state.players[0].inventory.contains_key(&Good::Clay));
    }

    #[test]
    fn branch_collector_pays_once_for_a_multiple_room_extension() {
        let mut game = fixture();
        game.state.card_table = CardTable::new([
            vec![CardId::BranchCollector, CardId::ClaySupports],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        activate_from_hand(&mut game, CardId::BranchCollector);
        activate_from_hand(&mut game, CardId::ClaySupports);
        game.state.players[0].inventory = goods(&[(Good::Clay, 6), (Good::Reed, 3)]);
        let renovation = "renovate_then_improvement";
        crate::schedule_round_space_for_test(&mut game, renovation);
        game.state.spaces.push(round_space(renovation));
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: renovation.into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        let renovate = game
            .legal_actions()
            .into_iter()
            .find(|choice| {
                matches!(
                    choice,
                    Command::ChooseFarm {
                        plan: farm::FarmPlan::Renovate { .. },
                        ..
                    }
                )
            })
            .unwrap();
        apply(&mut game, renovate);
        resolve_branch_collector_receipt(&mut game);
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        apply(&mut game, Command::FinishAction { player: 0 });
        run_until(&mut game, |game| game.state.pending.is_none());

        game.state.current_player = Some(0);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 1,
                space: "build_rooms_or_stables".into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        let clay_supports = cards::RoomCostChoice::Card {
            card: CardId::ClaySupports,
        };
        let funded = game.legal_actions().into_iter().find(|choice| matches!(choice,
            Command::ChooseFarm { plan: farm::FarmPlan::Build { rooms, stables }, room_costs, .. }
                if rooms.len() == 2 && stables.is_empty() && room_costs == &[clay_supports; 2]
        )).expect("the first room pays with the received Wood");
        apply(&mut game, funded);
        resolve_branch_collector_receipt(&mut game);
        run_until(&mut game, |game| game.state.pending.is_none());
        assert_eq!(game.state.players[0].farm.room_count(), 4);
        assert!(game.state.players[0].inventory.is_empty());
    }

    #[test]
    fn engineer_receipt_precedes_and_funds_same_card_play_payment() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![
                CardId::Engineer,
                CardId::BoarBreeding,
                CardId::ArdennesForest,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        activate_from_hand(&mut game, CardId::Engineer);
        game.state.players[0].inventory.insert(Good::Food, 0);
        game.state.players[0].inventory.insert(Good::Clay, 5);

        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "major_or_minor".into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        let invalid = Command::ChooseCard {
            player: 0,
            card: CardId::ArdennesForest,
            cost: CostChoice::Resources,
        };
        assert!(!game.legal_actions().contains(&invalid));
        let before = game.state.clone();
        assert!(game.apply("invalid-card-before", invalid).is_err());
        assert_eq!(game.state, before);
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::BoarBreeding,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |game| game.timing_observation().is_some());
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "card-play");
        assert_eq!(timing.boundary, Boundary::Before);
        let choice = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::Engineer)
            .unwrap();
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: choice.key,
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::CardPaymentBody)
        });
        assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
        apply(&mut game, Command::Advance);
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            0
        );
        assert_eq!(
            game.state.pending.as_ref().unwrap().stage,
            Stage::CardPaymentAfter
        );
        apply(&mut game, Command::Advance);
        assert_eq!(game.state.pending.as_ref().unwrap().stage, Stage::CardBody);
        apply(&mut game, Command::Advance);
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::BoarBreeding)
        );
    }
    #[test]
    fn legal_card_choices_list_only_affordable_printed_alternatives() {
        let chicken_wood = goods(&[(Good::Wood, 2), (Good::Reed, 1)]);
        let chicken_clay = goods(&[(Good::Clay, 2), (Good::Reed, 1)]);
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new(std::array::from_fn(|player| {
            if player == 0 {
                vec![CardId::ChickenCoop]
            } else {
                vec![]
            }
        }))
        .unwrap();

        game.state.players[0].inventory = chicken_wood.clone();
        assert_eq!(
            offered_costs(&game, 0, CardId::ChickenCoop),
            vec![CostChoice::ResourceAlternative {
                goods: chicken_wood.clone()
            }]
        );
        game.state.players[0].inventory = chicken_clay.clone();
        assert_eq!(
            offered_costs(&game, 0, CardId::ChickenCoop),
            vec![CostChoice::ResourceAlternative {
                goods: chicken_clay.clone()
            }]
        );
        game.state.players[0].inventory =
            goods(&[(Good::Wood, 2), (Good::Clay, 2), (Good::Reed, 1)]);
        assert_eq!(
            offered_costs(&game, 0, CardId::ChickenCoop),
            vec![
                CostChoice::ResourceAlternative {
                    goods: chicken_wood
                },
                CostChoice::ResourceAlternative {
                    goods: chicken_clay
                }
            ]
        );
        game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Clay, 2)]);
        assert!(offered_costs(&game, 0, CardId::ChickenCoop).is_empty());
    }
    #[test]
    fn farm_snapshot_schedule_cards_play_through_game_and_resolve_due_receipts() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![
                CardId::ArdennesForest,
                CardId::AmusementPark,
                CardId::Orchard,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Clay, 5)]);
        assert!(offered_costs(&game, 0, CardId::ArdennesForest).is_empty());
        game.state.players[0].inventory = goods(&[(Good::Clay, 6)]);
        assert_eq!(
            offered_costs(&game, 0, CardId::ArdennesForest),
            vec![CostChoice::Resources]
        );

        assert!(offered_costs(&game, 0, CardId::AmusementPark).is_empty());
        game.state.players[0].farm = farm_with_pastures(3);
        assert_eq!(
            offered_costs(&game, 0, CardId::AmusementPark),
            vec![CostChoice::Resources]
        );

        let mut orchard = fixture();
        orchard.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Orchard],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        assert!(offered_costs(&orchard, 0, CardId::Orchard).is_empty());
        orchard.state.players[0].farm = farm_with_planted_fields();
        assert_eq!(
            offered_costs(&orchard, 0, CardId::Orchard),
            vec![CostChoice::Resources]
        );

        acquire(&mut game, CardId::AmusementPark, CostChoice::Resources);
        game.state.players[0].farm = Farm::new();
        let reservations = game
            .state
            .card_table
            .reservations()
            .filter(|reservation| reservation.source == CardId::AmusementPark)
            .map(|reservation| (reservation.round, reservation.goods.clone()))
            .collect::<Vec<_>>();
        assert_eq!(
            reservations,
            vec![
                (2, goods(&[(Good::Food, 1)])),
                (3, goods(&[(Good::Food, 1)])),
                (4, goods(&[(Good::Food, 1)])),
                (5, goods(&[(Good::Food, 1)])),
            ]
        );

        let food_before = game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |game| game.timing_observation().is_some());
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.round, 2);
        assert_eq!(timing.player, 0);
        assert_eq!(timing.choices[0].source_card, CardId::AmusementPark);
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: timing.choices[0].key,
            },
        );
        run_until(&mut game, |game| {
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                == food_before + 1
        });
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Food).copied(),
            Some(food_before + 1)
        );
    }

    #[test]
    fn plum_patch_snapshots_planted_fields_through_card_play_and_receives_at_round_start() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::PlumPatch],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].farm = farm_with_planted_fields();

        acquire(&mut game, CardId::PlumPatch, CostChoice::Resources);
        game.state.players[0].farm = Farm::new();
        let reservations = game
            .state
            .card_table
            .reservations()
            .filter(|reservation| reservation.source == CardId::PlumPatch)
            .map(|reservation| (reservation.round, reservation.goods.clone()))
            .collect::<Vec<_>>();
        assert_eq!(
            reservations,
            vec![
                (2, goods(&[(Good::Food, 1)])),
                (3, goods(&[(Good::Food, 1)])),
            ]
        );

        let food_before = game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        run_until(&mut game, |game| game.timing_observation().is_some());
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.round, 2);
        assert_eq!(timing.player, 0);
        assert_eq!(timing.choices[0].source_card, CardId::PlumPatch);
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: timing.choices[0].key,
            },
        );
        run_until(&mut game, |game| {
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                == food_before + 1
        });
    }
    #[test]
    fn selected_alternative_is_the_only_payment_and_creates_the_expected_reservations() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new(std::array::from_fn(|player| {
            if player == 0 {
                vec![CardId::Granary]
            } else {
                vec![]
            }
        }))
        .unwrap();
        let before = goods(&[(Good::Wood, 3), (Good::Clay, 3)]);
        game.state.players[0].inventory = before.clone();
        let clay = goods(&[(Good::Clay, 3)]);
        acquire(
            &mut game,
            CardId::Granary,
            CostChoice::ResourceAlternative {
                goods: clay.clone(),
            },
        );

        assert_eq!(
            game.state.players[0].inventory.get(&Good::Wood).copied(),
            Some(3)
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Clay)
                .copied()
                .unwrap_or(0),
            0
        );
        let completed = game
            .state
            .trace
            .iter()
            .filter_map(|entry| entry.card.as_ref())
            .find(|fact| fact.card == CardId::Granary && fact.result.is_some())
            .unwrap();
        assert_eq!(completed.payment, clay);
        let reservations = game
            .state
            .card_table
            .reservations()
            .filter(|reservation| reservation.source == CardId::Granary)
            .collect::<Vec<_>>();
        assert_eq!(
            reservations
                .iter()
                .map(|reservation| reservation.round)
                .collect::<Vec<_>>(),
            vec![8, 10, 12]
        );
        assert!(reservations.iter().all(|reservation| {
            reservation.goods == goods(&[(Good::Grain, 1)])
                && reservation.status == crate::card_table::ReservationStatus::Pending
                && reservation.owner == 0
                && reservation.source_played_round == 1
        }));
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Granary)
        );
    }
    #[test]
    fn water_carrier_uses_well_build_history_and_live_well_build_events() {
        let mut historical = fixture();
        historical.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::VillageWell, CardId::WaterCarrier],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        direct_play(&mut historical, 0, CardId::Well, CostChoice::Resources);
        direct_play(
            &mut historical,
            0,
            CardId::VillageWell,
            CostChoice::ReturnImprovement { card: CardId::Well },
        );
        assert!(historical.state.card_table.has_been_played(CardId::Well));
        assert!(
            historical
                .state
                .card_table
                .major_supply()
                .contains(&CardId::Well)
        );
        acquire_at(
            &mut historical,
            "occupation",
            CardId::WaterCarrier,
            CostChoice::Resources,
        );
        let historical_rounds = historical
            .state
            .card_table
            .reservations()
            .filter(|reservation| reservation.source == CardId::WaterCarrier)
            .map(|reservation| reservation.round)
            .collect::<Vec<_>>();
        assert_eq!(historical_rounds, (2..=14).collect::<Vec<_>>());

        let mut live = fixture();
        live.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::WaterCarrier],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        setup_owned(&mut live, CardId::WaterCarrier);
        acquire(&mut live, CardId::Well, CostChoice::Resources);
        let live_receipts = live
            .state
            .card_table
            .reservations()
            .filter(|reservation| reservation.source == CardId::WaterCarrier)
            .collect::<Vec<_>>();
        assert_eq!(live_receipts.len(), 13);
        assert_eq!(live_receipts[0].round, 2);
        assert_eq!(live_receipts[12].round, 14);
        assert!(live_receipts.iter().all(|reservation| {
            reservation.source_schedule_ordinal == 1
                && reservation.resolution == cards::ReservationResolution::Receive
        }));
    }
    #[test]
    fn vegetable_garden_starts_with_supply_crops_and_reopens_after_two_harvests() {
        let mut game = fixture();
        let card = CardId::VegetableGarden;
        let occupations = [CardId::Tutor, CardId::Woodcutter, CardId::Fieldsman];
        let hand = occupations.into_iter().chain([card]).collect();
        game.state.card_table =
            crate::card_table::CardTable::new([hand, vec![], vec![], vec![], vec![]]).unwrap();
        for occupation in occupations {
            activate_from_hand(&mut game, occupation);
        }
        game.state.players[0].inventory.remove(&Good::Vegetable);
        acquire(&mut game, card, CostChoice::Resources);
        let sources = game.harvest_sources(0);
        assert_eq!(sources.len(), 1);
        let source = game.state.card_table.rule_source(0, card).unwrap();
        assert_eq!(game.state.players[0].farm.scoring_field_count(), 0);
        assert!(
            !game.state.players[0]
                .inventory
                .contains_key(&Good::Vegetable)
        );
        let crops = &mut game.state.players[0].card_crops;
        assert_eq!(crops.vegetable_count(), 2);
        assert_eq!(
            crops.harvest(sources[0]).unwrap(),
            goods(&[(Good::Vegetable, 1)])
        );
        assert!(crops.sow(source, 0, farm::Crop::Vegetable, 0).is_err());
        crops.harvest(sources[0]).unwrap();
        assert_eq!(crops.vegetable_count(), 0);
        assert_ne!(
            crops.sow(source, 0, farm::Crop::Vegetable, 0).unwrap(),
            sources[0]
        );
    }

    #[test]
    fn passing_improvements_receive_before_moving_to_the_left_hand() {
        for (card, cost, payment, receipt) in [
            (
                CardId::GardenWood,
                CostChoice::Resources,
                goods(&[(Good::Food, 1)]),
                goods(&[(Good::Wood, 3)]),
            ),
            (
                CardId::MarketStall,
                CostChoice::Resources,
                goods(&[(Good::Grain, 1)]),
                goods(&[(Good::Vegetable, 1)]),
            ),
            (
                CardId::CattleMarket,
                CostChoice::Resources,
                goods(&[(Good::Sheep, 1)]),
                goods(&[(Good::Cattle, 1)]),
            ),
            (
                CardId::ReedExchange,
                CostChoice::ResourceAlternative {
                    goods: goods(&[(Good::Wood, 2)]),
                },
                goods(&[(Good::Wood, 2)]),
                goods(&[(Good::Reed, 2)]),
            ),
            (
                CardId::WeeklyMarket,
                CostChoice::Resources,
                goods(&[(Good::Grain, 3)]),
                goods(&[(Good::Vegetable, 2)]),
            ),
            (
                CardId::Lumber,
                CostChoice::Resources,
                goods(&[(Good::Stone, 1)]),
                goods(&[(Good::Wood, 3)]),
            ),
            (
                CardId::CornSheaf,
                CostChoice::Resources,
                Inventory::new(),
                goods(&[(Good::Grain, 1)]),
            ),
            (
                CardId::BoarBreeding,
                CostChoice::Resources,
                goods(&[(Good::Food, 1)]),
                goods(&[(Good::Boar, 1)]),
            ),
            (
                CardId::StoneExchange,
                CostChoice::ResourceAlternative {
                    goods: goods(&[(Good::Clay, 2)]),
                },
                goods(&[(Good::Clay, 2)]),
                goods(&[(Good::Stone, 2)]),
            ),
        ] {
            let mut game = fixture();
            game.state.card_table =
                crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                    .unwrap();
            game.state.players[0].inventory.insert(Good::Grain, 3);
            game.state.players[0].inventory.insert(Good::Food, 1);
            if card == CardId::CattleMarket {
                game.state.players[0].inventory.insert(Good::Sheep, 1);
            }
            let before = game.state.players[0].inventory.clone();
            acquire(&mut game, card, cost);

            for good in [
                Good::Wood,
                Good::Clay,
                Good::Reed,
                Good::Stone,
                Good::Grain,
                Good::Vegetable,
                Good::Food,
                Good::Sheep,
                Good::Boar,
                Good::Cattle,
            ] {
                let expected = before.get(&good).copied().unwrap_or(0)
                    - payment.get(&good).copied().unwrap_or(0)
                    + receipt.get(&good).copied().unwrap_or(0);
                assert_eq!(
                    game.state.players[0]
                        .inventory
                        .get(&good)
                        .copied()
                        .unwrap_or(0),
                    expected,
                    "wrong final amount for {card:?} {good:?}"
                );
            }
            assert!(!game.state.card_table.owned(0).unwrap().contains(&card));
            assert!(game.state.card_table.hand(1).unwrap().contains(&card));
            assert_eq!(game.state.card_table.activation(card), None);
            let completed = game
                .state
                .trace
                .iter()
                .rev()
                .filter_map(|entry| entry.card.as_ref()?.result.as_ref())
                .find(|result| result.card == card)
                .unwrap();
            assert_eq!(completed.passed_to, Some(1));
        }
    }

    #[test]
    fn pass_left_disposition_resumes_once_after_an_immediate_receipt() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::CornSheaf],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "major_or_minor".into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::CornSheaf,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::CardDisposition)
                && !game.state.lifecycle.is_empty()
        });
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::CornSheaf)
        );
        let grain_before = game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0);
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        run_until(&mut restored, |game| game.state.pending.is_none());
        assert_eq!(
            restored.state.players[0]
                .inventory
                .get(&Good::Grain)
                .copied(),
            Some(grain_before + 1)
        );
        assert!(
            restored
                .state
                .card_table
                .hand(1)
                .unwrap()
                .contains(&CardId::CornSheaf)
        );
        assert_eq!(
            restored
                .state
                .lifecycle_trace
                .iter()
                .filter(|event| {
                    event.boundary.is_none()
                        && matches!(
                            event.result,
                            Some(LifecycleResult::ImmediateCardReceipt {
                                card: CardId::CornSheaf,
                                ..
                            })
                        )
                })
                .count(),
            1
        );
    }

    #[test]
    fn immediate_card_choice_is_semantic_atomic_saved_and_undone_with_the_action() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::BuildingMaterial],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        let before = game.state.clone();
        let wood_before = game.state.players[0].inventory[&Good::Wood];
        let clay_before = game.state.players[0].inventory[&Good::Clay];

        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::BuildingMaterial,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |game| {
            game.immediate_card_choice_observation().is_some()
        });

        let wood = ImmediateCardOption::Receive {
            goods: goods(&[(Good::Wood, 1)]),
        };
        let clay = ImmediateCardOption::Receive {
            goods: goods(&[(Good::Clay, 1)]),
        };
        assert_eq!(
            game.immediate_card_choice_observation().unwrap(),
            ImmediateCardChoiceObservation {
                player: 0,
                source_card: CardId::BuildingMaterial,
                options: vec![wood.clone(), clay.clone()],
                private_cards: vec![],
            }
        );
        assert_eq!(
            game.state.pending.as_ref().unwrap().stage,
            Stage::CardDisposition
        );
        let lifecycle = game.lifecycle_observation().unwrap();
        assert_eq!(lifecycle.operation.target, "card-play");
        assert_eq!(lifecycle.boundary, None);
        assert!(lifecycle.requires_choice);
        assert_eq!(
            game.legal_actions(),
            vec![
                Command::ChooseImmediateCardEffect {
                    player: 0,
                    source_card: CardId::BuildingMaterial,
                    option: wood,
                },
                Command::ChooseImmediateCardEffect {
                    player: 0,
                    source_card: CardId::BuildingMaterial,
                    option: clay.clone(),
                },
            ]
        );

        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        for (id, invalid) in [
            (
                "wrong-player",
                Command::ChooseImmediateCardEffect {
                    player: 1,
                    source_card: CardId::BuildingMaterial,
                    option: clay.clone(),
                },
            ),
            (
                "wrong-source",
                Command::ChooseImmediateCardEffect {
                    player: 0,
                    source_card: CardId::HelpfulNeighbors,
                    option: clay.clone(),
                },
            ),
            (
                "wrong-option",
                Command::ChooseImmediateCardEffect {
                    player: 0,
                    source_card: CardId::BuildingMaterial,
                    option: ImmediateCardOption::Receive {
                        goods: goods(&[(Good::Food, 1)]),
                    },
                },
            ),
        ] {
            let unchanged = restored.clone();
            assert!(restored.apply(id, invalid).is_err());
            assert_eq!(restored, unchanged);
        }

        apply(
            &mut restored,
            Command::ChooseImmediateCardEffect {
                player: 0,
                source_card: CardId::BuildingMaterial,
                option: clay.clone(),
            },
        );
        run_until(&mut restored, |game| game.state.pending.is_none());
        assert_eq!(
            restored.state.players[0].inventory[&Good::Wood],
            wood_before
        );
        assert_eq!(
            restored.state.players[0].inventory[&Good::Clay],
            clay_before + 1
        );
        assert!(
            restored
                .state
                .card_table
                .hand(1)
                .unwrap()
                .contains(&CardId::BuildingMaterial)
        );
        assert!(restored.ledger.iter().any(|entry| {
            matches!(
                entry.decision,
                Some(RecordDecision::ChooseImmediateCardEffect {
                    player: 0,
                    source_card: CardId::BuildingMaterial,
                    ref option,
                }) if *option == clay
            )
        }));
        apply(&mut restored, Command::Undo { player: 0 });
        assert_eq!(restored.state, before);
        assert!(restored.record().commands.is_empty());
    }

    #[test]
    fn animal_card_cost_and_immediate_receipt_open_one_final_housing_choice() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::CattleMarket],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory.insert(Good::Sheep, 1);
        let original_plan = crate::livestock::recommend_housing(
            &game.effective_animal_capacities(0),
            &game.state.players[0].inventory,
        )
        .unwrap();
        game.state.players[0].housing = original_plan.placements;
        let before = game.state.clone();

        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "major_or_minor".into(),
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::CattleMarket,
                cost: CostChoice::Resources,
            },
        );
        run_until(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::CardPaymentBody)
        });
        apply(&mut game, Command::Advance);
        assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), None);
        assert_eq!(game.state.players[0].inventory.get(&Good::Cattle), None);
        assert!(game.state.players[0].housing_pending);

        run_until(&mut game, |game| game.housing_observation().is_some());
        assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), None);
        assert_eq!(game.state.players[0].inventory.get(&Good::Cattle), Some(&1));
        assert_eq!(
            game.state.pending.as_ref().unwrap().stage,
            Stage::CardDisposition
        );
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::CattleMarket)
        );
        assert_eq!(
            game.housing_observation().unwrap().cause.target,
            "goods-receive"
        );

        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let plan = restored.housing_observation().unwrap().recommended;
        apply(&mut restored, Command::ChooseHousing { player: 0, plan });
        run_until(&mut restored, |game| game.state.pending.is_none());
        assert!(!restored.state.players[0].housing_pending);
        assert!(
            restored
                .state
                .card_table
                .hand(1)
                .unwrap()
                .contains(&CardId::CattleMarket)
        );
        assert_eq!(
            restored
                .state
                .lifecycle_trace
                .iter()
                .filter(|event| {
                    event.boundary.is_none()
                        && matches!(event.result, Some(LifecycleResult::Housing { .. }))
                })
                .count(),
            1
        );
        apply(&mut restored, Command::Undo { player: 0 });
        assert_eq!(restored.state, before);
        assert!(restored.record().commands.is_empty());
    }
    #[test]
    fn hearth_upgrade_returns_actual_owned_fireplace_without_fictitious_goods_payment() {
        let mut game = fixture();
        setup_owned(&mut game, CardId::Fireplace2);
        let inventory = game.state.players[0].inventory.clone();
        acquire(
            &mut game,
            CardId::CookingHearth5,
            CostChoice::ReturnImprovement {
                card: CardId::Fireplace2,
            },
        );
        assert_eq!(game.state.players[0].inventory, inventory);
        assert!(
            game.state
                .card_table
                .major_supply()
                .contains(&CardId::Fireplace2)
        );
        assert!(
            !game
                .state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Fireplace2)
        );
        assert!(game.state.trace.iter().all(|entry| {
            entry
                .operation
                .as_ref()
                .is_none_or(|op| op.target != "goods-pay")
        }));
        let result = game
            .state
            .trace
            .iter()
            .find_map(|entry| entry.card.as_ref().and_then(|fact| fact.result.as_ref()))
            .unwrap();
        assert_eq!(result.returned_cards, vec![CardId::Fireplace2]);
    }
    #[test]
    fn baking_kitchen_is_offered_only_with_an_owned_oven_and_returns_that_oven() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new(std::array::from_fn(|player| {
            if player == 0 {
                vec![CardId::BakersKitchen]
            } else {
                vec![]
            }
        }))
        .unwrap();
        assert!(offered_costs(&game, 0, CardId::BakersKitchen).is_empty());
        setup_owned(&mut game, CardId::ClayOven);
        assert_eq!(
            offered_costs(&game, 0, CardId::BakersKitchen),
            vec![CostChoice::ReturnImprovement {
                card: CardId::ClayOven
            }]
        );
        let stone = game.state.players[0].inventory[&Good::Stone];
        acquire_at(
            &mut game,
            "starting_player",
            CardId::BakersKitchen,
            CostChoice::ReturnImprovement {
                card: CardId::ClayOven,
            },
        );
        assert_eq!(game.state.players[0].inventory[&Good::Stone], stone - 2);
        assert!(
            game.state
                .card_table
                .major_supply()
                .contains(&CardId::ClayOven)
        );
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::BakersKitchen)
        );
        assert!(
            !game
                .state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::ClayOven)
        );
        assert!(game.state.trace.iter().any(|entry| {
            entry.card.as_ref().is_some_and(|fact| {
                fact.card == CardId::BakersKitchen
                    && fact.payment == goods(&[(Good::Stone, 2)])
                    && fact.return_cards == vec![CardId::ClayOven]
            })
        }));
    }
    #[test]
    fn cooking_is_one_source_identified_convert_and_cannot_be_used_for_unopened_baking() {
        let mut game = fixture();
        setup_owned(&mut game, CardId::CookingHearth4);
        let before = game.state.players[0].inventory.clone();
        let start = game.state.lifecycle_trace.len();
        let bad = game.clone();
        assert!(
            game.apply(
                "no-bake",
                Command::ConvertCard {
                    player: 0,
                    card: CardId::CookingHearth4,
                    recipe_index: 4,
                    units: 1
                }
            )
            .is_err()
        );
        assert_eq!(game, bad);
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::CookingHearth4,
                recipe_index: 0,
                units: 2,
            },
        );
        run_until(&mut game, |game| game.state.lifecycle.is_empty());
        assert_eq!(
            game.state.players[0].inventory[&Good::Vegetable],
            before[&Good::Vegetable] - 2
        );
        assert_eq!(game.state.players[0].inventory[&Good::Food], 6);
        let trace = &game.state.lifecycle_trace[start..];
        assert_eq!(trace.len(), 3);
        assert!(
            trace
                .iter()
                .all(|event| event.operation.target == "goods-convert")
        );
        assert!(trace[0].result.is_none());
        assert!(
            matches!(&trace[1].result,Some(LifecycleResult::CardConversion{source_card:CardId::CookingHearth4,recipe_index:0,input,output,..}) if input==&goods(&[(Good::Vegetable,2)]) && output==&goods(&[(Good::Food,6)]))
        );
        let after = game.clone();
        assert!(
            game.apply_bot("bot-no-undo", Command::Undo { player: 0 })
                .is_err()
        );
        assert_eq!(game, after);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state.players[0].inventory, before);
        assert_eq!(game.state.lifecycle_trace.len(), start);
    }
    #[test]
    fn card_conversion_candidates_include_every_affordable_batch_size() {
        let mut game = fixture();
        setup_owned(&mut game, CardId::CookingHearth4);
        let units: Vec<_> = game
            .card_conversion_candidates(0)
            .into_iter()
            .filter_map(|command| match command {
                Command::ConvertCard {
                    card: CardId::CookingHearth4,
                    recipe_index: 0,
                    units,
                    ..
                } => Some(units),
                _ => None,
            })
            .collect();
        assert_eq!(units, vec![1, 2, 3]);
    }
    #[test]
    fn every_executable_conversion_has_a_finite_candidate_bound() {
        for card in CardId::IMPLEMENTED {
            let definition = cards::card(card).unwrap();
            for (recipe_index, recipe) in definition.conversions.iter().enumerate() {
                assert!(
                    recipe.input_per_unit.values().any(|amount| *amount > 0)
                        || recipe.limit.input_maximum().is_some(),
                    "{card:?} recipe {recipe_index} has an infinite legal quantity domain"
                );
            }
        }
    }
    #[test]
    fn spices_reacts_after_a_pan_icon_card_converts_multiple_vegetables() {
        let mut game = fixture();
        setup_owned(&mut game, CardId::Spices);
        setup_owned(&mut game, CardId::CookingHearth4);
        let food_before = game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);

        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::CookingHearth4,
                recipe_index: 0,
                units: 2,
            },
        );
        run_until(&mut game, |game| game.timing_observation().is_some());

        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "goods-convert");
        assert_eq!(timing.boundary, Boundary::After);
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::Spices);
        assert_eq!(
            timing.choices[0].effect,
            TimingEffect::Receive {
                goods: goods(&[(Good::Food, 2)])
            }
        );
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: timing.choices[0].key,
            },
        );
        run_until(&mut game, |game| game.state.lifecycle.is_empty());

        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            food_before + 8
        );
        assert!(game.state.lifecycle_trace.iter().any(|event| {
            event.operation == timing.operation
                && event.boundary == Some(Boundary::After)
                && matches!(
                    &event.result,
                    Some(LifecycleResult::CardConversion {
                        source_card: CardId::CookingHearth4,
                        input,
                        ..
                    }) if input == &goods(&[(Good::Vegetable, 2)])
                )
        }));
    }
    #[test]
    fn added_game_conversion_commits_as_one_source_identified_convert() {
        let mut game = fixture();
        setup_owned(&mut game, CardId::Turner);
        let before = game.state.players[0].inventory.clone();
        let start = game.state.lifecycle_trace.len();
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::Turner,
                recipe_index: 0,
                units: 2,
            },
        );
        run_until(&mut game, |game| game.state.lifecycle.is_empty());
        assert_eq!(
            game.state.players[0].inventory[&Good::Wood],
            before[&Good::Wood] - 2
        );
        assert_eq!(game.state.players[0].inventory[&Good::Food], 2);
        let trace = &game.state.lifecycle_trace[start..];
        assert_eq!(trace.len(), 3);
        assert!(
            trace
                .iter()
                .all(|event| event.operation.target == "goods-convert")
        );
        assert!(matches!(
            &trace[1].result,
            Some(LifecycleResult::CardConversion {
                source_card: CardId::Turner,
                recipe_index: 0,
                input,
                output,
                ..
            }) if input == &goods(&[(Good::Wood, 2)])
                && output == &goods(&[(Good::Food, 2)])
        ));
    }
    #[test]
    fn multi_good_recipes_use_the_shared_convert_operation_without_pay_or_receive() {
        let mut game = fixture();
        setup_owned(&mut game, CardId::ClayFirer);
        let clay_before = game.state.players[0].inventory[&Good::Clay];
        let stone_before = game.state.players[0].inventory[&Good::Stone];
        let start = game.state.lifecycle_trace.len();
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::ClayFirer,
                recipe_index: 1,
                units: 2,
            },
        );
        run_until(&mut game, |game| game.state.lifecycle.is_empty());
        assert_eq!(
            game.state.players[0].inventory[&Good::Clay],
            clay_before - 6
        );
        assert_eq!(
            game.state.players[0].inventory[&Good::Stone],
            stone_before + 4
        );
        let trace = &game.state.lifecycle_trace[start..];
        assert_eq!(trace.len(), 3);
        assert!(
            trace
                .iter()
                .all(|event| event.operation.target == "goods-convert")
        );
        assert!(matches!(
            &trace[1].result,
            Some(LifecycleResult::CardConversion {
                source_card: CardId::ClayFirer,
                recipe_index: 1,
                input,
                output,
                ..
            }) if input == &goods(&[(Good::Clay, 6)])
                && output == &goods(&[(Good::Stone, 4)])
        ));
        assert!(!trace.iter().any(|event| matches!(
            event.result,
            Some(
                LifecycleResult::Payment { .. }
                    | LifecycleResult::ImmediateCardReceipt { .. }
                    | LifecycleResult::AbilityReceipt { .. }
                    | LifecycleResult::CardReceipt { .. }
            )
        )));
    }
    #[test]
    fn animal_conversion_output_can_be_cooked_before_its_housing_decision() {
        let mut game = fixture();
        setup_owned(&mut game, CardId::ClaySeller);
        setup_owned(&mut game, CardId::CookingHearth4);
        game.state.players[0].inventory = goods(&[(Good::Clay, 2)]);
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::ClaySeller,
                recipe_index: 0,
                units: 1,
            },
        );
        run_until(&mut game, |game| game.housing_observation().is_some());
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 1);
        assert!(game.legal_actions().contains(&Command::ConvertCard {
            player: 0,
            card: CardId::CookingHearth4,
            recipe_index: 1,
            units: 1,
        }));
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::CookingHearth4,
                recipe_index: 1,
                units: 1,
            },
        );
        run_until(&mut game, |game| game.state.lifecycle.is_empty());
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Sheep)
                .copied()
                .unwrap_or(0),
            0
        );
        assert_eq!(game.state.players[0].inventory[&Good::Food], 2);
        assert_eq!(
            game.state
                .lifecycle_trace
                .iter()
                .filter(|event| {
                    event.boundary.is_none()
                        && matches!(event.result, Some(LifecycleResult::CardConversion { .. }))
                })
                .count(),
            2
        );
        assert!(game.state.lifecycle_trace.iter().any(|event| {
            matches!(
                event.result,
                Some(LifecycleResult::Housing {
                    ref after,
                    ref released,
                    ..
                }) if after.is_empty() && released.is_empty()
            )
        }));
    }
    #[test]
    fn sheep_farmer_conversion_stays_disabled_in_breeding_descendant_decisions() {
        let mut game = fixture();
        setup_owned(&mut game, CardId::SheepFarmer);
        game.state.players[0].inventory = goods(&[(Good::Sheep, 3)]);
        game.state.players[0].housing_pending = true;
        game.state.phase = Phase::Harvest;
        let breeding = game.operation("harvest-breeding", None).unwrap();
        let receive = game
            .operation("goods-receive", Some(breeding.event_id))
            .unwrap();
        game.state.lifecycle = VecDeque::from([
            LifecycleStep::new(
                Phase::Harvest,
                game.state.round,
                &receive,
                None,
                Some(0),
                LifecycleEffect::AwaitHousing {
                    player: 0,
                    placement: None,
                },
            ),
            LifecycleStep::new(
                Phase::Harvest,
                game.state.round,
                &breeding,
                Some(Boundary::End),
                None,
                LifecycleEffect::None,
            ),
        ]);
        game.refresh_lifecycle_state();
        assert!(game.resolving_breeding());
        assert!(!game.legal_actions().contains(&Command::ConvertCard {
            player: 0,
            card: CardId::SheepFarmer,
            recipe_index: 0,
            units: 1,
        }));
        assert!(
            game.card_conversion_quote(0, CardId::SheepFarmer, 0, 1)
                .is_err()
        );

        game.state.lifecycle.clear();
        game.state.phase = Phase::Work;
        game.state.current_player = Some(0);
        game.state.players[0].housing_pending = false;
        assert!(!game.resolving_breeding());
        assert!(game.legal_actions().contains(&Command::ConvertCard {
            player: 0,
            card: CardId::SheepFarmer,
            recipe_index: 0,
            units: 1,
        }));
    }
    #[test]
    fn tinsmith_rate_is_replaced_when_another_player_owns_a_well() {
        let mut game = fixture();
        setup_owned(&mut game, CardId::Tinsmith);
        assert!(
            game.card_conversion_quote(0, CardId::Tinsmith, 0, 1)
                .is_ok()
        );
        assert!(
            game.card_conversion_quote(0, CardId::Tinsmith, 1, 1)
                .is_err()
        );

        game.state.players[1].inventory = goods(&[(Good::Stone, 3), (Good::Wood, 1)]);
        direct_play(&mut game, 1, CardId::Well, CostChoice::Resources);
        assert!(
            game.card_conversion_quote(0, CardId::Tinsmith, 0, 1)
                .is_err()
        );
        let (quote, target, opportunity) = game
            .card_conversion_quote(0, CardId::Tinsmith, 1, 2)
            .unwrap();
        assert_eq!(quote.input, goods(&[(Good::Clay, 4)]));
        assert_eq!(quote.output, goods(&[(Good::Food, 6)]));
        assert_eq!(target, Target::Game);
        assert_eq!(opportunity, None);
    }
    #[test]
    fn plane_actual_conversion_choice_keeps_equipment_limit_and_survives_retry_undo() {
        for source in [CardId::Joinery, CardId::Sawmill, CardId::Cabinetmaker] {
            for pay in [false, true] {
                let mut game = fixture();
                game.state.card_table = crate::card_table::CardTable::new([
                    vec![CardId::Plane, source]
                        .into_iter()
                        .filter(|id| !CardId::MAJORS.contains(id))
                        .collect(),
                    vec![],
                    vec![],
                    vec![],
                    vec![],
                ])
                .unwrap();
                direct_play(&mut game, 0, CardId::Plane, CostChoice::Resources);
                if source == CardId::Sawmill {
                    direct_play(&mut game, 0, CardId::Joinery, CostChoice::Resources);
                    direct_play(
                        &mut game,
                        0,
                        source,
                        CostChoice::ReturnImprovement {
                            card: CardId::Joinery,
                        },
                    );
                } else {
                    direct_play(&mut game, 0, source, CostChoice::Resources);
                }
                game.state.players[0].inventory = goods(&[(Good::Wood, 2)]);
                enter_harvest(&mut game, 4);
                let before_conversion = game.state.clone();
                apply(
                    &mut game,
                    Command::ConvertCard {
                        player: 0,
                        card: source,
                        recipe_index: 0,
                        units: 1,
                    },
                );
                run_until(&mut game, |g| {
                    g.timing_observation()
                        .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::Plane))
                });
                let timing = game.timing_observation().unwrap();
                assert_eq!(timing.operation.target, "goods-convert");
                assert_eq!(timing.choices.len(), 1);
                assert_eq!(
                    timing.choices[0].execution,
                    crate::abilities::Execution::Mandatory
                );
                let command = Command::ChooseEffectOption {
                    player: 0,
                    key: timing.choices[0].key,
                    option: if pay {
                        EffectOption::PayThenReceive {
                            cost: goods(&[(Good::Wood, 1)]),
                            goods: goods(&[(Good::Food, 2)]),
                        }
                    } else {
                        EffectOption::Receive {
                            goods: goods(&[(Good::Food, 1)]),
                        }
                    },
                };
                let saved = serde_json::to_string(&game).unwrap();
                game = serde_json::from_str(&saved).unwrap();
                let receipt = game.apply("plane-choice", command.clone()).unwrap();
                assert_eq!(
                    game.apply("plane-choice", command.clone()).unwrap(),
                    receipt
                );
                run_until(&mut game, |g| g.feeding_observation().is_some());
                assert_eq!(
                    game.state.players[0]
                        .inventory
                        .get(&Good::Wood)
                        .copied()
                        .unwrap_or(0),
                    if pay { 0 } else { 1 }
                );
                assert_eq!(
                    game.state.players[0].inventory[&Good::Food],
                    if source == CardId::Sawmill { 3 } else { 2 } + if pay { 2 } else { 1 }
                );
                assert_eq!(game.state.conversion_usage.len(), 1);
                assert_eq!(game.state.conversion_usage[0].used_input, 1);
                assert!(game.card_conversion_quote(0, source, 0, 1).is_err());
                assert!(game.timing_observation().is_none());
                let bodies = game
                    .state
                    .lifecycle_trace
                    .iter()
                    .filter(|event| event.boundary.is_none())
                    .collect::<Vec<_>>();
                assert_eq!(
                    bodies
                        .iter()
                        .filter(|event| event.operation.target == "goods-convert")
                        .count(),
                    1
                );
                let payments = bodies.iter().filter(|event| matches!(
                    &event.subject,
                    Some(crate::rounds::LifecycleSubject::AbilityPayment { source, .. }) if source.card() == CardId::Plane
                )).collect::<Vec<_>>();
                assert_eq!(payments.len(), usize::from(pay));
                for event in payments {
                    assert_eq!(event.operation.target, "goods-pay");
                    assert_eq!(
                        event.operation.parent_event_id,
                        Some(timing.operation.event_id)
                    );
                    assert!(matches!(
                        &event.subject,
                        Some(crate::rounds::LifecycleSubject::AbilityPayment { source, goods: payment })
                            if source.trigger_event_id == timing.operation.event_id
                                && payment == &goods(&[(Good::Wood, 1)])
                    ));
                    assert_eq!(
                        event.result,
                        Some(LifecycleResult::Payment {
                            goods: goods(&[(Good::Wood, 1)])
                        })
                    );
                }
                let receipts = bodies.iter().filter(|event| matches!(
                    &event.result,
                    Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::Plane
                )).collect::<Vec<_>>();
                assert_eq!(receipts.len(), 1);
                assert_eq!(receipts[0].operation.target, "goods-receive");
                assert_eq!(
                    receipts[0].operation.parent_event_id,
                    Some(timing.operation.event_id)
                );
                assert!(matches!(
                    &receipts[0].result,
                    Some(LifecycleResult::AbilityReceipt { source, from: GoodsSource::GeneralStock, goods: receipt, .. })
                        if source.trigger_event_id == timing.operation.event_id
                            && receipt == &goods(&[(Good::Food, if pay { 2 } else { 1 })])
                ));
                let completed_inventory = game.state.players[0].inventory.clone();
                apply(&mut game, Command::Undo { player: 0 });
                assert_eq!(game.state, before_conversion);
                assert!(game.state.conversion_usage.is_empty());
                apply(
                    &mut game,
                    Command::ConvertCard {
                        player: 0,
                        card: source,
                        recipe_index: 0,
                        units: 1,
                    },
                );
                run_until(&mut game, |g| {
                    g.timing_observation()
                        .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::Plane))
                });
                let key = game.timing_observation().unwrap().choices[0].key;
                let Command::ChooseEffectOption { option, .. } = command else {
                    unreachable!()
                };
                apply(
                    &mut game,
                    Command::ChooseEffectOption {
                        player: 0,
                        key,
                        option,
                    },
                );
                run_until(&mut game, |g| g.feeding_observation().is_some());
                assert_eq!(game.state.players[0].inventory, completed_inventory);
                assert_eq!(game.state.conversion_usage.len(), 1);
            }
        }
    }

    #[test]
    fn plane_nested_conversions_restore_outer_choice_and_recheck_affordability() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Plane, CardId::Cabinetmaker],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in [CardId::Plane, CardId::Joinery, CardId::Cabinetmaker] {
            direct_play(&mut game, 0, card, CostChoice::Resources);
        }
        game.state.players[0].inventory = goods(&[(Good::Wood, 2)]);
        enter_harvest(&mut game, 4);
        let harvest_id = game.state.round_context.harvest_id.unwrap();
        let trace_start = game.state.lifecycle_trace.len();
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::Joinery,
                recipe_index: 0,
                units: 1,
            },
        );
        run_until(&mut game, |g| g.timing_observation().is_some());
        let outer = game.timing_observation().unwrap();
        assert_eq!(outer.operation.target, "goods-convert");
        assert_eq!(outer.choices.len(), 1);
        assert_eq!(outer.choices[0].source_card, CardId::Plane);
        let stale_paid = Command::ChooseEffectOption {
            player: 0,
            key: outer.choices[0].key,
            option: EffectOption::PayThenReceive {
                cost: goods(&[(Good::Wood, 1)]),
                goods: goods(&[(Good::Food, 2)]),
            },
        };
        assert!(game.legal_actions().contains(&stale_paid));
        let inner_conversion = Command::ConvertCard {
            player: 0,
            card: CardId::Cabinetmaker,
            recipe_index: 0,
            units: 1,
        };
        assert!(game.legal_actions().contains(&inner_conversion));
        apply(&mut game, inner_conversion);
        run_until(&mut game, |g| {
            g.timing_observation()
                .is_some_and(|t| t.operation.event_id != outer.operation.event_id)
        });
        let inner = game.timing_observation().unwrap();
        assert_eq!(inner.operation.target, "goods-convert");
        assert_eq!(
            inner.operation.parent_event_id,
            Some(outer.operation.event_id)
        );
        assert_eq!(inner.choices.len(), 1);
        assert_eq!(inner.choices[0].source_card, CardId::Plane);
        assert_eq!(
            inner.choices[0].effect,
            TimingEffect::Receive {
                goods: goods(&[(Good::Food, 1)]),
            }
        );
        assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
        let saved = serde_json::to_string(&game).unwrap();
        let restored: Game = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored, game);
        game = restored;
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: inner.choices[0].key,
            },
        );
        run_until(&mut game, |g| {
            g.timing_observation()
                .is_some_and(|t| t.operation == outer.operation)
        });
        let resumed = game.timing_observation().unwrap();
        assert_eq!(resumed.choices.len(), 1);
        assert_eq!(resumed.choices[0].key, outer.choices[0].key);
        assert_eq!(resumed.choices[0].source_card, CardId::Plane);
        assert_eq!(
            resumed.choices[0].effect,
            TimingEffect::Receive {
                goods: goods(&[(Good::Food, 1)]),
            }
        );
        assert!(!game.legal_actions().contains(&stale_paid));
        let before_rejected_choice = game.clone();
        assert!(game.apply("plane-stale-paid", stale_paid).is_err());
        assert_eq!(game, before_rejected_choice);
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: resumed.choices[0].key,
            },
        );
        run_until(&mut game, |g| g.feeding_observation().is_some());
        assert!(game.timing_observation().is_none());
        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 6)]));
        assert_eq!(game.state.conversion_usage.len(), 2);
        for card in [CardId::Joinery, CardId::Cabinetmaker] {
            let usage = game
                .state
                .conversion_usage
                .iter()
                .find(|usage| usage.card() == card)
                .unwrap();
            assert_eq!(
                usage.scope,
                ConversionUsageScope::Recipe { recipe_index: 0 }
            );
            assert_eq!(usage.opportunity_id, harvest_id);
            assert_eq!(usage.used_input, 1);
            assert!(game.card_conversion_quote(0, card, 0, 1).is_err());
        }
        let trace = &game.state.lifecycle_trace[trace_start..];
        let conversions: Vec<_> = trace
            .iter()
            .filter(|event| event.boundary.is_none() && event.operation.target == "goods-convert")
            .collect();
        assert_eq!(conversions.len(), 2);
        for (event, card, operation) in [
            (conversions[0], CardId::Joinery, &outer.operation),
            (conversions[1], CardId::Cabinetmaker, &inner.operation),
        ] {
            assert_eq!(&event.operation, operation);
            assert_eq!(event.actor, Some(0));
            assert!(matches!(
                &event.result,
                Some(LifecycleResult::CardConversion {
                    source_card,
                    recipe_index: 0,
                    opportunity_id: Some(id),
                    input,
                    output,
                    transfer_target: GoodsSource::GeneralStock,
                    bonus_points: 0,
                    ..
                }) if *source_card == card && *id == harvest_id
                    && input == &goods(&[(Good::Wood, 1)])
                    && output == &goods(&[(Good::Food, 2)])
            ));
        }
        let receipts: Vec<_> = trace
            .iter()
            .filter(|event| {
                event.boundary.is_none()
                    && matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, .. })
                        if source.card() == CardId::Plane)
            })
            .collect();
        assert_eq!(receipts.len(), 2);
        for (receipt, operation) in [
            (receipts[0], &inner.operation),
            (receipts[1], &outer.operation),
        ] {
            assert_eq!(receipt.operation.target, "goods-receive");
            assert_eq!(receipt.operation.parent_event_id, Some(operation.event_id));
            assert_eq!(receipt.actor, Some(0));
            assert!(matches!(
                &receipt.result,
                Some(LifecycleResult::AbilityReceipt {
                    source,
                    from: GoodsSource::GeneralStock,
                    goods: received,
                    ..
                }) if source.card() == CardId::Plane
                    && source.key == outer.choices[0].key
                    && source.trigger_event_id == operation.event_id
                    && received == &goods(&[(Good::Food, 1)])
            ));
        }
        assert!(
            !trace
                .iter()
                .any(|event| event.operation.target == "goods-pay")
        );
    }

    #[test]
    fn plane_last_wood_conversion_offers_only_the_free_food() {
        let mut game = fixture();
        game.state.card_table = crate::card_table::CardTable::new([
            vec![CardId::Plane, CardId::Cabinetmaker],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        direct_play(&mut game, 0, CardId::Plane, CostChoice::Resources);
        direct_play(&mut game, 0, CardId::Cabinetmaker, CostChoice::Resources);
        game.state.players[0].inventory = goods(&[(Good::Wood, 1)]);
        enter_harvest(&mut game, 4);
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::Cabinetmaker,
                recipe_index: 0,
                units: 1,
            },
        );
        run_until(&mut game, |g| {
            g.timing_observation()
                .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::Plane))
        });
        let t = game.timing_observation().unwrap();
        assert_eq!(
            t.choices[0].effect,
            TimingEffect::Receive {
                goods: goods(&[(Good::Food, 1)])
            }
        );
        let before = game.clone();
        assert!(
            game.apply(
                "plane-unaffordable",
                Command::ChooseEffectOption {
                    player: 0,
                    key: t.choices[0].key,
                    option: EffectOption::PayThenReceive {
                        cost: goods(&[(Good::Wood, 1)]),
                        goods: goods(&[(Good::Food, 2)])
                    },
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: t.choices[0].key,
            },
        );
        run_until(&mut game, |g| g.feeding_observation().is_some());
        assert_eq!(game.state.players[0].inventory[&Good::Food], 3);
        assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
    }

    #[test]
    fn nl_basketmakers_son_requires_three_family_members_and_the_actual_workshop() {
        let mut game = fixture();
        let son = CardId::BasketmakersSon;
        let workshop = CardId::BasketmakersWorkshop;
        game.state.card_table = CardTable::new([
            vec![son, CardId::Basketmaker],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        activate_from_hand(&mut game, son);
        activate_from_hand(&mut game, CardId::Basketmaker);
        setup_owned(&mut game, workshop);

        for (family, equipment, grain) in [
            (2, workshop, 0),
            (3, CardId::Basketmaker, 0),
            (3, workshop, 2),
        ] {
            let mut branch = game.clone();
            branch.state.players[0].workers.resize(family, None);
            enter_harvest(&mut branch, 4);
            apply(
                &mut branch,
                Command::ConvertCard {
                    player: 0,
                    card: equipment,
                    recipe_index: 0,
                    units: 1,
                },
            );
            run_until(&mut branch, |game| game.feeding_observation().is_some());
            let inventory = &branch.state.players[0].inventory;
            assert_eq!(inventory.get(&Good::Grain).copied().unwrap_or(0), grain);
            assert_eq!(inventory[&Good::Food], 3);
        }
    }

    #[test]
    fn harvest_conversion_limit_belongs_to_actual_harvest_id_and_is_restored_by_undo() {
        for card in [
            CardId::Joinery,
            CardId::Pottery,
            CardId::BasketmakersWorkshop,
            CardId::Basketmaker,
            CardId::Potter,
            CardId::StoneCarver,
            CardId::Cabinetmaker,
        ] {
            let mut game = fixture();
            setup_owned(&mut game, card);
            enter_harvest(&mut game, 4);
            let first_harvest = game.state.round_context.harvest_id.unwrap();
            let before = game.state.players[0].inventory.clone();
            apply(
                &mut game,
                Command::ConvertCard {
                    player: 0,
                    card,
                    recipe_index: 0,
                    units: 1,
                },
            );
            run_until(&mut game, |game| game.feeding_observation().is_some());
            assert_eq!(game.state.conversion_usage[0].opportunity_id, first_harvest);
            assert_eq!(game.state.conversion_usage[0].used_input, 1);
            let unchanged = game.clone();
            assert!(
                game.apply(
                    "second-use",
                    Command::ConvertCard {
                        player: 0,
                        card,
                        recipe_index: 0,
                        units: 1
                    }
                )
                .is_err()
            );
            assert_eq!(game, unchanged);
            apply(&mut game, Command::Undo { player: 0 });
            assert_eq!(game.state.players[0].inventory, before);
            assert!(game.state.conversion_usage.is_empty());
            apply(
                &mut game,
                Command::ConvertCard {
                    player: 0,
                    card,
                    recipe_index: 0,
                    units: 1,
                },
            );
            run_until(&mut game, |game| game.feeding_observation().is_some());
            enter_harvest(&mut game, 7);
            assert_ne!(game.state.round_context.harvest_id, Some(first_harvest));
            apply(
                &mut game,
                Command::ConvertCard {
                    player: 0,
                    card,
                    recipe_index: 0,
                    units: 1,
                },
            );
            run_until(&mut game, |game| game.feeding_observation().is_some());
            assert_eq!(game.state.conversion_usage.len(), 2);
        }
    }
    #[test]
    fn feeding_conversions_use_the_current_players_feeding_step_and_keep_independent_limits() {
        let mut game = fixture();
        let cards = [
            CardId::HandMill,
            CardId::MasterBrewer,
            CardId::SchnapsDistiller,
            CardId::Millstone,
        ];
        game.state.card_table = crate::card_table::CardTable::new(std::array::from_fn(|player| {
            if player == 0 { cards.to_vec() } else { vec![] }
        }))
        .unwrap();
        for card in cards {
            setup_owned(&mut game, card);
        }
        add_goods(
            &mut game.state.players[0].inventory,
            &goods(&[(Good::Grain, 4), (Good::Vegetable, 2)]),
        );
        for card in [
            CardId::HandMill,
            CardId::MasterBrewer,
            CardId::SchnapsDistiller,
        ] {
            assert!(
                game.card_conversion_quote(0, card, 0, 1).is_err(),
                "{card} must wait for the owner's feeding step"
            );
        }

        enter_harvest(&mut game, 4);
        let opportunity = game
            .state
            .lifecycle
            .front()
            .expect("feeding decision")
            .event
            .operation
            .event_id;
        assert_eq!(
            game.state.lifecycle.front().unwrap().event.operation.target,
            "harvest-feeding"
        );
        let start = game.state.lifecycle_trace.len();
        let before = game.state.players[0].inventory.clone();

        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::HandMill,
                recipe_index: 0,
                units: 1,
            },
        );
        run_until(&mut game, |game| {
            game.feeding_observation()
                .is_some_and(|feeding| feeding.player == 0)
        });
        let encoded = serde_json::to_value(&game).unwrap();
        let restored: Game = serde_json::from_value(encoded).unwrap();
        assert_eq!(restored.state, game.state);
        let mut game = restored;
        assert!(game.state.conversion_usage.iter().any(|usage| {
            usage.card() == CardId::HandMill
                && usage.opportunity_id == opportunity
                && usage.used_input == 1
        }));

        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::HandMill,
                recipe_index: 0,
                units: 1,
            },
        );
        run_until(&mut game, |game| game.feeding_observation().is_some());
        let unchanged = game.clone();
        assert!(
            game.apply(
                "feeding-hand-mill-third",
                Command::ConvertCard {
                    player: 0,
                    card: CardId::HandMill,
                    recipe_index: 0,
                    units: 1,
                },
            )
            .is_err()
        );
        assert_eq!(game, unchanged);

        for card in [CardId::MasterBrewer, CardId::SchnapsDistiller] {
            apply(
                &mut game,
                Command::ConvertCard {
                    player: 0,
                    card,
                    recipe_index: 0,
                    units: 1,
                },
            );
            run_until(&mut game, |game| game.feeding_observation().is_some());
        }
        assert_eq!(
            game.state.players[0].inventory[&Good::Grain],
            before[&Good::Grain] - 3
        );
        assert_eq!(
            game.state.players[0].inventory[&Good::Vegetable],
            before[&Good::Vegetable] - 1
        );
        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            before.get(&Good::Food).copied().unwrap_or(0) + 12
        );
        assert_eq!(
            game.state
                .conversion_usage
                .iter()
                .filter(|usage| usage.opportunity_id == opportunity)
                .count(),
            3
        );
        assert!(game.state.lifecycle_trace[start..].iter().all(|event| {
            event.operation.target == "goods-convert"
                && !matches!(event.result, Some(LifecycleResult::Conversion { .. }))
        }));
        assert!(
            !game.state.lifecycle_trace[start..]
                .iter()
                .any(|event| event.operation.target == "bread-bake")
        );

        enter_harvest(&mut game, 7);
        let next_opportunity = game
            .state
            .lifecycle
            .front()
            .unwrap()
            .event
            .operation
            .event_id;
        assert_ne!(next_opportunity, opportunity);
        assert!(
            game.card_conversion_quote(0, CardId::HandMill, 0, 1)
                .is_ok()
        );
    }
    #[test]
    fn major_points_are_included_in_final_score_with_remaining_resource_bonuses() {
        let mut game = fixture();
        setup_owned(&mut game, CardId::Joinery);
        setup_owned(&mut game, CardId::Pottery);
        setup_owned(&mut game, CardId::BasketmakersWorkshop);
        let expected: [i32; 3] = [
            CardId::Joinery,
            CardId::Pottery,
            CardId::BasketmakersWorkshop,
        ]
        .map(|card| cards::score(card, &game.state.players[0].inventory).unwrap());
        enter_harvest(&mut game, 14);
        run_until(&mut game, |game| game.state.phase == Phase::GameComplete);
        let score = &game.state.outcome.as_ref().unwrap().scores[0];
        // Recommendation may convert at feeding, so score the final stock.
        let final_expected: i32 = [
            CardId::Joinery,
            CardId::Pottery,
            CardId::BasketmakersWorkshop,
        ]
        .into_iter()
        .map(|card| cards::score(card, &game.state.players[0].inventory).unwrap())
        .sum();
        assert!(expected.iter().sum::<i32>() >= final_expected);
        assert_eq!(score.cards, i64::from(final_expected));
        assert_eq!(
            score.total,
            i64::from(score.farm.total() + score.family + score.begging + score.animals)
                + score.cards
        );
    }

    #[test]
    fn work_phase_start_counts_only_printed_accumulation_spaces() {
        let mut game = fixture();
        for space in &mut game.state.spaces {
            space.accumulation.remove(&Good::Wood);
        }
        let forest = game
            .state
            .spaces
            .iter_mut()
            .find(|space| space.id == "forest")
            .unwrap();
        forest.accumulation.insert(Good::Wood, 9);
        let grain = game
            .state
            .spaces
            .iter_mut()
            .find(|space| space.id == "grain_seeds")
            .unwrap();
        grain.accumulation.insert(Good::Wood, 20);

        game.capture_work_phase_start();

        assert_eq!(game.state.work_phase_facts.wood_accumulation, 9);
    }

    #[test]
    fn old_master_work_start_uses_captured_forest_stock_not_other_wood_spaces() {
        let mut game = fixture();
        setup_owned(&mut game, CardId::OldMaster);
        game.state.round = 3;
        game.state.phase = Phase::Work;
        for space in &mut game.state.spaces {
            space.accumulation.remove(&Good::Wood);
        }
        game.state
            .spaces
            .iter_mut()
            .find(|space| space.id == "forest")
            .unwrap()
            .accumulation
            .insert(Good::Wood, 5);
        game.state
            .spaces
            .iter_mut()
            .find(|space| space.id == "grain_seeds")
            .unwrap()
            .accumulation
            .insert(Good::Wood, 99);
        game.capture_work_phase_start();
        assert_eq!(game.state.work_phase_facts.forest_wood_accumulation, 5);
        let operation = game.operation("work-phase", None).unwrap();
        let event = LifecycleEvent {
            action_cause: None,
            operation,
            boundary: Some(Boundary::Start),
            round: 3,
            actor: None,
            subject: None,
            result: None,
        };
        game.enter_timing(TimingContext::from_lifecycle(&event).unwrap())
            .unwrap();
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::OldMaster);
        assert_eq!(
            timing.choices[0].effect,
            TimingEffect::Receive {
                goods: goods(&[(Good::Wood, 1)]),
            }
        );
    }

    #[test]
    fn first_round_initializes_work_phase_snapshot_before_any_placement() {
        let mut game = Game::new(9137, 0).unwrap();

        assert_eq!(game.state.work_phase_facts.players.len(), PLAYER_COUNT);
        assert!(
            game.state
                .work_phase_facts
                .players
                .iter()
                .all(|facts| facts.spaces.is_empty())
        );
        game.capture_work_phase_end();
        assert_eq!(game.state.work_phase_facts.players.len(), PLAYER_COUNT);
    }
    fn feed_pellets_fixture(extra: &[CardId]) -> Game {
        let id = CardId::try_from(101338).unwrap();
        let mut game = fixture();
        let mut hand = vec![id];
        hand.extend_from_slice(extra);
        game.state.card_table = crate::card_table::CardTable::new([
            hand.iter()
                .copied()
                .filter(|card| {
                    crate::card_metadata::metadata(*card).kind != cards::CardKind::MajorImprovement
                })
                .collect(),
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for card in hand {
            setup_owned(&mut game, card);
        }
        game
    }
    #[test]
    fn feed_pellets_species_choices_share_one_harvest_budget_save_retry_undo() {
        let card = CardId::try_from(101338).unwrap();
        for selected in 0..3 {
            let mut game = feed_pellets_fixture(&[]);
            game.state.players[0].farm = farm_with_pastures(3);
            game.state.players[0].inventory = goods(&[
                (Good::Vegetable, 3),
                (Good::Sheep, 1),
                (Good::Boar, 1),
                (Good::Cattle, 1),
            ]);
            assert!(game.card_conversion_quote(0, card, selected, 1).is_err());
            assert!(game.card_conversion_quote(1, card, selected, 1).is_err());
            enter_harvest(&mut game, 4);
            let opportunity = game
                .state
                .lifecycle
                .front()
                .unwrap()
                .event
                .operation
                .event_id;
            let mut nonowner = game.clone();
            nonowner.state.card_table =
                crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                    .unwrap();
            assert!(
                nonowner
                    .card_conversion_quote(0, card, selected, 1)
                    .is_err()
            );
            let mut changed = game.clone();
            changed.state.players[0]
                .inventory
                .remove(&[Good::Sheep, Good::Boar, Good::Cattle][selected]);
            let unchanged = changed.clone();
            assert!(
                changed
                    .commit_card_conversion(
                        0,
                        crate::mooch::ConversionSource::Owned {
                            source: changed.state.card_table.rule_source(0, card).unwrap(),
                        },
                        selected,
                        1,
                        Target::HarvestFeeding,
                        Some(opportunity)
                    )
                    .is_err()
            );
            assert_eq!(changed, unchanged);
            let before = game.state.clone();
            let command = Command::ConvertCard {
                player: 0,
                card,
                recipe_index: selected,
                units: 1,
            };
            let transition = game.apply("pellets-one", command.clone()).unwrap();
            let once = game.clone();
            assert_eq!(game.apply("pellets-one", command).unwrap(), transition);
            assert_eq!(game, once);
            game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
            run_until(&mut game, |g| g.feeding_observation().is_some());
            assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 2);
            let animal = [Good::Sheep, Good::Boar, Good::Cattle][selected];
            assert_eq!(game.state.players[0].inventory[&animal], 2);
            assert_eq!(game.state.conversion_usage.len(), 1);
            let encoded = serde_json::to_value(&game.state.conversion_usage[0]).unwrap();
            assert_eq!(encoded["scope"]["kind"], "card");
            game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
            for recipe_index in 0..3 {
                let unchanged = game.clone();
                assert!(
                    game.apply(
                        &format!("pellets-second-{recipe_index}"),
                        Command::ConvertCard {
                            player: 0,
                            card,
                            recipe_index,
                            units: 1
                        }
                    )
                    .is_err()
                );
                assert_eq!(game, unchanged);
                assert!(
                    game.commit_card_conversion(
                        0,
                        crate::mooch::ConversionSource::Owned {
                            source: game.state.card_table.rule_source(0, card).unwrap(),
                        },
                        recipe_index,
                        1,
                        Target::HarvestFeeding,
                        Some(opportunity)
                    )
                    .is_err()
                );
                assert_eq!(game, unchanged);
            }
            apply(&mut game, Command::Undo { player: 0 });
            assert_eq!(game.state, before);
            assert!(game.state.conversion_usage.is_empty());
            apply(
                &mut game,
                Command::ConvertCard {
                    player: 0,
                    card,
                    recipe_index: selected,
                    units: 1,
                },
            );
            run_until(&mut game, |g| g.feeding_observation().is_some());
            enter_harvest(&mut game, 7);
            assert!(
                game.card_conversion_quote(0, card, (selected + 1) % 3, 1)
                    .is_ok()
            );
        }
    }
    #[test]
    fn feed_pellets_keeps_original_budget_through_suspended_feeding_grant() {
        let card = CardId::FeedPellets;
        let mut game = feed_pellets_fixture(&[CardId::MasterBuilder, CardId::Architect]);
        for x in 2..=4 {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Build {
                    rooms: vec![c(x, 0)],
                    stables: vec![],
                })
                .unwrap()
                .0;
        }
        game.state.players[0].inventory =
            goods(&[(Good::Food, 20), (Good::Vegetable, 2), (Good::Sheep, 1)]);
        enter_harvest(&mut game, 4);
        let opportunity = game.card_conversion_quote(0, card, 0, 1).unwrap().2;
        let claim = game.during_ability_choices().into_iter().next().unwrap();
        apply(&mut game, claim);
        let build = game
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command, Command::ChooseFarm { plan: FarmPlan::Build { rooms, .. }, .. } if rooms.len() == 1))
            .unwrap();
        apply(&mut game, build);
        run_until(&mut game, |g| {
            g.timing_observation().is_some_and(|timing| {
                timing.operation.target == "house-extend"
                    && timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::Architect)
            })
        });
        assert_eq!(game.state.phase, Phase::Feeding);
        assert!(
            !game
                .state
                .lifecycle
                .iter()
                .any(|step| step.event.operation.target == "harvest-feeding")
        );
        assert!(game.state.timing_frames.iter().any(|frame| {
            !serde_json::to_value(frame).unwrap()["suspended_lifecycle"]
                .as_array()
                .unwrap()
                .is_empty()
        }));
        let selected = Command::ConvertCard {
            player: 0,
            card,
            recipe_index: 0,
            units: 1,
        };
        assert!(
            game.legal_actions().contains(&selected),
            "feeding stays open inside the Architect reaction to a granted room"
        );
        assert_eq!(
            game.card_conversion_quote(0, card, 0, 1).unwrap().2,
            opportunity
        );
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        assert_eq!(restored, game);
        game.apply("pellets-nested-grant", selected.clone())
            .unwrap();
        restored.apply("pellets-nested-grant", selected).unwrap();
        run_until(&mut game, |g| g.feeding_observation().is_some());
        run_until(&mut restored, |g| g.feeding_observation().is_some());
        assert_eq!(restored, game);
        assert_eq!(game.state.players[0].farm.room_count(), 6);
        assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 1);
        assert_eq!(
            game.state.conversion_usage[0].opportunity_id,
            opportunity.unwrap()
        );
        let before = game.clone();
        assert!(
            game.apply(
                "pellets-nested-second",
                Command::ConvertCard {
                    player: 0,
                    card,
                    recipe_index: 0,
                    units: 1,
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
    }

    #[test]
    fn feed_pellets_late_species_is_available_inside_feeding_housing() {
        let card = CardId::try_from(101338).unwrap();
        let mut game = feed_pellets_fixture(&[CardId::SheepFarmer]);
        game.state.players[0].farm = farm_with_pastures(2);
        game.state.players[0].inventory = goods(&[(Good::Sheep, 3)]);
        enter_harvest(&mut game, 4);
        assert!(game.card_conversion_quote(0, card, 0, 1).is_err());
        assert!(game.card_conversion_quote(0, card, 1, 1).is_err());
        let source = game.allocate_id().unwrap();
        game.queue_card_receipts(
            CardId::MarketStall,
            source,
            source,
            vec![(0, goods(&[(Good::Vegetable, 1)]))],
            None,
        )
        .unwrap();
        run_until(&mut game, |g| g.feeding_observation().is_some());
        assert!(game.card_conversion_quote(0, card, 0, 1).is_ok());
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::SheepFarmer,
                recipe_index: 0,
                units: 1,
            },
        );
        run_until(&mut game, |g| g.housing_observation().is_some());
        assert!(game.feeding_observation().is_none());
        assert!(game.card_conversion_quote(0, card, 0, 1).is_err());
        let newly_eligible = Command::ConvertCard {
            player: 0,
            card,
            recipe_index: 1,
            units: 1,
        };
        assert!(game.legal_actions().contains(&newly_eligible));
        apply(&mut game, newly_eligible);
        run_until(&mut game, |g| g.feeding_observation().is_some());
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Boar, 2), (Good::Cattle, 1)])
        );
        assert_eq!(game.state.conversion_usage.len(), 1);
    }
    #[test]
    fn feed_pellets_output_is_an_ordinary_cookable_animal() {
        let card = CardId::try_from(101338).unwrap();
        let mut game = feed_pellets_fixture(&[CardId::Fireplace2]);
        game.state.players[0].inventory = goods(&[(Good::Sheep, 1), (Good::Vegetable, 1)]);
        enter_harvest(&mut game, 4);
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card,
                recipe_index: 0,
                units: 1,
            },
        );
        run_until(&mut game, |g| g.housing_observation().is_some());
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 2);
        let cook = Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index: 1,
            units: 1,
        };
        assert!(game.legal_actions().contains(&cook));
        apply(&mut game, cook);
        run_until(&mut game, |g| g.feeding_observation().is_some());
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Sheep, 1), (Good::Food, 2)])
        );
        let result = game
            .state
            .lifecycle_trace
            .iter()
            .find_map(|event| {
                if event.operation.target == "goods-convert" && event.boundary.is_none() {
                    match &event.result {
                        Some(rounds::LifecycleResult::CardConversion {
                            source_card,
                            input,
                            output,
                            ..
                        }) if *source_card == card => Some((input, output)),
                        _ => None,
                    }
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(result.0, &goods(&[(Good::Vegetable, 1)]));
        assert_eq!(result.1, &goods(&[(Good::Sheep, 1)]));
    }
}
