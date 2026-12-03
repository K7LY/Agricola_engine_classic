//! Material stock on a card is spent only through an authorized construction quote.
use crate::cards::{CardMaterialPayment, CostChoice};
use crate::occupation_sources::RuleSource;
use crate::*;

impl Game {
    fn fraudster_payment(&self, player: usize, cost: &Inventory) -> Option<CardMaterialPayment> {
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::GoodsFraudster)?;
        let stock = self.stored_materials(source)?;
        let goods = cost
            .iter()
            .filter_map(|(good, amount)| {
                let amount = stock.get(good).copied().unwrap_or(0).min(*amount);
                (amount > 0).then_some((*good, amount))
            })
            .collect::<Inventory>();
        (!goods.is_empty()).then_some(CardMaterialPayment { source, goods })
    }

    pub(crate) fn fraudster_materials_stock<'a>(
        &self,
        player: usize,
        personal: &'a Inventory,
    ) -> std::borrow::Cow<'a, Inventory> {
        let Some(stock) = self
            .state
            .card_table
            .rule_source(player, CardId::GoodsFraudster)
            .and_then(|source| self.stored_materials(source))
            .filter(|stock| !stock.is_empty())
        else {
            return std::borrow::Cow::Borrowed(personal);
        };
        let mut available = personal.clone();
        for (&good, &amount) in stock {
            let current = available.entry(good).or_default();
            *current = current.saturating_add(amount);
        }
        std::borrow::Cow::Owned(available)
    }

    pub(crate) fn split_fraudster_materials(
        &self,
        player: usize,
        cost: &Inventory,
    ) -> (Inventory, Option<CardMaterialPayment>) {
        let mut personal = cost.clone();
        let contribution = self.fraudster_payment(player, cost);
        if let Some(payment) = &contribution {
            crate::farm_actions::pay_inventory(&mut personal, &payment.goods)
                .expect("contribution is bounded by the cost");
        }
        (personal, contribution)
    }

    pub(crate) fn pay_with_fraudster_materials(
        &mut self,
        player: usize,
        cost: &Inventory,
    ) -> Result<(), RuleError> {
        let (personal, contribution) = self.split_fraudster_materials(player, cost);
        crate::farm_actions::pay_inventory(&mut self.state.players[player].inventory, &personal)?;
        if let Some(payment) = contribution {
            self.pay_card_materials(player, &payment)?;
        }
        Ok(())
    }

    pub(crate) fn settle_fraudster_materials(
        &mut self,
        source: RuleSource,
    ) -> Result<(Inventory, u32), RuleError> {
        let Some(index) = self
            .state
            .card_animal_states
            .iter()
            .position(|state| state.source == source)
        else {
            return Err(RuleError::InvalidDecision(
                "Goods Fraudster lacks its pending stock".into(),
            ));
        };
        let crate::card_animals::CardAnimalHolding::StoredGoods { goods } =
            self.state.card_animal_states.remove(index).holding
        else {
            return Err(RuleError::InvalidDecision(
                "Goods Fraudster has mismatched stock".into(),
            ));
        };
        let penalty = goods.values().sum();
        self.receive_begging(source.user(), crate::begging::BeggingOrigin::Other, penalty)?;
        Ok((goods, penalty))
    }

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
        self.extend_soda_choices(player, card, choices);
        self.extend_timetable_choices(player, card, choices);
        let Some(source) = self
            .state
            .card_table
            .rule_source(player, CardId::GoodsFraudster)
        else {
            return;
        };
        if self
            .stored_materials(source)
            .is_none_or(Inventory::is_empty)
        {
            return;
        }
        let extras = choices
            .iter()
            .filter_map(|base| {
                let quote = self
                    .state
                    .card_table
                    .plan_play_with_conditions_and_cost(
                        player,
                        card,
                        base.clone(),
                        self.card_play_conditions_for(player, card, None),
                        Inventory::new(),
                        self.state.round,
                    )
                    .ok()?;
                let payment = self.fraudster_payment(player, &quote.quote().pay)?;
                Some(CostChoice::CardMaterials {
                    source,
                    goods: payment.goods,
                    base: Box::new(base.clone()),
                })
            })
            .collect::<Vec<_>>();
        choices.extend(extras);
    }

    fn extend_timetable_choices(&self, player: usize, card: CardId, choices: &mut Vec<CostChoice>) {
        let Some(source) = self.state.card_table.rule_source(player, CardId::Timetable) else {
            return;
        };
        let Some(stock) = self
            .stored_materials(source)
            .filter(|stock| !stock.is_empty())
        else {
            return;
        };
        let owned: Vec<_> = self
            .state
            .card_table
            .rule_cards(player)
            .expect("known player")
            .into_iter()
            .collect();
        let conditions = self.card_play_conditions_for(player, card, None);
        if !cards::is_minor_improvement_for(card, &owned, conditions.farm) {
            return;
        }
        let base_choices = choices.clone();
        for base in base_choices {
            let Ok(quote) = self.state.card_table.plan_play_with_conditions(
                player,
                card,
                base.clone(),
                conditions,
                self.state.round,
            ) else {
                continue;
            };
            let applicable: Vec<_> = stock
                .keys()
                .copied()
                .filter(|good| {
                    quote
                        .quote()
                        .pay
                        .get(good)
                        .is_some_and(|&amount| amount > 0)
                })
                .collect();
            choices.extend((1..(1 << applicable.len())).map(|mask| {
                CostChoice::CardMaterials {
                    source,
                    goods: applicable
                        .iter()
                        .enumerate()
                        .filter(|(index, _)| mask & (1 << index) != 0)
                        .map(|(_, &good)| (good, 1))
                        .collect(),
                    base: Box::new(base.clone()),
                }
            }));
        }
    }

    fn extend_soda_choices(&self, player: usize, card: CardId, choices: &mut Vec<CostChoice>) {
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
