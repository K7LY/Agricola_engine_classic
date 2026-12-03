//! Ordinary animal acquisition, cooking continuations, housing, and breeding.
use super::*;
use crate::farm::{Animal, AnimalPen, AnimalPlacement};
use crate::livestock::{HousingPlan, legal_housing_plans, recommend_housing, validate_housing};
use crate::rounds::{LifecycleEffect, LifecycleStep};
use std::{borrow::Cow, collections::VecDeque};

const ANIMAL_GOODS: [Good; 3] = [Good::Sheep, Good::Boar, Good::Cattle];
const NURSERY: AnimalPen = AnimalPen::Card {
    card: CardId::AnimalNursery,
};

fn animal_selections(maximums: &Inventory) -> Vec<Inventory> {
    let mut selections = vec![Inventory::new()];
    for (&good, &maximum) in maximums {
        selections = selections
            .into_iter()
            .flat_map(|selection| {
                (0..=maximum).map(move |count| {
                    let mut next = selection.clone();
                    if count > 0 {
                        next.insert(good, count);
                    }
                    next
                })
            })
            .collect();
    }
    selections
}

fn nursery_placements(nursery: &Inventory) -> impl Iterator<Item = AnimalPlacement> + '_ {
    [Animal::Sheep, Animal::Boar, Animal::Cattle]
        .into_iter()
        .filter_map(move |animal| {
            nursery.get(&animal.good()).map(|&count| AnimalPlacement {
                pen: NURSERY,
                animal,
                count,
            })
        })
}

