//! Pure housing proposals for caller-supplied species capacities.
//!
//! Ownership remains in the caller's inventory. A plan accounts for every
//! owned animal exactly once, either housed or explicitly released. Neither
//! validation nor recommendation moves goods or emits rule events.
#[cfg(test)]
use crate::farm::Farm;
use crate::farm::{Animal, AnimalCapacity, AnimalPen, AnimalPlacement, AnimalSharing, CellId};
use crate::{Good, Inventory};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

const ANIMALS: [Animal; 3] = [Animal::Sheep, Animal::Boar, Animal::Cattle];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HousingPlan {
    pub placements: Vec<AnimalPlacement>,
    /// Only sheep/boar/cattle are allowed. Zero quantities are accepted and
    /// removed from the validated result; omitted species mean zero releases.
    pub released: Inventory,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HousingResult {
    pub placements: Vec<AnimalPlacement>,
    pub housed: Inventory,
    pub released: Inventory,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", content = "detail", rename_all = "snake_case")]
pub enum HousingError {
    InvalidLayout(String),
    Unsupported(String),
    InvalidReleaseGood(Good),
    AnimalConservation {
        animal: Animal,
        owned: u32,
        housed: u32,
        released: u32,
    },
}
impl fmt::Display for HousingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLayout(reason) => write!(f, "invalid animal housing: {reason}"),
            Self::Unsupported(reason) => write!(f, "unsupported animal housing: {reason}"),
            Self::InvalidReleaseGood(good) => write!(f, "housing cannot release {good:?}"),
            Self::AnimalConservation {
                animal,
                owned,
                housed,
                released,
            } => write!(
                f,
                "{animal:?}: {housed} housed + {released} released must equal {owned} owned"
            ),
        }
    }
}
impl std::error::Error for HousingError {}

/// Validate each pen's species and shared capacity against the current quote.
pub fn validate_animal_layout(
    capacities: &[AnimalCapacity],
    placements: &[AnimalPlacement],
) -> Result<Inventory, HousingError> {
    if shared_farm_cell(placements).is_some() {
        return Err(HousingError::InvalidLayout(
            "one farm cell cannot serve two livestock pens".into(),
        ));
    }
    let mut occupied = BTreeMap::new();
    let mut total = Inventory::new();
    for placement in placements {
        let capacity = capacities
            .iter()
            .find(|p| p.pen == placement.pen)
            .ok_or_else(|| HousingError::InvalidLayout("animal pen does not exist".into()))?;
        let counts = occupied.entry(placement.pen).or_insert([0; 3]);
        let species = ANIMALS
            .iter()
            .position(|&animal| animal == placement.animal)
            .unwrap();
        if placement.count == 0 || counts[species] > 0 {
            return Err(HousingError::InvalidLayout(
                "each pen/species needs one positive placement".into(),
            ));
        }
        counts[species] = placement.count;
        if !capacity.fits(*counts) {
            return Err(HousingError::InvalidLayout(
                "animals must fit the pen's shared capacity and species rule".into(),
            ));
        }
        let n = total.entry(placement.animal.good()).or_insert(0_u32);
        *n = n
            .checked_add(placement.count)
            .ok_or_else(|| HousingError::InvalidLayout("animal quantity overflow".into()))?;
    }
    let exclusive_stables = occupied
        .iter()
        .filter(|(pen, counts)| {
            capacities
                .iter()
                .find(|capacity| capacity.pen == **pen)
                .is_some_and(|capacity| capacity.uses_exclusive_capacity(**counts))
        })
        .count();
    if exclusive_stables > 1 {
        return Err(HousingError::InvalidLayout(
            "only one unfenced stable may use the exclusive capacity".into(),
        ));
    }
    let mut cowboy_cell = None;
    for pen in occupied.keys() {
        if let AnimalPen::CowboyCell { cell } = pen
            && (cowboy_cell.replace(*cell).is_some()
                || occupied.contains_key(&AnimalPen::FarmCell { cell: *cell }))
        {
            return Err(HousingError::InvalidLayout(
                "Cowboy requires one separately occupied unused cell".into(),
            ));
        }
    }
    let sheep_sites = capacities
        .iter()
        .filter(|capacity| {
            capacity.designated_sheep_cell().is_some()
                && occupied
                    .get(&capacity.pen)
                    .is_some_and(|counts| counts[0] > 0)
        })
        .count();
    if sheep_sites > 1 && !((sheep_sites == 2) && has_second_sheep_cell(capacities)) {
        return Err(HousingError::InvalidLayout(
            "sheep occupy more designated unused cells than the family can use".into(),
        ));
    }
    if !shared_species_capacities_fit(capacities, placements) {
        return Err(HousingError::InvalidLayout(
            "animals exceed their source's shared species capacity".into(),
        ));
    }
    Ok(total)
}

fn shared_farm_cell(placements: &[AnimalPlacement]) -> Option<(AnimalPen, AnimalPen)> {
    placements.iter().find_map(|placement| {
        let AnimalPen::NonbreedingFarmCell { cell } = placement.pen else { return None };
        placements.iter().find(|other| matches!(other.pen, AnimalPen::FarmCell { cell: other_cell } | AnimalPen::CowboyCell { cell: other_cell } if other_cell == cell)).map(|other| (placement.pen, other.pen))
    })
}
fn shared_species_capacities_fit(
    capacities: &[AnimalCapacity],
    placements: &[AnimalPlacement],
) -> bool {
    let mut groups = BTreeMap::new();
    for capacity in capacities {
        if let Some(crate::farm::SharedAnimalCapacity {
            source,
            animal,
            maximum,
        }) = capacity.shared_species_capacity()
        {
            groups.entry((source, animal)).or_insert((maximum, 0_u64));
        }
    }
    for placement in placements {
        if let Some(crate::farm::SharedAnimalCapacity { source, animal, .. }) = capacities
            .iter()
            .find(|capacity| capacity.pen == placement.pen)
            .and_then(AnimalCapacity::shared_species_capacity)
            && placement.animal == animal
        {
            groups
                .get_mut(&(source, animal))
                .expect("quoted capacity group")
                .1 += u64::from(placement.count);
        }
    }
    groups
        .values()
        .all(|&(maximum, used)| used <= u64::from(maximum))
}

/// Validate capacities, species separation, and exact ownership conservation.
/// Non-animal goods in the owner's inventory are irrelevant to housing.
pub fn validate_housing(
    capacities: &[AnimalCapacity],
    owned: &Inventory,
    plan: &HousingPlan,
) -> Result<HousingResult, HousingError> {
    for good in plan.released.keys() {
        if !matches!(good, Good::Sheep | Good::Boar | Good::Cattle) {
            return Err(HousingError::InvalidReleaseGood(*good));
        }
    }
    let housed = validate_animal_layout(capacities, &plan.placements)?;
    for animal in ANIMALS {
        let good = animal.good();
        let owned = amount(owned, good);
        let housed = amount(&housed, good);
        let released = amount(&plan.released, good);
        if u64::from(housed) + u64::from(released) != u64::from(owned) {
            return Err(HousingError::AnimalConservation {
                animal,
                owned,
                housed,
                released,
            });
        }
    }
    Ok(HousingResult {
        placements: plan.placements.clone(),
        housed,
        released: plan
            .released
            .iter()
            .filter(|(_, count)| **count > 0)
            .map(|(&good, &count)| (good, count))
            .collect(),
    })
}

/// Enumerates every complete housing decision in canonical pen order.
///
/// Each pen is empty or contains positive counts allowed by its sharing rule.
/// Animals not assigned to a pen are released, so every returned plan accounts
/// for the complete owned inventory. Counts are bounded by the supplied pen
/// capacities and ownership. This eager enumeration uses space proportional
/// to its output; an unlimited pen can produce a plan for every owned count.
/// Use `recommend_housing` to find one maximum-headcount layout without
/// enumerating those counts.
pub fn legal_housing_plans(capacities: &[AnimalCapacity], owned: &Inventory) -> Vec<HousingPlan> {
    let mut pens = capacities.to_vec();
    pens.sort_by_key(|capacity| capacity.pen);
    let remaining = ANIMALS.map(|animal| amount(owned, animal.good()));
    let mut plans = Vec::new();
    enumerate_housing(
        &pens,
        0,
        remaining,
        false,
        has_single_cell_designations(&pens),
        &mut Vec::new(),
        &mut plans,
    );
    debug_assert!(
        plans
            .iter()
            .all(|plan| validate_housing(capacities, owned, plan).is_ok())
    );
    plans
}

fn enumerate_housing(
    pens: &[AnimalCapacity],
    index: usize,
    remaining: [u32; 3],
    exclusive_used: bool,
    designated_cells: bool,
    placements: &mut Vec<AnimalPlacement>,
    plans: &mut Vec<HousingPlan>,
) {
    if index == pens.len() {
        let released = ANIMALS
            .into_iter()
            .zip(remaining)
            .filter_map(|(animal, count)| (count > 0).then_some((animal.good(), count)))
            .collect();
        plans.push(HousingPlan {
            placements: placements.clone(),
            released,
        });
        return;
    }

    for counts in pen_assignments(&pens[index], remaining) {
        let consumes = pens[index].uses_exclusive_capacity(counts);
        if exclusive_used && consumes {
            continue;
        }
        let length = placements.len();
        let next = place_assignment(&pens[index], counts, remaining, placements);
        let separated = !matches!(pens[index].pen, AnimalPen::NonbreedingFarmCell { .. })
            || shared_farm_cell(placements).is_none();
        let allowed = separated
            && (counts == [0; 3]
                || if designated_cells {
                    validate_animal_layout(pens, placements).is_ok()
                } else {
                    shared_species_capacities_fit(pens, placements)
                });
        if !allowed {
            placements.truncate(length);
            continue;
        }
        enumerate_housing(
            pens,
            index + 1,
            next,
            exclusive_used || consumes,
            designated_cells,
            placements,
            plans,
        );
        placements.truncate(length);
    }
}

