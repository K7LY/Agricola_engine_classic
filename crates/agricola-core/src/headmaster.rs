//! Occupation-only Food remains on its exact physical or borrowed activation.
use super::*;
use crate::cards::{CardFoodBudget, CardFoodPayment};

const OCCUPATION_FOOD_SOURCES: [CardId; 3] =
    [CardId::Headmaster, CardId::Scribbler, CardId::Chocolade];

pub(crate) fn is_occupation_food_source(card: CardId) -> bool {
    OCCUPATION_FOOD_SOURCES.contains(&card)
}

fn occupation_food_costs(
    sources: &[(occupation_sources::RuleSource, u32)],
    base: &CostChoice,
    total: u32,
) -> Vec<CostChoice> {
    let wrap = |source, maximum, base| CostChoice::OccupationCardFood {
        budget: CardFoodBudget {
            source,
            maximum: std::num::NonZeroU32::new(maximum).expect("positive Food budget"),
        },
        base: Box::new(base),
    };
    let mut allocations = vec![(base.clone(), total)];
    for &(source, food) in sources.iter().rev() {
        let previous = allocations.len();
        for index in 0..previous {
            let (base, remaining) = allocations[index].clone();
            allocations.extend(
                (1..=food.min(remaining))
                    .map(|amount| (wrap(source, amount, base.clone()), remaining - amount)),
            );
        }
    }
    allocations
        .into_iter()
        .skip(1)
        .map(|(choice, _)| choice)
        .collect()
}

impl Game {
    #[cfg(test)]
    pub(crate) fn headmaster_food(
        &self,
        player: usize,
    ) -> Option<(occupation_sources::RuleSource, u32)> {
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::Headmaster)?;
        Some((source, self.occupation_food_on(source)?))
    }

    pub(crate) fn occupation_food_on(&self, source: occupation_sources::RuleSource) -> Option<u32> {
        if !is_occupation_food_source(source.card())
            || !self.state.card_table.rule_source_live(source)
        {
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
        Some(food)
    }

    fn occupation_food_sources(&self, player: usize) -> Vec<(occupation_sources::RuleSource, u32)> {
        OCCUPATION_FOOD_SOURCES
            .iter()
            .filter_map(|&card| self.state.card_table.rule_source(player, card))
            .filter_map(|source| Some((source, self.occupation_food_on(source)?)))
            .filter(|&(_, food)| food > 0)
            .collect()
    }

    pub(crate) fn validate_card_food_payment(
        &self,
        player: usize,
        payment: cards::CardFoodPayment,
    ) -> Result<(), RuleError> {
        if payment.source.user() != player
            || self
                .occupation_food_on(payment.source)
                .is_none_or(|food| food < payment.amount.get())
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
        let sources = self.occupation_food_sources(player);
        if sources.is_empty() {
            return choices;
        }
        for base in choices.clone() {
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
            choices.extend(occupation_food_costs(&sources, &base, total));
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
        let sources = self.occupation_food_sources(player);
        if sources.is_empty() {
            return choices;
        }
        for base in choices.clone() {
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
                .unwrap_or(0);
            choices.extend(occupation_food_costs(&sources, &base, maximum));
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
        let food_fee = cost.get(&Good::Food).copied().unwrap_or(0);
        self.occupation_food_sources(player)
            .into_iter()
            .flat_map(|(source, food)| {
                (1..=food.min(food_fee)).map(move |amount| CardFoodPayment {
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
