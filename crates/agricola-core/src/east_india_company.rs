use super::*;
use crate::occupation_sources::RuleSource;

impl Game {
    pub(crate) fn initialize_east_india_company(&mut self, source: RuleSource) {
        self.state.card_animal_states.push(CardAnimalState {
            source,
            holding: card_animals::CardAnimalHolding::StoredGoods {
                goods: goods(&[
                    (Good::Grain, 1),
                    (Good::Vegetable, 1),
                    (Good::Sheep, 1),
                    (Good::Boar, 1),
                    (Good::Cattle, 1),
                    (Good::Wood, 1),
                    (Good::Clay, 1),
                    (Good::Reed, 1),
                    (Good::Stone, 1),
                ]),
            },
        });
    }

    pub(crate) fn east_india_company_stock(&self, source: RuleSource) -> Option<&Inventory> {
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

    pub(crate) fn draw_east_india_company(
        &mut self,
        source: &AbilityReceiptSource,
        operation: &OperationRef,
    ) -> Result<Good, RuleError> {
        let invalid =
            || RuleError::InvalidDecision("East India Company draw lost its card or stock".into());
        let player = source.source.user();
        if source.card() != CardId::EastIndiaCompany
            || !self.ability_payment_active(player, source)
            || !self.state.card_table.rule_source_live(source.source)
            || operation.parent_event_id != Some(source.trigger_event_id)
        {
            return Err(invalid());
        }
        let mut random = self.state.card_random;
        let stock = self
            .east_india_company_stock(source.source)
            .ok_or_else(invalid)?;
        let index = random.draw_indices(stock.len() as u32, 1)?[0];
        let good = *stock.keys().nth(index as usize).ok_or_else(invalid)?;
        self.state.players[player]
            .inventory
            .get(&good)
            .copied()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| RuleError::InvalidDecision("card stock receipt overflow".into()))?;
        let state = self
            .state
            .card_animal_states
            .iter_mut()
            .find(|state| state.source == source.source)
            .ok_or_else(invalid)?;
        let card_animals::CardAnimalHolding::StoredGoods { goods: stock } = &mut state.holding
        else {
            return Err(invalid());
        };
        stock.remove(&good);
        self.state.card_random = random;
        self.undo = None;
        self.queue_follow_up_receipt(
            player,
            source.clone(),
            goods(&[(good, 1)]),
            GoodsSource::CardStock {
                card: source.card(),
                activation_event_id: source.activation_event_id(),
            },
            operation,
        )?;
        Ok(good)
    }
}
