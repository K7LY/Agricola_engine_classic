//! Material stock on a card is spent only through an authorized construction quote.
use crate::cards::{CardMaterialPayment, CostChoice};
use crate::occupation_sources::RuleSource;
use crate::*;

impl Game {
    pub(crate) fn stored_materials(&self, source: RuleSource) -> Option<&Inventory> {
        self.state
            .card_animal_states
            .iter()
            .find_map(|state| match &state.holding {
                crate::card_animals::CardAnimalHolding::StoredGoods { goods }
                    if state.source == source =>
                {
                    Some(goods)
                }
                _ => None,
            })
    }

    pub(crate) fn material_payment_valid(
        &self,
        player: usize,
        payment: &CardMaterialPayment,
    ) -> bool {
        payment.source.user() == player
            && self.state.card_table.rule_source_live(payment.source)
            && self
                .stored_materials(payment.source)
                .is_some_and(|stock| crate::farm_actions::affordable(stock, &payment.goods))
    }

    pub(crate) fn pay_card_materials(
        &mut self,
        player: usize,
        payment: &CardMaterialPayment,
    ) -> Result<(), RuleError> {
        if !self.material_payment_valid(player, payment) {
            return Err(RuleError::InvalidDecision(
                "stored construction materials changed".into(),
            ));
        }
        let state = self
            .state
            .card_animal_states
            .iter_mut()
            .find(|state| state.source == payment.source)
            .expect("validated card stock");
        let crate::card_animals::CardAnimalHolding::StoredGoods { goods } = &mut state.holding
        else {
            unreachable!("validated material stock")
        };
        crate::farm_actions::pay_inventory(goods, &payment.goods)
    }

    pub(crate) fn extend_material_card_choices(
        &self,
        player: usize,
        card: CardId,
        choices: &mut Vec<CostChoice>,
    ) {
        if !cards::is_well_improvement(card) {
            return;
        }
        let Some(source) = self
            .state
            .card_table
            .rule_source(player, CardId::SodaProducer)
        else {
            return;
        };
        let held = self
            .stored_materials(source)
            .and_then(|stock| stock.get(&Good::Stone))
            .copied()
            .unwrap_or(0);
        if held == 0 {
            return;
        }
        let extra = choices
            .iter()
            .filter_map(|base| {
                self.state
                    .card_table
                    .plan_play_with_conditions_and_cost(
                        player,
                        card,
                        base.clone(),
                        self.card_play_conditions_for(player, card, None),
                        Inventory::new(),
                        self.state.round,
                    )
                    .ok()
                    .map(|plan| {
                        (
                            base,
                            plan.quote().pay.get(&Good::Stone).copied().unwrap_or(0),
                        )
                    })
            })
            .flat_map(|(base, stone)| {
                (1..=held.min(stone)).map(move |amount| CostChoice::CardMaterials {
                    source,
                    goods: goods(&[(Good::Stone, amount)]),
                    base: Box::new(base.clone()),
                })
            })
            .collect::<Vec<_>>();
        choices.extend(extra);
    }
}
