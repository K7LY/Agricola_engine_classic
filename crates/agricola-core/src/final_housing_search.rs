use crate::Inventory;
use crate::farm::{Animal, AnimalCapacity, AnimalPen, AnimalPlacement, AnimalSharing};
use crate::livestock::validate_animal_layout;

const ANIMALS: [Animal; 3] = [Animal::Sheep, Animal::Boar, Animal::Cattle];

/// Find the first maximum-scoring layout that retains every animal.
///
/// Farm cells in the same class must be interchangeable for `score`: its
/// result must not depend on their individual addresses. Non-farm pens are
/// always distinct. The caller classifies cells with the same score behavior;
/// capacity, sharing and source constraints are compared here separately.
pub(crate) fn best_final_housing<C, S>(
    capacities: &[AnimalCapacity],
    inventory: &Inventory,
    cell_class: C,
    mut score: S,
) -> Option<Vec<AnimalPlacement>>
where
    C: Fn(AnimalPen) -> u8,
    S: FnMut(&[AnimalPlacement]) -> i64,
{
    if crate::livestock::cowboy_cells(capacities).next().is_some() {
        let mut best = None;
        for cell in
            std::iter::once(None).chain(crate::livestock::cowboy_cells(capacities).map(Some))
        {
            let projected = crate::livestock::project_cowboy_cell(capacities, cell);
            if let Some(layout) =
                best_projected_housing(&projected, inventory, &cell_class, &mut score)
            {
                let value = score(&layout);
                if best.as_ref().is_none_or(|(highest, _)| value > *highest) {
                    best = Some((value, layout));
                }
            }
        }
        return best.map(|(_, layout)| layout);
    }
    best_projected_housing(capacities, inventory, cell_class, score)
}

fn best_projected_housing<C, S>(
    capacities: &[AnimalCapacity],
    inventory: &Inventory,
    cell_class: C,
    score: S,
) -> Option<Vec<AnimalPlacement>>
where
    C: Fn(AnimalPen) -> u8,
    S: FnMut(&[AnimalPlacement]) -> i64,
{
    let mut pens = capacities.to_vec();
    pens.sort_by_key(|pen| pen.pen);
    let previous: Vec<Option<usize>> = pens
        .iter()
        .enumerate()
        .map(|(index, pen)| {
            if !matches!(pen.pen, AnimalPen::FarmCell { .. }) {
                return None;
            }
            (0..index).rev().find(|&other| {
                let candidate = &pens[other];
                matches!(candidate.pen, AnimalPen::FarmCell { .. })
                    && pen.capacities == candidate.capacities
                    && pen.sharing == candidate.sharing
                    && pen.constraint == candidate.constraint
                    && cell_class(pen.pen) == cell_class(candidate.pen)
            })
        })
        .collect();
    let remaining = ANIMALS.map(|animal| inventory.get(&animal.good()).copied().unwrap_or(0));
    let mut search = Search {
        assignments: vec![[0; 3]; pens.len()],
        pens,
        previous,
        placements: Vec::new(),
        best: None,
        score,
    };
    search.visit(0, remaining, false);
    search.best.map(|(_, placements)| placements)
}

struct Search<S> {
    pens: Vec<AnimalCapacity>,
    previous: Vec<Option<usize>>,
    assignments: Vec<[u32; 3]>,
    placements: Vec<AnimalPlacement>,
    best: Option<(i64, Vec<AnimalPlacement>)>,
    score: S,
}

impl<S: FnMut(&[AnimalPlacement]) -> i64> Search<S> {
    fn visit(&mut self, index: usize, remaining: [u32; 3], exclusive: bool) {
        if index == self.pens.len() {
            if remaining == [0; 3] {
                let score = (self.score)(&self.placements);
                if self.best.as_ref().is_none_or(|(best, _)| score > *best) {
                    self.best = Some((score, self.placements.clone()));
                }
            }
            return;
        }
        for (species, &amount) in remaining.iter().enumerate() {
            let room: u64 = self.pens[index..]
                .iter()
                .map(|pen| u64::from(pen.capacities[species]))
                .sum();
            if room < u64::from(amount) {
                return;
            }
        }
        let pen = &self.pens[index];
        let limits = std::array::from_fn::<_, 3, _>(|i| remaining[i].min(pen.capacities[i]));
        let sharing = pen.sharing;
        self.try_assignment(index, remaining, exclusive, [0; 3]);
        match sharing {
            AnimalSharing::SingleSpecies => {
                for (species, &limit) in limits.iter().enumerate() {
                    for count in 1..=limit {
                        let mut counts = [0; 3];
                        counts[species] = count;
                        self.try_assignment(index, remaining, exclusive, counts);
                    }
                }
            }
            AnimalSharing::Mixed { .. } => {
                for sheep in 0..=limits[0] {
                    for boar in 0..=limits[1] {
                        for cattle in 0..=limits[2] {
                            let counts = [sheep, boar, cattle];
                            if counts != [0; 3] && self.pens[index].fits(counts) {
                                self.try_assignment(index, remaining, exclusive, counts);
                            }
                        }
                    }
                }
            }
        }
    }

    fn try_assignment(
        &mut self,
        index: usize,
        remaining: [u32; 3],
        exclusive: bool,
        counts: [u32; 3],
    ) {
        let pen = &self.pens[index];
        if let Some(previous) = self.previous[index]
            && assignment_order(pen.sharing, self.assignments[previous])
                > assignment_order(pen.sharing, counts)
        {
            return;
        }
        let consumes = pen.uses_exclusive_capacity(counts);
        if exclusive && consumes {
            return;
        }
        let length = self.placements.len();
        for (species, animal) in ANIMALS.into_iter().enumerate() {
            if counts[species] > 0 {
                self.placements.push(AnimalPlacement {
                    pen: pen.pen,
                    animal,
                    count: counts[species],
                });
            }
        }
        if validate_animal_layout(&self.pens, &self.placements).is_ok() {
            self.assignments[index] = counts;
            self.visit(
                index + 1,
                std::array::from_fn(|i| remaining[i] - counts[i]),
                exclusive || consumes,
            );
        }
        self.placements.truncate(length);
    }
}