fn pen_assignments(pen: &AnimalCapacity, remaining: [u32; 3]) -> Vec<[u32; 3]> {
    let limits = std::array::from_fn::<_, 3, _>(|i| remaining[i].min(pen.capacities[i]));
    let mut assignments = vec![[0; 3]];
    match pen.sharing {
        AnimalSharing::SingleSpecies => {
            for species in 0..3 {
                for count in 1..=limits[species] {
                    let mut counts = [0; 3];
                    counts[species] = count;
                    assignments.push(counts);
                }
            }
        }
        AnimalSharing::Mixed { .. } => {
            for sheep in 0..=limits[0] {
                for boar in 0..=limits[1] {
                    for cattle in 0..=limits[2] {
                        let counts = [sheep, boar, cattle];
                        if counts != [0; 3] && pen.fits(counts) {
                            assignments.push(counts);
                        }
                    }
                }
            }
        }
    }
    assignments
}
fn single_species_assignments(
    pen: &AnimalCapacity,
    remaining: [u32; 3],
    ceilings: [u32; 3],
) -> Vec<[u32; 3]> {
    (0..3)
        .filter_map(|species| {
            let count = remaining[species]
                .min(pen.capacities[species])
                .min(ceilings[species]);
            let mut counts = [0; 3];
            counts[species] = count;
            (count > 0).then_some(counts)
        })
        .collect()
}
fn place_assignment(
    pen: &AnimalCapacity,
    counts: [u32; 3],
    mut remaining: [u32; 3],
    placements: &mut Vec<AnimalPlacement>,
) -> [u32; 3] {
    for (species, animal) in ANIMALS.into_iter().enumerate() {
        let count = counts[species];
        if count > 0 {
            placements.push(AnimalPlacement {
                pen: pen.pen,
                animal,
                count,
            });
        }
        remaining[species] -= count;
    }
    remaining
}

/// Recommend a layout retaining the maximum total number of animals. This is
/// a policy proposal, not a rule that chooses releases on a player's behalf.
///
/// Pens are considered by descending capacity, breaking ties by AnimalPen's
/// stable order (house, unfenced stable by cell, pasture by anchor, card). Equally
/// good assignments prefer sheep, then boar, then cattle in that pen order.
/// This optimizes headcount, not endgame points or breeding prospects.
///
/// The search assigns species patterns to pens, never individual animals. Mixed
/// pens use a flow graph with explicit lexicographic tie breaking. Counts are
/// bounded by the supplied capacity and per-species ownership; total headcount
/// uses u64 because each of the three species can own u32::MAX animals.
pub fn recommend_housing(
    capacities: &[AnimalCapacity],
    owned: &Inventory,
) -> Result<HousingPlan, HousingError> {
    recommend_housing_internal(capacities, owned, None)
}

#[derive(Clone, Copy)]
struct ReceiptConstraint<'a> {
    animal: Animal,
    existing: u32,
    received: u32,
    destinations: &'a [CellId],
    each: u32,
}

/// Maximize retained livestock while honoring a receipt's pasture placement rule.
pub(crate) fn recommend_housing_with_receipt(
    capacities: &[AnimalCapacity],
    owned: &Inventory,
    animal: Animal,
    existing: u32,
    received: u32,
    destinations: &[CellId],
    each: u32,
) -> Result<HousingPlan, HousingError> {
    let mut unique = std::collections::BTreeSet::new();
    if destinations.iter().any(|cell| !unique.insert(*cell)) {
        return Err(HousingError::Unsupported(
            "duplicate receipt destination".into(),
        ));
    }
    if capacities.iter().any(|pen| {
        matches!(pen.pen, AnimalPen::Pasture { anchor } if destinations.contains(&anchor))
            && pen
                .shared_species_capacity()
                .is_some_and(|limit| limit.animal == animal)
    }) {
        return Err(HousingError::Unsupported(
            "receipt destination intersects a shared species capacity".into(),
        ));
    }
    recommend_housing_internal(
        capacities,
        owned,
        Some(ReceiptConstraint {
            animal,
            existing,
            received,
            destinations,
            each,
        }),
    )
}

fn cowboy_cells(capacities: &[AnimalCapacity]) -> impl Iterator<Item = CellId> + '_ {
    capacities.iter().filter_map(|capacity| match capacity.pen {
        AnimalPen::CowboyCell { cell } => Some(cell),
        _ => None,
    })
}

fn has_second_sheep_cell(capacities: &[AnimalCapacity]) -> bool {
    capacities.iter().any(|capacity| {
        matches!(
            capacity.constraint,
            Some(
                crate::farm::AnimalCapacityConstraint::DesignatedSheepCells {
                    second_cell: true,
                    ..
                }
            )
        )
    })
}

pub(crate) fn has_single_cell_designations(capacities: &[AnimalCapacity]) -> bool {
    cowboy_cells(capacities).next().is_some()
        || capacities
            .iter()
            .any(|capacity| capacity.designated_sheep_cell().is_some())
}

fn project_designated_cells(
    capacities: &[AnimalCapacity],
    cowboy: Option<CellId>,
    sheep_cells: &[CellId],
) -> Vec<AnimalCapacity> {
    capacities
        .iter()
        .filter_map(|capacity| {
            match capacity.pen {
                AnimalPen::CowboyCell { cell } if cowboy != Some(cell) => return None,
                AnimalPen::FarmCell { cell } if cowboy == Some(cell) => return None,
                _ => {}
            }
            let mut projected = capacity.clone();
            if let Some(cell) = capacity.designated_sheep_cell()
                && !sheep_cells.contains(&cell)
            {
                projected.capacities[0] = 0;
            }
            Some(projected)
        })
        .collect()
}

pub(crate) fn project_single_cell_designations(
    capacities: &[AnimalCapacity],
) -> impl Iterator<Item = Vec<AnimalCapacity>> + '_ {
    let sheep_cells: Vec<_> = capacities
        .iter()
        .filter_map(AnimalCapacity::designated_sheep_cell)
        .collect();
    let maximum = 1 + usize::from(has_second_sheep_cell(capacities));
    std::iter::once(None)
        .chain(cowboy_cells(capacities).map(Some))
        .flat_map(move |cowboy| {
            let available: Vec<_> = sheep_cells
                .iter()
                .copied()
                .filter(|&cell| cowboy != Some(cell))
                .collect();
            // A designated cell can stay empty; every smaller assignment fits a maximal choice.
            let choices = if available.len() <= maximum {
                vec![available]
            } else if maximum == 1 {
                available.iter().map(|&cell| vec![cell]).collect()
            } else {
                available
                    .iter()
                    .enumerate()
                    .flat_map(|(i, &first)| {
                        available[i + 1..]
                            .iter()
                            .map(move |&second| vec![first, second])
                    })
                    .collect()
            };
            choices
                .into_iter()
                .map(move |sheep| project_designated_cells(capacities, cowboy, &sheep))
        })
}

fn recommend_housing_internal(
    capacities: &[AnimalCapacity],
    owned: &Inventory,
    receipt: Option<ReceiptConstraint<'_>>,
) -> Result<HousingPlan, HousingError> {
    if !has_single_cell_designations(capacities) {
        return recommend_projected_housing(capacities, owned, receipt);
    }
    let mut best = None;
    for projected in project_single_cell_designations(capacities) {
        let plan = recommend_projected_housing(&projected, owned, receipt)?;
        let released = plan.released.values().copied().map(u64::from).sum::<u64>();
        if released == 0 {
            return Ok(plan);
        }
        if best.as_ref().is_none_or(|(fewest, _)| released < *fewest) {
            best = Some((released, plan));
        }
    }
    Ok(best.expect("includes selection without optional cells").1)
}