fn housed_births<'a>(offspring: &'a Inventory, nursery: &Inventory) -> Cow<'a, Inventory> {
    if nursery.is_empty() {
        return Cow::Borrowed(offspring);
    }
    Cow::Owned(
        offspring
            .iter()
            .filter_map(|(&good, &count)| {
                let remaining = count - nursery.get(&good).copied().unwrap_or(0);
                (remaining > 0).then_some((good, remaining))
            })
            .collect(),
    )
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimalChoice {
    SheepAndFood,
    Boar,
    Cattle,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HousingObservation {
    pub player: usize,
    pub cause: OperationRef,
    pub previous: Vec<AnimalPlacement>,
    pub owned: Inventory,
    pub recommended: HousingPlan,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HousingDomain {
    pub player: usize,
    pub capacities: Vec<crate::farm::AnimalCapacity>,
    pub receipt: Option<HousingReceiptConstraint>,
    pub maximum_offspring: Option<Inventory>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HousingReceiptConstraint {
    pub animal: crate::farm::Animal,
    pub existing: u32,
    pub received: u32,
    pub destinations: Vec<crate::farm::CellId>,
    pub each: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BreedingObservation {
    pub player: usize,
    pub parents: Inventory,
    pub eligible: Vec<Good>,
    /// One selected species may cost one Food to double its offspring.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub livestock_keeper_paid_species: Vec<Good>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PaidOffspring {
    pub source: crate::occupation_sources::RuleSource,
    pub animal: Good,
}

#[derive(Clone)]
struct BreedingPlan {
    offspring: Inventory,
    placements: Vec<AnimalPlacement>,
    paid: Option<PaidOffspring>,
}
pub(crate) fn has_animals(goods: &Inventory) -> bool {
    ANIMAL_GOODS
        .iter()
        .any(|good| goods.get(good).copied().unwrap_or(0) > 0)
}
fn animal_inventory(stock: &Inventory) -> Inventory {
    stock
        .iter()
        .filter(|(good, count)| ANIMAL_GOODS.contains(good) && **count > 0)
        .map(|(&good, &count)| (good, count))
        .collect()
}
fn same_layout(left: &[AnimalPlacement], right: &[AnimalPlacement]) -> bool {
    let canonical = |layout: &[AnimalPlacement]| {
        layout
            .iter()
            .map(|p| (p.pen, p.animal, p.count))
            .collect::<BTreeSet<_>>()
    };
    canonical(left) == canonical(right)
}
fn invalid(error: impl fmt::Display) -> RuleError {
    RuleError::InvalidDecision(format!("animals: {error}"))
}
pub(crate) fn score_animal(animal: crate::farm::Animal, count: u32) -> i32 {
    match (animal, count) {
        (_, 0) => -1,
        (crate::farm::Animal::Sheep, 1..=3)
        | (crate::farm::Animal::Boar, 1..=2)
        | (crate::farm::Animal::Cattle, 1) => 1,
        (crate::farm::Animal::Sheep, 4..=5)
        | (crate::farm::Animal::Boar, 3..=4)
        | (crate::farm::Animal::Cattle, 2..=3) => 2,
        (crate::farm::Animal::Sheep, 6..=7)
        | (crate::farm::Animal::Boar, 5..=6)
        | (crate::farm::Animal::Cattle, 4..=5) => 3,
        _ => 4,
    }
}
pub(crate) fn score_animals(stock: &Inventory) -> i32 {
    [
        crate::farm::Animal::Sheep,
        crate::farm::Animal::Boar,
        crate::farm::Animal::Cattle,
    ]
    .into_iter()
    .map(|animal| score_animal(animal, stock.get(&animal.good()).copied().unwrap_or(0)))
    .sum()
}

impl Game {
    pub(crate) fn effective_animal_capacities(
        &self,
        player: usize,
    ) -> Vec<crate::farm::AnimalCapacity> {
        let receipt_event_id = self.state.lifecycle.front()
            .filter(|step| matches!(step.effect, LifecycleEffect::AwaitHousing { player: owner, .. } if owner == player))
            .map(|step| step.event.operation.event_id);
        self.animal_capacities_for_receipt(player, receipt_event_id)
    }

    fn animal_capacities_for_receipt(
        &self,
        player: usize,
        receipt_event_id: Option<u64>,
    ) -> Vec<crate::farm::AnimalCapacity> {
        let owned = self
            .state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .iter()
            .copied()
            .collect::<Vec<_>>();
        let mut capacities =
            self.animal_capacities_on(player, &self.state.players[player].farm, &owned);
        self.restrict_home_zoo_capacity(player, receipt_event_id, &mut capacities);
        capacities
    }

    pub(crate) fn animal_capacities_on(
        &self,
        player: usize,
        farm: &crate::farm::Farm,
        owned: &[CardId],
    ) -> Vec<crate::farm::AnimalCapacity> {
        let mut capacities = cards::animal_capacities(farm, owned).expect("owned supported cards");
        if owned.contains(&CardId::Reformer) {
            let table = &self.state.card_table;
            for (position, play) in table
                .successful_plays()
                .filter(|play| {
                    play.owner == player
                        && cards::metadata(play.card).kind == cards::CardKind::Occupation
                })
                .enumerate()
            {
                if table
                    .activation(play.card)
                    .is_some_and(|card| card.event_id == play.event_id)
                    || table
                        .marked_occupation_plays(player)
                        .any(|marker| marker == play)
                {
                    capacities.push(crate::farm::AnimalCapacity {
                        pen: crate::farm::AnimalPen::PlayedOccupation { position },
                        capacities: [1; 3],
                        sharing: crate::farm::AnimalSharing::SingleSpecies,
                        constraint: None,
                    });
                }
            }
        }
        capacities
    }

    pub(crate) fn populate_wild_animals(
        &mut self,
        player: usize,
    ) -> Result<Vec<ImmediateCardOption>, RuleError> {
        use crate::farm::Animal;
        let capacities = self.effective_animal_capacities(player);
        let mut options = Vec::new();
        for space in self
            .state
            .spaces
            .iter_mut()
            .filter(|space| !space.refill.is_empty())
        {
            for animal in [Animal::Sheep, Animal::Boar, Animal::Cattle] {
                let good = animal.good();
                let Some(count) = space.accumulation.get_mut(&good).filter(|n| **n >= 2) else {
                    continue;
                };
                *count = count
                    .checked_add(1)
                    .ok_or_else(|| invalid("animal pile overflow"))?;
                let mut stock = self.state.players[player].inventory.clone();
                let headcount = stock.entry(good).or_default();
                let Some(total) = headcount.checked_add(1) else {
                    continue;
                };
                *headcount = total;
                if recommend_housing(&capacities, &stock)
                    .map_err(invalid)?
                    .released
                    .is_empty()
                {
                    options.push(ImmediateCardOption::TakeWildAnimal {
                        space: space.id.clone(),
                        animal,
                    });
                }
            }
        }
        if !options.is_empty() {
            options.insert(0, ImmediateCardOption::LeaveWildAnimals);
        }
        Ok(options)
    }

    pub(crate) fn animal_choices(&self, player: usize) -> Vec<Command> {
        [
            AnimalChoice::SheepAndFood,
            AnimalChoice::Boar,
            AnimalChoice::Cattle,
        ]
        .into_iter()
        .filter(|choice| {
            *choice != AnimalChoice::Cattle
                || self.state.players[player]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0)
                    > 0
        })
        .map(|choice| Command::ChooseAnimal { player, choice })
        .collect()
    }
    pub(crate) fn choose_animal(
        &mut self,
        player: usize,
        choice: AnimalChoice,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if !self.state.lifecycle.is_empty() {
            return Err(RuleError::ResolutionPending);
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
        if pending.stage != Stage::ActionChoice || pending.space != "p5_take_animals" {
            return Err(RuleError::DecisionRequired);
        }
        if choice == AnimalChoice::Cattle
            && self.state.players[player]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                == 0
        {
            return Err(RuleError::InsufficientGoods);
        }
        let received = match choice {
            AnimalChoice::SheepAndFood => goods(&[(Good::Sheep, 1), (Good::Food, 1)]),
            AnimalChoice::Boar => goods(&[(Good::Boar, 1)]),
            AnimalChoice::Cattle => goods(&[(Good::Cattle, 1)]),
        };
        if choice == AnimalChoice::Cattle {
            let pay = self.operation("goods-pay", Some(pending.action_event_id))?;
            let mut steps = VecDeque::new();
            Self::queue_operation(
                &mut steps,
                self.state.phase,
                self.state.round,
                &pay,
                Some(player),
                LifecycleEffect::PayAnimal { player },
            );
            for step in &mut steps {
                step.event.subject = Some(LifecycleSubject::AnimalChoice { choice });
            }
            self.state.lifecycle = steps;
        }
        let take_event_id = self.allocate_id()?;
        pending.take_event_id = Some(take_event_id);
        pending.bundles = vec![GoodsFact {
            bundle_id: self.allocate_id()?,
            goods: received,
            from: GoodsSource::GeneralStock,
            cause: ActionCause {
                event_id: pending.action_event_id,
                space: pending.space.clone(),
            },
            take_event_id,
            receive_event_id: self.allocate_id()?,
            base: true,
        }];
        pending.stage = Stage::GoodsTakeBefore;
        self.state.pending = Some(pending);
        Ok(())
    }
    pub(crate) fn invalidate_housing(&mut self, player: usize) {
        let capacities = self.effective_animal_capacities(player);
        let actor = &mut self.state.players[player];
        if validate_housing(
            &capacities,
            &actor.inventory,
            &HousingPlan {
                placements: actor.housing.clone(),
                released: Inventory::new(),
            },
        )
        .is_err()
        {
            actor.housing_pending = true;
        }
    }
    /// Inserts a decision after `preceding_steps` queued lifecycle entries.
    /// A nested conversion reuses its enclosing receipt's settlement window.
    pub(crate) fn open_housing(
        &mut self,
        player: usize,
        cause: OperationRef,
        preceding_steps: usize,
        action_cause: Option<ActionUseCause>,
    ) {
        self.state.players[player].housing_pending = true;
        if self.state.lifecycle.iter().any(|step|matches!(step.effect,LifecycleEffect::AwaitHousing {player:owner, ..} if owner==player)) {return;}
        let mut marker = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &cause,
            None,
            Some(player),
            LifecycleEffect::AwaitHousing {
                player,
                placement: None,
            },
        );
        marker.event.action_cause = action_cause;
        self.state
            .lifecycle
            .insert(preceding_steps.min(self.state.lifecycle.len()), marker);
        self.refresh_lifecycle_state();
    }
    fn receipt_placement_valid(&self, player: usize, plan: &HousingPlan) -> bool {
        let Some(LifecycleEffect::AwaitHousing {
            placement: Some(scope),
            ..
        }) = self.state.lifecycle.front().map(|step| &step.effect)
        else {
            return true;
        };
        let good = scope.animal.good();
        // Animals are fungible: consumption/releases use this receipt first.
        // Existing animals therefore never acquire the new receipt's location duty.
        let retained = self.state.players[player]
            .inventory
            .get(&good)
            .copied()
            .unwrap_or(0)
            .saturating_sub(plan.released.get(&good).copied().unwrap_or(0));
        let required = retained.saturating_sub(scope.existing).min(scope.received);
        let placed: u32 = scope
            .destinations
            .iter()
            .map(|anchor| {
                plan.placements
                    .iter()
                    .filter(|placement| {
                        placement.animal == scope.animal
                            && placement.pen == crate::farm::AnimalPen::Pasture { anchor: *anchor }
                    })
                    .map(|placement| placement.count)
                    .sum::<u32>()
                    .min(scope.each)
            })
            .sum();
        placed >= required
    }
    fn receipt_housing_recommendation(&self, player: usize) -> HousingPlan {
        let actor = &self.state.players[player];
        let capacities = self.effective_animal_capacities(player);
        if let Some(LifecycleEffect::AwaitHousing {
            placement: Some(scope),
            ..
        }) = self.state.lifecycle.front().map(|step| &step.effect)
        {
            if capacities
                .iter()
                .any(|capacity| capacity.pen.is_farm_cell())
            {
                crate::livestock::recommend_housing_with_receipt(
                    &capacities,
                    &actor.inventory,
                    scope.animal,
                    scope.existing,
                    scope.received,
                    &scope.destinations,
                    scope.each,
                )
                .expect("release-all meets receipt placement")
            } else {
                legal_housing_plans(&capacities, &actor.inventory)
                    .into_iter()
                    .filter(|plan| self.receipt_placement_valid(player, plan))
                    .min_by_key(|plan| plan.released.values().sum::<u32>())
                    .expect("release-all meets receipt placement")
            }
        } else {
            recommend_housing(&capacities, &actor.inventory)
                .expect("valid farm has a release-all layout")
        }
    }
    pub(crate) fn housing_observation(&self) -> Option<HousingObservation> {
        let next = self.state.lifecycle.front()?;
        let LifecycleEffect::AwaitHousing { player, .. } = next.effect else {
            return None;
        };
        let actor = &self.state.players[player];
        Some(HousingObservation {
            player,
            cause: next.event.operation.clone(),
            previous: actor.housing.clone(),
            owned: animal_inventory(&actor.inventory),
            recommended: self.receipt_housing_recommendation(player),
        })
    }
    pub(crate) fn housing_domain(&self, player: usize) -> Option<HousingDomain> {
        let capacities = self.effective_animal_capacities(player);
        if !capacities
            .iter()
            .any(|capacity| capacity.pen.is_farm_cell())
        {
            return None;
        }
        let effect = self.state.lifecycle.front().map(|step| &step.effect);
        let (receipt, maximum_offspring) = match effect {
            Some(LifecycleEffect::AwaitHousing {
                player: owner,
                placement,
            }) if *owner == player => (
                placement.as_ref().map(|scope| HousingReceiptConstraint {
                    animal: scope.animal,
                    existing: scope.existing,
                    received: scope.received,
                    destinations: scope.destinations.clone(),
                    each: scope.each,
                }),
                None,
            ),
            Some(LifecycleEffect::AwaitBreeding { player: owner, .. })
                if *owner == player
                    && self
                        .breeding_observation()
                        .is_some_and(|breeding| breeding.player == player) =>
            {
                (
                    None,
                    Some(
                        self.current_breeding_yields(player)
                            .expect("owned supported cards"),
                    ),
                )
            }
            _ if self.standalone_housing_allowed(player)
                && has_animals(&self.state.players[player].inventory) =>
            {
                (None, None)
            }
            _ => return None,
        };
        Some(HousingDomain {
            player,
            capacities,
            receipt,
            maximum_offspring,
        })
    }

    fn standalone_housing_allowed(&self, player: usize) -> bool {
        self.state.pending.is_none()
            && self.state.current_player == Some(player)
            && ((self.state.phase == Phase::Work && self.state.lifecycle.is_empty())
                || self.feeding_observation().is_some())
    }
    pub(crate) fn standalone_housing_candidates(&self, player: usize) -> Vec<Command> {
        if !self.standalone_housing_allowed(player)
            || !has_animals(&self.state.players[player].inventory)
        {
            return vec![];
        }
        let actor = &self.state.players[player];
        let capacities = self.effective_animal_capacities(player);
        let plans = if capacities
            .iter()
            .any(|capacity| capacity.pen.is_farm_cell())
        {
            vec![
                recommend_housing(&capacities, &actor.inventory)
                    .expect("valid farm has a release-all layout"),
            ]
        } else {
            legal_housing_plans(&capacities, &actor.inventory)
        };
        plans
            .into_iter()
            .filter(|plan| {
                !plan.released.is_empty() || !same_layout(&actor.housing, &plan.placements)
            })
            .map(|plan| Command::ChooseHousing { player, plan })
            .collect()
    }
    pub(crate) fn housing_choices(&self, player: usize) -> Vec<Command> {
        if self.housing_observation().is_none() {
            return vec![];
        }
        let actor = &self.state.players[player];
        let capacities = self.effective_animal_capacities(player);
        let early_birth = self.early_newborn_budget(player).is_some();
        let plans = if early_birth
            || capacities
                .iter()
                .any(|capacity| capacity.pen.is_farm_cell())
        {
            vec![self.receipt_housing_recommendation(player)]
        } else {
            legal_housing_plans(&capacities, &actor.inventory)
        };
        let mut result = plans
            .into_iter()
            .filter(|plan| {
                (!self.resolving_birth_settlement() && !early_birth) || plan.released.is_empty()
            })
            .filter(|plan| self.receipt_placement_valid(player, plan))
            .map(|plan| Command::ChooseHousing { player, plan })
            .collect::<Vec<_>>();
        result.extend(self.card_conversion_candidates(player));
        result.extend(self.raw_conversion_candidates(player));
        result
    }
    pub(crate) fn recommend_housing_action(&self, actions: Vec<Command>) -> Option<Command> {
        let housing = self.housing_observation()?;
        // Cooking a species that the layout would release preserves food;
        // otherwise keep the maximum-headcount proposal. This is Bot policy.
        for command in &actions {
            if let Command::ConvertCard {
                player,
                card,
                recipe_index,
                units,
            } = command
                && let Ok((quote, _, _)) =
                    self.card_conversion_quote(*player, *card, *recipe_index, *units)
                && quote.input.iter().any(|(good, _)| {
                    housing.recommended.released.get(good).copied().unwrap_or(0) > 0
                })
            {
                return Some(command.clone());
            }
        }
        actions.into_iter().find(|command| {
            matches!(command, Command::ChooseHousing { plan, .. }
                    if plan.released == housing.recommended.released
                        && same_layout(&plan.placements, &housing.recommended.placements))
        })
    }
    pub(crate) fn choose_housing(
        &mut self,
        player: usize,
        plan: HousingPlan,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let pending = self.housing_observation();
        if let Some(housing) = &pending {
            if housing.player != player {
                return Err(RuleError::WrongPlayer {
                    expected: housing.player,
                    actual: player,
                });
            }
        } else if !self.standalone_housing_allowed(player) {
            return Err(RuleError::DecisionRequired);
        }
        if (self.resolving_birth_settlement() || self.early_newborn_budget(player).is_some())
            && plan.released.values().any(|amount| *amount > 0)
        {
            return Err(invalid(
                "birth settlement must retain every parent and offspring",
            ));
        }
        let validated = validate_housing(
            &self.effective_animal_capacities(player),
            &self.state.players[player].inventory,
            &plan,
        )
        .map_err(invalid)?;
        if !self.receipt_placement_valid(player, &plan) {
            return Err(invalid(
                "retained pasture receipt animals must enter their new pastures",
            ));
        }
        if pending.is_none()
            && validated.released.is_empty()
            && same_layout(&validated.placements, &self.state.players[player].housing)
        {
            return Err(invalid(
                "standalone housing must change a placement or release animals",
            ));
        }
        let cause = if let Some(housing) = pending {
            self.state.lifecycle.pop_front();
            housing.cause.event_id
        } else {
            self.begin_attempt(player);
            self.state.round_context.work_id
        };
        self.state.players[player].housing_pending = true;
        let operation = self.operation("animal-reallocate", Some(cause))?;
        let mut step = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &operation,
            None,
            Some(player),
            LifecycleEffect::ApplyHousing {
                player,
                plan: plan.clone(),
            },
        );
        step.event.subject = Some(LifecycleSubject::Housing { plan });
        self.state.lifecycle.push_front(step);
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn commit_housing(
        &mut self,
        player: usize,
        plan: HousingPlan,
        receipt_event_id: Option<u64>,
    ) -> Result<LifecycleResult, RuleError> {
        if (self.resolving_birth_settlement() || self.early_newborn_budget(player).is_some())
            && plan.released.values().any(|amount| *amount > 0)
        {
            return Err(invalid(
                "birth settlement must retain every parent and offspring",
            ));
        }
        let capacities = self.animal_capacities_for_receipt(player, receipt_event_id);
        let actor = &mut self.state.players[player];
        let validated = validate_housing(&capacities, &actor.inventory, &plan).map_err(invalid)?;
        let before = actor.housing.clone();
        for (&good, &amount) in &validated.released {
            let stock = actor
                .inventory
                .get_mut(&good)
                .expect("validated release owned");
            *stock -= amount;
            if *stock == 0 {
                actor.inventory.remove(&good);
            }
        }
        actor.housing = validated.placements.clone();
        actor.housing_pending = false;
        self.consume_terminal_animals(player, &validated.released);
        Ok(LifecycleResult::Housing {
            before,
            after: validated.placements,
            released: validated.released,
        })
    }
    pub(crate) fn grasshopper_birth_source(
        &self,
        player: usize,
        born: Good,
    ) -> Option<crate::occupation_sources::PhysicalRuleSource> {
        let source = self
            .state
            .card_table
            .physical_rule_source(player, CardId::GrasshopperBundles)?;
        let actor = &self.state.players[player];
        let grain = |goods: Inventory| u64::from(goods.get(&Good::Grain).copied().unwrap_or(0));
        let species = match grain(actor.farm.crops()) + grain(actor.card_crops.goods()) {
            0..=3 => Good::Sheep,
            4..=7 => Good::Boar,
            _ => Good::Cattle,
        };
        (born == species).then_some(source)
    }

    fn breeding_parent_count(&self, player: usize, animal: Good) -> u32 {
        let actor = &self.state.players[player];
        let nonbreeding_farm_animals = actor
            .housing
            .iter()
            .filter(|placement| {
                placement.animal.good() == animal
                    && matches!(
                        placement.pen,
                        crate::farm::AnimalPen::NonbreedingFarmCell { .. }
                    )
            })
            .map(|placement| placement.count)
            .sum();
        actor
            .inventory
            .get(&animal)
            .copied()
            .unwrap_or(0)
            .saturating_sub(
                self.home_zoo_animals(player)
                    .get(&animal)
                    .copied()
                    .unwrap_or(0),
            )
            .saturating_sub(nonbreeding_farm_animals)
            .saturating_add(u32::from(
                animal == Good::Sheep
                    && self
                        .state
                        .card_table
                        .rule_source(player, CardId::Ram)
                        .is_some(),
            ))
    }
    fn breeding_stock(&self, player: usize) -> Inventory {
        ANIMAL_GOODS
            .into_iter()
            .filter_map(|animal| {
                let count = self.breeding_parent_count(player, animal);
                (count > 0).then_some((animal, count))
            })
            .collect()
    }
    pub(crate) fn eligible_breeding(
        &self,
        player: usize,
        scope: crate::rounds::BreedingScope,
    ) -> Vec<Good> {
        ANIMAL_GOODS
            .into_iter()
            .filter(|good| {
                (match scope {
                    crate::rounds::BreedingScope::Normal
                    | crate::rounds::BreedingScope::EarlyNormal { .. } => true,
                    crate::rounds::BreedingScope::SingleSpecies { animal } => {
                        *good == animal.good()
                    }
                }) && self.breeding_parent_count(player, *good) >= 2
            })
            .collect()
    }
    pub(crate) fn breeding_observation(&self) -> Option<BreedingObservation> {
        let LifecycleEffect::AwaitBreeding { player, scope } = self.state.lifecycle.front()?.effect
        else {
            return None;
        };
        let eligible = self.eligible_breeding(player, scope);
        if eligible.is_empty() {
            return None;
        }
        Some(BreedingObservation {
            player,
            parents: self.breeding_stock(player),
            eligible,
            livestock_keeper_paid_species: if self.livestock_breeding_source(player).is_some() {
                self.current_breeding_yields(player)
                    .ok()?
                    .into_iter()
                    .filter_map(|(animal, count)| (count == 1).then_some(animal))
                    .collect()
            } else {
                vec![]
            },
        })
    }
    fn livestock_breeding_source(
        &self,
        player: usize,
    ) -> Option<crate::occupation_sources::RuleSource> {
        let marker = self.state.lifecycle.front()?;
        if marker.event.operation.target != "harvest-breeding"
            || !matches!(marker.effect, LifecycleEffect::AwaitBreeding { player: owner, scope: crate::rounds::BreedingScope::Normal | crate::rounds::BreedingScope::EarlyNormal { .. } } if owner == player)
            || self.state.players[player]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                == 0
        {
            return None;
        }
        self.state
            .card_table
            .rule_source(player, CardId::LivestockKeeper)
    }
    fn current_breeding_yields(&self, player: usize) -> Result<Inventory, cards::CardError> {
        let Some(LifecycleEffect::AwaitBreeding { scope, .. }) =
            self.state.lifecycle.front().map(|s| &s.effect)
        else {
            return Ok(Inventory::new());
        };
        match scope {
            crate::rounds::BreedingScope::Normal
            | crate::rounds::BreedingScope::EarlyNormal { .. } => {
                let owned = self
                    .state
                    .card_table
                    .rule_cards(player)
                    .expect("known player")
                    .iter()
                    .copied()
                    .collect::<Vec<_>>();
                cards::breeding_yields(&self.breeding_stock(player), &owned)
            }
            crate::rounds::BreedingScope::SingleSpecies { animal } => {
                let good = animal.good();
                Ok(if self.breeding_parent_count(player, good) >= 2 {
                    goods(&[(good, 1)])
                } else {
                    Inventory::new()
                })
            }
        }
    }
    fn feasible_birth_plans(&self, player: usize) -> Vec<BreedingPlan> {
        let actor = &self.state.players[player];
        let yields = self
            .current_breeding_yields(player)
            .expect("owned supported cards");
        let upgrade = self.livestock_breeding_source(player);
        let mut maximum = yields.clone();
        if upgrade.is_some() {
            for count in maximum.values_mut().filter(|count| **count == 1) {
                *count = 2;
            }
        }
        let capacities = self.effective_animal_capacities(player);
        let has_farm_cells = capacities
            .iter()
            .any(|capacity| matches!(capacity.pen, AnimalPen::FarmCell { .. }));
        let early = self.early_breeding_scope(player).is_some();
        let nursery_available = self
            .state
            .card_table
            .rule_source(player, CardId::AnimalNursery)
            .is_some();
        let mut feasible = Vec::new();
        for offspring in animal_selections(&maximum) {
            let mut upgrades = offspring
                .iter()
                .filter(|(good, count)| **count > yields[*good]);
            let paid = upgrades.next().map(|(&animal, _)| PaidOffspring {
                source: upgrade.expect("optional higher yield"),
                animal,
            });
            if upgrades.next().is_some() {
                continue;
            }
            let nursery_selections = if nursery_available {
                animal_selections(&offspring)
            } else {
                vec![Inventory::new()]
            };
            for nursery in nursery_selections {
                let birth_stock = housed_births(&offspring, &nursery);
                let mut owned = actor.inventory.clone();
                if birth_stock.iter().any(|(&good, &count)| {
                    let Some(after) = owned.get(&good).copied().unwrap_or(0).checked_add(count)
                    else {
                        return true;
                    };
                    owned.insert(good, after);
                    false
                }) {
                    continue;
                }
                if early {
                    if self.can_settle_early_births(player, &birth_stock, &owned) {
                        feasible.push(BreedingPlan {
                            offspring: offspring.clone(),
                            placements: nursery_placements(&nursery).collect(),
                            paid,
                        });
                    }
                    continue;
                }
                let housing = if has_farm_cells {
                    vec![
                        recommend_housing(&capacities, &owned)
                            .expect("valid farm has a release-all layout"),
                    ]
                } else {
                    legal_housing_plans(&capacities, &owned)
                };
                for mut plan in housing.into_iter().filter(|plan| plan.released.is_empty()) {
                    plan.placements.extend(nursery_placements(&nursery));
                    feasible.push(BreedingPlan {
                        offspring: offspring.clone(),
                        placements: plan.placements,
                        paid,
                    });
                }
            }
        }
        feasible
            .iter()
            .filter(|plan| {
                !feasible.iter().any(|other| {
                    other.paid == plan.paid
                        && other.offspring != plan.offspring
                        && ANIMAL_GOODS.iter().all(|good| {
                            other.offspring.get(good).copied().unwrap_or(0)
                                >= plan.offspring.get(good).copied().unwrap_or(0)
                        })
                })
            })
            .cloned()
            .collect()
    }

    pub(crate) fn breeding_choices(&self, player: usize) -> Vec<Command> {
        self.feasible_birth_plans(player)
            .into_iter()
            .map(
                |BreedingPlan {
                     offspring,
                     placements,
                     ..
                 }| {
                    if self.early_breeding_scope(player).is_some() && placements.is_empty() {
                        Command::ChooseEarlyBreeding { player, offspring }
                    } else {
                        Command::ChooseBreeding {
                            player,
                            offspring,
                            placements,
                        }
                    }
                },
            )
            .fold(Vec::new(), |mut choices, command| {
                if !choices.contains(&command) {
                    choices.push(command);
                }
                choices
            })
    }
    pub(crate) fn choose_breeding(
        &mut self,
        player: usize,
        offspring: Inventory,
        placements: Vec<AnimalPlacement>,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let early = self.early_breeding_scope(player).is_some();
        let observation = self
            .breeding_observation()
            .ok_or(RuleError::DecisionRequired)?;
        if observation.player != player {
            return Err(RuleError::WrongPlayer {
                expected: observation.player,
                actual: player,
            });
        }
        let plan = self.feasible_birth_plans(player).into_iter().find(|plan| plan.offspring == offspring)
            .ok_or_else(|| invalid("birth selection must be feasible and inclusion-maximal while retaining every parent"))?;
        let mut nursery = Inventory::new();
        let mut housing = Vec::new();
        for placement in placements {
            if placement.pen == NURSERY {
                let good = placement.animal.good();
                if placement.count == 0
                    || placement.count > offspring.get(&good).copied().unwrap_or(0)
                    || nursery.insert(good, placement.count).is_some()
                    || self
                        .state
                        .card_table
                        .rule_source(player, CardId::AnimalNursery)
                        .is_none()
                {
                    return Err(invalid(
                        "Animal Nursery accepts only distinct newborn allocations",
                    ));
                }
            } else {
                housing.push(placement);
            }
        }
        let birth_stock = housed_births(&offspring, &nursery);
        let mut final_owned = self.state.players[player].inventory.clone();
        for (&good, &count) in birth_stock.iter() {
            let sum = final_owned
                .get(&good)
                .copied()
                .unwrap_or(0)
                .checked_add(count)
                .ok_or_else(|| invalid("owned animal count overflow"))?;
            final_owned.insert(good, sum);
        }
        if early {
            if nursery.is_empty()
                || !housing.is_empty()
                || !self.can_settle_early_births(player, &birth_stock, &final_owned)
            {
                return Err(invalid(
                    "early breeding binds only the allocation of newborns to Animal Nursery",
                ));
            }
            return self.begin_breeding_births(player, offspring, nursery, None, plan.paid);
        }
        validate_housing(
            &self.effective_animal_capacities(player),
            &final_owned,
            &HousingPlan {
                placements: housing.clone(),
                released: Inventory::new(),
            },
        )
        .map_err(invalid)?;
        self.begin_breeding_births(player, offspring, nursery, Some(housing), plan.paid)
    }
    pub(crate) fn choose_early_breeding(
        &mut self,
        player: usize,
        offspring: Inventory,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let plan = self.early_breeding_scope(player).and_then(|_| self.feasible_birth_plans(player)
            .into_iter().find(|plan| plan.offspring == offspring && plan.placements.is_empty()))
            .ok_or_else(|| invalid("early births must be feasible and inclusion-maximal while retaining every parent"))?;
        self.begin_breeding_births(player, offspring, Inventory::new(), None, plan.paid)
    }
    pub(crate) fn housed_offspring(&self, player: usize, settlement_id: u64) -> Option<&Inventory> {
        self.state
            .lifecycle_trace
            .iter()
            .rev()
            .take_while(|e| e.round == self.state.round)
            .find_map(|e| match &e.result {
                Some(LifecycleResult::HousedOffspring { available })
                    if e.operation.event_id == settlement_id
                        && e.boundary.is_none()
                        && e.actor == Some(player) =>
                {
                    Some(available)
                }
                _ => None,
            })
    }

    fn begin_breeding_births(
        &mut self,
        player: usize,
        offspring: Inventory,
        nursery: Inventory,
        placements: Option<Vec<AnimalPlacement>>,
        paid: Option<PaidOffspring>,
    ) -> Result<(), RuleError> {
        let nursery_source = self
            .state
            .card_table
            .rule_source(player, CardId::AnimalNursery);
        self.begin_attempt(player);
        let marker = self.state.lifecycle.pop_front().expect("breeding marker");
        let mut steps = VecDeque::new();
        if let Some(paid) = paid {
            let operation = self.operation("goods-pay", Some(marker.event.operation.event_id))?;
            Self::queue_operation(
                &mut steps,
                self.state.phase,
                self.state.round,
                &operation,
                Some(player),
                LifecycleEffect::PayLivestockBreeding { player, paid },
            );
            for step in &mut steps {
                step.event.subject = Some(LifecycleSubject::LivestockBreedingFee {
                    source: paid.source,
                    animal: paid.animal,
                });
            }
        }
        for &animal in offspring.keys() {
            let parents = self.breeding_parent_count(player, animal);
            let count = offspring[&animal];
            let breed = self.operation("animal-breed", Some(marker.event.operation.event_id))?;
            Self::queue_operation(
                &mut steps,
                self.state.phase,
                self.state.round,
                &breed,
                Some(player),
                LifecycleEffect::Breed {
                    animal,
                    parents,
                    offspring: count,
                },
            );
            for step in steps.iter_mut().rev().take(3) {
                step.event.subject = Some(LifecycleSubject::AnimalBirth {
                    animal,
                    parents,
                    offspring: count,
                });
            }
            let stored = nursery.get(&animal).copied().unwrap_or(0);
            if stored > 0 {
                let source = nursery_source
                    .ok_or_else(|| invalid("Animal Nursery allocation lost its active card"))?;
                let storage = self.operation("animal-nursery-store", Some(breed.event_id))?;
                Self::queue_operation(
                    &mut steps,
                    self.state.phase,
                    self.state.round,
                    &storage,
                    Some(player),
                    LifecycleEffect::StoreNurseryBirth {
                        source,
                        animal,
                        amount: stored,
                    },
                );
            }
            let count = count - stored;
            if count == 0 {
                continue;
            }
            let receive = self.operation("goods-receive", Some(breed.event_id))?;
            let bundle_id = self.allocate_id()?;
            Self::queue_operation(
                &mut steps,
                self.state.phase,
                self.state.round,
                &receive,
                Some(player),
                LifecycleEffect::ReceiveBirth {
                    player,
                    animal,
                    amount: count,
                    bundle_id,
                },
            );
            for step in steps.iter_mut().rev().take(3) {
                step.event.subject = Some(LifecycleSubject::AnimalReceipt {
                    animal,
                    amount: count,
                    bundle_id,
                    cause_event_id: breed.event_id,
                });
            }
        }
        if let Some(placements) = placements {
            let operation =
                self.operation("animal-reallocate", Some(marker.event.operation.event_id))?;
            let plan = HousingPlan {
                placements,
                released: Inventory::new(),
            };
            let mut step = LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &operation,
                None,
                Some(player),
                LifecycleEffect::ApplyHousing {
                    player,
                    plan: plan.clone(),
                },
            );
            step.event.subject = Some(LifecycleSubject::Housing { plan });
            steps.push_back(step);
        } else {
            steps.push_back(LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &marker.event.operation,
                None,
                Some(player),
                LifecycleEffect::AwaitHousing {
                    player,
                    placement: None,
                },
            ));
        }
        if marker.event.operation.target == "harvest-breeding"
            && offspring.len() >= 2
            && self
                .state
                .card_table
                .physical_rule_source(player, CardId::FertilityShrine)
                .is_some()
        {
            let settlement =
                self.operation("breeding-settlement", Some(marker.event.operation.event_id))?;
            Self::queue_operation(
                &mut steps,
                self.state.phase,
                self.state.round,
                &settlement,
                Some(player),
                LifecycleEffect::SettleOffspring {
                    player,
                    previous_stock: animal_inventory(&self.state.players[player].inventory),
                },
            );
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        self.state.players[player].housing_pending = true;
        self.refresh_lifecycle_state();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::farm::{Animal, AnimalPen, CellId, FarmPlan};
    fn c(x: u8, y: u8) -> CellId {
        CellId::new(x, y).unwrap()
    }
    fn apply(game: &mut Game, command: Command) -> Transition {
        let id = format!("test-{}", game.ledger.len());
        game.apply(&id, command).unwrap()
    }
    fn advance_until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
        for _ in 0..300 {
            if stop(game) {
                return;
            }
            apply(game, Command::Advance);
        }
        panic!("resolution did not reach target");
    }
    fn place(game: &mut Game, space: &str) {
        apply(
            game,
            Command::Place {
                player: 0,
                worker: 0,
                space: space.into(),
            },
        );
    }
    fn settle(game: &mut Game) {
        let plan = game.housing_observation().unwrap().recommended;
        apply(game, Command::ChooseHousing { player: 0, plan });
        advance_until(game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
    }
    fn add_fireplace(game: &mut Game) {
        game.state.players[0].inventory.insert(Good::Clay, 2);
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::Fireplace2,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                None,
                1,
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
    fn assign(game: &mut Game, owned: Inventory) {
        game.state.players[0].inventory = owned;
        let plan = recommend_housing(
            &game.effective_animal_capacities(0),
            &game.state.players[0].inventory,
        )
        .unwrap();
        assert!(plan.released.is_empty());
        game.state.players[0].housing = plan.placements;
    }
    fn enter_breeding(game: &mut Game) {
        game.state.phase = Phase::Harvest;
        game.state.current_player = Some(0);
        let operation = game
            .operation("harvest-breeding", Some(game.state.round_context.round_id))
            .unwrap();
        game.state.lifecycle = VecDeque::from([LifecycleStep::new(
            Phase::Harvest,
            game.state.round,
            &operation,
            None,
            Some(0),
            LifecycleEffect::AwaitBreeding {
                player: 0,
                scope: crate::rounds::BreedingScope::Normal,
            },
        )]);
    }
    #[test]
    fn market_cattle_pays_before_take_and_receives_from_general_stock() {
        let mut game = Game::new(3, 0).unwrap();
        let before = game.state.clone();
        place(&mut game, "p5_take_animals");
        advance_until(&mut game, |g| {
            g.state.pending.as_ref().unwrap().stage == Stage::ActionChoice
        });
        apply(
            &mut game,
            Command::ChooseAnimal {
                player: 0,
                choice: AnimalChoice::Cattle,
            },
        );
        advance_until(&mut game, |g| g.housing_observation().is_some());
        assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
        assert_eq!(game.state.players[0].inventory[&Good::Cattle], 1);
        assert!(game.state.players[0].housing_pending);
        let pay = game
            .state
            .lifecycle_trace
            .iter()
            .find(|e| e.operation.target == "goods-pay" && e.boundary.is_none())
            .unwrap();
        let receive = game
            .state
            .trace
            .iter()
            .find(|e| e.stage == Stage::GoodsReceiveBody)
            .unwrap();
        assert_eq!(
            pay.operation.parent_event_id,
            Some(receive.goods[0].cause.event_id)
        );
        assert_eq!(receive.goods[0].from, GoodsSource::GeneralStock);
        settle(&mut game);
        assert!(!game.state.players[0].housing_pending);
        assert_eq!(game.state.players[0].housing[0].animal, Animal::Cattle);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
        assert!(game.record().commands.is_empty());
        game.validate().unwrap();
    }
    #[test]
    fn market_zero_food_rejects_cattle_but_sheep_grants_one_food() {
        let mut game = Game::new(0, 0).unwrap();
        game.state.players[0].inventory.clear();
        place(&mut game, "p5_take_animals");
        advance_until(&mut game, |g| {
            g.state.pending.as_ref().unwrap().stage == Stage::ActionChoice
        });
        let before = game.clone();
        assert!(matches!(
            game.apply(
                "bad",
                Command::ChooseAnimal {
                    player: 0,
                    choice: AnimalChoice::Cattle
                }
            ),
            Err(RuleError::InsufficientGoods)
        ));
        assert_eq!(game, before);
        apply(
            &mut game,
            Command::ChooseAnimal {
                player: 0,
                choice: AnimalChoice::SheepAndFood,
            },
        );
        advance_until(&mut game, |g| g.housing_observation().is_some());
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Sheep, 1), (Good::Food, 1)])
        );
        assert!(
            !game
                .state
                .lifecycle_trace
                .iter()
                .any(|e| e.operation.target == "goods-pay")
        );
    }
    #[test]
    fn accumulated_same_species_stays_one_bundle_and_can_all_be_cooked_before_housing() {
        let mut game = Game::new(0, 0).unwrap();
        add_fireplace(&mut game);
        crate::schedule_round_space_for_test(&mut game, "sheep");
        if !game.state.spaces.iter().any(|s| s.id == "sheep") {
            game.state.spaces.push(round_space("sheep"));
        }
        game.state
            .spaces
            .iter_mut()
            .find(|s| s.id == "sheep")
            .unwrap()
            .accumulation = goods(&[(Good::Sheep, 3)]);
        let before = game.state.clone();
        place(&mut game, "sheep");
        advance_until(&mut game, |g| g.housing_observation().is_some());
        let old_receive = game
            .state
            .trace
            .iter()
            .find(|e| e.stage == Stage::GoodsReceiveAfter)
            .unwrap()
            .goods[0]
            .clone();
        assert_eq!(old_receive.goods, goods(&[(Good::Sheep, 3)]));
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::Fireplace2,
                recipe_index: 1,
                units: 3,
            },
        );
        for _ in 0..3 {
            apply(&mut game, Command::Advance);
        }
        assert!(game.housing_observation().is_some());
        assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), None);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 8);
        assert_eq!(
            game.state
                .trace
                .iter()
                .filter(|e| e.stage == Stage::GoodsReceiveBody)
                .count(),
            1
        );
        settle(&mut game);
        assert!(game.state.players[0].housing.is_empty());
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
        assert!(game.record().commands.is_empty());
    }
    #[test]
    fn cooking_previously_housed_animals_requires_new_layout_and_undo_restores_both() {
        let mut game = Game::new(0, 0).unwrap();
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![c(4, 2)],
            })
            .unwrap()
            .0;
        assign(&mut game, goods(&[(Good::Sheep, 2), (Good::Food, 1)]));
        add_fireplace(&mut game);
        let before = game.state.clone();
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::Fireplace2,
                recipe_index: 1,
                units: 2,
            },
        );
        advance_until(&mut game, |g| g.housing_observation().is_some());
        assert!(game.state.players[0].housing_pending);
        assert_eq!(game.state.players[0].housing.len(), 2);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 5);
        let plan = game.housing_observation().unwrap().recommended;
        apply(&mut game, Command::ChooseHousing { player: 0, plan });
        apply(&mut game, Command::Advance);
        assert!(!game.state.players[0].housing_pending);
        assert!(game.state.players[0].housing.is_empty());
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
    }
    #[test]
    fn voluntary_release_of_previously_housed_animals_is_explicit_and_undoable() {
        let mut game = Game::new(0, 0).unwrap();
        assign(&mut game, goods(&[(Good::Cattle, 1)]));
        let before = game.state.clone();
        let trace_count = game.state.lifecycle_trace.len();
        apply(
            &mut game,
            Command::ChooseHousing {
                player: 0,
                plan: HousingPlan {
                    placements: vec![],
                    released: goods(&[(Good::Cattle, 1)]),
                },
            },
        );
        apply(&mut game, Command::Advance);
        assert!(game.state.players[0].inventory.is_empty());
        assert!(game.state.players[0].housing.is_empty());
        assert_eq!(game.state.lifecycle_trace.len(), trace_count + 1);
        let event = game.state.lifecycle_trace.last().unwrap();
        assert_eq!(event.operation.target, "animal-reallocate");
        assert_eq!(event.boundary, None);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
    }
    #[test]
    fn splitting_a_full_pasture_reopens_housing_before_parent_handoff() {
        let mut game = Game::new(0, 0).unwrap();
        let mut edges = BTreeSet::new();
        for cell in [c(3, 2), c(4, 2)] {
            for edge in cell.edges() {
                if !edges.insert(edge) {
                    edges.remove(&edge);
                }
            }
        }
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Fence {
                edges: edges.into_iter().collect(),
            })
            .unwrap()
            .0;
        assign(&mut game, goods(&[(Good::Sheep, 4), (Good::Wood, 5)]));
        crate::schedule_round_space_for_test(&mut game, "fences");
        if !game.state.spaces.iter().any(|s| s.id == "fences") {
            game.state.spaces.push(round_space("fences"));
        }
        let before = game.state.clone();
        place(&mut game, "fences");
        advance_until(&mut game, |g| {
            g.state.pending.as_ref().unwrap().stage == Stage::ActionChoice
        });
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
                plan: FarmPlan::Fence {
                    edges: vec![c(3, 2).edges()[1]],
                },
            },
        );
        advance_until(&mut game, |g| g.housing_observation().is_some());
        assert!(game.state.players[0].housing_pending);
        assert_eq!(game.state.players[0].farm.pastures().len(), 2);
        assert!(
            game.housing_observation()
                .unwrap()
                .recommended
                .released
                .is_empty()
        );
        settle(&mut game);
        assert_eq!(game.state.players[0].housing.len(), 2);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
    }
    #[test]
    fn animal_nursery_accepts_only_real_newborns_and_counts_them_only_at_scoring() {
        let mut game = Game::new(0, 0).unwrap();
        let cards = [
            CardId::AnimalNursery,
            CardId::Academic,
            CardId::Woodcutter,
            CardId::Loom,
            CardId::LivestockKeeper,
        ];
        game.state.card_table =
            CardTable::new([cards.to_vec(), vec![], vec![], vec![], vec![]]).unwrap();
        for card in cards {
            let cost = goods(&[(Good::Wood, 2)]);
            let prepared = game
                .state
                .card_table
                .prepare_play(0, card, &cost, CostChoice::Resources, Some(0), 1)
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, activation)
                .unwrap();
        }
        let pasture = c(2, 1);
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![pasture, c(4, 2)],
            })
            .unwrap()
            .0
            .plan(FarmPlan::Fence {
                edges: pasture.edges().to_vec(),
            })
            .unwrap()
            .0;
        assign(
            &mut game,
            goods(&[(Good::Sheep, 5), (Good::Boar, 1), (Good::Food, 1)]),
        );
        add_fireplace(&mut game);
        let inventory = game.state.players[0].inventory.clone();
        let score_before = game.calculate_outcome().scores[0].clone();
        enter_breeding(&mut game);
        let choice = |game: &Game, count| {
            game.breeding_choices(0).into_iter().find(|command| {
                matches!(command, Command::ChooseBreeding { offspring, placements, .. }
                    if *offspring == goods(&[(Good::Sheep, count)])
                        && placements.iter().any(|placement| placement.pen == NURSERY && placement.count == count))
            })
        };
        let mut paid = game.clone();
        let doubled = choice(&paid, 2).expect("the Nursery can hold both paid births");
        apply(&mut paid, doubled);
        advance_until(&mut paid, |game| game.state.lifecycle.is_empty());
        assert_eq!(paid.nursery_animals(0), Some(&goods(&[(Good::Sheep, 2)])));
        assert_eq!(
            paid.state.players[0].inventory,
            goods(&[(Good::Sheep, 5), (Good::Boar, 1)])
        );
        let command = choice(&game, 1).expect("the Nursery can hold the free birth");
        let Command::ChooseBreeding {
            offspring,
            mut placements,
            ..
        } = command.clone()
        else {
            unreachable!("breeding choice")
        };
        assert_eq!(offspring, goods(&[(Good::Sheep, 1)]));
        placements
            .iter_mut()
            .find(|placement| placement.pen == NURSERY)
            .unwrap()
            .count = 2;
        let before = game.clone();
        assert!(
            game.apply(
                "parent-in-nursery",
                Command::ChooseBreeding {
                    player: 0,
                    offspring,
                    placements
                }
            )
            .is_err()
        );
        assert!(game == before);
        apply(&mut game, command);
        advance_until(&mut game, |game| game.state.lifecycle.is_empty());
        assert_eq!(game.nursery_animals(0), Some(&goods(&[(Good::Sheep, 1)])));
        assert_eq!(game.state.players[0].inventory, inventory);
        assert_eq!(game.conversion_input_stock(0).get(&Good::Sheep), Some(&5));
        assert!(
            game.state.players[0]
                .housing
                .iter()
                .all(|placement| placement.pen != NURSERY)
        );
        let score_after = &game.calculate_outcome().scores[0];
        assert_eq!(score_after.animals, score_before.animals + 1);
        assert_eq!(score_after.cards, score_before.cards + 1);
        assert_eq!(score_after.farm, score_before.farm);
        assert!(game.state.lifecycle_trace.iter().any(|event| {
            event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(LifecycleResult::NurseryBirth {
                        animal: Good::Sheep,
                        amount: 1,
                        ..
                    })
                )
        }));
    }
    #[test]
    fn sheep_birth_descendant_cannot_cook_newborn_or_parents() {
        let mut game = Game::new(0, 0).unwrap();
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![c(3, 2), c(4, 2)],
            })
            .unwrap()
            .0;
        assign(&mut game, goods(&[(Good::Sheep, 2), (Good::Vegetable, 1)]));
        add_fireplace(&mut game);
        enter_breeding(&mut game);
        let period = game
            .state
            .lifecycle
            .front()
            .unwrap()
            .event
            .operation
            .clone();
        game.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Harvest,
            game.state.round,
            &period,
            Some(Boundary::End),
            None,
            LifecycleEffect::None,
        ));
        let mut before_birth = game.clone();
        before_birth.open_housing(0, period, 0, None);
        let cook_parent_before_birth = Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index: 1,
            units: 1,
        };
        assert!(
            before_birth
                .legal_actions()
                .contains(&cook_parent_before_birth)
        );
        apply(&mut before_birth, cook_parent_before_birth);
        let choice = game.breeding_choices(0).into_iter().next().unwrap();
        apply(&mut game, choice);
        advance_until(&mut game, |g| {
            g.state.players[0].inventory[&Good::Sheep] == 3
        });
        let receipt = game
            .state
            .lifecycle_trace
            .iter()
            .rev()
            .find(|event| matches!(event.result, Some(LifecycleResult::AnimalReceipt { .. })))
            .unwrap()
            .operation
            .clone();
        // A receipt reaction may open a nested housing continuation before the
        // already accepted final birth layout settles.
        game.open_housing(0, receipt, 0, None);
        assert!(game.housing_observation().is_some());
        let cook = Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index: 1,
            units: 1,
        };
        let before = game.clone();
        assert!(game.apply("cook-newborn", cook.clone()).is_err());
        assert_eq!(game, before);
        assert!(!game.legal_actions().contains(&cook));
        let mut released = recommend_housing(
            &game.effective_animal_capacities(0),
            &goods(&[(Good::Sheep, 2)]),
        )
        .unwrap();
        released.released = goods(&[(Good::Sheep, 1)]);
        assert!(
            game.apply(
                "release-newborn",
                Command::ChooseHousing {
                    player: 0,
                    plan: released
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        assert!(game.legal_actions().iter().all(|command| !matches!(command, Command::ChooseHousing { plan, .. } if !plan.released.is_empty())));
        let cook_vegetable = Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index: 0,
            units: 1,
        };
        assert!(game.legal_actions().contains(&cook_vegetable));
        apply(&mut game, cook_vegetable);
    }
    fn sheep_owned(game: &mut Game, cards: &[CardId]) {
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
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
            let id = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, id).unwrap();
        }
    }
    fn sheep_pasture(stable: bool) -> Farm {
        let mut farm = Farm::new();
        if stable {
            farm = farm
                .plan(FarmPlan::Build {
                    rooms: vec![],
                    stables: vec![c(4, 2)],
                })
                .unwrap()
                .0;
        }
        farm.plan(FarmPlan::Fence {
            edges: c(4, 2).edges().into_iter().collect(),
        })
        .unwrap()
        .0
    }
    #[test]
    fn keeper_stablemaster_game_capacity_choice_commit_and_revalidation() {
        let mut game = Game::new(0, 0).unwrap();
        let master = CardId::try_from(101208).unwrap();
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![c(3, 2), c(4, 2)],
            })
            .unwrap()
            .0;
        game.state.players[0].inventory = goods(&[(Good::Sheep, 6)]);
        sheep_owned(&mut game, &[master, CardId::ShepherdsPipe]);
        let placement = |cell, count| AnimalPlacement {
            pen: AnimalPen::UnfencedStable { cell },
            animal: Animal::Sheep,
            count,
        };
        let bad = Command::ChooseHousing {
            player: 0,
            plan: HousingPlan {
                placements: vec![placement(c(3, 2), 3), placement(c(4, 2), 3)],
                released: Inventory::new(),
            },
        };
        let before = game.clone();
        assert!(!game.legal_actions().contains(&bad));
        assert!(game.apply("two-enhanced-stables", bad).is_err());
        assert_eq!(game, before);
        let placements = vec![
            AnimalPlacement {
                pen: AnimalPen::House {},
                animal: Animal::Sheep,
                count: 1,
            },
            placement(c(3, 2), 3),
            placement(c(4, 2), 2),
        ];
        let good = Command::ChooseHousing {
            player: 0,
            plan: HousingPlan {
                placements: placements.clone(),
                released: Inventory::new(),
            },
        };
        assert!(game.legal_actions().contains(&good));
        let result = game.apply("one-enhanced-stable", good.clone()).unwrap();
        let once = game.clone();
        assert_eq!(game.apply("one-enhanced-stable", good).unwrap(), result);
        assert_eq!(game, once);
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        advance_until(&mut game, |g| g.state.lifecycle.is_empty());
        advance_until(&mut restored, |g| g.state.lifecycle.is_empty());
        assert_eq!(restored, game);
        assert_eq!(game.state.players[0].housing, placements);
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 6);
        // A later ownership update removes the exclusive bonus through the same
        // boundary used by card return, without erasing already owned animals.
        game.state.card_table =
            crate::card_table::CardTable::new([vec![], vec![], vec![], vec![], vec![]]).unwrap();
        game.invalidate_housing(0);
        assert!(game.state.players[0].housing_pending);
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 6);
        assert!(
            recommend_housing(
                &game.effective_animal_capacities(0),
                &game.state.players[0].inventory
            )
            .unwrap()
            .released
            .values()
            .sum::<u32>()
                > 0
        );
    }

    #[test]
    fn keeper_stablemaster_births_retain_parents_and_respect_one_stable() {
        let mut game = Game::new(0, 0).unwrap();
        let master = CardId::try_from(101208).unwrap();
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![c(3, 2), c(4, 2)],
            })
            .unwrap()
            .0;
        game.state.players[0].inventory = goods(&[(Good::Sheep, 2), (Good::Boar, 2)]);
        sheep_owned(&mut game, &[master]);
        let inventory = game.state.players[0].inventory.clone();
        assign(&mut game, inventory);
        enter_breeding(&mut game);
        let candidates = game.breeding_choices(0);
        assert!(!candidates.is_empty());
        assert!(candidates.iter().all(|c| matches!(c, Command::ChooseBreeding { offspring, .. } if offspring.values().sum::<u32>() == 1)));
        assert!(candidates.iter().any(|c| matches!(c, Command::ChooseBreeding { offspring, .. } if offspring == &goods(&[(Good::Boar, 1)]))));
        let before = game.clone();
        let bad = Command::ChooseBreeding {
            player: 0,
            offspring: goods(&[(Good::Sheep, 1), (Good::Boar, 1)]),
            placements: vec![],
        };
        assert!(game.apply("overbook-births", bad).is_err());
        assert_eq!(game, before);
        let choice = candidates.into_iter().find(|c| matches!(c, Command::ChooseBreeding { offspring, .. } if offspring == &goods(&[(Good::Boar, 1)]))).unwrap();
        apply(&mut game, choice);
        advance_until(&mut game, |g| g.state.lifecycle.is_empty());
        assert_eq!(game.state.players[0].inventory[&Good::Boar], 3);
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 2);
        assert!(game.state.lifecycle_trace.iter().any(|event| matches!(
            event.result,
            Some(LifecycleResult::Breeding {
                animal: Good::Boar,
                parents: 2,
                offspring: 1,
                grasshopper_source: None,
            })
        )));
        assert_eq!(
            validate_housing(
                &game.effective_animal_capacities(0),
                &game.state.players[0].inventory,
                &HousingPlan {
                    placements: game.state.players[0].housing.clone(),
                    released: Inventory::new()
                }
            )
            .unwrap()
            .housed,
            goods(&[(Good::Sheep, 2), (Good::Boar, 3)])
        );
        // Keeper plus the existing trough allows two species to retain parents
        // and offspring together in one pasture.
        let mut mixed = Game::new(0, 0).unwrap();
        mixed.state.players[0].farm = sheep_pasture(true);
        mixed.state.players[0].inventory =
            goods(&[(Good::Wood, 2), (Good::Sheep, 2), (Good::Boar, 2)]);
        sheep_owned(
            &mut mixed,
            &[CardId::try_from(101216).unwrap(), CardId::DrinkingTrough],
        );
        let inventory = mixed.state.players[0].inventory.clone();
        assign(&mut mixed, inventory);
        enter_breeding(&mut mixed);
        let choice = mixed.breeding_choices(0).into_iter().find(|c| matches!(c, Command::ChooseBreeding { offspring, .. } if offspring == &goods(&[(Good::Sheep, 1), (Good::Boar, 1)]))).unwrap();
        apply(&mut mixed, choice);
        advance_until(&mut mixed, |g| g.state.lifecycle.is_empty());
        assert_eq!(mixed.state.players[0].inventory[&Good::Sheep], 3);
        assert_eq!(mixed.state.players[0].inventory[&Good::Boar], 3);
        assert!(
            mixed.state.players[0]
                .housing
                .iter()
                .any(|p| p.animal == Animal::Sheep && p.count == 3)
        );
        assert!(
            mixed.state.players[0]
                .housing
                .iter()
                .any(|p| p.animal == Animal::Boar && p.count == 3)
        );
    }

    #[test]
    fn wildlife_reserve_pipe_birth_uses_species_limits_without_trough_save_and_retry() {
        let mut game = Game::new(0, 0).unwrap();
        game.state.players[0].inventory = goods(&[
            (Good::Wood, 4),
            (Good::Sheep, 2),
            (Good::Boar, 2),
            (Good::Cattle, 1),
        ]);
        sheep_owned(
            &mut game,
            &[
                CardId::PigCatcher,
                CardId::BerryPicker,
                CardId::WildlifeReserve,
                CardId::DrinkingTrough,
                CardId::ShepherdsPipe,
            ],
        );
        let inventory = game.state.players[0].inventory.clone();
        assign(&mut game, inventory);
        enter_breeding(&mut game);
        assert!(!game.breeding_choices(0).iter().any(|c| matches!(c,Command::ChooseBreeding {offspring,..} if offspring.values().sum::<u32>()==3)));
        assert!(!game.breeding_choices(0).iter().any(|c| matches!(c,Command::ChooseBreeding {offspring,..} if offspring.contains_key(&Good::Boar))));
        let command=game.breeding_choices(0).into_iter().find(|c| matches!(c,Command::ChooseBreeding {offspring,..} if offspring==&goods(&[(Good::Sheep,1)]))).expect("only the Pipe sheep birth fits reserve plus house");
        let result = game.apply("reserve-birth", command.clone()).unwrap();
        let after = game.clone();
        assert_eq!(game.apply("reserve-birth", command).unwrap(), result);
        assert_eq!(game, after);
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        advance_until(&mut game, |g| g.state.lifecycle.is_empty());
        advance_until(&mut restored, |g| g.state.lifecycle.is_empty());
        assert_eq!(game, restored);
        validate_housing(
            &game.effective_animal_capacities(0),
            &game.state.players[0].inventory,
            &HousingPlan {
                placements: game.state.players[0].housing.clone(),
                released: Inventory::new(),
            },
        )
        .unwrap();
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 3);
        assert_eq!(game.state.players[0].inventory[&Good::Boar], 2);
        assert_eq!(game.state.players[0].inventory[&Good::Cattle], 1);
    }

    #[test]
    fn yard_trough_game_mixed_births_save_and_retry() {
        let mut game = Game::new(0, 0).unwrap();
        game.state.players[0].inventory =
            goods(&[(Good::Wood, 4), (Good::Sheep, 2), (Good::Boar, 2)]);
        sheep_owned(
            &mut game,
            &[
                CardId::OrganicFarmer,
                CardId::AnimalYard,
                CardId::DrinkingTrough,
                CardId::ShepherdsPipe,
            ],
        );
        let inventory = game.state.players[0].inventory.clone();
        assign(&mut game, inventory);
        assert!(
            game.state.players[0]
                .housing
                .iter()
                .filter(|p| p.pen
                    == AnimalPen::Card {
                        card: CardId::AnimalYard
                    })
                .count()
                >= 2
        );
        enter_breeding(&mut game);
        assert!(!game.breeding_choices(0).iter().any(|c| matches!(c,Command::ChooseBreeding {offspring,..} if offspring.contains_key(&Good::Boar))));
        let command = game.breeding_choices(0).into_iter().find(|c| matches!(c, Command::ChooseBreeding { offspring, .. } if offspring == &goods(&[(Good::Sheep,1)]))).expect("only the Pipe sheep birth fits the yard plus house");
        let result = game.apply("yard-trough-birth", command.clone()).unwrap();
        let after = game.clone();
        assert_eq!(game.apply("yard-trough-birth", command).unwrap(), result);
        assert_eq!(game, after);
        let mut restored: Game =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        advance_until(&mut game, |g| g.state.lifecycle.is_empty());
        advance_until(&mut restored, |g| g.state.lifecycle.is_empty());
        assert_eq!(restored, game);
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 3);
        assert_eq!(game.state.players[0].inventory[&Good::Boar], 2);
        assert!(!game.state.players[0].housing_pending);
        crate::livestock::validate_housing(
            &game.effective_animal_capacities(0),
            &game.state.players[0].inventory,
            &HousingPlan {
                placements: game.state.players[0].housing.clone(),
                released: Inventory::new(),
            },
        )
        .unwrap();
    }

    #[test]
    fn sheep_pipe_housing_and_breeding_share_effective_species_capacity() {
        let mut game = Game::new(0, 0).unwrap();
        game.state.players[0].farm = sheep_pasture(false);
        game.state.players[0].inventory = goods(&[(Good::Sheep, 4), (Good::Boar, 1)]);
        sheep_owned(&mut game, &[CardId::ShepherdsPipe]);
        let cause = game.operation("goods-receive", None).unwrap();
        game.open_housing(0, cause, 0, None);
        let recommended = game.housing_observation().unwrap().recommended;
        assert!(recommended.released.is_empty());
        apply(
            &mut game,
            Command::ChooseHousing {
                player: 0,
                plan: recommended,
            },
        );
        advance_until(&mut game, |g| g.state.lifecycle.is_empty());
        assert_eq!(
            game.state.players[0]
                .housing
                .iter()
                .find(|p| p.animal == crate::farm::Animal::Sheep)
                .unwrap()
                .count,
            4
        );
    }
    #[test]
    fn sheep_shepherd_maximum_fitting_quantities_keep_all_parents() {
        for (parents, pipe, stable, extra_pet, want) in [
            (2, false, false, false, 1),
            (3, false, true, false, 1),
            (4, true, true, false, 2),
            (4, false, true, false, 1),
            (4, false, true, true, 0),
        ] {
            let mut game = Game::new(0, 0).unwrap();
            game.state.players[0].farm = sheep_pasture(stable);
            game.state.players[0].inventory = goods(&[(Good::Sheep, parents)]);
            if extra_pet {
                game.state.players[0].inventory.insert(Good::Boar, 1);
            }
            let cards = if pipe {
                vec![CardId::Shepherd, CardId::ShepherdsPipe]
            } else {
                vec![CardId::Shepherd]
            };
            sheep_owned(&mut game, &cards);
            let inventory = game.state.players[0].inventory.clone();
            assign(&mut game, inventory);
            enter_breeding(&mut game);
            let choices = game.breeding_choices(0);
            assert!(!choices.is_empty());
            let chosen = choices[0].clone();
            for command in choices {
                let Command::ChooseBreeding { offspring, .. } = command else {
                    unreachable!()
                };
                assert_eq!(
                    offspring.get(&Good::Sheep).copied().unwrap_or(0),
                    want,
                    "parents={parents} stable={stable} pet={extra_pet}"
                );
            }
            apply(&mut game, chosen);
            advance_until(&mut game, |g| g.state.lifecycle.is_empty());
            assert_eq!(
                game.state.players[0].inventory[&Good::Sheep],
                parents + want
            );
        }
    }
    #[test]
    fn sheep_shepherd_preserves_competing_joint_maximum_birth_vectors() {
        let mut game = Game::new(0, 0).unwrap();
        let cells = [c(3, 2), c(4, 2)];
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: cells.to_vec(),
            })
            .unwrap()
            .0
            .plan(FarmPlan::Fence {
                edges: cells
                    .into_iter()
                    .flat_map(|cell| cell.edges())
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect(),
            })
            .unwrap()
            .0;
        game.state.players[0].inventory = goods(&[(Good::Sheep, 5), (Good::Boar, 4)]);
        sheep_owned(&mut game, &[CardId::Shepherd, CardId::ShepherdsPipe]);
        let inventory = game.state.players[0].inventory.clone();
        assign(&mut game, inventory);
        enter_breeding(&mut game);
        let vectors = game
            .breeding_choices(0)
            .into_iter()
            .map(|command| match command {
                Command::ChooseBreeding {
                    offspring,
                    placements,
                    ..
                } => {
                    let mut final_inventory = game.state.players[0].inventory.clone();
                    add_goods(&mut final_inventory, &offspring);
                    validate_housing(
                        &game.effective_animal_capacities(0),
                        &final_inventory,
                        &HousingPlan {
                            placements,
                            released: Inventory::new(),
                        },
                    )
                    .unwrap();
                    offspring
                }
                _ => unreachable!(),
            })
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            vectors,
            [
                goods(&[(Good::Sheep, 2)]),
                goods(&[(Good::Sheep, 1), (Good::Boar, 1)])
            ]
            .into()
        );
    }
    #[test]
    fn sheep_two_lambs_keep_one_birth_receipt_and_retry_undo_counts() {
        let mut game = Game::new(0, 0).unwrap();
        game.state.players[0].farm = sheep_pasture(true);
        game.state.players[0].inventory = goods(&[(Good::Sheep, 4), (Good::Boar, 1)]);
        sheep_owned(&mut game, &[CardId::ShepherdsPipe, CardId::Shepherd]);
        let inventory = game.state.players[0].inventory.clone();
        assign(&mut game, inventory);
        enter_breeding(&mut game);
        let before = game.state.clone();
        let command = game.breeding_choices(0).into_iter().next().unwrap();
        let accepted = game.apply("two-lambs", command.clone()).unwrap();
        let once = game.clone();
        assert_eq!(game.apply("two-lambs", command).unwrap(), accepted);
        assert_eq!(game, once);
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        advance_until(&mut game, |g| g.state.lifecycle.is_empty());
        advance_until(&mut restored, |g| g.state.lifecycle.is_empty());
        assert_eq!(game, restored);
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 6);
        let births = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| {
                matches!(
                    event.result,
                    Some(LifecycleResult::Breeding { offspring: 2, .. })
                ) && event.boundary.is_none()
            })
            .collect::<Vec<_>>();
        assert_eq!(births.len(), 1);
        let receipts = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| {
                matches!(event.result, Some(LifecycleResult::AnimalReceipt { .. }))
                    && event.boundary.is_none()
            })
            .collect::<Vec<_>>();
        assert_eq!(receipts.len(), 1);
        assert!(
            matches!(&receipts[0].result, Some(LifecycleResult::AnimalReceipt { goods: received, .. }) if received == &goods(&[(Good::Sheep, 2)]))
        );
        assert!(matches!(
            births[0].subject,
            Some(LifecycleSubject::AnimalBirth {
                offspring: 2,
                parents: 4,
                ..
            })
        ));
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
    }
    #[test]
    fn grasshopper_bundles_adds_only_an_actual_matching_harvest_birth() {
        let mut game = Game::new(0, 0).unwrap();
        let card = CardId::GrasshopperBundles;
        let pens = [c(3, 2), c(4, 2)];
        let edges = pens
            .iter()
            .flat_map(|cell| cell.edges())
            .collect::<BTreeSet<_>>();
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: pens.to_vec(),
            })
            .unwrap()
            .0
            .plan(FarmPlan::Fence {
                edges: edges.into_iter().collect(),
            })
            .unwrap()
            .0;
        game.state.card_table =
            crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                .unwrap();
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                game.card_play_conditions(0, None),
                1,
            )
            .unwrap();
        let id = game.allocate_id().unwrap();
        let farm = game.card_farm_facts(0);
        game.state
            .card_table
            .commit_play_with_farm(prepared, id, farm, cards::CardPlayTiming::Ordinary)
            .unwrap();
        assign(
            &mut game,
            goods(&[(Good::Sheep, 2), (Good::Boar, 2), (Good::Grain, 10)]),
        );
        enter_breeding(&mut game);
        let op = game
            .state
            .lifecycle
            .front()
            .unwrap()
            .event
            .operation
            .clone();
        game.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Harvest,
            game.state.round,
            &op,
            Some(Boundary::End),
            None,
            LifecycleEffect::None,
        ));
        let decision = game
            .breeding_choices(0)
            .into_iter()
            .find(
                |cmd| matches!(cmd, Command::ChooseBreeding {offspring, ..} if offspring.len()==2),
            )
            .unwrap();
        apply(&mut game, decision);
        advance_until(&mut game, |g| {
            g.legal_actions()
                .iter()
                .any(|c| matches!(c, Command::ChooseEffect { .. }))
        });
        let mut decline = game.clone();
        apply(&mut decline, Command::FinishTiming { player: 0 });
        assert_eq!(decline.state.players[0].inventory[&Good::Sheep], 3);
        let accept = game
            .legal_actions()
            .into_iter()
            .find(|c| matches!(c, Command::ChooseEffect { .. }))
            .unwrap();
        apply(&mut game, accept);
        advance_until(&mut game, |g| g.breeding_observation().is_some());
        let extra = game.breeding_choices(0).into_iter().find(|cmd| matches!(cmd, Command::ChooseBreeding {offspring, ..} if *offspring==goods(&[(Good::Sheep,1)]))).unwrap();
        apply(&mut game, extra);
        advance_until(&mut game, |g| {
            g.state.players[0].inventory[&Good::Sheep] == 4
        });
        assert_eq!(game.state.players[0].inventory[&Good::Boar], 3);
    }

    #[test]
    fn livestock_keeper_breeding_offers_free_births_and_one_food_for_one_species() {
        let mut game = Game::new(0, 0).unwrap();
        let first = c(3, 2);
        let second = c(4, 2);
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![first, second],
            })
            .unwrap()
            .0
            .plan(FarmPlan::Fence {
                edges: first
                    .edges()
                    .into_iter()
                    .chain(second.edges())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
            })
            .unwrap()
            .0;
        sheep_owned(&mut game, &[CardId::LivestockKeeper]);
        assign(
            &mut game,
            goods(&[(Good::Boar, 2), (Good::Cattle, 2), (Good::Food, 1)]),
        );
        enter_breeding(&mut game);
        let mut ordinary = game.clone();
        let choice = |game: &Game, boar, cattle| {
            game.breeding_choices(0).into_iter().find(|decision| {
                matches!(decision, Command::ChooseBreeding { offspring, .. }
                if *offspring == goods(&[(Good::Boar, boar), (Good::Cattle, cattle)]))
            })
        };
        let ordinary_births = choice(&ordinary, 1, 1).unwrap();
        apply(&mut ordinary, ordinary_births);
        advance_until(&mut ordinary, |game| game.state.lifecycle.is_empty());
        assert_eq!(ordinary.state.players[0].inventory[&Good::Food], 1);

        assert!(choice(&game, 2, 2).is_none());
        let bonus = choice(&game, 2, 1).unwrap();
        apply(&mut game, bonus);
        advance_until(&mut game, |game| game.state.lifecycle.is_empty());
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Boar, 4), (Good::Cattle, 3)])
        );
        let payment = game
            .state
            .lifecycle_trace
            .iter()
            .position(|event| {
                event.boundary.is_none()
                    && matches!(
                        event.subject,
                        Some(LifecycleSubject::LivestockBreedingFee {
                            animal: Good::Boar,
                            ..
                        })
                    )
            })
            .unwrap();
        let birth = game
            .state
            .lifecycle_trace
            .iter()
            .position(|event| {
                event.boundary.is_none()
                    && matches!(
                        event.result,
                        Some(LifecycleResult::Breeding {
                            animal: Good::Boar,
                            offspring: 2,
                            ..
                        })
                    )
            })
            .unwrap();
        assert!(payment < birth);

        let mut doubled = Game::new(0, 0).unwrap();
        doubled.state.players[0].farm = sheep_pasture(true);
        doubled.state.players[0].inventory = goods(&[(Good::Sheep, 4), (Good::Food, 1)]);
        sheep_owned(
            &mut doubled,
            &[
                CardId::ShepherdsPipe,
                CardId::Shepherd,
                CardId::LivestockKeeper,
            ],
        );
        assign(&mut doubled, goods(&[(Good::Sheep, 4), (Good::Food, 1)]));
        enter_breeding(&mut doubled);
        assert!(
            doubled
                .breeding_observation()
                .unwrap()
                .livestock_keeper_paid_species
                .is_empty()
        );
    }

    #[test]
    fn pi_fertility_shrine_requires_housed_newborns_of_a_multi_species_harvest() {
        let mut game = Game::new(0, 0).unwrap();
        let card = CardId::FertilityShrine;
        game.state.players[0].inventory.insert(Good::Stone, 2);
        sheep_owned(&mut game, &[CardId::LivestockKeeper, card]);
        let def = cards::card(card).unwrap();
        assert_eq!(def.printed_points, -1);
        assert_eq!(game.calculate_outcome().scores[0].cards, -1);
        let cells = [c(3, 2), c(4, 2)];
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: cells.to_vec(),
            })
            .unwrap()
            .0
            .plan(FarmPlan::Fence {
                edges: cells
                    .into_iter()
                    .flat_map(|cell| cell.edges())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
            })
            .unwrap()
            .0;
        let select_births = |g: &Game, births| {
            g.breeding_choices(0).into_iter()
            .find(|command| matches!(command, Command::ChooseBreeding { offspring, .. } if *offspring == births)).unwrap()
        };
        let mut single = game.clone();
        assign(&mut single, goods(&[(Good::Boar, 2), (Good::Food, 1)]));
        enter_breeding(&mut single);
        let only_twins = select_births(&single, goods(&[(Good::Boar, 2)]));
        apply(&mut single, only_twins);
        advance_until(&mut single, |g| g.state.lifecycle.is_empty());
        assert_eq!(single.state.players[0].family_count(), 2);
        assert!(
            !single
                .state
                .lifecycle_trace
                .iter()
                .any(|e| e.operation.target == "breeding-settlement")
        );
        assign(
            &mut game,
            goods(&[(Good::Boar, 2), (Good::Cattle, 2), (Good::Food, 1)]),
        );
        enter_breeding(&mut game);
        let births = select_births(&game, goods(&[(Good::Boar, 2), (Good::Cattle, 1)]));
        apply(&mut game, births);
        advance_until(&mut game, |g| {
            g.timing_observation()
                .is_some_and(|t| t.choices.iter().any(|c| c.source_card == card))
        });
        assert!(!game.state.players[0].housing_pending);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Boar, 4), (Good::Cattle, 3)])
        );
        let payments: Vec<_> = game
            .legal_actions()
            .into_iter()
            .filter_map(|command| {
                if let Command::ChooseEffectOption {
                    option: EffectOption::GrantAction { action },
                    ..
                } = &command
                {
                    Some((action.supply_payment()?.clone(), command))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(payments.len(), 2);
        assert!(
            payments
                .iter()
                .any(|(cost, _)| *cost == goods(&[(Good::Boar, 1), (Good::Cattle, 1)]))
        );
        let command = payments
            .into_iter()
            .find(|(cost, _)| *cost == goods(&[(Good::Boar, 2)]))
            .unwrap()
            .1;
        game = serde_json::from_slice(&serde_json::to_vec(&game).unwrap()).unwrap();
        apply(&mut game, command);
        for _ in 0..130 {
            if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
                break;
            }
            let command = game
                .legal_actions()
                .into_iter()
                .find(|c| matches!(c, Command::ChooseFamilyGrowth { .. }))
                .or_else(|| game.recommend())
                .expect("harvest growth resolves");
            apply(&mut game, command);
        }
        assert!(game.state.pending.is_none() && game.state.lifecycle.is_empty());
        assert_eq!(game.state.players[0].family_count(), 3);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Boar, 2), (Good::Cattle, 3)])
        );
        assert_eq!(
            game.state.players[0]
                .housing
                .iter()
                .map(|p| p.count)
                .sum::<u32>(),
            5
        );
        assert_eq!(game.state.players[0].farm.room_count(), 2);
        assert!(
            game.state
                .trace
                .iter()
                .any(|e| e.stage == Stage::FamilyGrowBody)
        );
    }

    #[test]
    fn breeding_must_take_a_fitting_child_and_cannot_cook_or_discard_parents() {
        let mut game = Game::new(0, 0).unwrap();
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![c(3, 2), c(4, 2)],
            })
            .unwrap()
            .0;
        assign(&mut game, goods(&[(Good::Sheep, 2)]));
        add_fireplace(&mut game);
        enter_breeding(&mut game);
        let original = game.clone();
        assert!(
            game.apply(
                "omit",
                Command::ChooseBreeding {
                    player: 0,
                    offspring: Inventory::new(),
                    placements: game.state.players[0].housing.clone()
                }
            )
            .is_err()
        );
        assert!(
            game.apply(
                "cook",
                Command::ConvertCard {
                    player: 0,
                    card: CardId::Fireplace2,
                    recipe_index: 1,
                    units: 1
                }
            )
            .is_err()
        );
        assert!(
            game.apply(
                "release",
                Command::ChooseHousing {
                    player: 0,
                    plan: HousingPlan {
                        placements: vec![],
                        released: goods(&[(Good::Sheep, 2)])
                    }
                }
            )
            .is_err()
        );
        assert_eq!(game, original);
        let command = game.breeding_choices(0).into_iter().next().unwrap();
        apply(&mut game, command);
        advance_until(&mut game, |g| g.state.lifecycle.is_empty());
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 3);
        assert!(!game.state.players[0].housing_pending);
        let birth = game
            .state
            .lifecycle_trace
            .iter()
            .find(|e| e.operation.target == "animal-breed" && e.boundary.is_none())
            .unwrap();
        assert_eq!(
            birth.result,
            Some(LifecycleResult::Breeding {
                animal: Good::Sheep,
                parents: 2,
                offspring: 1,
                grasshopper_source: None,
            })
        );
        let receipt = game
            .state
            .lifecycle_trace
            .iter()
            .find(|e| {
                matches!(e.result, Some(LifecycleResult::AnimalReceipt { .. }))
                    && e.boundary.is_none()
            })
            .unwrap();
        assert_eq!(
            receipt.operation.parent_event_id,
            Some(birth.operation.event_id)
        );
        assert!(
            matches!(receipt.result,Some(LifecycleResult::AnimalReceipt {bundle_id,..}) if bundle_id>0)
        );
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, original.state);
    }
    #[test]
    fn competing_feasible_birth_sets_are_choices_but_not_an_empty_choice() {
        let mut game = Game::new(0, 0).unwrap();
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![c(1, 1), c(2, 1), c(3, 1), c(4, 1)],
            })
            .unwrap()
            .0;
        assign(&mut game, goods(&[(Good::Sheep, 2), (Good::Boar, 2)]));
        enter_breeding(&mut game);
        let choices = game.breeding_choices(0);
        assert!(choices.len() >= 2);
        let sets: Vec<_> = choices
            .iter()
            .map(|c| match c {
                Command::ChooseBreeding { offspring, .. } => offspring.clone(),
                _ => unreachable!(),
            })
            .collect();
        assert!(sets.contains(&goods(&[(Good::Sheep, 1)])));
        assert!(sets.contains(&goods(&[(Good::Boar, 1)])));
        assert_eq!(
            sets.iter().collect::<std::collections::BTreeSet<_>>().len(),
            2
        );
        assert!(!sets.contains(&Inventory::new()));
    }
    #[test]
    fn housing_rejects_invented_animals_and_score_uses_survivors() {
        let mut game = Game::new(0, 0).unwrap();
        assign(&mut game, goods(&[(Good::Boar, 1)]));
        let before = game.clone();
        let plan = HousingPlan {
            placements: vec![AnimalPlacement {
                pen: AnimalPen::House {},
                animal: Animal::Cattle,
                count: 1,
            }],
            released: Inventory::new(),
        };
        assert!(
            game.apply("invent", Command::ChooseHousing { player: 0, plan })
                .is_err()
        );
        assert_eq!(game, before);
        for (stock, expected) in [
            (Inventory::new(), -3),
            (
                goods(&[(Good::Sheep, 3), (Good::Boar, 2), (Good::Cattle, 1)]),
                3,
            ),
            (
                goods(&[(Good::Sheep, 8), (Good::Boar, 7), (Good::Cattle, 6)]),
                12,
            ),
        ] {
            assert_eq!(score_animals(&stock), expected);
        }
    }
    #[test]
    fn standalone_noop_housing_and_equivalent_reordering_are_rejected() {
        let mut game = Game::new(0, 0).unwrap();
        let before = game.clone();
        assert!(
            game.apply(
                "empty",
                Command::ChooseHousing {
                    player: 0,
                    plan: HousingPlan {
                        placements: vec![],
                        released: Inventory::new()
                    }
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![c(4, 2)],
            })
            .unwrap()
            .0;
        assign(&mut game, goods(&[(Good::Sheep, 2)]));
        let before = game.clone();
        let mut placements = game.state.players[0].housing.clone();
        placements.reverse();
        assert!(
            game.apply(
                "same",
                Command::ChooseHousing {
                    player: 0,
                    plan: HousingPlan {
                        placements,
                        released: goods(&[(Good::Sheep, 0)])
                    }
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        let alternatives = game.standalone_housing_candidates(0);
        assert!(!alternatives.is_empty());
        for command in alternatives {
            let mut candidate = game.clone();
            candidate.apply("alternative", command).unwrap();
        }
    }
    fn i_special_receipt_fixture(existing: u32, current: u32) -> Game {
        let mut game = Game::new(0, 0).unwrap();
        game.state.players[0].farm = sheep_pasture(true);
        game.state.players[0].inventory = goods(&[(Good::Sheep, current)]);
        game.open_housing(
            0,
            OperationRef {
                event_id: game.state.round_context.work_id,
                parent_event_id: None,
                target: "goods-receive".into(),
            },
            0,
            None,
        );
        if let LifecycleEffect::AwaitHousing { placement, .. } =
            &mut game.state.lifecycle.front_mut().unwrap().effect
        {
            *placement = Some(crate::rounds::PastureReceiptPlacement {
                animal: Animal::Sheep,
                existing,
                received: 2,
                destinations: vec![c(4, 2)],
                each: 2,
            });
        }
        game
    }
    #[test]
    fn i_special_receipt_initial_housing_requires_surviving_new_sheep() {
        let mut game = i_special_receipt_fixture(0, 2);
        let bad = HousingPlan {
            placements: vec![AnimalPlacement {
                pen: AnimalPen::House {},
                animal: Animal::Sheep,
                count: 1,
            }],
            released: goods(&[(Good::Sheep, 1)]),
        };
        assert!(
            game.choose_housing(0, bad).is_err(),
            "remaining new sheep must enter the named pasture"
        );
    }
    #[test]
    fn i_special_receipt_cooked_or_released_new_sheep_do_not_move_existing_sheep() {
        for (current, released) in [(1, 0), (3, 2)] {
            let mut game = i_special_receipt_fixture(1, current);
            let plan = HousingPlan {
                placements: vec![AnimalPlacement {
                    pen: AnimalPen::House {},
                    animal: Animal::Sheep,
                    count: 1,
                }],
                released: if released == 0 {
                    Inventory::new()
                } else {
                    goods(&[(Good::Sheep, released)])
                },
            };
            assert!(game.choose_housing(0, plan).is_ok());
        }
    }

    #[test]
    fn i_special_pig_borrowed_inventory_counts_as_parents_and_cannot_return_or_cook() {
        let mut game = Game::new(0, 0).unwrap();
        sheep_owned(&mut game, &[CardId::TenantFarmer]);
        add_fireplace(&mut game);
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![c(3, 2), c(4, 2)],
            })
            .unwrap()
            .0
            .plan(FarmPlan::Fence {
                edges: c(4, 2).edges().into_iter().collect(),
            })
            .unwrap()
            .0;
        assign(&mut game, goods(&[(Good::Boar, 2), (Good::Sheep, 2)]));
        enter_breeding(&mut game);
        let marker = game.state.lifecycle.front_mut().unwrap();
        marker.event.operation.target = "card-breeding".into();
        if let LifecycleEffect::AwaitBreeding { scope, .. } = &mut marker.effect {
            *scope = crate::rounds::BreedingScope::SingleSpecies {
                animal: Animal::Boar,
            };
        }
        assert_eq!(
            game.breeding_observation().unwrap().eligible,
            vec![Good::Boar]
        );
        assert!(game.breeding_choices(0).iter().all(|command| matches!(command,Command::ChooseBreeding { offspring,.. } if *offspring==goods(&[(Good::Boar,1)]))));
        assert!(
            !game.legal_actions().iter().any(|command| matches!(
                command,
                Command::ChooseEffectOption {
                    option: EffectOption::ReturnAnimals { .. },
                    ..
                }
            )),
            "parent animals cannot be returned during card breeding"
        );
        assert!(
            game.card_conversion_quote(0, CardId::Fireplace2, 2, 1)
                .is_err()
        );
        assert!(
            game.choose_breeding(0, Inventory::new(), game.state.players[0].housing.clone())
                .is_err()
        );
        let period = game
            .state
            .lifecycle
            .front()
            .unwrap()
            .event
            .operation
            .clone();
        game.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Harvest,
            game.state.round,
            &period,
            Some(Boundary::End),
            None,
            LifecycleEffect::None,
        ));
        let selected = game.breeding_choices(0)[0].clone();
        apply(&mut game, selected);
        advance_until(&mut game, |g| {
            g.state.players[0].inventory[&Good::Boar] == 3
        });
        let receipt = game
            .state
            .lifecycle_trace
            .iter()
            .rev()
            .find(|event| matches!(event.result, Some(LifecycleResult::AnimalReceipt { .. })))
            .unwrap()
            .operation
            .clone();
        game.open_housing(0, receipt, 0, None);
        assert!(game.resolving_birth_settlement());
        let cook = Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index: 2,
            units: 1,
        };
        assert!(!game.legal_actions().contains(&cook));
        assert!(game.apply("cook-card-child", cook).is_err());
        assert!(!game.legal_actions().iter().any(|command| matches!(
            command,
            Command::ChooseEffectOption {
                option: EffectOption::ReturnAnimals { .. },
                ..
            }
        )));
        assert!(
            game.choose_housing(
                0,
                HousingPlan {
                    placements: vec![],
                    released: goods(&[(Good::Boar, 3), (Good::Sheep, 2)])
                }
            )
            .is_err()
        );
        let plan = game.housing_observation().unwrap().recommended;
        apply(&mut game, Command::ChooseHousing { player: 0, plan });
        advance_until(&mut game, |g| g.state.lifecycle.is_empty());
        assert_eq!(game.state.players[0].inventory[&Good::Boar], 3);
        assert!(
            game.state.card_animal_states.is_empty(),
            "a birth cannot create a second loan obligation"
        );
        game.state.phase = Phase::Work;
        game.state.current_player = Some(0);
        assert!(game.legal_actions().iter().any(|command| matches!(
            command,
            Command::ChooseEffectOption {
                option: EffectOption::ReturnAnimals { .. },
                ..
            }
        )));
    }

    fn sheepdog_housing_game() -> Game {
        let mut game = Game::new(7, 0).unwrap();
        game.state.card_table =
            CardTable::new([vec![CardId::Sheepdog], vec![], vec![], vec![], vec![]]).unwrap();
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::Sheepdog,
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
        assign(&mut game, goods(&[(Good::Sheep, 8)]));
        game
    }

    #[test]
    fn farm_cell_housing_accepts_unlisted_valid_layout_without_enumeration() {
        let mut game = sheepdog_housing_game();
        let cause = game.operation("test-receipt", None).unwrap();
        game.open_housing(0, cause, 0, None);
        let observed = game.observe(0).unwrap();
        let domain = observed.housing_domain.unwrap();
        assert_eq!(domain.player, 0);
        assert_eq!(
            domain
                .capacities
                .iter()
                .filter(|capacity| capacity.pen.is_farm_cell())
                .count(),
            13
        );
        assert!(domain.receipt.is_none());
        let actions = game.legal_actions_for(0).unwrap();
        assert!(actions.len() < 10);
        let plan = HousingPlan {
            placements: [9_u8, 10, 11, 12]
                .into_iter()
                .map(|cell| AnimalPlacement {
                    pen: AnimalPen::FarmCell {
                        cell: CellId::try_from(cell).unwrap(),
                    },
                    animal: Animal::Sheep,
                    count: 2,
                })
                .collect(),
            released: Inventory::new(),
        };
        assert!(!actions.contains(&Command::ChooseHousing {
            player: 0,
            plan: plan.clone()
        }));
        assert!(game.observe(1).unwrap().housing_domain.is_none());
        apply(&mut game, Command::ChooseHousing { player: 0, plan });
    }

    #[test]
    fn farm_cell_breeding_without_a_pair_has_no_domain_and_advances() {
        let mut game = sheepdog_housing_game();
        assign(&mut game, goods(&[(Good::Sheep, 1)]));
        enter_breeding(&mut game);
        let observation = game.observe(0).unwrap();
        assert!(observation.breeding.is_none());
        assert!(observation.housing_domain.is_none());
        assert!(observation.legal_actions.contains(&Command::Advance));
        apply(&mut game, Command::Advance);
        assert!(!matches!(
            game.state.lifecycle.front().map(|step| &step.effect),
            Some(LifecycleEffect::AwaitBreeding { player: 0, .. })
        ));
    }

    #[test]
    fn farm_cell_breeding_accepts_unlisted_layout_with_maximal_offspring() {
        let mut game = sheepdog_housing_game();
        enter_breeding(&mut game);
        let observation = game.observe(0).unwrap();
        let domain = observation.housing_domain.unwrap();
        assert_eq!(domain.maximum_offspring, Some(goods(&[(Good::Sheep, 1)])));
        let choices = game.breeding_choices(0);
        assert_eq!(choices.len(), 1);
        let mut placements: Vec<_> = [9_u8, 10, 11, 12]
            .into_iter()
            .map(|cell| AnimalPlacement {
                pen: AnimalPen::FarmCell {
                    cell: CellId::try_from(cell).unwrap(),
                },
                animal: Animal::Sheep,
                count: 2,
            })
            .collect();
        placements.push(AnimalPlacement {
            pen: AnimalPen::House {},
            animal: Animal::Sheep,
            count: 1,
        });
        let command = Command::ChooseBreeding {
            player: 0,
            offspring: goods(&[(Good::Sheep, 1)]),
            placements,
        };
        assert!(!choices.contains(&command));
        apply(&mut game, command);
    }

    #[test]
    fn farm_cell_mixed_species_recommendation_remains_compact() {
        let mut game = Game::new(7, 0).unwrap();
        game.state.card_table = CardTable::new([
            vec![CardId::Sheepdog, CardId::CowBell],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Clay, 1)]);
        for card in [CardId::Sheepdog, CardId::CowBell] {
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
        assign(&mut game, goods(&[(Good::Sheep, 6), (Good::Cattle, 4)]));
        let cause = game.operation("test-receipt", None).unwrap();
        game.open_housing(0, cause, 0, None);
        let observation = game.observe(0).unwrap();
        let housing = observation.housing.unwrap();
        assert!(housing.recommended.released.is_empty());
        assert!(observation.legal_actions.len() < 10);
        assert_eq!(
            observation
                .housing_domain
                .unwrap()
                .capacities
                .iter()
                .filter(|capacity| capacity.pen.is_farm_cell())
                .count(),
            13
        );
    }
}
