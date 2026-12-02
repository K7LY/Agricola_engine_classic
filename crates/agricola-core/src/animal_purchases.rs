//! Animal purchases funded by physical action-space Food or foreign receipts.
use crate::{Good, Inventory, RuleError};

pub(crate) fn price(animals: &Inventory, budget: u32) -> Result<u32, RuleError> {
    let mut total = 0u64;
    if animals.is_empty() {
        return Err(invalid());
    }
    for (&animal, &amount) in animals {
        let price = match animal {
            Good::Sheep | Good::Boar => 2,
            Good::Cattle => 3,
            _ => return Err(invalid()),
        };
        if amount == 0 {
            return Err(invalid());
        }
        total += u64::from(amount) * price;
    }
    if total > u64::from(budget) {
        return Err(invalid());
    }
    Ok(total as u32)
}
fn invalid() -> RuleError {
    RuleError::InvalidDecision(
        "animal purchase exceeds physical Food budget or contains invalid animals".into(),
    )
}

// Enumerate every ordinary 14-round accumulation choice. For artificially large
// stocks use deterministic representative quantities; explicit semantic commands
// still accept every valid quantity through the same uncapped price validator.
pub(crate) fn candidates(budget: u32) -> Vec<Inventory> {
    fn quantities(max: u32, exhaustive: bool) -> Vec<u32> {
        if exhaustive {
            return (0..=max).collect();
        }
        let mut choices = vec![0, 1.min(max), max / 2, max];
        choices.sort_unstable();
        choices.dedup();
        choices
    }
    let mut choices = vec![];
    for sheep in quantities(budget / 2, budget <= 28) {
        let left = budget - 2 * sheep;
        for boar in quantities(left / 2, budget <= 28) {
            for cattle in quantities((left - 2 * boar) / 3, budget <= 28) {
                let animals: Inventory = [
                    (Good::Sheep, sheep),
                    (Good::Boar, boar),
                    (Good::Cattle, cattle),
                ]
                .into_iter()
                .filter(|(_, n)| *n > 0)
                .collect();
                if !animals.is_empty() {
                    choices.push(animals);
                }
            }
        }
    }
    choices
}

/// One actual completed foreign receipt, with no second animal stock ledger.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimalReceiptPurchase {
    pub seller: usize,
    pub animal: Good,
    pub food: u32,
}
/// One completed birth receipt resumes only after its accepted joint layout.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeferredAnimalReceiptPurchase {
    pub receipt: crate::LifecycleEvent,
    pub settlement: crate::OperationRef,
    pub source: crate::occupation_sources::RuleSource,
}

pub(crate) fn harvest_price(animals: &Inventory) -> Result<u32, RuleError> {
    let mut count = 0;
    let mut cost = 0;
    for (&good, &number) in animals {
        if number == 0 || number > 2 - count {
            return Err(invalid());
        }
        count += number;
        cost += number * receipt_price(good).ok_or_else(invalid)?;
    }
    if count == 0 {
        return Err(invalid());
    }
    Ok(cost)
}

pub(crate) fn harvest_candidates(food: u32) -> Vec<Inventory> {
    let species = [Good::Sheep, Good::Boar, Good::Cattle];
    let mut options = Vec::new();
    for (index, &first) in species.iter().enumerate() {
        let one = crate::goods(&[(first, 1)]);
        if harvest_price(&one).is_ok_and(|price| price <= food) {
            options.push(one.clone());
        }
        for &second in &species[index..] {
            let mut pair = one.clone();
            *pair.entry(second).or_default() += 1;
            if harvest_price(&pair).is_ok_and(|price| price <= food) {
                options.push(pair);
            }
        }
    }
    options
}

