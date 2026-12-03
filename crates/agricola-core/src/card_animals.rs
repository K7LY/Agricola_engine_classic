//! Activation-bound returned loans and consumed animal markers.
use super::*;
use crate::occupation_sources::RuleSource;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CardAnimalHolding {
    RoundCardFences {
        remaining: BTreeSet<String>,
    },
    DistinctMarkers {
        goods: BTreeSet<Good>,
    },
    DrawBag {
        bag: crate::veterinarian::VeterinarianBag,
    },
    NurseryBirths {
        animals: Inventory,
    },
    LoanReturned {
        animals: Inventory,
    },
    CropLoanReturned {
        crops: Inventory,
    },
    StoredConverted {
        animals: Inventory,
    },
    StoredGoods {
        goods: Inventory,
    },
    HeldFences {
        count: std::num::NonZeroU8,
    },
    HeldStables {
        count: std::num::NonZeroU8,
    },
    GrainOnImprovements {
        markers: BTreeMap<CardId, std::num::NonZeroU32>,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardAnimalState {
    pub source: RuleSource,
    pub holding: CardAnimalHolding,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CardAnimalMovement {
    ReturnRoundFence {
        space: String,
    },
    ReserveFencePieces {
        amount: u32,
    },
    HoldStablePiece,
    StoreDistinctMarker {
        good: Good,
    },
    StorePersonalBuildingResource {
        good: Good,
    },
    MoveStorehouseGoods {
        operation: cards::StorehouseOperation,
        goods: Inventory,
    },
    ReturnLoan {
        animals: Inventory,
    },
    StoreConverted {
        animal: Good,
        amount: u32,
    },
    RedeemConverted {},
    StoreGoods {
        good: Good,
        amount: u32,
    },
    StorePaidBuildingResource {
        good: Good,
    },
}
/// Canonical half-open ordinal ranges in one actual conversion's animal credit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConvertedAnimalClaim {
    pub source: CardId,
    pub animal: Good,
    pub ranges: Vec<(u32, u32)>,
}
fn incompatible(a: CardId, b: CardId) -> bool {
    a == b
        || !matches!(
            (a, b),
            (CardId::BrushMaker, CardId::BasinMaker) | (CardId::BasinMaker, CardId::BrushMaker)
        )
}
/// No per-animal allocation or iteration: inventory can contain u32 quantities.
pub(crate) fn free_converted_ranges(
    claims: &[ConvertedAnimalClaim],
    source: CardId,
    animal: Good,
    total: u32,
) -> Vec<(u32, u32)> {
    let mut occupied: Vec<_> = claims
        .iter()
        .filter(|c| c.animal == animal && incompatible(source, c.source))
        .flat_map(|c| c.ranges.iter().copied())
        .collect();
    occupied.sort_unstable();
    let mut cursor = 0;
    let mut free = Vec::new();
    for (start, end) in occupied {
        let start = start.min(total);
        let end = end.min(total);
        if cursor < start {
            free.push((cursor, start));
        }
        cursor = cursor.max(end);
    }
    if cursor < total {
        free.push((cursor, total));
    }
    free
}
impl Game {
    pub(crate) fn fencing_master_pieces(&self, player: usize) -> u32 {
        let Some(source) = self
            .state
            .card_table
            .rule_source(player, CardId::FencingMaster)
        else {
            return 0;
        };
        self.state
            .card_animal_states
            .iter()
            .find_map(|state| match state.holding {
                CardAnimalHolding::HeldFences { count } if state.source == source => {
                    Some(u32::from(count.get()))
                }
                _ => None,
            })
            .unwrap_or(0)
    }

    pub(crate) fn fencing_master_reserve_limit(&self, player: usize) -> u32 {
        let occupation_plays = self
            .state
            .card_table
            .successful_plays()
            .filter(|play| {
                play.owner == player
                    && cards::metadata(play.card).kind == cards::CardKind::Occupation
            })
            .take(4)
            .count();
        self.available_fence_pieces(player, None)
            .min(if occupation_plays >= 4 { 1 } else { 2 })
    }

    pub(crate) fn use_fencing_master_pieces(&mut self, player: usize, built: u32) {
        let Some(source) = self
            .state
            .card_table
            .rule_source(player, CardId::FencingMaster)
        else {
            return;
        };
        let Some(index) = self
            .state
            .card_animal_states
            .iter()
            .position(|state| state.source == source)
        else {
            return;
        };
        let CardAnimalHolding::HeldFences { count } = self.state.card_animal_states[index].holding
        else {
            return;
        };
        let remaining = count.get().saturating_sub(built.min(15) as u8);
        if let Some(count) = std::num::NonZeroU8::new(remaining) {
            self.state.card_animal_states[index].holding = CardAnimalHolding::HeldFences { count };
        } else {
            self.state.card_animal_states.remove(index);
        }
    }

    pub(crate) fn converted_animal_redemption(&self, player: usize) -> Option<u32> {
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::SchlachterChurch)?;
        let state = self
            .state
            .card_animal_states
            .iter()
            .find(|state| state.source == source)?;
        let CardAnimalHolding::StoredConverted { animals } = &state.holding else {
            return None;
        };
        let amount = animals
            .values()
            .copied()
            .try_fold(0_u32, u32::checked_add)?;
        let personal = self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        (amount > 0 && personal.checked_add(amount).is_some()).then_some(amount)
    }

    pub(crate) fn round_card_fences(&self, source: RuleSource) -> Option<&BTreeSet<String>> {
        self.state
            .card_animal_states
            .iter()
            .find_map(|state| match &state.holding {
                CardAnimalHolding::RoundCardFences { remaining } if state.source == source => {
                    Some(remaining)
                }
                _ => None,
            })
    }
    pub(crate) fn place_round_card_fences(&mut self, player: usize) {
        let Some(source) = self
            .state
            .card_table
            .rule_source(player, CardId::PestExterminator)
        else {
            return;
        };
        let farm = &self.state.players[player].farm;
        if !farm.fences().is_empty()
            || farm.hops_fence_count() > 0
            || self.available_fence_pieces(player, None) < 14
            || self.round_card_fences(source).is_some()
        {
            return;
        }
        self.state.card_animal_states.push(CardAnimalState {
            source,
            holding: CardAnimalHolding::RoundCardFences {
                remaining: self.round_order.iter().cloned().collect(),
            },
        });
    }

    pub(crate) fn stored_goods_for_source(&self, source: RuleSource) -> Option<&Inventory> {
        let state = self
            .state
            .card_animal_states
            .iter()
            .find(|state| state.source == source)?;
        match &state.holding {
            card_animals::CardAnimalHolding::StoredGoods { goods } => Some(goods),
            _ => None,
        }
    }

    pub(crate) fn queue_follow_up_receipt(
        &mut self,
        player: usize,
        source: AbilityReceiptSource,
        goods: Inventory,
        from: GoodsSource,
        origin: &OperationRef,
    ) -> Result<(), RuleError> {
        let receive = self.operation("goods-receive", Some(origin.event_id))?;
        let bundle_id = self.allocate_id()?;
        let mut steps = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &receive,
            Some(player),
            rounds::LifecycleEffect::ReceiveAbility {
                from: from.clone(),
                player,
                bundle_id,
                source: source.clone(),
                goods: goods.clone(),
            },
        );
        let action_cause = self.active_action_conversion_cause(player).filter(|cause| {
            cause.action_event_id == source.trigger_event_id && cause.player == player
        });
        for step in &mut steps {
            step.event.action_cause = action_cause;
            step.event.subject = Some(rounds::LifecycleSubject::AbilityReceipt {
                bundle_id,
                source: source.clone(),
                from: from.clone(),
                goods: goods.clone(),
            });
        }
        let position = self
            .state
            .lifecycle
            .iter()
            .position(|s| s.event.operation != *origin)
            .unwrap_or(self.state.lifecycle.len());
        for (offset, step) in steps.into_iter().enumerate() {
            self.state.lifecycle.insert(position + offset, step);
        }
        Ok(())
    }
    pub(crate) fn held_founding_father_stables(&self, player: usize) -> usize {
        let Some(source) = self
            .state
            .card_table
            .rule_source(player, CardId::FoundingFather)
        else {
            return 0;
        };
        self.state
            .card_animal_states
            .iter()
            .find_map(|state| match state.holding {
                CardAnimalHolding::HeldStables { count } if state.source == source => {
                    Some(usize::from(count.get()))
                }
                _ => None,
            })
            .unwrap_or(0)
    }

    pub(crate) fn use_founding_father_stable(&mut self, player: usize) -> Result<(), RuleError> {
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::FoundingFather)
            .ok_or_else(|| RuleError::InvalidDecision("stable holder is inactive".into()))?;
        let position = self
            .state
            .card_animal_states
            .iter()
            .position(|state| state.source == source)
            .ok_or_else(|| RuleError::InvalidDecision("Founding Father holds no stable".into()))?;
        let CardAnimalHolding::HeldStables { count } =
            self.state.card_animal_states[position].holding
        else {
            return Err(RuleError::InvalidDecision("wrong stable holding".into()));
        };
        if let Some(count) = std::num::NonZeroU8::new(count.get() - 1) {
            self.state.card_animal_states[position].holding =
                CardAnimalHolding::HeldStables { count };
        } else {
            self.state.card_animal_states.remove(position);
        }
        Ok(())
    }

    pub(crate) fn clear_expired_borrowed_goods(&mut self) {
        let table = &self.state.card_table;
        self.state.card_animal_states.retain(|state| {
            matches!(state.source, RuleSource::Physical { .. })
                || table.rule_source_live(state.source)
        });
        for player in &mut self.state.players {
            player.card_crops.clear_expired_borrowed(table);
        }
    }
    pub(crate) fn additional_scoring_animals(&self, player: usize) -> Inventory {
        let mut animals = goods(&[(
            Good::Sheep,
            self.state.players[player].gift_sheep.len() as u32,
        )]);
        if self
            .state
            .card_table
            .rule_source(player, CardId::Ram)
            .is_some()
        {
            let sheep = animals.entry(Good::Sheep).or_insert(0);
            *sheep = sheep.saturating_add(1);
        }
        animals
    }

    pub(crate) fn nursery_animals(&self, player: usize) -> Option<&Inventory> {
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::AnimalNursery)?;
        self.state
            .card_animal_states
            .iter()
            .find_map(|state| match &state.holding {
                CardAnimalHolding::NurseryBirths { animals } if state.source == source => {
                    Some(animals)
                }
                _ => None,
            })
    }

    pub(crate) fn store_nursery_birth(
        &mut self,
        source: RuleSource,
        operation: &OperationRef,
        animal: Good,
        amount: u32,
    ) -> Result<LifecycleResult, RuleError> {
        let invalid = || {
            RuleError::InvalidDecision(
                "Animal Nursery requires an active card and a matching newborn".into(),
            )
        };
        if source.card() != CardId::AnimalNursery
            || !self.state.card_table.rule_source_live(source)
            || operation.target != "animal-nursery-store"
            || amount == 0
            || !self.state.lifecycle_trace.iter().rev().any(|event| {
                Some(event.operation.event_id) == operation.parent_event_id
                    && event.actor == Some(source.user()) && event.boundary.is_none()
                    && matches!(event.result, Some(LifecycleResult::Breeding { animal: born, offspring, .. }) if born == animal && offspring >= amount)
            })
        {
            return Err(invalid());
        }
        let held = self
            .state
            .card_animal_states
            .iter_mut()
            .find(|state| state.source == source);
        if let Some(held) = held {
            let CardAnimalHolding::NurseryBirths { animals } = &mut held.holding else {
                return Err(invalid());
            };
            let count = animals.entry(animal).or_insert(0);
            *count = count.checked_add(amount).ok_or_else(invalid)?;
        } else {
            self.state.card_animal_states.push(CardAnimalState {
                source,
                holding: CardAnimalHolding::NurseryBirths {
                    animals: goods(&[(animal, amount)]),
                },
            });
        }
        Ok(LifecycleResult::NurseryBirth {
            source,
            animal,
            amount,
        })
    }

    /// Dead markers affect the printed counting rules, never live housing or breeding.
    pub(crate) fn inventory_with_taxidermist(&self, player: usize) -> Inventory {
        let mut inventory = self.state.players[player].inventory.clone();
        let source = CardId::Taxidermist;
        if self
            .state
            .card_table
            .rule_cards(player)
            .is_ok_and(|owned| owned.contains(&source))
        {
            let activation = self.state.card_table.rule_source(player, source);
            if let Some(CardAnimalState {
                holding: CardAnimalHolding::StoredConverted { animals },
                ..
            }) = self
                .state
                .card_animal_states
                .iter()
                .find(|s| Some(s.source) == activation)
            {
                for (&good, &amount) in animals {
                    let current = inventory.get(&good).copied().unwrap_or(0);
                    inventory.insert(good, current.saturating_add(amount));
                }
            }
        }
        inventory
    }
    pub(crate) fn move_card_animals(
        &mut self,
        player: usize,
        source: &AbilityReceiptSource,
        movement: &CardAnimalMovement,
    ) -> Result<(), RuleError> {
        let invalid =
            || RuleError::InvalidDecision("card animal movement is no longer valid".into());
        if !self.ability_payment_active(player, source)
            || (source.source.user() != player
                && !matches!(
                    movement,
                    CardAnimalMovement::StorePaidBuildingResource { .. }
                ))
            || !self.state.card_table.rule_source_live(source.source)
        {
            return Err(invalid());
        }
        let ability_index = match source.key {
            BoundaryKey::Ability { ability_index, .. }
            | BoundaryKey::BorrowedAbility { ability_index, .. } => ability_index,
            _ => return Err(invalid()),
        };
        let definition = cards::card(source.card()).map_err(|_| invalid())?;
        let ability = definition
            .abilities
            .get(usize::from(ability_index))
            .ok_or_else(invalid)?;
        let holding = match (movement, &ability.effect) {
            (
                CardAnimalMovement::ReserveFencePieces { amount },
                cards::AbilityEffect::ReserveFencePieces,
            ) if *amount > 0 && *amount <= self.fencing_master_reserve_limit(player) => {
                let count = self.fencing_master_pieces(player) + amount;
                CardAnimalHolding::HeldFences {
                    count: std::num::NonZeroU8::new(u8::try_from(count).map_err(|_| invalid())?)
                        .ok_or_else(invalid)?,
                }
            }
            (CardAnimalMovement::HoldStablePiece, cards::AbilityEffect::HoldStablePiece) => {
                let frame = self.state.timing_frames.last().ok_or_else(invalid)?;
                if !matches!(
                    self.timing_effect(frame, source.key)?,
                    Some(cards::Effect::HoldStablePiece {
                        source: CardId::FoundingFather
                    })
                ) {
                    return Err(invalid());
                }
                let count = self.held_founding_father_stables(player) + 1;
                CardAnimalHolding::HeldStables {
                    count: std::num::NonZeroU8::new(u8::try_from(count).map_err(|_| invalid())?)
                        .ok_or_else(invalid)?,
                }
            }
            (
                CardAnimalMovement::ReturnRoundFence { space },
                cards::AbilityEffect::ReturnRoundFence,
            ) => {
                let frame = self.state.timing_frames.last().ok_or_else(invalid)?;
                if !matches!(self.timing_effect(frame, source.key)?, Some(cards::Effect::ReturnRoundFence { space: expected }) if expected == *space)
                {
                    return Err(invalid());
                }
                let mut remaining = self
                    .round_card_fences(source.source)
                    .cloned()
                    .ok_or_else(invalid)?;
                if !remaining.remove(space) {
                    return Err(invalid());
                }
                CardAnimalHolding::RoundCardFences { remaining }
            }
            (
                CardAnimalMovement::MoveStorehouseGoods { operation, goods },
                cards::AbilityEffect::StorehouseStock {
                    operation: expected,
                },
            ) if operation == expected => {
                self.move_storehouse_goods(source.source, *operation, goods)?
            }
            (
                CardAnimalMovement::StorePaidBuildingResource { good },
                cards::AbilityEffect::StorePaidBuildingResource,
            ) => self.store_expert_builder_resource(player, source, *good)?,
            (
                CardAnimalMovement::StorePersonalBuildingResource { good },
                cards::AbilityEffect::StorePersonalBuildingResource,
            ) if cards::is_building_resource(*good) => {
                let mut goods = self
                    .state
                    .card_animal_states
                    .iter()
                    .find(|state| state.source == source.source)
                    .map(|state| match &state.holding {
                        CardAnimalHolding::StoredGoods { goods } => Ok(goods.clone()),
                        _ => Err(invalid()),
                    })
                    .transpose()?
                    .unwrap_or_default();
                let total = goods
                    .get(good)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(1)
                    .ok_or_else(invalid)?;
                crate::farm_actions::pay_inventory(
                    &mut self.state.players[player].inventory,
                    &crate::goods(&[(*good, 1)]),
                )?;
                goods.insert(*good, total);
                CardAnimalHolding::StoredGoods { goods }
            }
            (
                CardAnimalMovement::StoreDistinctMarker { good },
                cards::AbilityEffect::StoreDistinctMarker { good: allowed },
            ) if good == allowed => {
                let frame = self.state.timing_frames.last().ok_or_else(invalid)?;
                if !matches!(self.timing_effect(frame, source.key)?, Some(cards::Effect::StoreDistinctMarker { good: candidate, .. }) if candidate == *good)
                {
                    return Err(invalid());
                }
                let mut goods = self
                    .state
                    .card_animal_states
                    .iter()
                    .find(|state| state.source == source.source)
                    .map(|state| match &state.holding {
                        CardAnimalHolding::DistinctMarkers { goods } => Ok(goods.clone()),
                        _ => Err(invalid()),
                    })
                    .transpose()?
                    .unwrap_or_default();
                if !goods.insert(*good) {
                    return Err(invalid());
                }
                if matches!(good, Good::Sheep | Good::Boar | Good::Cattle) {
                    self.allocate_converted_animals(source, *good, 1)?;
                }
                CardAnimalHolding::DistinctMarkers { goods }
            }
            (
                CardAnimalMovement::ReturnLoan { animals },
                cards::AbilityEffect::ReturnAnimals { animals: allowed },
            ) => {
                if self.animal_feed_due(player)
                    || animals.is_empty()
                    || animals
                        .iter()
                        .any(|(&good, &amount)| amount != 1 || !allowed.contains(&good))
                    || self
                        .state
                        .card_animal_states
                        .iter()
                        .any(|s| s.source == source.source)
                {
                    return Err(invalid());
                }
                for (&good, &amount) in animals {
                    let held = self.state.players[player]
                        .inventory
                        .get(&good)
                        .copied()
                        .unwrap_or(0);
                    if held < amount {
                        return Err(invalid());
                    }
                }
                for (&good, &amount) in animals {
                    let inventory = &mut self.state.players[player].inventory;
                    let remaining = inventory[&good] - amount;
                    if remaining == 0 {
                        inventory.remove(&good);
                    } else {
                        inventory.insert(good, remaining);
                    }
                    // Remove the returned physical animal from its former housing.
                    if let Some(index) = self.state.players[player]
                        .housing
                        .iter()
                        .position(|p| p.animal.good() == good)
                    {
                        let placement = &mut self.state.players[player].housing[index];
                        placement.count -= 1;
                        if placement.count == 0 {
                            self.state.players[player].housing.remove(index);
                        }
                    }
                }
                self.consume_terminal_animals(player, animals);
                CardAnimalHolding::LoanReturned {
                    animals: animals.clone(),
                }
            }
            (
                CardAnimalMovement::StoreConverted { animal, amount },
                cards::AbilityEffect::StoreConvertedAnimals { animal: allowed },
            ) if animal == allowed && *amount > 0 => {
                let old = self
                    .state
                    .card_animal_states
                    .iter()
                    .find(|s| s.source == source.source);
                let mut animals = match old.map(|s| &s.holding) {
                    Some(CardAnimalHolding::StoredConverted { animals })
                        if source.card() == CardId::SchlachterChurch && animals.is_empty() =>
                    {
                        return Err(invalid());
                    }
                    Some(CardAnimalHolding::StoredConverted { animals }) => animals.clone(),
                    None => Inventory::new(),
                    _ => return Err(invalid()),
                };
                let total = animals
                    .get(animal)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(*amount)
                    .ok_or_else(invalid)?;
                if source.card() == CardId::Taxidermist && total > 1 {
                    return Err(invalid());
                }
                self.allocate_converted_animals(source, *animal, *amount)?;
                animals.insert(*animal, total);
                CardAnimalHolding::StoredConverted { animals }
            }
            (
                CardAnimalMovement::RedeemConverted {},
                cards::AbilityEffect::RedeemConvertedAnimals,
            ) if self.converted_animal_redemption(player).is_some() => {
                // A previously filled but now empty conversion holding marks the spent Church.
                CardAnimalHolding::StoredConverted {
                    animals: Inventory::new(),
                }
            }
            (
                CardAnimalMovement::StoreGoods { good, amount },
                cards::AbilityEffect::StoreSupplyGood { .. }
                | cards::AbilityEffect::StoreConvertedCrop { .. }
                | cards::AbilityEffect::StoreFishingFood
                | cards::AbilityEffect::StoreReedForAnimalFood,
            ) => {
                let frame = self.state.timing_frames.last().ok_or_else(invalid)?;
                if !matches!(self.timing_effect(frame, source.key)?, Some(cards::Effect::StoreSupplyGood { good: candidate, amount: expected, .. }) if candidate == *good && *amount > 0 && *amount <= expected.get())
                {
                    return Err(invalid());
                }
                let mut goods = self
                    .state
                    .card_animal_states
                    .iter()
                    .find(|state| state.source == source.source)
                    .map(|state| match &state.holding {
                        CardAnimalHolding::StoredGoods { goods } => Ok(goods.clone()),
                        _ => Err(invalid()),
                    })
                    .transpose()?
                    .unwrap_or_default();
                let total = goods
                    .get(good)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(*amount)
                    .ok_or_else(invalid)?;
                if source.card() == CardId::FishPond {
                    let root = self
                        .state
                        .pending
                        .as_mut()
                        .and_then(crate::Pending::worker_action_mut)
                        .filter(|p| p.player == player && p.space == "fishing")
                        .ok_or_else(invalid)?;
                    let stored = root
                        .action_use
                        .fish_pond_food
                        .map_or(0, std::num::NonZeroU32::get);
                    root.action_use.fish_pond_food =
                        std::num::NonZeroU32::new(stored.checked_add(*amount).ok_or_else(invalid)?);
                    crate::farm_actions::pay_inventory(
                        &mut self.state.players[player].inventory,
                        &crate::goods(&[(*good, *amount)]),
                    )?;
                }
                goods.insert(*good, total);
                CardAnimalHolding::StoredGoods { goods }
            }
            (
                CardAnimalMovement::StoreGoods {
                    good: Good::Food,
                    amount,
                },
                cards::AbilityEffect::StoreSheepConversionFood,
            ) => {
                if *amount == 0 || *amount != self.converted_animal_input(source, Good::Sheep)? {
                    return Err(invalid());
                }
                let mut goods = self
                    .state
                    .card_animal_states
                    .iter()
                    .find(|s| s.source == source.source)
                    .map(|s| match &s.holding {
                        CardAnimalHolding::StoredGoods { goods } => Ok(goods.clone()),
                        _ => Err(invalid()),
                    })
                    .transpose()?
                    .unwrap_or_default();
                let total = goods
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(*amount)
                    .ok_or_else(invalid)?;
                goods.insert(Good::Food, total);
                CardAnimalHolding::StoredGoods { goods }
            }
            (
                CardAnimalMovement::StoreGoods { good, amount },
                cards::AbilityEffect::StoreConversionGoods { rule },
            ) if *amount > 0 && *good == rule.good() => {
                let paid = self.state.lifecycle_trace.iter().rev().find_map(|event| {
                    if event.boundary.is_some() || event.actor != Some(player) {
                        return None;
                    }
                    match (&event.subject, &event.result) {
                        (
                            Some(LifecycleSubject::AbilityPayment {
                                source: paid_source,
                                ..
                            }),
                            Some(LifecycleResult::Payment { goods }),
                        ) if paid_source == source && event.operation.target == "goods-pay" => {
                            Some(goods.len() == 1 && goods.get(good) == Some(amount))
                        }
                        (_, Some(LifecycleResult::CardAnimals { source: stored, .. }))
                            if stored == source =>
                        {
                            Some(false)
                        }
                        _ => None,
                    }
                });
                if paid != Some(true) {
                    return Err(invalid());
                }
                let old = self
                    .state
                    .card_animal_states
                    .iter()
                    .find(|s| s.source == source.source);
                let mut goods = match old.map(|s| &s.holding) {
                    Some(CardAnimalHolding::StoredGoods { goods }) => goods.clone(),
                    None => Inventory::new(),
                    _ => return Err(invalid()),
                };
                let total = goods
                    .get(good)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(*amount)
                    .ok_or_else(invalid)?;
                if *rule == cards::ConversionStoreRule::PeltFood
                    && total > self.state.players[player].farm.room_count() as u32
                {
                    return Err(invalid());
                }
                if *rule == cards::ConversionStoreRule::BasinWood {
                    self.allocate_converted_animals(source, Good::Boar, amount.div_ceil(2))?;
                }
                goods.insert(*good, total);
                CardAnimalHolding::StoredGoods { goods }
            }
            _ => return Err(invalid()),
        };
        if let Some(old) = self
            .state
            .card_animal_states
            .iter_mut()
            .find(|s| s.source == source.source)
        {
            old.holding = holding;
        } else {
            self.state.card_animal_states.push(CardAnimalState {
                source: source.source,
                holding,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod k_consumption_claim_tests {
    use super::*;
    use crate::rounds::LifecycleEffect;

    fn advance(game: &mut Game) {
        game.apply(&format!("storage-{}", game.ledger.len()), Command::Advance)
            .unwrap();
    }

    fn paid_storage(card: CardId) -> (Game, AbilityReceiptSource, CardAnimalMovement) {
        let mut game = Game::new(9137, 0).unwrap();
        let occupations = [CardId::Woodcutter, CardId::ClayMixer, CardId::Fisherman];
        game.state.card_table = CardTable::new([
            occupations.into_iter().chain([card]).collect(),
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for owned in occupations.into_iter().chain([card, CardId::Fireplace2]) {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    owned,
                    &goods(&[(Good::Wood, 20), (Good::Clay, 20), (Good::Food, 20)]),
                    CostChoice::Resources,
                    (cards::metadata(owned).kind == cards::CardKind::Occupation).then_some(0),
                    game.state.round,
                )
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, activation)
                .unwrap();
        }
        game.state.players[0].inventory = goods(&[(Good::Boar, 2), (Good::Wood, 2)]);
        let recipe_index = cards::card(CardId::Fireplace2)
            .unwrap()
            .conversions
            .iter()
            .position(|recipe| recipe.input_per_unit.contains_key(&Good::Boar))
            .unwrap();
        game.apply(
            "storage-cook",
            Command::ConvertCard {
                player: 0,
                card: CardId::Fireplace2,
                recipe_index,
                units: 2,
            },
        )
        .unwrap();
        for _ in 0..100 {
            if let Some(timing) = game.timing_observation() {
                let choice = timing
                    .choices
                    .into_iter()
                    .find(|choice| choice.source_card == card)
                    .unwrap();
                game.apply(
                    "storage-choose",
                    Command::ChooseEffectOption {
                        player: 0,
                        key: choice.key,
                        option: EffectOption::StoreConversionGoods { amount: 1 },
                    },
                )
                .unwrap();
                break;
            }
            advance(&mut game);
        }
        for _ in 0..100 {
            if let Some(LifecycleEffect::CardAnimals {
                source, movement, ..
            }) = game.state.lifecycle.front().map(|step| &step.effect)
            {
                let source = source.clone();
                let movement = movement.clone();
                return (game, source, movement);
            }
            advance(&mut game);
        }
        panic!("storage did not reach its paid body");
    }

    #[test]
    fn k_consumption_stored_goods_require_exact_completed_payment() {
        for card in [CardId::BasinMaker, CardId::Pelts] {
            let (mut game, source, movement) = paid_storage(card);
            let payment = game
                .state
                .lifecycle_trace
                .iter()
                .rposition(|event| {
                    event.boundary.is_none()
                        && matches!(&event.subject,
                            Some(LifecycleSubject::AbilityPayment { source: paid, .. })
                                if paid == &source)
                        && matches!(event.result, Some(LifecycleResult::Payment { .. }))
                })
                .unwrap();
            for fault in 0..4 {
                let mut stale = game.clone();
                let mut changed = movement.clone();
                match fault {
                    0 => {
                        stale.state.lifecycle_trace.remove(payment);
                    }
                    1 => stale.state.lifecycle_trace[payment].actor = Some(1),
                    2 => {
                        let Some(LifecycleSubject::AbilityPayment { source: paid, .. }) =
                            &mut stale.state.lifecycle_trace[payment].subject
                        else {
                            unreachable!()
                        };
                        paid.trigger_event_id += 1;
                    }
                    _ => {
                        let CardAnimalMovement::StoreGoods { amount, .. } = &mut changed else {
                            unreachable!()
                        };
                        *amount = 2;
                    }
                }
                let before = stale.state.clone();
                assert!(stale.move_card_animals(0, &source, &changed).is_err());
                assert_eq!(stale.state, before, "{card:?}: fault {fault}");
            }
            let inventory = game.state.players[0].inventory.clone();
            assert!(!inventory.contains_key(&Good::Boar));
            advance(&mut game);
            assert_eq!(game.state.players[0].inventory, inventory);
            let CardAnimalMovement::StoreGoods { good, amount } = movement else {
                unreachable!()
            };
            assert_eq!(
                game.state.card_animal_states[0].holding,
                CardAnimalHolding::StoredGoods {
                    goods: goods(&[(good, amount)])
                }
            );
            let before = game.state.clone();
            assert!(
                game.move_card_animals(
                    0,
                    &source,
                    &CardAnimalMovement::StoreGoods { good, amount }
                )
                .is_err()
            );
            assert_eq!(game.state, before);
        }
    }

    #[test]
    fn k_consumption_stored_goods_recheck_room_and_storage_headroom_before_claiming() {
        for card in [CardId::BasinMaker, CardId::Pelts] {
            let (mut game, source, movement) = paid_storage(card);
            let (good, amount) = if card == CardId::Pelts {
                (Good::Food, game.state.players[0].farm.room_count() as u32)
            } else {
                (Good::Wood, u32::MAX)
            };
            game.state.card_animal_states.push(CardAnimalState {
                source: source.source,
                holding: CardAnimalHolding::StoredGoods {
                    goods: goods(&[(good, amount)]),
                },
            });
            let before = game.state.clone();
            assert!(game.move_card_animals(0, &source, &movement).is_err());
            assert_eq!(game.state, before);
        }
    }

    #[test]
    fn k_consumption_claims_use_actual_union_and_preserve_compatible_overlap() {
        let claims = [
            ConvertedAnimalClaim {
                source: CardId::BrushMaker,
                animal: Good::Boar,
                ranges: vec![(0, 1)],
            },
            ConvertedAnimalClaim {
                source: CardId::BasinMaker,
                animal: Good::Boar,
                ranges: vec![(1, 2)],
            },
        ];
        assert_eq!(
            free_converted_ranges(&claims, CardId::Tanner, Good::Boar, 3),
            vec![(2, 3)]
        );
        assert_eq!(
            free_converted_ranges(&claims, CardId::BrushMaker, Good::Boar, 3),
            vec![(1, 3)]
        );
        assert_eq!(
            free_converted_ranges(&claims, CardId::BasinMaker, Good::Boar, 3),
            vec![(0, 1), (2, 3)]
        );
        assert_eq!(
            free_converted_ranges(&claims, CardId::Tanner, Good::Cattle, u32::MAX),
            vec![(0, u32::MAX)]
        );
        let overlap = [
            ConvertedAnimalClaim {
                source: CardId::BrushMaker,
                animal: Good::Boar,
                ranges: vec![(0, 2)],
            },
            ConvertedAnimalClaim {
                source: CardId::BasinMaker,
                animal: Good::Boar,
                ranges: vec![(0, 1)],
            },
        ];
        assert_eq!(
            free_converted_ranges(&overlap, CardId::Tanner, Good::Boar, 3),
            vec![(2, 3)]
        );
    }

    #[test]
    fn k_consumption_claims_match_exhaustive_small_individual_oracle() {
        let sources = [CardId::BrushMaker, CardId::BasinMaker, CardId::Tanner];
        for total in 0..=4 {
            let masks = 1u32 << total;
            for brush in 0..masks {
                for basin in 0..masks {
                    for tanner in 0..masks {
                        let occupied = [brush, basin, tanner];
                        let claims: Vec<_> = sources
                            .iter()
                            .zip(occupied)
                            .map(|(&source, mask)| ConvertedAnimalClaim {
                                source,
                                animal: Good::Boar,
                                ranges: (0..total)
                                    .rev()
                                    .filter(|ordinal| mask & (1 << ordinal) != 0)
                                    .map(|ordinal| (ordinal, ordinal + 1))
                                    .collect(),
                            })
                            .collect();
                        for (source_index, &source) in sources.iter().enumerate() {
                            let blocked = match source_index {
                                0 => brush | tanner,
                                1 => basin | tanner,
                                _ => brush | basin | tanner,
                            };
                            let expected: Vec<_> = (0..total)
                                .filter(|ordinal| blocked & (1 << ordinal) == 0)
                                .collect();
                            let free = free_converted_ranges(&claims, source, Good::Boar, total);
                            assert!(free.iter().all(|&(start, end)| start < end && end <= total));
                            assert!(free.windows(2).all(|pair| pair[0].1 < pair[1].0));
                            let actual: Vec<_> = free
                                .into_iter()
                                .flat_map(|(start, end)| start..end)
                                .collect();
                            assert_eq!(actual, expected, "{source:?}: {occupied:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn k_consumption_claims_cover_u32_max_without_individual_allocation() {
        let claims = [
            ConvertedAnimalClaim {
                source: CardId::BrushMaker,
                animal: Good::Boar,
                ranges: vec![(u32::MAX - 2, u32::MAX), (0, 1)],
            },
            ConvertedAnimalClaim {
                source: CardId::BasinMaker,
                animal: Good::Boar,
                ranges: vec![(1, u32::MAX - 1)],
            },
        ];
        assert_eq!(
            free_converted_ranges(&claims, CardId::BrushMaker, Good::Boar, u32::MAX),
            vec![(1, u32::MAX - 2)]
        );
        assert!(free_converted_ranges(&claims, CardId::Tanner, Good::Boar, u32::MAX).is_empty());
    }
}
