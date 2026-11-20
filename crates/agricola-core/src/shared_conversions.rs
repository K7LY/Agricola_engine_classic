//! Shared cards retain a real source owner independently from each decision user.
use crate::{
    Game, Good, Inventory, RuleError,
    cards::{self, CardId, Modifier},
};
use serde::Serialize;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SharedFieldConversionRule {
    pub input: Good,
    pub input_amount: u32,
    pub output: Good,
    pub output_amount: u32,
    pub owner_fee: u32,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SharedConversionQuote {
    pub input: Inventory,
    pub output: Inventory,
    pub fee: Inventory,
}
impl SharedFieldConversionRule {
    pub(crate) fn input(self) -> Inventory {
        crate::goods(&[(self.input, self.input_amount)])
    }
    pub(crate) fn output(self) -> Inventory {
        crate::goods(&[(self.output, self.output_amount)])
    }
    pub(crate) fn fee(self) -> Inventory {
        crate::goods(&[(self.output, self.owner_fee)])
    }
    fn quote(
        &self,
        inventory: &Inventory,
        owner: usize,
        user: usize,
    ) -> Option<SharedConversionQuote> {
        let mut projected = inventory.clone();
        crate::farm_actions::pay_inventory(&mut projected, &self.input()).ok()?;
        checked_receive(&mut projected, &self.output()).ok()?;
        let fee = if owner == user {
            Inventory::new()
        } else {
            self.fee()
        };
        crate::farm_actions::pay_inventory(&mut projected, &fee).ok()?;
        Some(SharedConversionQuote {
            input: self.input(),
            output: self.output(),
            fee,
        })
    }
}
pub(crate) fn checked_receive(
    inventory: &mut Inventory,
    goods: &Inventory,
) -> Result<(), RuleError> {
    for (&good, &amount) in goods {
        let total = inventory
            .get(&good)
            .copied()
            .unwrap_or(0)
            .checked_add(amount)
            .ok_or_else(|| {
                RuleError::InvalidDecision("shared conversion output overflow".into())
            })?;
        inventory.insert(good, total);
    }
    Ok(())
}
pub(crate) fn rule(card: CardId) -> Option<SharedFieldConversionRule> {
    cards::card(card)
        .ok()?
        .modifiers
        .into_iter()
        .find_map(|modifier| match modifier {
            Modifier::SharedFieldConversion { rule } => Some(rule),
            _ => None,
        })
}
impl Game {
    pub(crate) fn shared_conversion_quote(
        &self,
        user: usize,
        owner: usize,
        card: CardId,
    ) -> Option<SharedConversionQuote> {
        if !self
            .state
            .card_table
            .active_owned(owner)
            .ok()?
            .contains(&card)
        {
            return None;
        }
        let rule = rule(card)?;
        if !self.conversion_permitted(user, &rule.input(), &rule.output()) {
            return None;
        }
        rule.quote(&self.state.players[user].inventory, owner, user)
    }
}