fn recommend_projected_housing(
    capacities: &[AnimalCapacity],
    owned: &Inventory,
    receipt: Option<ReceiptConstraint<'_>>,
) -> Result<HousingPlan, HousingError> {
    let mut pens = capacities.to_vec();
    pens.sort_by(|left, right| {
        right
            .maximum()
            .cmp(&left.maximum())
            .then_with(|| left.pen.cmp(&right.pen))
    });
    let owned_counts = ANIMALS.map(|animal| amount(owned, animal.good()));
    let search_counts = std::array::from_fn(|species| {
        let mut groups = BTreeMap::new();
        let mut ordinary = 0_u64;
        for pen in &pens {
            if let Some(crate::farm::SharedAnimalCapacity {
                source,
                animal,
                maximum,
            }) = pen.shared_species_capacity()
                && animal == ANIMALS[species]
            {
                groups.entry(source).or_insert(u64::from(maximum));
            } else {
                ordinary += u64::from(pen.capacities[species]);
            }
        }
        u64::from(owned_counts[species]).min(ordinary + groups.values().sum::<u64>()) as u32
    });
    let mut best_total = 0u64;
    let mut best_counts = vec![[0; 3]; pens.len()];
    // Sort once by the original quote. Project only count ceilings: changing
    // a mixed pen's logical capacity would also change its species bonus.
    let designations =
        std::iter::once(None).chain(pens.iter().enumerate().filter_map(|(i, pen)| {
            matches!(
                pen.constraint,
                Some(crate::farm::AnimalCapacityConstraint::OneUnfencedStable { .. })
            )
            .then_some(Some(i))
        }));
    for selected in designations {
        let ceilings: Vec<[u32; 3]> = pens
            .iter()
            .enumerate()
            .map(|(i, pen)| match pen.constraint {
                Some(crate::farm::AnimalCapacityConstraint::OneUnfencedStable {
                    ordinary_capacities,
                }) if selected != Some(i) => std::array::from_fn(|species| {
                    pen.capacities[species].min(ordinary_capacities[species])
                }),
                _ => pen.capacities,
            })
            .collect();
        let counts = if receipt.is_some()
            || pens.iter().any(|pen| {
                matches!(pen.sharing, AnimalSharing::Mixed { .. })
                    || pen.shared_species_capacity().is_some()
            }) {
            MixedHousingSearch::new(&pens, search_counts, &ceilings, receipt).solve()
        } else {
            single_species_recommendation(&pens, search_counts, &ceilings)
        };
        let total = counts.iter().flatten().map(|&count| u64::from(count)).sum();
        if total > best_total || (total == best_total && counts > best_counts) {
            best_total = total;
            best_counts = counts;
        }
    }
    let mut placements = Vec::new();
    let mut remaining = owned_counts;
    for (pen, counts) in pens.iter().zip(best_counts) {
        remaining = place_assignment(pen, counts, remaining, &mut placements);
    }
    let released = ANIMALS
        .into_iter()
        .zip(remaining)
        .filter_map(|(animal, count)| (count > 0).then_some((animal.good(), count)))
        .collect();
    let plan = HousingPlan {
        placements,
        released,
    };
    if let Some((nonbreeding, ordinary)) = shared_farm_cell(&plan.placements) {
        // The unconstrained plan bounds both choices for this shared space.
        let released =
            |plan: &HousingPlan| plan.released.values().copied().map(u64::from).sum::<u64>();
        let quote = |removed| {
            let choices: Vec<_> = capacities
                .iter()
                .filter(|capacity| capacity.pen != removed)
                .cloned()
                .collect();
            recommend_projected_housing(&choices, owned, receipt)
        };
        let ordinary_plan = quote(nonbreeding)?;
        if released(&ordinary_plan) == released(&plan) {
            return Ok(ordinary_plan);
        }
        let nonbreeding_plan = quote(ordinary)?;
        return Ok(if released(&ordinary_plan) <= released(&nonbreeding_plan) {
            ordinary_plan
        } else {
            nonbreeding_plan
        });
    }
    validate_housing(capacities, owned, &plan)?;
    Ok(plan)
}

fn single_species_recommendation(
    pens: &[AnimalCapacity],
    mut remaining: [u32; 3],
    ceilings: &[[u32; 3]],
) -> Vec<[u32; 3]> {
    let inventory_total = remaining.iter().map(|&n| u64::from(n)).sum::<u64>();
    let mut suffix_capacity = vec![0u64; pens.len() + 1];
    for index in (0..pens.len()).rev() {
        suffix_capacity[index] =
            (suffix_capacity[index + 1] + pens[index].maximum()).min(inventory_total);
    }
    let mut search = HousingSearch {
        pens,
        ceilings,
        suffix_capacity: &suffix_capacity,
        scores: BTreeMap::new(),
    };
    let mut result = vec![[0; 3]; pens.len()];
    for (index, pen) in pens.iter().enumerate() {
        let best = search.best(index, remaining);
        if best == 0 {
            break;
        }
        for counts in single_species_assignments(pen, remaining, ceilings[index]) {
            let next = std::array::from_fn(|i| remaining[i] - counts[i]);
            if counts.iter().map(|&n| u64::from(n)).sum::<u64>() + search.best(index + 1, next)
                == best
            {
                result[index] = counts;
                remaining = next;
                break;
            }
        }
    }
    result
}

