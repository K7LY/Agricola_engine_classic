//! Occupation-only Food remains on its exact physical or borrowed activation.
use super::*;
use crate::cards::{CardFoodBudget, CardFoodPayment};

impl Game {
    pub(crate) fn headmaster_food(
        &self,
        player: usize,
    ) -> Option<(occupation_sources::RuleSource, u32)> {
        self.occupation_food_stock(player, CardId::Headmaster)
    }
    fn occupation_food_stock(
        &self,
        player: usize,
        card: CardId,
    ) -> Option<(occupation_sources::RuleSource, u32)> {
        if !cards::is_occupation_food_card(card) {
            return None;
        }
        let source = self.state.card_table.rule_source(player, card)?;
        if !self.state.card_table.rule_source_live(source) {
            return None;
        }
        let food = self
            .state
            .card_animal_states
            .iter()
            .find(|state| state.source == source)
            .and_then(|state| match &state.holding {
                card_animals::CardAnimalHolding::StoredGoods { goods } => {
                    goods.get(&Good::Food).copied()
                }
                _ => None,
            })
            .unwrap_or(0);
        Some((source, food))
    }
    fn occupation_food_stocks(
        &self,
        player: usize,
    ) -> impl Iterator<Item = (occupation_sources::RuleSource, u32)> {
        [CardId::Headmaster, CardId::Chocolade]
            .into_iter()
            .filter_map(move |card| self.occupation_food_stock(player, card))
            .filter(|(_, food)| *food > 0)
    }
    pub(crate) fn validate_card_food_payment(
        &self,
        player: usize,
        payment: cards::CardFoodPayment,
    ) -> Result<(), RuleError> {
        if payment.source.user() != player
            || self
                .occupation_food_stock(player, payment.source.card())
                .is_none_or(|(source, food)| {
                    source != payment.source || food < payment.amount.get()
                })
        {
            return Err(RuleError::InvalidDecision(
                "occupation card Food source or balance changed".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn pay_card_food(
        &mut self,
        player: usize,
        payment: cards::CardFoodPayment,
    ) -> Result<(), RuleError> {
        self.validate_card_food_payment(player, payment)?;
        let state = self
            .state
            .card_animal_states
            .iter_mut()
            .find(|state| state.source == payment.source)
            .expect("validated card Food");
        let card_animals::CardAnimalHolding::StoredGoods { goods } = &mut state.holding else {
            unreachable!("validated card Food holding")
        };
        let remaining = goods[&Good::Food] - payment.amount.get();
        if remaining == 0 {
            goods.remove(&Good::Food);
        } else {
            goods.insert(Good::Food, remaining);
        }
        Ok(())
    }
    pub(crate) fn card_food_cost_choices(
        &self,
        player: usize,
        card: CardId,
        mut choices: Vec<CostChoice>,
        fee: Option<u32>,
        contextual: &Inventory,
    ) -> Vec<CostChoice> {
        self.extend_golden_rose_choices(player, Some(card), fee, contextual, &mut choices);
        if cards::metadata(card).kind != cards::CardKind::Occupation {
            return choices;
        }
        let bases = choices.clone();
        for (source, food) in self.occupation_food_stocks(player) {
            for base in &bases {
                let Ok(prepared) = self.state.card_table.plan_play_with_conditions_and_cost(
                    player,
                    card,
                    base.clone(),
                    self.card_play_conditions(player, fee),
                    contextual.clone(),
                    self.state.round,
                ) else {
                    continue;
                };
                let total = prepared.quote().pay.get(&Good::Food).copied().unwrap_or(0);
                choices.extend((1..=food.min(total)).map(|amount| {
                    CostChoice::OccupationCardFood {
                        budget: CardFoodBudget {
                            source,
                            maximum: std::num::NonZeroU32::new(amount).unwrap(),
                        },
                        base: Box::new(base.clone()),
                    }
                }));
            }
        }
        choices
    }
    fn extend_golden_rose_choices(
        &self,
        player: usize,
        card: Option<CardId>,
        fee: Option<u32>,
        contextual: &Inventory,
        choices: &mut Vec<CostChoice>,
    ) {
        if self
            .state
            .card_table
            .physical_rule_source(player, CardId::GoldenRose)
            .is_none()
        {
            return;
        }
        let owned: Vec<_> = self
            .state
            .card_table
            .rule_cards(player)
            .expect("active player")
            .into_iter()
            .collect();
        let candidates: Vec<_> = match card {
            Some(card)
                if cards::metadata(card).kind == cards::CardKind::Occupation
                    || cards::is_minor_improvement_for(
                        card,
                        &owned,
                        self.card_farm_facts(player),
                    ) =>
            {
                vec![card]
            }
            Some(_) => return,
            None => self
                .state
                .card_table
                .hand(player)
                .expect("active player")
                .iter()
                .copied()
                .filter(|card| cards::metadata(*card).kind == cards::CardKind::Occupation)
                .collect(),
        };
        let bases = choices.clone();
        for base in bases {
            let maximum = candidates
                .iter()
                .filter_map(|&card| {
                    self.state
                        .card_table
                        .plan_play_with_conditions_and_cost(
                            player,
                            card,
                            base.clone(),
                            self.card_play_conditions_for(player, card, fee),
                            contextual.clone(),
                            self.state.round,
                        )
                        .ok()
                })
                .map(|plan| {
                    plan.quote()
                        .pay
                        .get(&Good::Food)
                        .copied()
                        .unwrap_or_default()
                })
                .max()
                .unwrap_or_default()
                .min(2);
            choices.extend((1..=maximum).map(|maximum| CostChoice::GoldenRose {
                maximum: std::num::NonZeroU32::new(maximum).expect("positive discount"),
                base: Box::new(base.clone()),
            }));
        }
    }
    pub(crate) fn random_occupation_cost_choices(
        &self,
        player: usize,
        fee: u32,
    ) -> Vec<CostChoice> {
        let mut choices = self.occupation_cost_choices(fee);
        self.extend_golden_rose_choices(player, None, Some(fee), &Inventory::new(), &mut choices);
        let bases = choices.clone();
        for (source, food) in self.occupation_food_stocks(player) {
            for base in &bases {
                let maximum = self
                    .state
                    .card_table
                    .hand(player)
                    .ok()
                    .into_iter()
                    .flatten()
                    .filter(|&&card| cards::metadata(card).kind == cards::CardKind::Occupation)
                    .filter_map(|&card| {
                        self.state
                            .card_table
                            .plan_play_with_conditions(
                                player,
                                card,
                                base.clone(),
                                self.card_play_conditions(player, Some(fee)),
                                self.state.round,
                            )
                            .ok()
                    })
                    .map(|plan| plan.quote().pay.get(&Good::Food).copied().unwrap_or(0))
                    .max()
                    .unwrap_or(0)
                    .min(food);
                choices.extend((1..=maximum).map(|maximum| CostChoice::OccupationCardFood {
                    budget: CardFoodBudget {
                        source,
                        maximum: std::num::NonZeroU32::new(maximum).unwrap(),
                    },
                    base: Box::new(base.clone()),
                }));
            }
        }
        choices
    }
    pub(crate) fn occupation_grant_card_food_choices(
        &self,
        player: usize,
        action: &cards::GrantedAction,
    ) -> Vec<CardFoodPayment> {
        if !matches!(
            action.base_action(),
            cards::GrantedAction::PlayCard {
                allow_occupation: true,
                allow_minor: false,
                ..
            }
        ) {
            return vec![];
        }
        let Some(cost) = action.trigger_actor_payment() else {
            return vec![];
        };
        let food_cost = cost.get(&Good::Food).copied().unwrap_or(0);
        self.occupation_food_stocks(player)
            .flat_map(|(source, food)| {
                (1..=food.min(food_cost)).map(move |amount| CardFoodPayment {
                    source,
                    amount: std::num::NonZeroU32::new(amount).unwrap(),
                })
            })
            .collect()
    }
    pub(crate) fn occupation_grant_personal_payment(
        &self,
        player: usize,
        action: &cards::GrantedAction,
        card_food: Option<CardFoodPayment>,
    ) -> Result<Inventory, RuleError> {
        let mut personal = action.trigger_actor_payment().cloned().unwrap_or_default();
        if let Some(payment) = card_food {
            self.validate_card_food_payment(player, payment)?;
            if !self
                .occupation_grant_card_food_choices(player, action)
                .contains(&payment)
            {
                return Err(RuleError::InvalidDecision(
                    "card Food requires an occupation grant fee".into(),
                ));
            }
            let food = personal
                .get_mut(&Good::Food)
                .expect("validated occupation grant Food");
            *food -= payment.amount.get();
            personal.retain(|_, amount| *amount > 0);
        }
        Ok(personal)
    }
}
