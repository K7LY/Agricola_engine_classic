//! Card Reed is physical stock available only to house operations.
use super::*;
use cards::StoredReedPayment;
use occupation_sources::{PhysicalRuleSource, RuleSource};

fn invalid() -> RuleError {
    RuleError::InvalidDecision("stored house Reed source, amount or balance changed".into())
}
pub(crate) fn stored_reed_amount(
    rooms: &[cards::RoomCostChoice],
    renovation: Option<cards::HouseCostPlan>,
) -> Result<u32, RuleError> {
    rooms.iter().try_fold(
        renovation.map_or(0, |plan| plan.reed.stored_reed()),
        |total, choice| total.checked_add(choice.stored_reed()).ok_or_else(invalid),
    )
}
pub(crate) fn personal_cost(
    mut cost: Inventory,
    payment: Option<StoredReedPayment>,
) -> Result<Inventory, RuleError> {
    if let Some(payment) = payment {
        let reed = cost.get_mut(&Good::Reed).ok_or_else(invalid)?;
        *reed = reed.checked_sub(payment.amount.get()).ok_or_else(invalid)?;
        cost.retain(|_, amount| *amount > 0);
    }
    Ok(cost)
}
impl Game {
    pub(crate) fn pelt_roof_reed(&self, player: usize) -> Option<(PhysicalRuleSource, u32)> {
        let RuleSource::Physical { source } = self
            .state
            .card_table
            .rule_source(player, CardId::PeltRoof)?
        else {
            return None;
        };
        if !self
            .state
            .card_table
            .rule_source_live(RuleSource::Physical { source })
        {
            return None;
        }
        let amount = self
            .state
            .card_animal_states
            .iter()
            .find(|state| state.source == RuleSource::Physical { source })
            .and_then(|state| match &state.holding {
                card_animals::CardAnimalHolding::StoredGoods { goods } => {
                    goods.get(&Good::Reed).copied()
                }
                _ => None,
            })
            .unwrap_or(0);
        Some((source, amount))
    }
    pub(crate) fn stored_reed_payment(
        &self,
        player: usize,
        rooms: &[cards::RoomCostChoice],
        renovation: Option<cards::HouseCostPlan>,
        cost: &Inventory,
    ) -> Result<Option<StoredReedPayment>, RuleError> {
        let Some(amount) = std::num::NonZeroU32::new(stored_reed_amount(rooms, renovation)?) else {
            return Ok(None);
        };
        let (source, balance) = self.pelt_roof_reed(player).ok_or_else(invalid)?;
        if balance < amount.get() || cost.get(&Good::Reed).copied().unwrap_or(0) < amount.get() {
            return Err(invalid());
        }
        Ok(Some(StoredReedPayment { source, amount }))
    }
    pub(crate) fn personal_farm_payment(
        &self,
        player: usize,
        rooms: &[cards::RoomCostChoice],
        renovation: Option<cards::HouseCostPlan>,
        cost: Inventory,
    ) -> Result<Inventory, RuleError> {
        let payment = self.stored_reed_payment(player, rooms, renovation, &cost)?;
        personal_cost(cost, payment)
    }
    pub(crate) fn validate_stored_reed_source(
        &self,
        player: usize,
        payment: Option<StoredReedPayment>,
    ) -> Result<(), RuleError> {
        if let Some(payment) = payment
            && (payment.source.owner != player
                || payment.source.card != CardId::PeltRoof
                || self.state.card_table.rule_source(player, CardId::PeltRoof)
                    != Some(RuleSource::Physical {
                        source: payment.source,
                    })
                || !self
                    .state
                    .card_table
                    .rule_source_live(RuleSource::Physical {
                        source: payment.source,
                    }))
        {
            return Err(invalid());
        }
        Ok(())
    }
    pub(crate) fn pay_stored_reed(
        &mut self,
        player: usize,
        payment: StoredReedPayment,
    ) -> Result<(), RuleError> {
        self.validate_stored_reed_source(player, Some(payment))?;
        let state = self
            .state
            .card_animal_states
            .iter_mut()
            .find(|state| {
                state.source
                    == RuleSource::Physical {
                        source: payment.source,
                    }
            })
            .ok_or_else(invalid)?;
        let card_animals::CardAnimalHolding::StoredGoods { goods } = &mut state.holding else {
            return Err(invalid());
        };
        let remaining = goods
            .get(&Good::Reed)
            .copied()
            .unwrap_or(0)
            .checked_sub(payment.amount.get())
            .ok_or_else(invalid)?;
        if remaining == 0 {
            goods.remove(&Good::Reed);
        } else {
            goods.insert(Good::Reed, remaining);
        }
        Ok(())
    }
}
