use crate::{Good, Inventory, PLAYER_COUNT};
use std::collections::BTreeSet;

pub(crate) fn counts<'a>(
    growths: impl IntoIterator<Item = (usize, &'a crate::FamilyGrowthFact)>,
) -> [usize; PLAYER_COUNT] {
    let mut born = BTreeSet::new();
    for (player, fact) in growths {
        for worker in fact.offspring_workers() {
            born.insert((player, worker));
        }
    }
    std::array::from_fn(|player| born.iter().filter(|(owner, _)| *owner == player).count())
}

pub(crate) fn gifts<'a>(
    owner: usize,
    growths: impl IntoIterator<Item = (usize, &'a crate::FamilyGrowthFact)>,
) -> Vec<(usize, Inventory)> {
    let counts = counts(growths);
    let minimum = *counts.iter().min().expect("players");
    let food = counts.iter().sum::<usize>().min(6) as u32;
    (0..PLAYER_COUNT)
        .filter_map(|player| {
            let mut goods = Inventory::new();
            if player == owner && food > 0 {
                goods.insert(Good::Food, food);
            }
            if counts[player] == minimum {
                goods.insert(Good::Vegetable, 1);
            }
            (!goods.is_empty()).then_some((player, goods))
        })
        .collect()
}