struct HousingSearch<'a> {
    pens: &'a [AnimalCapacity],
    ceilings: &'a [[u32; 3]],
    suffix_capacity: &'a [u64],
    scores: BTreeMap<(usize, [u32; 3]), u64>,
}
impl HousingSearch<'_> {
    fn best(&mut self, index: usize, remaining: [u32; 3]) -> u64 {
        if index == self.pens.len() {
            return 0;
        }
        let upper_bound = remaining
            .iter()
            .map(|&n| u64::from(n))
            .sum::<u64>()
            .min(self.suffix_capacity[index]);
        if upper_bound == 0 {
            return 0;
        }
        if let Some(score) = self.scores.get(&(index, remaining)) {
            return *score;
        }
        // A supplied pen may have no capacity for any remaining species.
        // Skipping it must retain the optimum available in later pens.
        let mut best = self.best(index + 1, remaining);
        for counts in single_species_assignments(&self.pens[index], remaining, self.ceilings[index])
        {
            let next = std::array::from_fn(|i| remaining[i] - counts[i]);
            best = best.max(
                counts.iter().map(|&n| u64::from(n)).sum::<u64>() + self.best(index + 1, next),
            );
            if best == upper_bound {
                break;
            }
        }
        self.scores.insert((index, remaining), best);
        best
    }
}
// Mixed pens have only eight species-presence patterns. For a fixed pattern,
// one shared slot per present species is reserved; the remaining dedicated and
// shared slots form an integral flow problem whose size does not depend on counts.
struct MixedHousingSearch<'a> {
    pens: &'a [AnimalCapacity],
    ceilings: &'a [[u32; 3]],
    owned: [u32; 3],
    total: u64,
    suffix: Vec<u64>,
    best_total: u64,
    best_counts: Vec<[u32; 3]>,
    receipt: Option<ReceiptConstraint<'a>>,
}
impl<'a> MixedHousingSearch<'a> {
    fn new(
        pens: &'a [AnimalCapacity],
        owned: [u32; 3],
        ceilings: &'a [[u32; 3]],
        receipt: Option<ReceiptConstraint<'a>>,
    ) -> Self {
        let total = owned.iter().map(|&n| u64::from(n)).sum();
        let mut suffix = vec![0; pens.len() + 1];
        for i in (0..pens.len()).rev() {
            // This is an ownership bound, not a truncated logical capacity.
            suffix[i] = (suffix[i + 1] + pens[i].maximum()).min(total);
        }
        Self {
            pens,
            ceilings,
            owned,
            total,
            suffix,
            best_total: 0,
            best_counts: vec![[0; 3]; pens.len()],
            receipt,
        }
    }
    fn solve(mut self) -> Vec<[u32; 3]> {
        self.choose_masks(&mut Vec::new(), [0; 3], 0);
        self.best_counts
    }
    fn choose_masks(&mut self, masks: &mut Vec<u8>, reserved: [u32; 3], capacity: u64) {
        let index = masks.len();
        let bound = (capacity + self.suffix[index]).min(self.total);
        if bound < self.best_total {
            return;
        }
        if bound == self.best_total {
            // An independently attainable per-coordinate upper bound may rule
            // out this entire prefix when its lexicographic best cannot improve.
            for (i, &mask) in masks.iter().enumerate() {
                let upper = std::array::from_fn::<_, 3, _>(|species| {
                    if mask & (1 << species) != 0 {
                        self.ceilings[i][species].min(self.owned[species])
                    } else {
                        0
                    }
                });
                match upper.cmp(&self.best_counts[i]) {
                    std::cmp::Ordering::Less => return,
                    std::cmp::Ordering::Greater => break,
                    std::cmp::Ordering::Equal => {}
                }
            }
        }
        if index == self.pens.len() {
            self.solve_masks(masks, reserved);
            return;
        }
        let pen = &self.pens[index];
        let mut choices = Vec::new();
        for mask in 0u8..8 {
            let active = mask.count_ones();
            if !pen.permits_species_mask(mask) {
                continue;
            }
            let mut next = reserved;
            let mut possible = true;
            let mut potential = [0; 3];
            let mut bonus = 0u64;
            let mut shared_room = 0u64;
            for species in 0..3 {
                if mask & (1 << species) == 0 {
                    continue;
                }
                let cap =
                    self.ceilings[index][species].min(pen.species_capacity_in_mask(mask, species));
                if cap == 0 || next[species] >= self.owned[species] {
                    possible = false;
                    break;
                }
                next[species] += 1;
                potential[species] = cap.min(self.owned[species]);
                if let AnimalSharing::Mixed { shared_capacity } = pen.sharing {
                    let extra = pen.capacities[species]
                        .saturating_sub(shared_capacity)
                        .min(cap - 1);
                    bonus += u64::from(extra);
                    shared_room += u64::from(cap - 1 - extra);
                }
            }
            if !possible {
                continue;
            }
            let maximum = match pen.sharing {
                AnimalSharing::SingleSpecies => u64::from(*potential.iter().max().unwrap()),
                AnimalSharing::Mixed { shared_capacity } => {
                    u64::from(active) + bonus + u64::from(shared_capacity - active).min(shared_room)
                }
            };
            choices.push((potential, mask, next, maximum));
        }
        choices.sort_by_key(|choice| std::cmp::Reverse(choice.0));
        for (_, mask, next, maximum) in choices {
            masks.push(mask);
            self.choose_masks(masks, next, (capacity + maximum).min(self.total));
            masks.pop();
        }
    }
    fn solve_masks(&mut self, masks: &[u8], reserved: [u32; 3]) {
        self.solve_masks_case(masks, reserved, false);
        if self.receipt.is_some() {
            self.solve_masks_case(masks, reserved, true);
        }
    }
    fn solve_masks_case(&mut self, masks: &[u8], reserved: [u32; 3], saturated: bool) {
        let mut flow = HousingFlow::new(5); // source, three species, sink
        let source = 0;
        let sink = 4;
        let mut groups = BTreeMap::new();
        for pen in self.pens {
            if let Some(crate::farm::SharedAnimalCapacity {
                source,
                animal,
                maximum,
            }) = pen.shared_species_capacity()
            {
                groups
                    .entry((source, animal))
                    .or_insert((maximum, 0_u32, 0_usize));
            }
        }
        for (i, pen) in self.pens.iter().enumerate() {
            if let Some(crate::farm::SharedAnimalCapacity { source, animal, .. }) =
                pen.shared_species_capacity()
            {
                let species = ANIMALS.iter().position(|&a| a == animal).unwrap();
                groups.get_mut(&(source, animal)).unwrap().1 +=
                    u32::from(masks[i] & (1 << species) != 0);
            }
        }
        for (maximum, used, node) in groups.values_mut() {
            if *used > *maximum {
                return;
            }
            *node = flow.node();
        }
        let receipt_species = self
            .receipt
            .map(|r| ANIMALS.iter().position(|&a| a == r.animal).unwrap());
        let mut qualified_reserved = vec![false; self.pens.len()];
        let mut qualified = 0_u32;
        if let (Some(receipt), Some(species)) = (self.receipt, receipt_species) {
            for (i, pen) in self.pens.iter().enumerate() {
                if masks[i] & (1 << species) != 0
                    && receipt.each > 0
                    && matches!(pen.pen, AnimalPen::Pasture { anchor } if receipt.destinations.contains(&anchor))
                    && qualified < receipt.received
                {
                    qualified_reserved[i] = true;
                    qualified += 1;
                }
            }
            if !saturated && reserved[species].saturating_sub(qualified) > receipt.existing {
                return;
            }
            if saturated
                && receipt.received.saturating_sub(qualified)
                    > self.owned[species] - reserved[species]
            {
                return;
            }
        }
        let mut species_edges = Vec::new();
        for (species, &used) in reserved.iter().enumerate() {
            let edge = (source, species + 1, u64::from(self.owned[species] - used));
            if !saturated || Some(species) == receipt_species {
                flow.add(edge.0, edge.1, edge.2);
            } else {
                species_edges.push(edge);
            }
        }
        let mut receipt_nodes = None;
        if let (Some(receipt), Some(species)) = (self.receipt, receipt_species) {
            let old = flow.node();
            let new = flow.node();
            let remaining_new = receipt.received.saturating_sub(qualified);
            let new_edge = flow.add(species + 1, new, u64::from(remaining_new));
            let reserved_old = reserved[species] - qualified;
            let old_capacity = if saturated {
                self.owned[species] - reserved[species]
            } else {
                receipt.existing.saturating_sub(reserved_old)
            };
            if !saturated {
                flow.add(species + 1, old, u64::from(old_capacity));
            }
            receipt_nodes = Some((old, new, new_edge, old_capacity, remaining_new));
        }
        for (&(_, animal), &(maximum, used, node)) in &groups {
            let species = ANIMALS.iter().position(|&a| a == animal).unwrap();
            let origin = if Some(species) == receipt_species {
                receipt_nodes.expect("receipt species has branches").0
            } else {
                species + 1
            };
            flow.add(origin, node, u64::from(maximum - used));
        }
        let mut edges = vec![[None; 3]; self.pens.len()];
        for (i, pen) in self.pens.iter().enumerate() {
            let shared = match pen.sharing {
                AnimalSharing::SingleSpecies => None,
                AnimalSharing::Mixed { shared_capacity }
                    if u64::from(shared_capacity)
                        >= pen.capacities.into_iter().map(u64::from).sum::<u64>() =>
                {
                    None
                }
                AnimalSharing::Mixed { shared_capacity } => {
                    let node = flow.node();
                    flow.add(
                        node,
                        sink,
                        u64::from(shared_capacity - masks[i].count_ones()),
                    );
                    Some((node, shared_capacity))
                }
            };
            for (species, edge_slot) in edges[i].iter_mut().enumerate() {
                if masks[i] & (1 << species) == 0 {
                    continue;
                }
                let node = flow.node();
                let capacity = self.ceilings[i][species]
                    .min(pen.species_capacity_in_mask(masks[i], species))
                    - 1;
                let group = pen
                    .shared_species_capacity()
                    .filter(|limit| ANIMALS[species] == limit.animal)
                    .map(|limit| groups[&(limit.source, limit.animal)].2);
                *edge_slot = if let Some(group) = group {
                    Some(flow.add(group, node, u64::from(capacity)))
                } else if let (Some(receipt), Some((old, new, _, _, _))) =
                    (self.receipt, receipt_nodes)
                    && Some(species) == receipt_species
                {
                    let entry = flow.node();
                    flow.add(old, entry, u64::from(capacity));
                    if matches!(pen.pen, AnimalPen::Pasture { anchor } if receipt.destinations.contains(&anchor))
                    {
                        let qualifying = receipt
                            .each
                            .saturating_sub(u32::from(qualified_reserved[i]));
                        flow.add(new, entry, u64::from(capacity.min(qualifying)));
                    }
                    Some(flow.add(entry, node, u64::from(capacity)))
                } else {
                    Some(flow.add(species + 1, node, u64::from(capacity)))
                };
                if let Some((shared_node, shared_capacity)) = shared {
                    let bonus = pen.capacities[species]
                        .saturating_sub(shared_capacity)
                        .min(capacity);
                    flow.add(node, sink, u64::from(bonus));
                    flow.add(node, shared_node, u64::from(capacity - bonus));
                } else {
                    flow.add(node, sink, u64::from(capacity));
                }
            }
        }
        let base = reserved.into_iter().map(u64::from).sum::<u64>();
        let mut initial = 0;
        if saturated && let Some((old, _, edge, old_capacity, required)) = receipt_nodes {
            initial = flow.augment(source, sink, u64::from(required));
            if initial != u64::from(required) {
                return;
            }
            flow.maximize_and_lock(edge);
            flow.add(receipt_species.unwrap() + 1, old, u64::from(old_capacity));
            for (from, to, capacity) in species_edges {
                flow.add(from, to, capacity);
            }
        }
        let total = base + initial + flow.augment(source, sink, self.total - base - initial);
        if total < self.best_total {
            return;
        }
        let mut counts = vec![[0; 3]; self.pens.len()];
        for (i, edge_row) in edges.iter().enumerate() {
            for (species, &edge) in edge_row.iter().enumerate() {
                if let Some(edge) = edge {
                    flow.maximize_and_lock(edge);
                    counts[i][species] = u32::try_from(flow.used(edge) + 1)
                        .expect("flow is bounded by the u32 species capacity");
                }
            }
        }
        if total > self.best_total || counts > self.best_counts {
            self.best_total = total;
            self.best_counts = counts;
        }
    }
}
#[derive(Clone, Copy)]
struct HousingFlowEdge {
    to: usize,
    reverse: usize,
    remaining: u64,
    locked: bool,
}
struct HousingFlow {
    edges: Vec<Vec<HousingFlowEdge>>,
}
impl HousingFlow {
    fn new(nodes: usize) -> Self {
        Self {
            edges: vec![Vec::new(); nodes],
        }
    }
    fn node(&mut self) -> usize {
        let node = self.edges.len();
        self.edges.push(Vec::new());
        node
    }
    fn add(&mut self, from: usize, to: usize, capacity: u64) -> (usize, usize) {
        let index = self.edges[from].len();
        let reverse = self.edges[to].len();
        self.edges[from].push(HousingFlowEdge {
            to,
            reverse,
            remaining: capacity,
            locked: false,
        });
        self.edges[to].push(HousingFlowEdge {
            to: from,
            reverse: index,
            remaining: 0,
            locked: false,
        });
        (from, index)
    }
    fn used(&self, (from, index): (usize, usize)) -> u64 {
        let edge = self.edges[from][index];
        self.edges[edge.to][edge.reverse].remaining
    }
    fn augment(&mut self, from: usize, to: usize, limit: u64) -> u64 {
        let mut total = 0;
        while total < limit {
            let mut previous = vec![None; self.edges.len()];
            previous[from] = Some((from, usize::MAX));
            let mut queue = std::collections::VecDeque::from([from]);
            while let Some(node) = queue.pop_front() {
                if node == to {
                    break;
                }
                for (i, edge) in self.edges[node].iter().enumerate() {
                    if edge.remaining > 0 && !edge.locked && previous[edge.to].is_none() {
                        previous[edge.to] = Some((node, i));
                        queue.push_back(edge.to);
                    }
                }
            }
            if previous[to].is_none() {
                break;
            }
            let mut node = to;
            let mut amount = limit - total;
            while node != from {
                let (parent, index) = previous[node].unwrap();
                amount = amount.min(self.edges[parent][index].remaining);
                node = parent;
            }
            node = to;
            while node != from {
                let (parent, index) = previous[node].unwrap();
                let reverse = self.edges[parent][index].reverse;
                self.edges[parent][index].remaining -= amount;
                self.edges[node][reverse].remaining += amount;
                node = parent;
            }
            total += amount;
        }
        total
    }
    fn maximize_and_lock(&mut self, (from, index): (usize, usize)) {
        let edge = self.edges[from][index];
        // Every return path closes a residual cycle through the target edge.
        // Such cycles preserve total retained headcount. Locking earlier edges
        // makes each successive maximum an explicit lexicographic objective.
        self.edges[from][index].locked = true;
        self.edges[edge.to][edge.reverse].locked = true;
        let extra = self.augment(edge.to, from, edge.remaining);
        self.edges[from][index].remaining -= extra;
        self.edges[edge.to][edge.reverse].remaining += extra;
    }
}

