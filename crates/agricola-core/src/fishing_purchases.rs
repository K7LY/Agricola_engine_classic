//! One complete purchase funded by actual Fishing action-space Food.
use crate::{Good, Inventory, RuleError};
const ITEMS: [Good; 9] = [
    Good::Wood,
    Good::Clay,
    Good::Reed,
    Good::Stone,
    Good::Grain,
    Good::Sheep,
    Good::Boar,
    Good::Vegetable,
    Good::Cattle,
];
fn unit_price(good: Good) -> Option<u32> {
    Some(match good {
        Good::Wood | Good::Clay | Good::Reed | Good::Stone => 1,
        Good::Grain | Good::Sheep | Good::Boar => 2,
        Good::Vegetable | Good::Cattle => 3,
        _ => return None,
    })
}
pub(crate) fn price(items: &Inventory, budget: u32) -> Result<u32, RuleError> {
    let invalid = || {
        RuleError::InvalidDecision(
            "Fish Seller requires one or two items within actual Fishing Food".into(),
        )
    };
    let mut count = 0u64;
    let mut price = 0u64;
    for (&good, &amount) in items {
        if amount == 0 {
            return Err(invalid());
        }
        count += u64::from(amount);
        price += u64::from(unit_price(good).ok_or_else(invalid)?) * u64::from(amount);
    }
    if !(1..=2).contains(&count) || price > u64::from(budget) {
        return Err(invalid());
    }
    Ok(price as u32)
}
pub(crate) fn candidates(budget: u32) -> Vec<Inventory> {
    let mut result = vec![];
    for (index, &first) in ITEMS.iter().enumerate() {
        let single = Inventory::from([(first, 1)]);
        if price(&single, budget).is_ok() {
            result.push(single);
        }
        for &second in &ITEMS[index..] {
            let mut pair = Inventory::from([(first, 1)]);
            *pair.entry(second).or_default() += 1;
            if price(&pair, budget).is_ok() {
                result.push(pair);
            }
        }
    }
    result
}
