//! Building materials held on Storehouse Minder are separate from personal stock.
use crate::card_animals::CardAnimalHolding;
use crate::cards::StorehouseOperation;
use crate::occupation_sources::RuleSource;
use crate::*;

impl Game {
    fn storehouse_holding(&self, source: RuleSource) -> Option<&CardAnimalHolding> {
        self.state
            .card_animal_states
            .iter()
            .find(|state| state.source == source)
            .map(|state| &state.holding)
    }

    pub(crate) fn storehouse_options(
        &self,
        player: usize,
        operation: StorehouseOperation,
    ) -> Vec<Inventory> {
        let Some(source) = self
            .state
            .card_table
            .rule_source(player, CardId::StorehouseMinder)
        else {
            return vec![];
        };
        let empty = Inventory::new();
        let held = match self.storehouse_holding(source) {
            Some(CardAnimalHolding::StoredGoods { goods }) => goods,
            None => &empty,
            _ => return vec![],
        };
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
        };
        let maximum = match operation {
            StorehouseOperation::Seed => 4,
            StorehouseOperation::Replenish => 2,
            StorehouseOperation::Withdraw => 1,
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
            .rule_source(player, CardId::StorehouseMinder)
            != Some(source)
            || !self.storehouse_options(player, operation).contains(goods)
        {
            return Err(RuleError::InvalidDecision(
                "Storehouse Minder stock changed".into(),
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
            StorehouseOperation::Replenish => add_goods(&mut held, goods),
            StorehouseOperation::Withdraw => {
                farm_actions::pay_inventory(&mut held, goods)?;
                add_goods(personal, goods);
            }
        }
        Ok(CardAnimalHolding::StoredGoods { goods: held })
    }
}
