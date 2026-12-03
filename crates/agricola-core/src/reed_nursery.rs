//! Reed Nursery pays final bonus points from real field stacks or personal stock.
use crate::farm::Crop;
use crate::*;

const REED_FOR_POINTS: [(u8, u32); 4] = [(1, 1), (4, 2), (6, 3), (8, 4)];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReedNurseryPayment {
    pub from_supply: u8,
    pub from_fields: u8,
}

impl ReedNurseryPayment {
    pub fn points(self) -> Option<u32> {
        let paid = self.from_supply.checked_add(self.from_fields)?;
        REED_FOR_POINTS
            .into_iter()
            .find_map(|(reed, points)| (paid == reed).then_some(points))
    }
}

impl Game {
    pub(crate) fn reed_nursery_payments(&self, player: usize) -> Vec<ReedNurseryPayment> {
        let owner = &self.state.players[player];
        let supply = owner.inventory.get(&Good::Reed).copied().unwrap_or(0);
        let fields = owner.farm.crops().get(&Good::Reed).copied().unwrap_or(0);
        REED_FOR_POINTS
            .into_iter()
            .flat_map(|(total, _)| {
                (0..=total).filter_map(move |from_supply| {
                    let from_fields = total - from_supply;
                    (u32::from(from_supply) <= supply && u32::from(from_fields) <= fields)
                        .then_some(ReedNurseryPayment {
                            from_supply,
                            from_fields,
                        })
                })
            })
            .collect()
    }

    pub(crate) fn exchange_nursery_reed(
        &mut self,
        source: AbilityReceiptSource,
        payment: ReedNurseryPayment,
    ) -> Result<LifecycleResult, RuleError> {
        let player = source.source.user();
        let invalid =
            || RuleError::InvalidDecision("Reed Nursery exchange is no longer valid".into());
        if source.card() != CardId::ReedNursery
            || !self.ability_payment_active(player, &source)
            || !self.reed_nursery_payments(player).contains(&payment)
        {
            return Err(invalid());
        }
        let bonus_points = payment.points().ok_or_else(invalid)?;
        let mut farm = self.state.players[player].farm.clone();
        let mut remaining = u32::from(payment.from_fields);
        if remaining > 0 {
            // Field reed has the same scoring value in every stack. Choose a
            // stable farm-cell order without listing equivalent exchanges.
            let stocks: Vec<_> = farm
                .fields()
                .into_iter()
                .flat_map(|cell| farm.field_stacks(cell))
                .filter(|stack| stack.crop == Crop::Reed)
                .map(|stack| (stack.id, stack.count))
                .collect();
            for (stack, amount) in stocks {
                let withdrawn = amount.min(remaining);
                farm.withdraw_crop_stack(stack, withdrawn)
                    .map_err(|_| invalid())?;
                remaining -= withdrawn;
                if remaining == 0 {
                    break;
                }
            }
        }
        if remaining != 0 {
            return Err(invalid());
        }
        let owner = &mut self.state.players[player];
        farm_actions::pay_inventory(
            &mut owner.inventory,
            &goods(&[(Good::Reed, u32::from(payment.from_supply))]),
        )?;
        owner.farm = farm;
        Ok(LifecycleResult::AbilityPoints {
            source,
            bonus_points,
        })
    }
}
