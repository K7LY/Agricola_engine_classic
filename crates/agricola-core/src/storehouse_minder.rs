//! Building materials held on Storehouse Minder are separate from personal stock.
use crate::card_animals::CardAnimalHolding;
use crate::cards::StorehouseOperation;
use crate::occupation_sources::RuleSource;
use crate::*;

fn stock_card(operation: StorehouseOperation) -> CardId {
    match operation {
        StorehouseOperation::Seed
        | StorehouseOperation::Replenish
        | StorehouseOperation::Withdraw => CardId::StorehouseMinder,
        StorehouseOperation::AccumulateWood
        | StorehouseOperation::AccumulateStone
        | StorehouseOperation::WithdrawForRenovation => CardId::SparrenCastle,
        StorehouseOperation::PayCooperativeGrowth => CardId::MemberOfCooperative,
    }
}

impl Game {
    fn storehouse_holding(&self, source: RuleSource) -> Option<&CardAnimalHolding> {
        self.state
            .card_animal_states
            .iter()
            .find(|state| state.source == source)
            .map(|state| &state.holding)
    }

    fn sparren_castle_withdrawals(&self, player: usize, space: &str) -> Vec<Inventory> {
        if !matches!(space, "renovate_then_improvement" | "renovate_then_fences") {
            return vec![];
        }
        let Some(source) = self
            .state
            .card_table
            .rule_source(player, CardId::SparrenCastle)
        else {
            return vec![];
        };
        let Some(CardAnimalHolding::StoredGoods { goods: held }) = self.storehouse_holding(source)
        else {
            return vec![];
        };
        if held.is_empty() {
            return vec![];
        }
        let wood = held.get(&Good::Wood).copied().unwrap_or(0);
        let stone = held.get(&Good::Stone).copied().unwrap_or(0);
        (0..=wood.min(5))
            .flat_map(|wood| {
                (0..=stone.min(5 - wood)).filter_map(move |stone| {
                    let mut stock = self.state.players[player].inventory.clone();
                    let mut choice = Inventory::new();
                    for (good, amount) in [(Good::Wood, wood), (Good::Stone, stone)] {
                        if amount > 0 {
                            let total =
                                stock.get(&good).copied().unwrap_or(0).checked_add(amount)?;
                            stock.insert(good, total);
                            choice.insert(good, amount);
                        }
                    }
                    let available = self.fraudster_materials_stock(player, &stock);
                    self.has_payable_simple_farm_plan(player, space, &available)
                        .then_some(choice)
                })
            })
            .collect()
    }

    pub(crate) fn sparren_castle_funds_renovation(&self, player: usize, space: &str) -> bool {
        !self.sparren_castle_withdrawals(player, space).is_empty()
    }

    pub(crate) fn storehouse_options(
        &self,
        player: usize,
        operation: StorehouseOperation,
    ) -> Vec<Inventory> {
        let Some(source) = self
            .state
            .card_table
            .rule_source(player, stock_card(operation))
        else {
            return vec![];
        };
        let empty = Inventory::new();
        let held = match self.storehouse_holding(source) {
            Some(CardAnimalHolding::StoredGoods { goods }) => goods,
            None => &empty,
            _ => return vec![],
        };
        match operation {
            StorehouseOperation::PayCooperativeGrowth => {
                let cost = goods(&[(Good::Food, PLAYER_COUNT as u32)]);
                return farm_actions::affordable(held, &cost)
                    .then_some(cost)
                    .into_iter()
                    .collect();
            }
            StorehouseOperation::WithdrawForRenovation => {
                return self
                    .state
                    .pending
                    .as_ref()
                    .filter(|pending| pending.player == player)
                    .map_or_else(Vec::new, |pending| {
                        self.sparren_castle_withdrawals(player, &pending.space)
                    });
            }
            StorehouseOperation::AccumulateWood | StorehouseOperation::AccumulateStone => {
                let good = if operation == StorehouseOperation::AccumulateWood {
                    Good::Wood
                } else {
                    Good::Stone
                };
                return (held.get(&good) != Some(&u32::MAX))
                    .then(|| goods(&[(good, 1)]))
                    .into_iter()
                    .collect();
            }
            _ => {}
        }
        let personal = &self.state.players[player].inventory;
        let materials: Vec<_> = match operation {
            StorehouseOperation::Seed => personal
                .iter()
                .filter(|&(&good, &amount)| {
                    cards::is_building_resource(good) && amount > 0 && !held.contains_key(&good)
                })
                .map(|(&good, _)| (good, 1))
                .collect(),
            StorehouseOperation::Replenish => held
                .iter()
                .filter(|&(&good, &amount)| {
                    cards::is_building_resource(good) && (1..u32::MAX).contains(&amount)
                })
                .map(|(&good, _)| (good, 1))
                .collect(),
            StorehouseOperation::Withdraw => held
                .iter()
                .filter(|&(&good, &amount)| {
                    cards::is_building_resource(good)
                        && amount > 0
                        && personal
                            .get(&good)
                            .copied()
                            .unwrap_or(0)
                            .checked_add(amount)
                            .is_some()
                })
                .map(|(&good, &amount)| (good, amount))
                .collect(),
            _ => unreachable!("Castle stock handled separately"),
        };
        let maximum = match operation {
            StorehouseOperation::Seed => 4,
            StorehouseOperation::Replenish => 2,
            StorehouseOperation::Withdraw => 1,
            _ => unreachable!("Castle stock handled separately"),
        };
        (1_usize..1 << materials.len())
            .filter(|mask| mask.count_ones() <= maximum)
            .map(|mask| {
                materials
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &good)| (mask & (1 << i) != 0).then_some(good))
                    .collect()
            })
            .collect()
    }

    pub(crate) fn move_storehouse_goods(
        &mut self,
        source: RuleSource,
        operation: StorehouseOperation,
        goods: &Inventory,
    ) -> Result<CardAnimalHolding, RuleError> {
        let player = source.user();
        if self
            .state
            .card_table
            .rule_source(player, stock_card(operation))
            != Some(source)
            || !self.storehouse_options(player, operation).contains(goods)
        {
            return Err(RuleError::InvalidDecision(
                "stored resource choice changed".into(),
            ));
        }
        let mut held = match self.storehouse_holding(source) {
            Some(CardAnimalHolding::StoredGoods { goods }) => goods.clone(),
            _ => Inventory::new(),
        };
        let personal = &mut self.state.players[player].inventory;
        match operation {
            StorehouseOperation::Seed => {
                farm_actions::pay_inventory(personal, goods)?;
                add_goods(&mut held, goods);
            }
            StorehouseOperation::Replenish
            | StorehouseOperation::AccumulateWood
            | StorehouseOperation::AccumulateStone => add_goods(&mut held, goods),
            StorehouseOperation::Withdraw | StorehouseOperation::WithdrawForRenovation => {
                farm_actions::pay_inventory(&mut held, goods)?;
                add_goods(personal, goods);
            }
            StorehouseOperation::PayCooperativeGrowth => {
                farm_actions::pay_inventory(&mut held, goods)?;
            }
        }
        Ok(CardAnimalHolding::StoredGoods { goods: held })
    }
}