fn amount(inventory: &Inventory, good: Good) -> u32 {
    inventory.get(&good).copied().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::farm::{AnimalPen, CellId, EdgeId, FarmPlan};
    use std::collections::BTreeSet;
    #[test]
    fn receipt_recommendation_rejects_duplicate_and_intersecting_destinations() {
        use crate::farm::AnimalCapacityConstraint;
        let anchor = c(2, 0);
        let pens = [AnimalCapacity {
            pen: AnimalPen::Pasture { anchor },
            capacities: [2, 1, 0],
            sharing: AnimalSharing::Mixed { shared_capacity: 2 },
            constraint: Some(AnimalCapacityConstraint::SharedSpeciesCapacity {
                source: crate::cards::CardId::CowBell,
                animal: Animal::Sheep,
                maximum: 1,
            }),
        }];
        let owned = crate::goods(&[(Good::Sheep, 2)]);
        assert!(matches!(
            recommend_housing_with_receipt(
                &pens,
                &owned,
                Animal::Sheep,
                0,
                2,
                &[anchor, anchor],
                1
            ),
            Err(HousingError::Unsupported(_))
        ));
        assert!(matches!(
            recommend_housing_with_receipt(&pens, &owned, Animal::Sheep, 0, 2, &[anchor], 1),
            Err(HousingError::Unsupported(_))
        ));
        assert!(
            recommend_housing_with_receipt(&pens, &owned, Animal::Boar, 0, 1, &[anchor], 1).is_ok()
        );
    }

    #[test]
    fn shared_species_limit_applies_inside_a_constrained_mixed_pen() {
        use crate::farm::AnimalCapacityConstraint;
        let pens = [AnimalCapacity {
            pen: AnimalPen::FarmCell { cell: c(4, 0) },
            capacities: [2, 1, 0],
            sharing: AnimalSharing::Mixed { shared_capacity: 2 },
            constraint: Some(AnimalCapacityConstraint::SharedSpeciesCapacity {
                source: crate::cards::CardId::CowBell,
                animal: Animal::Sheep,
                maximum: 1,
            }),
        }];
        let owned = crate::goods(&[(Good::Sheep, 2)]);
        let ordinary = recommend_housing(&pens, &owned).unwrap();
        assert_eq!(ordinary.released, crate::goods(&[(Good::Sheep, 1)]));
        let plan = recommend_housing_with_receipt(&pens, &owned, Animal::Sheep, 2, 0, &[], 0)
            .expect("the valid maximum retains one sheep");
        assert_eq!(plan.released, crate::goods(&[(Good::Sheep, 1)]));
    }

    #[test]
    fn receipt_recommendation_matches_exhaustive_retention_for_small_habitats() {
        use crate::farm::AnimalCapacityConstraint;
        let destinations = [c(2, 0), c(3, 0)];
        let pens = [
            AnimalCapacity {
                pen: AnimalPen::Pasture {
                    anchor: destinations[0],
                },
                capacities: [2, 2, 2],
                sharing: AnimalSharing::Mixed { shared_capacity: 2 },
                constraint: None,
            },
            AnimalCapacity {
                pen: AnimalPen::Pasture {
                    anchor: destinations[1],
                },
                capacities: [2, 1, 1],
                sharing: AnimalSharing::SingleSpecies,
                constraint: None,
            },
            AnimalCapacity {
                pen: AnimalPen::FarmCell { cell: c(4, 0) },
                capacities: [1, 0, 1],
                sharing: AnimalSharing::Mixed { shared_capacity: 2 },
                constraint: Some(AnimalCapacityConstraint::SharedSpeciesCapacity {
                    source: crate::cards::CardId::CowBell,
                    animal: Animal::Cattle,
                    maximum: 1,
                }),
            },
            AnimalCapacity {
                pen: AnimalPen::UnfencedStable { cell: c(4, 1) },
                capacities: [2, 2, 2],
                sharing: AnimalSharing::SingleSpecies,
                constraint: Some(AnimalCapacityConstraint::OneUnfencedStable {
                    ordinary_capacities: [1; 3],
                }),
            },
        ];
        for sheep in 0..=3 {
            for boar in 0..=2 {
                for cattle in 0..=2 {
                    let owned = crate::goods(&[
                        (Good::Sheep, sheep),
                        (Good::Boar, boar),
                        (Good::Cattle, cattle),
                    ]);
                    let plans = legal_housing_plans(&pens, &owned);
                    for animal in ANIMALS {
                        for existing in 0..=2 {
                            for received in 0..=2 {
                                for each in 0..=2 {
                                    let eligible = |plan: &HousingPlan| {
                                        let retained = amount(&owned, animal.good())
                                            - amount(&plan.released, animal.good());
                                        let placed: u32 = destinations
                                            .iter()
                                            .map(|anchor| {
                                                plan.placements
                                                    .iter()
                                                    .filter(|p| {
                                                        p.pen
                                                            == (AnimalPen::Pasture {
                                                                anchor: *anchor,
                                                            })
                                                            && p.animal == animal
                                                    })
                                                    .map(|p| p.count)
                                                    .sum::<u32>()
                                                    .min(each)
                                            })
                                            .sum();
                                        placed >= retained.saturating_sub(existing).min(received)
                                    };
                                    let expected = plans
                                        .iter()
                                        .filter(|plan| eligible(plan))
                                        .map(|plan| {
                                            plan.placements
                                                .iter()
                                                .map(|p| u64::from(p.count))
                                                .sum::<u64>()
                                        })
                                        .max()
                                        .unwrap();
                                    let actual = recommend_housing_with_receipt(
                                        &pens,
                                        &owned,
                                        animal,
                                        existing,
                                        received,
                                        &destinations,
                                        each,
                                    )
                                    .unwrap();
                                    assert!(
                                        eligible(&actual),
                                        "animal={animal:?} existing={existing} received={received} each={each} owned={owned:?} actual={actual:?}"
                                    );
                                    assert_eq!(
                                        actual
                                            .placements
                                            .iter()
                                            .map(|p| u64::from(p.count))
                                            .sum::<u64>(),
                                        expected,
                                        "animal={animal:?} existing={existing} received={received} each={each} owned={owned:?}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn c(x: u8, y: u8) -> CellId {
        CellId::new(x, y).unwrap()
    }
    fn boundary(cells: &[CellId]) -> BTreeSet<EdgeId> {
        let mut edges = BTreeSet::new();
        for cell in cells {
            for edge in cell.edges() {
                if !edges.insert(edge) {
                    edges.remove(&edge);
                }
            }
        }
        edges
    }
    fn two_pastures() -> Farm {
        let edges = boundary(&[c(2, 2), c(3, 2)])
            .union(&boundary(&[c(4, 2)]))
            .copied()
            .collect();
        Farm::new().plan(FarmPlan::Fence { edges }).unwrap().0
    }
    #[test]
    fn mixed_recommendation_covers_full_u32_species_quantities() {
        let owned = [
            (Good::Sheep, u32::MAX),
            (Good::Boar, u32::MAX),
            (Good::Cattle, u32::MAX),
        ]
        .into();
        let large = AnimalCapacity {
            pen: AnimalPen::House {},
            capacities: [u32::MAX; 3],
            constraint: None,
            sharing: AnimalSharing::Mixed { shared_capacity: 3 },
        };
        let plan = recommend_housing(std::slice::from_ref(&large), &owned).unwrap();
        let result = validate_housing(std::slice::from_ref(&large), &owned, &plan).unwrap();
        assert_eq!(
            result.housed.values().map(|&n| u64::from(n)).sum::<u64>(),
            3 * u64::from(u32::MAX) - 6
        );
        assert_eq!(
            result.released,
            [(Good::Sheep, 2), (Good::Boar, 2), (Good::Cattle, 2)].into()
        );
        assert_eq!(
            recommend_housing(std::slice::from_ref(&large), &owned).unwrap(),
            plan
        );

        let pens = [
            AnimalCapacity {
                constraint: None,
                sharing: AnimalSharing::Mixed {
                    shared_capacity: u32::MAX,
                },
                ..large
            },
            AnimalCapacity {
                pen: AnimalPen::Card {
                    card: crate::cards::CardId::AnimalYard,
                },
                capacities: [u32::MAX; 3],
                constraint: None,
                sharing: AnimalSharing::Mixed {
                    shared_capacity: u32::MAX,
                },
            },
        ];
        let plan = recommend_housing(&pens, &owned).unwrap();
        let result = validate_housing(&pens, &owned, &plan).unwrap();
        assert_eq!(
            result.housed,
            [(Good::Sheep, u32::MAX), (Good::Boar, u32::MAX)].into()
        );
        assert_eq!(result.released, [(Good::Cattle, u32::MAX)].into());
        assert_eq!(recommend_housing(&pens, &owned).unwrap(), plan);
    }

    #[test]
    fn mixed_recommendation_matches_exhaustive_headcount_and_tie_breaking() {
        let models = [
            ([1; 3], AnimalSharing::SingleSpecies),
            ([2; 3], AnimalSharing::SingleSpecies),
            ([3, 1, 0], AnimalSharing::SingleSpecies),
            ([2, 1, 3], AnimalSharing::Mixed { shared_capacity: 0 }),
            ([3, 1, 1], AnimalSharing::Mixed { shared_capacity: 1 }),
            ([2; 3], AnimalSharing::Mixed { shared_capacity: 2 }),
            ([3, 1, 2], AnimalSharing::Mixed { shared_capacity: 2 }),
            ([1, 2, 3], AnimalSharing::Mixed { shared_capacity: 3 }),
        ];
        for (a, sharing_a) in models {
            for (b, sharing_b) in models {
                let pens = [
                    AnimalCapacity {
                        pen: AnimalPen::House {},
                        capacities: a,
                        constraint: None,
                        sharing: sharing_a,
                    },
                    AnimalCapacity {
                        pen: AnimalPen::Card {
                            card: crate::cards::CardId::AnimalYard,
                        },
                        capacities: b,
                        constraint: None,
                        sharing: sharing_b,
                    },
                ];
                let mut ordered = pens.clone();
                ordered.sort_by(|a, b| {
                    b.maximum()
                        .cmp(&a.maximum())
                        .then_with(|| a.pen.cmp(&b.pen))
                });
                let counts = |plan: &HousingPlan| {
                    ordered
                        .iter()
                        .map(|pen| {
                            std::array::from_fn::<_, 3, _>(|species| {
                                plan.placements
                                    .iter()
                                    .find(|p| p.pen == pen.pen && p.animal == ANIMALS[species])
                                    .map_or(0, |p| p.count)
                            })
                        })
                        .collect::<Vec<_>>()
                };
                let objective = |plan: &HousingPlan| {
                    (
                        plan.placements
                            .iter()
                            .map(|p| u64::from(p.count))
                            .sum::<u64>(),
                        counts(plan),
                    )
                };
                for sheep in 0..=3 {
                    for boar in 0..=3 {
                        for cattle in 0..=3 {
                            let owned = [
                                (Good::Sheep, sheep),
                                (Good::Boar, boar),
                                (Good::Cattle, cattle),
                            ]
                            .into();
                            let expected = legal_housing_plans(&pens, &owned)
                                .iter()
                                .map(objective)
                                .max()
                                .unwrap();
                            let actual = recommend_housing(&pens, &owned).unwrap();
                            validate_housing(&pens, &owned, &actual).unwrap();
                            assert_eq!(objective(&actual), expected, "{pens:?}/{owned:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn yard_trough_mixed_pen_limits_and_exact_recommendation() {
        use crate::cards::{self, CardId};
        let yard = CardId::try_from(101058).unwrap();
        let trough = CardId::try_from(101059).unwrap();
        let pen: AnimalPen =
            serde_json::from_value(serde_json::json!({"type":"card", "card":"101058"})).unwrap();
        for (owned, sheep, boar, cattle, allowed) in [
            (vec![yard], 1, 1, 0, true),
            (vec![yard], 1, 1, 1, false),
            (vec![yard, CardId::ShepherdsPipe], 4, 0, 0, true),
            (vec![yard, CardId::ShepherdsPipe], 3, 1, 0, true),
            (vec![yard, CardId::ShepherdsPipe], 2, 2, 0, false),
            (vec![yard, trough], 1, 1, 0, true),
            (vec![yard, trough], 1, 1, 1, false),
            (vec![yard, trough], 1, 2, 1, false),
            (vec![yard, trough], 2, 2, 1, false),
            (vec![yard, trough, CardId::ShepherdsPipe], 3, 1, 0, true),
            (vec![yard, trough, CardId::ShepherdsPipe], 2, 2, 0, false),
            (vec![yard, trough, CardId::ShepherdsPipe], 3, 2, 1, false),
            (vec![yard, trough, CardId::ShepherdsPipe], 2, 3, 1, false),
        ] {
            let pens = cards::animal_capacities(&Farm::new(), &owned).unwrap();
            let placements = ANIMALS
                .into_iter()
                .zip([sheep, boar, cattle])
                .filter_map(|(animal, count)| {
                    (count > 0).then_some(AnimalPlacement { pen, animal, count })
                })
                .collect::<Vec<_>>();
            assert_eq!(
                validate_animal_layout(&pens, &placements).is_ok(),
                allowed,
                "{owned:?} / {sheep},{boar},{cattle}"
            );
            if allowed {
                let inventory = validate_animal_layout(&pens, &placements).unwrap();
                let proposal = recommend_housing(&pens, &inventory).unwrap();
                assert!(proposal.released.is_empty());
                assert!(
                    legal_housing_plans(&pens, &inventory).contains(&HousingPlan {
                        placements: placements.clone(),
                        released: Inventory::new()
                    })
                );
                let mut repeated = placements.clone();
                repeated.push(placements[0].clone());
                assert!(validate_animal_layout(&pens, &repeated).is_err());
            }
        }
        let pens = cards::animal_capacities(&Farm::new(), &[yard]).unwrap();
        let huge = [
            (Good::Sheep, u32::MAX),
            (Good::Boar, u32::MAX),
            (Good::Cattle, u32::MAX),
        ]
        .into();
        let large =
            cards::animal_capacities(&Farm::new(), &[yard, trough, CardId::ShepherdsPipe]).unwrap();
        let proposal = recommend_housing(&large, &huge).unwrap();
        assert_eq!(
            validate_housing(&large, &huge, &proposal)
                .unwrap()
                .housed
                .values()
                .sum::<u32>(),
            5
        );
        let owned = [(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 1)].into();
        assert!(
            recommend_housing(&pens, &owned)
                .unwrap()
                .released
                .is_empty()
        );
        assert!(
            validate_animal_layout(
                &Farm::new().animal_capacities(),
                &[AnimalPlacement {
                    pen,
                    animal: Animal::Sheep,
                    count: 1
                }]
            )
            .is_err()
        );
    }

    #[test]
    fn mixed_layout_accounts_for_every_owned_animal_without_mutation() {
        let farm = two_pastures();
        let owned: Inventory = [
            (Good::Wood, 12),
            (Good::Sheep, 5),
            (Good::Boar, 2),
            (Good::Cattle, 1),
        ]
        .into();
        let original = (farm.clone(), owned.clone());
        let plan = HousingPlan {
            placements: vec![
                AnimalPlacement {
                    pen: AnimalPen::House {},
                    animal: Animal::Cattle,
                    count: 1,
                },
                AnimalPlacement {
                    pen: AnimalPen::Pasture { anchor: c(2, 2) },
                    animal: Animal::Sheep,
                    count: 4,
                },
                AnimalPlacement {
                    pen: AnimalPen::Pasture { anchor: c(4, 2) },
                    animal: Animal::Boar,
                    count: 2,
                },
            ],
            released: [(Good::Sheep, 1), (Good::Cattle, 0)].into(),
        };
        let result = validate_housing(&farm.animal_capacities(), &owned, &plan).unwrap();
        assert_eq!(
            result.housed,
            [(Good::Sheep, 4), (Good::Boar, 2), (Good::Cattle, 1)].into()
        );
        assert_eq!(result.released, [(Good::Sheep, 1)].into());
        assert_eq!((farm, owned), original);
    }
    #[test]
    fn nonanimals_and_invented_or_missing_animals_are_rejected() {
        let farm = Farm::new();
        let owned: Inventory = [(Good::Sheep, 2)].into();
        let mut plan = HousingPlan {
            placements: vec![],
            released: [(Good::Sheep, 2)].into(),
        };
        assert!(validate_housing(&farm.animal_capacities(), &owned, &plan).is_ok());
        plan.released.insert(Good::Wood, 0);
        assert_eq!(
            validate_housing(&farm.animal_capacities(), &owned, &plan),
            Err(HousingError::InvalidReleaseGood(Good::Wood))
        );
        plan.released = [(Good::Sheep, 1)].into();
        assert!(matches!(
            validate_housing(&farm.animal_capacities(), &owned, &plan),
            Err(HousingError::AnimalConservation { .. })
        ));
        plan.released = [(Good::Sheep, 3)].into();
        assert!(validate_housing(&farm.animal_capacities(), &owned, &plan).is_err());
        plan.released = [(Good::Sheep, 2), (Good::Boar, 1)].into();
        assert!(validate_housing(&farm.animal_capacities(), &owned, &plan).is_err());
    }
    #[test]
    fn duplicate_pens_overcapacity_and_wrong_pen_are_rejected() {
        let farm = Farm::new();
        let owned: Inventory = [(Good::Sheep, 2)].into();
        let mut plan = HousingPlan {
            placements: vec![AnimalPlacement {
                pen: AnimalPen::House {},
                animal: Animal::Sheep,
                count: 2,
            }],
            released: Inventory::new(),
        };
        assert!(matches!(
            validate_housing(&farm.animal_capacities(), &owned, &plan),
            Err(HousingError::InvalidLayout(_))
        ));
        plan.placements[0].count = 1;
        plan.placements.push(plan.placements[0].clone());
        assert!(matches!(
            validate_housing(&farm.animal_capacities(), &owned, &plan),
            Err(HousingError::InvalidLayout(_))
        ));
        plan.placements.truncate(1);
        plan.placements[0].pen = AnimalPen::UnfencedStable { cell: c(4, 2) };
        assert!(matches!(
            validate_housing(&farm.animal_capacities(), &owned, &plan),
            Err(HousingError::InvalidLayout(_))
        ));
    }
    #[test]
    fn exact_search_finds_full_layout_that_greedy_species_priority_misses() {
        let farm = two_pastures(); // Capacities 4, 2, 1.
        let owned: Inventory = [(Good::Sheep, 3), (Good::Boar, 4)].into();
        let plan = recommend_housing(&farm.animal_capacities(), &owned).unwrap();
        let result = validate_housing(&farm.animal_capacities(), &owned, &plan).unwrap();
        assert!(plan.released.is_empty());
        assert_eq!(result.housed, owned);
        assert_eq!(plan.placements[0].animal, Animal::Boar);
    }
    #[test]
    fn impossible_species_mix_returns_maximum_headcount_with_explicit_releases() {
        let farm = two_pastures();
        let owned: Inventory = [(Good::Sheep, 3), (Good::Boar, 3), (Good::Cattle, 3)].into();
        let plan = recommend_housing(&farm.animal_capacities(), &owned).unwrap();
        let result = validate_housing(&farm.animal_capacities(), &owned, &plan).unwrap();
        // No species can fill the capacity-four pen: maximum is 3 + 2 + 1.
        assert_eq!(result.housed.values().sum::<u32>(), 6);
        assert_eq!(result.released.values().sum::<u32>(), 3);
        assert_eq!(
            plan,
            recommend_housing(&farm.animal_capacities(), &owned).unwrap()
        );
    }
    #[test]
    fn empty_farm_uses_one_pet_and_empty_ownership_needs_no_release() {
        let farm = Farm::new();
        assert_eq!(
            recommend_housing(&farm.animal_capacities(), &Inventory::new()).unwrap(),
            HousingPlan {
                placements: vec![],
                released: Inventory::new()
            }
        );
        let owned: Inventory = [(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 1)].into();
        let plan = recommend_housing(&farm.animal_capacities(), &owned).unwrap();
        assert_eq!(
            plan.placements,
            vec![AnimalPlacement {
                pen: AnimalPen::House {},
                animal: Animal::Sheep,
                count: 1
            }]
        );
        assert_eq!(plan.released, [(Good::Boar, 1), (Good::Cattle, 1)].into());
    }
    #[test]
    fn legal_plans_enumerate_every_house_pet_or_release_choice() {
        let farm = Farm::new();
        let owned: Inventory = [(Good::Sheep, 1), (Good::Boar, 1)].into();
        let plans = legal_housing_plans(&farm.animal_capacities(), &owned);
        assert_eq!(plans.len(), 3);
        assert!(
            plans
                .iter()
                .all(|plan| validate_housing(&farm.animal_capacities(), &owned, plan).is_ok())
        );
        assert!(plans.iter().any(|plan| plan.placements.is_empty()));
        for animal in [Animal::Sheep, Animal::Boar] {
            assert!(plans.iter().any(|plan| {
                plan.placements
                    == vec![AnimalPlacement {
                        pen: AnimalPen::House {},
                        animal,
                        count: 1,
                    }]
            }));
        }
    }
    #[test]
    fn legal_plans_include_distinct_complete_pasture_layouts_without_duplicates() {
        let farm = two_pastures();
        let owned: Inventory = [(Good::Sheep, 2), (Good::Boar, 2)].into();
        let plans = legal_housing_plans(&farm.animal_capacities(), &owned);
        assert!(
            plans
                .iter()
                .all(|plan| validate_housing(&farm.animal_capacities(), &owned, plan).is_ok())
        );
        assert!(plans.iter().filter(|plan| plan.released.is_empty()).count() >= 2);
        for (index, plan) in plans.iter().enumerate() {
            assert!(
                !plans[..index].contains(plan),
                "housing plans are canonical and unique"
            );
        }
    }
    #[test]
    fn huge_owned_counts_remain_bounded_and_conservation_does_not_overflow() {
        let (farm, _) = two_pastures()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![c(2, 2), c(3, 2), c(4, 2), c(0, 2)],
            })
            .unwrap();
        let owned: Inventory = [
            (Good::Sheep, u32::MAX),
            (Good::Boar, u32::MAX),
            (Good::Cattle, u32::MAX),
            (Good::Wood, u32::MAX),
        ]
        .into();
        let plan = recommend_housing(&farm.animal_capacities(), &owned).unwrap();
        let result = validate_housing(&farm.animal_capacities(), &owned, &plan).unwrap();
        assert_eq!(
            result.housed.values().map(|&n| u64::from(n)).sum::<u64>(),
            farm.animal_capacities()
                .iter()
                .map(|p| p.maximum())
                .sum::<u64>()
        );
        for animal in ANIMALS {
            assert_eq!(
                u64::from(amount(&result.housed, animal.good()))
                    + u64::from(amount(&result.released, animal.good())),
                u64::from(u32::MAX)
            );
        }
        let invalid = HousingPlan {
            placements: vec![AnimalPlacement {
                pen: AnimalPen::House {},
                animal: Animal::Sheep,
                count: 1,
            }],
            released: [(Good::Sheep, u32::MAX)].into(),
        };
        assert!(matches!(
            validate_housing(
                &farm.animal_capacities(),
                &[(Good::Sheep, u32::MAX)].into(),
                &invalid
            ),
            Err(HousingError::AnimalConservation { .. })
        ));
    }
    #[test]
    fn representative_full_farm_search_is_valid_for_all_small_species_counts() {
        let (farm, _) = two_pastures()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: vec![c(0, 1), c(1, 1), c(2, 1), c(3, 1)],
            })
            .unwrap();
        for sheep in 0..=4 {
            for boar in 0..=4 {
                for cattle in 0..=4 {
                    let owned: Inventory = [
                        (Good::Sheep, sheep),
                        (Good::Boar, boar),
                        (Good::Cattle, cattle),
                    ]
                    .into();
                    let plan = recommend_housing(&farm.animal_capacities(), &owned).unwrap();
                    validate_housing(&farm.animal_capacities(), &owned, &plan).unwrap();
                    assert!(plan.placements.len() <= farm.animal_capacities().len());
                }
            }
        }
    }

    #[test]
    fn recommendation_skips_a_pen_without_capacity_for_the_remaining_species() {
        let capacities = [
            AnimalCapacity {
                pen: AnimalPen::House {},
                capacities: [3, 0, 0],
                constraint: None,
                sharing: AnimalSharing::SingleSpecies,
            },
            AnimalCapacity {
                pen: AnimalPen::UnfencedStable { cell: c(3, 2) },
                capacities: [0, 2, 0],
                constraint: None,
                sharing: AnimalSharing::SingleSpecies,
            },
        ];
        let owned = [(Good::Boar, 1)].into();
        let recommendation = recommend_housing(&capacities, &owned).unwrap();
        let result = validate_housing(&capacities, &owned, &recommendation).unwrap();
        let optimum = legal_housing_plans(&capacities, &owned)
            .iter()
            .map(|plan| {
                validate_housing(&capacities, &owned, plan)
                    .unwrap()
                    .housed
                    .values()
                    .sum::<u32>()
            })
            .max()
            .unwrap();
        assert_eq!(optimum, 1);
        assert_eq!(result.housed.values().sum::<u32>(), optimum);
        assert!(result.released.is_empty());
    }

    #[test]
    fn supplied_capacity_layout_rejects_overflowing_species_total() {
        let capacities = [
            AnimalCapacity {
                pen: AnimalPen::House {},
                capacities: [u32::MAX; 3],
                constraint: None,
                sharing: AnimalSharing::SingleSpecies,
            },
            AnimalCapacity {
                pen: AnimalPen::UnfencedStable { cell: c(4, 2) },
                capacities: [u32::MAX; 3],
                constraint: None,
                sharing: AnimalSharing::SingleSpecies,
            },
        ];
        let placements = [
            AnimalPlacement {
                pen: capacities[0].pen,
                animal: Animal::Sheep,
                count: u32::MAX,
            },
            AnimalPlacement {
                pen: capacities[1].pen,
                animal: Animal::Sheep,
                count: 1,
            },
        ];
        assert!(matches!(
            validate_animal_layout(&capacities, &placements),
            Err(HousingError::InvalidLayout(_))
        ));
        let forged = HousingPlan {
            placements: placements.to_vec(),
            released: Inventory::new(),
        };
        assert!(validate_housing(&capacities, &Inventory::new(), &forged).is_err());
    }

    #[test]
    fn supplied_capacity_recommendation_keeps_maximum_without_total_overflow() {
        let capacities = [
            AnimalCapacity {
                pen: AnimalPen::House {},
                capacities: [u32::MAX; 3],
                constraint: None,
                sharing: AnimalSharing::SingleSpecies,
            },
            AnimalCapacity {
                pen: AnimalPen::UnfencedStable { cell: c(4, 2) },
                capacities: [u32::MAX; 3],
                constraint: None,
                sharing: AnimalSharing::SingleSpecies,
            },
        ];
        let owned = [
            (Good::Sheep, u32::MAX),
            (Good::Boar, u32::MAX),
            (Good::Cattle, u32::MAX),
        ]
        .into();
        for pens in [&capacities[..1], &capacities[..]] {
            let plan = recommend_housing(pens, &owned).unwrap();
            let result = validate_housing(pens, &owned, &plan).unwrap();
            assert_eq!(
                result
                    .housed
                    .values()
                    .map(|&count| u64::from(count))
                    .sum::<u64>(),
                u64::from(u32::MAX) * pens.len() as u64
            );
            assert_eq!(result.housed.get(&Good::Sheep), Some(&u32::MAX));
            for animal in ANIMALS {
                assert_eq!(
                    u64::from(amount(&result.housed, animal.good()))
                        + u64::from(amount(&result.released, animal.good())),
                    u64::from(u32::MAX)
                );
            }
            assert_eq!(recommend_housing(pens, &owned).unwrap(), plan);
        }
    }
    #[test]
    fn exclusive_stable_recommendation_respects_the_supplied_species_limit() {
        let capacities = [
            AnimalCapacity {
                pen: AnimalPen::House {},
                capacities: [0, 2, 0],
                sharing: AnimalSharing::SingleSpecies,
                constraint: None,
            },
            AnimalCapacity {
                pen: AnimalPen::UnfencedStable { cell: c(3, 2) },
                capacities: [1, 3, 0],
                sharing: AnimalSharing::SingleSpecies,
                constraint: Some(crate::farm::AnimalCapacityConstraint::OneUnfencedStable {
                    ordinary_capacities: [2, 3, 0],
                }),
            },
        ];
        let owned = [(Good::Sheep, 2)].into();
        let plan = recommend_housing(&capacities, &owned).unwrap();
        let result = validate_housing(&capacities, &owned, &plan).unwrap();
        assert_eq!(result.housed, [(Good::Sheep, 1)].into());
        assert_eq!(result.released, [(Good::Sheep, 1)].into());
    }

    #[test]
    fn exclusive_stable_recommendation_keeps_an_ordinary_mixed_assignment() {
        let capacities = [
            AnimalCapacity {
                pen: AnimalPen::UnfencedStable { cell: c(3, 2) },
                capacities: [3, 0, 0],
                sharing: AnimalSharing::SingleSpecies,
                constraint: Some(crate::farm::AnimalCapacityConstraint::OneUnfencedStable {
                    ordinary_capacities: [1, 0, 0],
                }),
            },
            AnimalCapacity {
                pen: AnimalPen::UnfencedStable { cell: c(4, 2) },
                capacities: [2, 2, 0],
                sharing: AnimalSharing::Mixed { shared_capacity: 2 },
                constraint: Some(crate::farm::AnimalCapacityConstraint::OneUnfencedStable {
                    ordinary_capacities: [1, 1, 0],
                }),
            },
        ];
        let owned = [(Good::Sheep, 3), (Good::Boar, 2)].into();
        let plan = recommend_housing(&capacities, &owned).unwrap();
        let result = validate_housing(&capacities, &owned, &plan).unwrap();
        let maximum = legal_housing_plans(&capacities, &owned)
            .iter()
            .map(|p| {
                validate_housing(&capacities, &owned, p)
                    .unwrap()
                    .housed
                    .values()
                    .sum::<u32>()
            })
            .max()
            .unwrap();
        assert_eq!(maximum, 4);
        assert_eq!(result.housed.values().sum::<u32>(), maximum);
    }

    #[test]
    fn exclusive_stable_and_mixed_pasture_recommendation_matches_all_legal_plans() {
        for ordinary_capacities in [[1; 3], [2, 1, 1]] {
            for constrained_sharing in [
                AnimalSharing::SingleSpecies,
                AnimalSharing::Mixed { shared_capacity: 2 },
            ] {
                let mut capacities = vec![AnimalCapacity {
                    pen: AnimalPen::Pasture { anchor: c(4, 2) },
                    capacities: [4, 2, 2],
                    sharing: AnimalSharing::Mixed { shared_capacity: 2 },
                    constraint: None,
                }];
                for cell in [c(3, 2), c(2, 2)] {
                    capacities.push(AnimalCapacity {
                        pen: AnimalPen::UnfencedStable { cell },
                        capacities: [3; 3],
                        sharing: constrained_sharing,
                        constraint: Some(
                            crate::farm::AnimalCapacityConstraint::OneUnfencedStable {
                                ordinary_capacities,
                            },
                        ),
                    });
                }
                capacities.sort_by(|a, b| {
                    b.maximum()
                        .cmp(&a.maximum())
                        .then_with(|| a.pen.cmp(&b.pen))
                });
                let rank = |plan: &HousingPlan| {
                    let counts: Vec<_> = capacities
                        .iter()
                        .flat_map(|pen| {
                            ANIMALS.map(|animal| {
                                plan.placements
                                    .iter()
                                    .find(|p| p.pen == pen.pen && p.animal == animal)
                                    .map_or(0, |p| p.count)
                            })
                        })
                        .collect();
                    (counts.iter().sum::<u32>(), counts)
                };
                for sheep in 0..=3 {
                    for boar in 0..=3 {
                        for cattle in 0..=3 {
                            let owned = [
                                (Good::Sheep, sheep),
                                (Good::Boar, boar),
                                (Good::Cattle, cattle),
                            ]
                            .into();
                            let recommendation = recommend_housing(&capacities, &owned).unwrap();
                            let expected = legal_housing_plans(&capacities, &owned)
                                .into_iter()
                                .max_by_key(rank)
                                .unwrap();
                            assert_eq!(
                                rank(&recommendation),
                                rank(&expected),
                                "ordinary={ordinary_capacities:?} owned={owned:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn keeper_stablemaster_only_one_bonus_stable_and_pipe_maximum() {
        use crate::cards::{self, CardId};
        let master = CardId::try_from(101208).unwrap();
        let cells = [c(3, 2), c(4, 2)];
        let farm = Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: cells.into(),
            })
            .unwrap()
            .0;
        let placements = |counts: [u32; 2], animal| {
            cells
                .into_iter()
                .zip(counts)
                .map(|(cell, count)| AnimalPlacement {
                    pen: AnimalPen::UnfencedStable { cell },
                    animal,
                    count,
                })
                .collect::<Vec<_>>()
        };
        for (owned_cards, counts, animal, allowed) in [
            (vec![master], [3, 1], Animal::Boar, true),
            (vec![master], [3, 2], Animal::Boar, false),
            (vec![master], [2, 2], Animal::Sheep, false),
            (
                vec![master, CardId::ShepherdsPipe],
                [3, 2],
                Animal::Sheep,
                true,
            ),
            (
                vec![master, CardId::ShepherdsPipe],
                [3, 3],
                Animal::Sheep,
                false,
            ),
            (
                vec![master, CardId::ShepherdsPipe],
                [4, 1],
                Animal::Sheep,
                false,
            ),
            (vec![], [3, 1], Animal::Boar, false),
        ] {
            let pens = cards::animal_capacities(&farm, &owned_cards).unwrap();
            assert_eq!(
                validate_animal_layout(&pens, &placements(counts, animal)).is_ok(),
                allowed
            );
        }
        for (owned_cards, good, count, expected) in [
            (vec![master], Good::Boar, 6, 5),
            (vec![master, CardId::ShepherdsPipe], Good::Sheep, 7, 6),
            (
                vec![master, CardId::ShepherdsPipe],
                Good::Sheep,
                u32::MAX,
                6,
            ),
        ] {
            let pens = cards::animal_capacities(&farm, &owned_cards).unwrap();
            let owned = [(good, count)].into();
            let plan = recommend_housing(&pens, &owned).unwrap();
            assert_eq!(
                validate_housing(&pens, &owned, &plan)
                    .unwrap()
                    .housed
                    .values()
                    .sum::<u32>(),
                expected
            );
            if count < 10 {
                let plans = legal_housing_plans(&pens, &owned);
                let canonical = |layout: &[AnimalPlacement]| {
                    layout
                        .iter()
                        .map(|p| (p.pen, p.animal, p.count))
                        .collect::<BTreeSet<_>>()
                };
                assert!(
                    plans
                        .iter()
                        .any(|candidate| candidate.released == plan.released
                            && canonical(&candidate.placements) == canonical(&plan.placements))
                );
                assert!(
                    plans
                        .iter()
                        .all(|plan| validate_housing(&pens, &owned, plan).is_ok())
                );
                let maximum = plans
                    .iter()
                    .map(|plan| {
                        validate_housing(&pens, &owned, plan)
                            .unwrap()
                            .housed
                            .values()
                            .sum::<u32>()
                    })
                    .max()
                    .unwrap();
                assert_eq!(maximum, expected);
            }
        }
        let pens = cards::animal_capacities(&farm, &[master, CardId::ShepherdsPipe]).unwrap();
        let owned = [(Good::Sheep, 3), (Good::Boar, 3)].into();
        let plan = recommend_housing(&pens, &owned).unwrap();
        assert!(plan.released.is_empty());
        assert!(
            plan.placements
                .iter()
                .any(|p| p.animal == Animal::Boar && p.count == 3)
        );
    }
    #[test]
    fn constrained_mixed_recommendation_preserves_original_species_bonus() {
        use crate::farm::AnimalCapacityConstraint::OneUnfencedStable;
        let pens = [
            AnimalCapacity {
                pen: AnimalPen::UnfencedStable { cell: c(3, 2) },
                capacities: [3, 0, 0],
                sharing: AnimalSharing::SingleSpecies,
                constraint: Some(OneUnfencedStable {
                    ordinary_capacities: [0; 3],
                }),
            },
            AnimalCapacity {
                pen: AnimalPen::UnfencedStable { cell: c(2, 2) },
                capacities: [4, 2, 2],
                sharing: AnimalSharing::Mixed { shared_capacity: 2 },
                constraint: Some(OneUnfencedStable {
                    ordinary_capacities: [3, 1, 1],
                }),
            },
        ];
        let owned: Inventory = [(Good::Sheep, 6), (Good::Boar, 1)].into();
        let plan = recommend_housing(&pens, &owned).unwrap();
        assert!(plan.released.is_empty());
        assert_eq!(
            validate_animal_layout(&pens, &plan.placements).unwrap(),
            owned
        );
        assert!(
            plan.placements
                .iter()
                .any(|p| p.pen == pens[1].pen && p.animal == Animal::Sheep && p.count == 3)
        );
        assert!(
            plan.placements
                .iter()
                .any(|p| p.pen == pens[1].pen && p.animal == Animal::Boar && p.count == 1)
        );
    }

    #[test]
    fn keeper_large_mixed_pasture_recommendation_uses_the_actual_card_quote() {
        let cells: Vec<_> = (2..=4)
            .flat_map(|x| (0..=1).map(move |y| c(x, y)))
            .collect();
        let farm = crate::farm::Farm::new()
            .plan(FarmPlan::Build {
                rooms: vec![],
                stables: cells[..4].to_vec(),
            })
            .unwrap()
            .0
            .plan(FarmPlan::Fence {
                edges: boundary(&cells).into_iter().collect(),
            })
            .unwrap()
            .0;
        let capacities = crate::cards::animal_capacities(
            &farm,
            &[
                crate::cards::CardId::AnimalKeeper,
                crate::cards::CardId::DrinkingTrough,
                crate::cards::CardId::ShepherdsPipe,
            ],
        )
        .unwrap();
        let pasture = capacities
            .iter()
            .find(|p| matches!(p.pen, AnimalPen::Pasture { .. }))
            .unwrap();
        assert_eq!(pasture.capacities, [196, 194, 194]);
        assert_eq!(
            pasture.sharing,
            AnimalSharing::Mixed {
                shared_capacity: 194
            }
        );
        let owned: Inventory = [(Good::Sheep, 196), (Good::Boar, 196), (Good::Cattle, 196)].into();
        let plan = recommend_housing(&capacities, &owned).unwrap();
        validate_housing(&capacities, &owned, &plan).unwrap();
        let housed = validate_animal_layout(&capacities, &plan.placements).unwrap();
        assert_eq!(housed.values().map(|&n| u64::from(n)).sum::<u64>(), 197);
    }
}
