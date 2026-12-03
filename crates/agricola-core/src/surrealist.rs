//! Alternative prices for the lower row of the classic major improvement board.
use crate::cards::{CostChoice, GrantedAction, ImprovementOpportunity};
use crate::*;

const BUILD_POINTS: [(Good, u32); 5] = [
    (Good::Stone, 4),
    (Good::Clay, 3),
    (Good::Wood, 2),
    (Good::Reed, 1),
    (Good::Food, 1),
];
const MINIMUM: u32 = 9;

pub(crate) fn eligible_major(card: CardId) -> bool {
    matches!(
        card,
        CardId::ClayOven
            | CardId::StoneOven
            | CardId::Joinery
            | CardId::Pottery
            | CardId::BasketmakersWorkshop
    )
}

pub(crate) fn valid_price(price: &Inventory) -> bool {
    !price.is_empty()
        && price.values().all(|&amount| amount > 0)
        && price
            .keys()
            .all(|good| BUILD_POINTS.iter().any(|(supported, _)| supported == good))
        && BUILD_POINTS
            .iter()
            .map(|(good, value)| {
                u64::from(price.get(good).copied().unwrap_or(0)) * u64::from(*value)
            })
            .sum::<u64>()
            >= u64::from(MINIMUM)
}

fn affordable_costs(stock: &Inventory) -> Vec<CostChoice> {
    fn enumerate(
        weights: &[(Good, u32)],
        stock: &Inventory,
        points: u32,
        cost: &mut Inventory,
        choices: &mut Vec<CostChoice>,
    ) {
        if points >= MINIMUM {
            if BUILD_POINTS
                .iter()
                .all(|(good, value)| !cost.contains_key(good) || points - value < MINIMUM)
            {
                choices.push(CostChoice::Surrealist {
                    goods: cost.clone(),
                });
            }
            return;
        }
        let Some((&(good, value), tail)) = weights.split_first() else {
            return;
        };
        enumerate(tail, stock, points, cost, choices);
        let limit = stock
            .get(&good)
            .copied()
            .unwrap_or(0)
            .min((MINIMUM - points).div_ceil(value));
        for units in 1..=limit {
            cost.insert(good, units);
            enumerate(tail, stock, points + units * value, cost, choices);
        }
        cost.remove(&good);
    }
    let mut choices = vec![];
    enumerate(&BUILD_POINTS, stock, 0, &mut Inventory::new(), &mut choices);
    choices
}

pub(crate) fn grant_allows_major(action: &GrantedAction) -> bool {
    match action.base_action() {
        GrantedAction::PlayMajorImprovement { .. } => true,
        GrantedAction::PlayImprovement { opportunity, .. } => {
            *opportunity != ImprovementOpportunity::Minor
        }
        GrantedAction::OriginalImprovementSequence {
            opportunities,
            index,
        }
        | GrantedAction::AdditionalImprovementSequence {
            opportunities,
            index,
        } => opportunities
            .get(*index)
            .is_some_and(|opportunity| *opportunity != ImprovementOpportunity::Minor),
        _ => false,
    }
}

impl Game {
    pub(crate) fn extend_surrealist_choices(
        &self,
        player: usize,
        card: CardId,
        stock: &Inventory,
        costs: &mut Vec<CostChoice>,
    ) {
        if !eligible_major(card)
            || self
                .state
                .card_table
                .rule_source(player, CardId::Surrealist)
                .is_none()
        {
            return;
        }
        let available = self.fraudster_materials_stock(player, stock);
        let mut alternatives = affordable_costs(&available);
        self.extend_material_card_choices(player, card, &mut alternatives);
        costs.extend(alternatives);
    }
}