pub(crate) fn receipt_price(animal: Good) -> Option<u32> {
    match animal {
        Good::Sheep => Some(2),
        Good::Boar => Some(3),
        Good::Cattle => Some(4),
        _ => None,
    }
}
impl crate::Game {
    pub(crate) fn defer_birth_receipt_purchase(
        &mut self,
        receipt: &crate::LifecycleEvent,
    ) -> Result<(), RuleError> {
        let Some(crate::LifecycleResult::AnimalReceipt { goods, .. }) = &receipt.result else {
            return Ok(());
        };
        if !goods.values().any(|&amount| amount >= 2) {
            return Ok(());
        }
        let Some(seller) = receipt.actor else {
            return Ok(());
        };
        let mut sources: Vec<_> = (0..crate::PLAYER_COUNT)
            .filter(|&player| player != seller)
            .filter_map(|player| {
                self.state
                    .card_table
                    .rule_source(player, crate::CardId::BigBacker)
            })
            .collect();
        sources.sort_by_key(|source| {
            matches!(
                source,
                crate::occupation_sources::RuleSource::Borrowed { .. }
            )
        });
        if sources.is_empty() {
            return Ok(());
        }
        let breeding = self
            .state
            .lifecycle_trace
            .iter()
            .find(|event| {
                Some(event.operation.event_id) == receipt.operation.parent_event_id
                    && event.operation.target == "animal-breed"
            })
            .and_then(|event| event.operation.parent_event_id)
            .ok_or_else(|| {
                RuleError::InvalidDecision("birth receipt lost its breeding parent".into())
            })?;
        let (index, settlement) = self
            .state
            .lifecycle
            .iter()
            .enumerate()
            .find_map(|(index, step)| {
                let settled = matches!(&step.effect,
                    crate::rounds::LifecycleEffect::ApplyHousing { player, plan }
                    if *player == seller && plan.released.is_empty()
                ) && step.event.operation.parent_event_id == Some(breeding);
                let awaiting = matches!(&step.effect,
                    crate::rounds::LifecycleEffect::AwaitHousing { player, .. } if *player == seller
                ) && step.event.operation.event_id == breeding;
                (settled || awaiting).then(|| (index, step.event.operation.clone()))
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("birth receipt lost its joint housing plan".into())
            })?;
        for source in sources {
            let deferred = DeferredAnimalReceiptPurchase {
                receipt: receipt.clone(),
                settlement: settlement.clone(),
                source,
            };
            let operation =
                self.operation("animal-receipt-purchase", Some(receipt.operation.event_id))?;
            let marker = crate::LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &operation,
                None,
                Some(source.user()),
                crate::rounds::LifecycleEffect::OpenSettledAnimalReceiptPurchase {
                    deferred: Box::new(deferred),
                },
            );
            let mut insertion = index + 1;
            while self.state.lifecycle.get(insertion).is_some_and(|step| matches!(&step.effect,
                crate::rounds::LifecycleEffect::OpenSettledAnimalReceiptPurchase { deferred: other }
                if other.settlement.event_id == self.state.lifecycle[index].event.operation.event_id)) { insertion += 1; }
            self.state.lifecycle.insert(insertion, marker);
        }
        Ok(())
    }

    pub(crate) fn commit_animal_receipt_purchase(
        &mut self,
        buyer: usize,
        source: &crate::AbilityReceiptSource,
        purchase: &AnimalReceiptPurchase,
    ) -> Result<(), RuleError> {
        if !self.ability_payment_active(buyer, source)
            || self
                .quote_animal_receipt_purchase(buyer, source, purchase.animal)
                .as_ref()
                != Some(purchase)
        {
            return Err(RuleError::InvalidDecision(
                "animal receipt purchase changed".into(),
            ));
        }
        crate::farm_actions::pay_inventory(
            &mut self.state.players[buyer].inventory,
            &crate::goods(&[(Good::Food, purchase.food)]),
        )?;
        crate::farm_actions::pay_inventory(
            &mut self.state.players[purchase.seller].inventory,
            &crate::goods(&[(purchase.animal, 1)]),
        )?;
        crate::add_goods(
            &mut self.state.players[purchase.seller].inventory,
            &crate::goods(&[(Good::Food, purchase.food)]),
        );
        let seller = &mut self.state.players[purchase.seller];
        if let Some(index) = seller
            .housing
            .iter()
            .position(|p| p.animal.good() == purchase.animal)
        {
            seller.housing[index].count -= 1;
            if seller.housing[index].count == 0 {
                seller.housing.remove(index);
            }
        }
        seller.housing_pending = true;
        Ok(())
    }
}
