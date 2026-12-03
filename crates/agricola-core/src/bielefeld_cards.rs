use crate::{
    CardId, Game, GoodsSource, Inventory, Pending, RuleError,
    card_animals::{CardAnimalHolding, CardAnimalState},
};

impl Game {
    pub(crate) fn route_bielefeld_card_stock(
        &mut self,
        pending: &mut Pending,
    ) -> Result<(), RuleError> {
        let Some(source) = self
            .state
            .card_table
            .rule_source(pending.player, CardId::BielefeldCards)
        else {
            return Ok(());
        };
        if !self
            .state
            .spaces
            .iter()
            .any(|space| space.id == pending.space && !space.refill.is_empty())
        {
            return Ok(());
        }
        let mut held = self
            .state
            .card_animal_states
            .iter()
            .find(|stock| stock.source == source)
            .and_then(|stock| match &stock.holding {
                CardAnimalHolding::StoredGoods { goods } => Some(goods.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let mut used = false;
        for bundle in &mut pending.bundles {
            if !bundle.base
                || bundle.goods.is_empty()
                || !matches!(&bundle.from, GoodsSource::ActionSpace { space } if *space == pending.space)
            {
                continue;
            }
            let mut released = Inventory::new();
            for (&good, &amount) in &bundle.goods {
                let total = amount
                    .checked_add(held.get(&good).copied().unwrap_or(0))
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("card stock quantity overflow".into())
                    })?;
                let remainder = total % 4;
                if remainder == 0 {
                    held.remove(&good);
                } else {
                    held.insert(good, remainder);
                }
                if total > remainder {
                    released.insert(good, total - remainder);
                }
            }
            bundle.from = GoodsSource::CardStock {
                card: source.card(),
                activation_event_id: source.physical().activation_event_id,
            };
            bundle.goods = released;
            used = true;
        }
        if used {
            let holding = CardAnimalHolding::StoredGoods { goods: held };
            if let Some(stock) = self
                .state
                .card_animal_states
                .iter_mut()
                .find(|stock| stock.source == source)
            {
                stock.holding = holding;
            } else {
                self.state
                    .card_animal_states
                    .push(CardAnimalState { source, holding });
            }
        }
        Ok(())
    }
}
