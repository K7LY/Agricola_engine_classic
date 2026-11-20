//! Immediate livestock purchases keep the selected animals and exact building payment together.
use super::*;
use crate::{card_table::CardPlayHistory, rounds::LifecycleEffect};
use std::collections::VecDeque;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImmediateAnimalPurchase {
    pub animals: Inventory,
    pub payment: Inventory,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImmediateAnimalPurchaseObservation {
    pub source: CardPlayHistory,
    pub choices: Vec<ImmediateAnimalPurchase>,
}
impl ImmediateAnimalPurchase {
    pub fn price(&self) -> Result<u32, RuleError> {
        let invalid = || {
            RuleError::InvalidDecision(
                "invalid livestock purchase or building-resource payment".into(),
            )
        };
        let mut heads = 0u32;
        let mut price = 0u32;
        for (&animal, &amount) in &self.animals {
            let unit = match animal {
                Good::Sheep => 2u32,
                Good::Boar => 3,
                Good::Cattle => 4,
                _ => return Err(invalid()),
            };
            if amount == 0 {
                return Err(invalid());
            }
            heads = heads.checked_add(amount).ok_or_else(invalid)?;
            price = price
                .checked_add(unit.checked_mul(amount).ok_or_else(invalid)?)
                .ok_or_else(invalid)?;
        }
        if heads > 2 {
            return Err(invalid());
        }
        let mut paid = 0u32;
        for (&good, &amount) in &self.payment {
            if amount == 0 || !matches!(good, Good::Wood | Good::Clay | Good::Reed | Good::Stone) {
                return Err(invalid());
            }
            paid = paid.checked_add(amount).ok_or_else(invalid)?;
        }
        if paid != price {
            return Err(invalid());
        }
        Ok(price)
    }
}
fn purchase_choices(stock: &Inventory) -> Vec<ImmediateAnimalPurchase> {
    fn payments(
        stock: &Inventory,
        index: usize,
        price: u32,
        payment: &mut Inventory,
        animals: &Inventory,
        choices: &mut Vec<ImmediateAnimalPurchase>,
    ) {
        const BUILDING: [Good; 4] = [Good::Wood, Good::Clay, Good::Reed, Good::Stone];
        if index == BUILDING.len() {
            if price == 0 {
                choices.push(ImmediateAnimalPurchase {
                    animals: animals.clone(),
                    payment: payment.clone(),
                });
            }
            return;
        }
        let good = BUILDING[index];
        for amount in 0..=price.min(stock.get(&good).copied().unwrap_or(0)) {
            if amount > 0 {
                payment.insert(good, amount);
            } else {
                payment.remove(&good);
            }
            payments(stock, index + 1, price - amount, payment, animals, choices);
        }
        payment.remove(&good);
    }
    let mut choices = vec![ImmediateAnimalPurchase::default()];
    for sheep in 0..=2 {
        for boar in 0..=2 - sheep {
            for cattle in 0..=2 - sheep - boar {
                if sheep + boar + cattle == 0 {
                    continue;
                }
                let animals = [
                    (Good::Sheep, sheep),
                    (Good::Boar, boar),
                    (Good::Cattle, cattle),
                ]
                .into_iter()
                .filter(|(_, amount)| *amount > 0)
                .collect();
                payments(
                    stock,
                    0,
                    sheep * 2 + boar * 3 + cattle * 4,
                    &mut Inventory::new(),
                    &animals,
                    &mut choices,
                );
            }
        }
    }
    choices
}
impl Game {
    pub(crate) fn validate_immediate_animal_purchase(
        &self,
        source: CardPlayHistory,
        purchase: &ImmediateAnimalPurchase,
    ) -> Result<(), RuleError> {
        if source.card != CardId::BarteringHut
            || self.stored_good_source(source.owner, source.card) != Some(source)
        {
            return Err(RuleError::InvalidDecision(
                "livestock purchase lost its actual card-play source".into(),
            ));
        }
        purchase.price()?;
        let mut stock = self.state.players[source.owner].inventory.clone();
        farm_actions::pay_inventory(&mut stock, &purchase.payment)
    }
    pub(crate) fn queue_immediate_animal_purchase(
        &mut self,
        source: CardPlayHistory,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        self.validate_immediate_animal_purchase(source, &ImmediateAnimalPurchase::default())?;
        self.state.lifecycle.push_front(rounds::LifecycleStep {
            phase: self.state.phase,
            effect: LifecycleEffect::AwaitImmediateAnimalPurchase { source },
            event: LifecycleEvent {
                round: self.state.round,
                operation: OperationRef {
                    target: "card-play".into(),
                    event_id: source.event_id,
                    parent_event_id: None,
                },
                boundary: None,
                actor: Some(source.owner),
                action_cause: cause,
                subject: None,
                result: None,
            },
        });
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn immediate_animal_purchase_observation(
        &self,
    ) -> Option<ImmediateAnimalPurchaseObservation> {
        let LifecycleEffect::AwaitImmediateAnimalPurchase { source } =
            self.state.lifecycle.front()?.effect
        else {
            return None;
        };
        self.validate_immediate_animal_purchase(source, &ImmediateAnimalPurchase::default())
            .ok()?;
        Some(ImmediateAnimalPurchaseObservation {
            source,
            choices: purchase_choices(&self.state.players[source.owner].inventory),
        })
    }
    pub(crate) fn choose_immediate_animal_purchase(
        &mut self,
        player: usize,
        source_card: CardId,
        purchase: ImmediateAnimalPurchase,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let choice = self
            .immediate_animal_purchase_observation()
            .ok_or_else(|| {
                RuleError::InvalidDecision(
                    "no immediate livestock purchase is awaiting a choice".into(),
                )
            })?;
        if choice.source.owner != player {
            return Err(RuleError::WrongPlayer {
                expected: choice.source.owner,
                actual: player,
            });
        }
        if choice.source.card != source_card {
            return Err(RuleError::InvalidDecision(
                "livestock purchase source does not match".into(),
            ));
        }
        self.validate_immediate_animal_purchase(choice.source, &purchase)?;
        let mut marker = self
            .state
            .lifecycle
            .pop_front()
            .expect("observed purchase marker");
        let cause = marker.event.action_cause;
        marker.event.result = Some(LifecycleResult::ImmediateAnimalPurchase {
            source: choice.source,
            purchase: purchase.clone(),
        });
        self.state.lifecycle_trace.push(marker.event);
        if !purchase.animals.is_empty() {
            let operation = self.operation("goods-pay", Some(choice.source.event_id))?;
            self.queue_card_receipts(
                source_card,
                choice.source.event_id,
                operation.event_id,
                vec![(player, purchase.animals.clone())],
                cause,
            )?;
            let mut payment = VecDeque::new();
            Self::queue_operation(
                &mut payment,
                self.state.phase,
                self.state.round,
                &operation,
                Some(player),
                LifecycleEffect::PayImmediateAnimalPurchase {
                    source: choice.source,
                    purchase: purchase.clone(),
                },
            );
            for step in &mut payment {
                step.event.action_cause = cause;
                step.event.subject = Some(LifecycleSubject::ImmediateAnimalPurchase {
                    source: choice.source,
                    purchase: purchase.clone(),
                });
            }
            payment.append(&mut self.state.lifecycle);
            self.state.lifecycle = payment;
        }
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn validate_immediate_animal_receipt(
        &self,
        player: usize,
        activation_event_id: u64,
        operation: &OperationRef,
        animals: &Inventory,
    ) -> Result<(), RuleError> {
        let paid = self.state.lifecycle_trace.iter().any(|event| {
            event.boundary.is_none() && event.operation.target == "goods-pay" && Some(event.operation.event_id) == operation.parent_event_id && matches!((&event.subject, &event.result), (Some(LifecycleSubject::ImmediateAnimalPurchase { source, purchase }), Some(LifecycleResult::Payment { goods })) if source.owner == player && source.event_id == activation_event_id && source.card == CardId::BarteringHut && self.stored_good_source(player, source.card) == Some(*source) && purchase.animals == *animals && purchase.payment == *goods)
        });
        if !paid {
            return Err(RuleError::InvalidDecision(
                "livestock receipt has no actual matching purchase payment".into(),
            ));
        }
        Ok(())
    }
}