fn assignment_order(sharing: AnimalSharing, counts: [u32; 3]) -> (u32, u32, u32, u32) {
    match sharing {
        AnimalSharing::SingleSpecies => counts
            .iter()
            .position(|&n| n > 0)
            .map_or((0, 0, 0, 0), |species| {
                (species as u32 + 1, counts[species], 0, 0)
            }),
        AnimalSharing::Mixed { .. } if counts == [0; 3] => (0, 0, 0, 0),
        AnimalSharing::Mixed { .. } => (1, counts[0], counts[1], counts[2]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Good;
    use crate::cards::CardId;
    use crate::farm::{AnimalCapacityConstraint, CellId};
    use crate::livestock::{legal_housing_plans, validate_animal_layout};

    fn cell(x: u8, y: u8) -> AnimalPen {
        AnimalPen::FarmCell {
            cell: CellId::new(x, y).unwrap(),
        }
    }

    fn capacity(pen: AnimalPen, capacities: [u32; 3], sharing: AnimalSharing) -> AnimalCapacity {
        AnimalCapacity {
            pen,
            capacities,
            sharing,
            constraint: None,
        }
    }

    #[test]
    fn same_class_farm_cells_match_exhaustive_scoring_with_other_pens() {
        let field_a = cell(0, 0);
        let field_b = cell(1, 0);
        let mut farm_a = capacity(
            cell(0, 1),
            [2, 0, 2],
            AnimalSharing::Mixed { shared_capacity: 4 },
        );
        farm_a.constraint = Some(AnimalCapacityConstraint::SharedSpeciesCapacity {
            source: CardId::CowBell,
            animal: Animal::Cattle,
            maximum: 4,
        });
        let mut farm_b = farm_a.clone();
        farm_b.pen = cell(1, 1);
        let pens = vec![
            capacity(AnimalPen::House {}, [1, 1, 1], AnimalSharing::SingleSpecies),
            capacity(
                AnimalPen::Pasture {
                    anchor: CellId::new(2, 0).unwrap(),
                },
                [2, 2, 2],
                AnimalSharing::SingleSpecies,
            ),
            capacity(field_a, [2, 2, 2], AnimalSharing::SingleSpecies),
            capacity(field_b, [2, 2, 2], AnimalSharing::SingleSpecies),
            farm_a,
            farm_b,
        ];
        let class = |pen| u8::from(pen == field_a || pen == field_b);
        let score = |layout: &[AnimalPlacement]| -> i64 {
            let corral = [field_a, field_b]
                .into_iter()
                .filter(|pen| layout.iter().any(|p| p.pen == *pen))
                .count() as i64;
            let pasture = layout
                .iter()
                .filter(|p| matches!(p.pen, AnimalPen::Pasture { .. }))
                .map(|p| i64::from(p.count == 1))
                .sum::<i64>();
            corral * 3 + pasture
        };
        for sheep in 0..=2 {
            for boar in 0..=1 {
                for cattle in 0..=2 {
                    let inventory = [
                        (Good::Sheep, sheep),
                        (Good::Boar, boar),
                        (Good::Cattle, cattle),
                    ]
                    .into_iter()
                    .collect();
                    let expected = legal_housing_plans(&pens, &inventory)
                        .into_iter()
                        .filter(|plan| plan.released.is_empty())
                        .map(|plan| score(&plan.placements))
                        .max();
                    let actual = best_final_housing(&pens, &inventory, class, score);
                    assert_eq!(actual.as_deref().map(score), expected, "{inventory:?}");
                    if let Some(layout) = actual {
                        assert!(validate_animal_layout(&pens, &layout).is_ok());
                    }
                }
            }
        }
    }

    #[test]
    fn non_farm_ties_keep_the_first_complete_layout() {
        let pens = vec![
            capacity(AnimalPen::House {}, [1, 1, 1], AnimalSharing::SingleSpecies),
            capacity(
                AnimalPen::Pasture {
                    anchor: CellId::new(2, 0).unwrap(),
                },
                [2, 2, 2],
                AnimalSharing::SingleSpecies,
            ),
        ];
        let inventory = [(Good::Sheep, 1)].into_iter().collect();
        let expected = legal_housing_plans(&pens, &inventory)
            .into_iter()
            .find(|plan| plan.released.is_empty())
            .unwrap()
            .placements;
        assert_eq!(
            best_final_housing(&pens, &inventory, |_| 0, |_| 0),
            Some(expected)
        );
    }

    #[test]
    fn interchangeable_cells_do_not_enumerate_their_permutations() {
        let pens = (0..13)
            .map(|n| capacity(cell(n % 5, n / 5), [2, 0, 0], AnimalSharing::SingleSpecies))
            .collect::<Vec<_>>();
        let inventory = [(Good::Sheep, 13)].into_iter().collect();
        let mut scored = 0;
        let layout = best_final_housing(
            &pens,
            &inventory,
            |_| 0,
            |_| {
                scored += 1;
                0
            },
        )
        .unwrap();
        assert_eq!(layout.iter().map(|p| p.count).sum::<u32>(), 13);
        assert!(scored < 100, "{scored} distinct assignments");
        assert_eq!(
            best_final_housing(&pens, &inventory, |_| 0, |_| 0),
            Some(layout)
        );
    }
}
