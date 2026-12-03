//! Both the Food and the passing card use the neighbor chosen for this play.
use super::*;
use std::num::NonZeroU32;

pub(crate) fn neighbors(owner: usize) -> [usize; 2] {
    [
        (owner + 1) % PLAYER_COUNT,
        (owner + PLAYER_COUNT - 1) % PLAYER_COUNT,
    ]
}

impl Game {
    pub(crate) fn spittoon_neighbor(
        &self,
        owner: usize,
        activation: u64,
    ) -> Result<usize, RuleError> {
        let card = CardId::Spittoon;
        let active = self.state.card_table.physical_rule_source(owner, card);
        if active.is_none_or(|source| source.activation_event_id != activation) {
            return Err(RuleError::InvalidDecision(
                "Spittoon is no longer active".into(),
            ));
        }
        self.state
            .lifecycle_trace
            .iter()
            .rev()
            .find_map(|event| {
                if event.operation.event_id != activation || event.actor != Some(owner) {
                    return None;
                }
                match &event.result {
                    Some(LifecycleResult::ImmediateCardChoice {
                        source_card,
                        option: ImmediateCardOption::SpittoonNeighbor { player },
                    }) if *source_card == card && neighbors(owner).contains(player) => {
                        Some(*player)
                    }
                    _ => None,
                }
            })
            .ok_or_else(|| RuleError::InvalidDecision("Spittoon requires a chosen neighbor".into()))
    }

    pub(crate) fn spittoon_food(&self, payer: usize) -> u32 {
        self.state.players[payer]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            .saturating_add(self.personal_supply_card_food(payer))
            .min(2)
    }

    pub(crate) fn take_spittoon_food(
        &mut self,
        payer: usize,
        amount: &Inventory,
    ) -> Result<Option<cards::CardFoodPayment>, RuleError> {
        let total = self.spittoon_food(payer);
        if total == 0 || *amount != goods(&[(Good::Food, total)]) {
            return Err(RuleError::InvalidDecision("neighbor's food changed".into()));
        }
        let personal = self.state.players[payer]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            .min(total);
        let stored = NonZeroU32::new(total - personal)
            .map(|amount| {
                let source = self
                    .state
                    .card_table
                    .rule_source(payer, CardId::BountifulHarvest)
                    .ok_or_else(|| {
                        RuleError::InvalidDecision("stored food source changed".into())
                    })?;
                Ok::<_, RuleError>(cards::CardFoodPayment { source, amount })
            })
            .transpose()?;
        if personal > 0 {
            farm_actions::pay_inventory(
                &mut self.state.players[payer].inventory,
                &goods(&[(Good::Food, personal)]),
            )?;
        }
        Ok(stored)
    }
}
