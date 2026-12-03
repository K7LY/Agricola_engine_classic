//! Reed on an accumulation space can fund the current room or renovation payment.
use super::*;
use crate::farm::FarmPlan;
use crate::farm_actions::FarmStep;
use std::borrow::Cow;

pub(crate) fn supports(plan: &FarmPlan) -> bool {
    matches!(plan, FarmPlan::Renovate { .. })
        || matches!(plan, FarmPlan::Build { rooms, .. } if !rooms.is_empty())
}

pub(crate) fn project(stock: &Inventory, cost: &mut Inventory, board_reed: &mut u32) {
    if let Some(reed) = cost.get_mut(&Good::Reed) {
        let external =
            (*board_reed).min(reed.saturating_sub(stock.get(&Good::Reed).copied().unwrap_or(0)));
        *board_reed -= external;
        *reed -= external;
        if *reed == 0 {
            cost.remove(&Good::Reed);
        }
    }
}

impl Game {
    fn pitchfork_piles(&self) -> impl Iterator<Item = (&str, u32)> {
        self.state.spaces.iter().filter_map(|space| {
            let amount = space.accumulation.get(&Good::Reed).copied()?;
            (!space.refill.is_empty()
                && amount > 0
                && !self
                    .scheduled_space_round(&space.id)
                    .is_some_and(|round| round > self.state.round))
            .then_some((space.id.as_str(), amount))
        })
    }

    pub(crate) fn pitchfork_available(&self, player: usize) -> u32 {
        if self
            .state
            .card_table
            .physical_rule_source(player, CardId::Pitchfork)
            .is_none()
        {
            return 0;
        }
        self.pitchfork_piles()
            .fold(0u32, |total, (_, amount)| total.saturating_add(amount))
    }

    pub(crate) fn pitchfork_stock<'a>(
        &self,
        player: usize,
        stock: &'a Inventory,
        eligible: bool,
    ) -> Cow<'a, Inventory> {
        let mut funded = Cow::Borrowed(stock);
        if eligible {
            let reed = self.pitchfork_available(player);
            if reed > 0 {
                let count = funded.to_mut().entry(Good::Reed).or_default();
                *count = count.saturating_add(reed);
            }
        }
        funded
    }

    pub(crate) fn pitchfork_payment_choices(&self, pending: &Pending) -> Option<Vec<Command>> {
        if pending.stage != Stage::PaymentBody
            || !self.state.lifecycle.is_empty()
            || self
                .state
                .card_table
                .physical_rule_source(pending.player, CardId::Pitchfork)
                .is_none()
        {
            return None;
        }
        let FarmStep::Operation {
            fact,
            payment: Some(payment),
            ..
        } = pending.farm_steps.get(pending.farm_step_index)?
        else {
            return None;
        };
        if !supports(&fact.plan) {
            return None;
        }
        let mut cost = crate::pelt_roof::personal_cost(fact.cost.clone(), fact.stored_reed).ok()?;
        self.apply_village_school_discount(pending.player, Some(payment.event_id), &mut cost)
            .ok()?;
        let required = cost.get(&Good::Reed).copied()?;
        let personal = self.state.players[pending.player]
            .inventory
            .get(&Good::Reed)
            .copied()
            .unwrap_or(0);
        let minimum = required.saturating_sub(personal);
        let mut choices = vec![(0u32, BTreeMap::new())];
        for (space, quantity) in self.pitchfork_piles() {
            for (used, mut drawn) in choices.clone() {
                for count in 1..=quantity.min(required - used) {
                    drawn.insert(space.to_owned(), count);
                    choices.push((used + count, drawn.clone()));
                }
            }
        }
        Some(
            choices
                .into_iter()
                .filter(|(used, _)| *used >= minimum)
                .map(|(used, piles)| {
                    if used == 0 {
                        Command::Advance
                    } else {
                        Command::PayPitchforkReed {
                            player: pending.player,
                            piles,
                        }
                    }
                })
                .collect(),
        )
    }

    pub(crate) fn pay_with_pitchfork(
        &mut self,
        player: usize,
        piles: &BTreeMap<String, u32>,
    ) -> Result<TraceEntry, RuleError> {
        let pending = self
            .state
            .pending
            .as_ref()
            .ok_or(RuleError::NoResolutionPending)?;
        let command = Command::PayPitchforkReed {
            player,
            piles: piles.clone(),
        };
        if player != pending.player
            || !self
                .pitchfork_payment_choices(pending)
                .is_some_and(|choices| choices.contains(&command))
        {
            return Err(RuleError::InvalidDecision(
                "select available reed for the current house payment".into(),
            ));
        }
        let pending = self
            .state
            .pending
            .as_mut()
            .expect("verified current payment");
        let FarmStep::Operation { fact, .. } = &mut pending.farm_steps[pending.farm_step_index]
        else {
            unreachable!()
        };
        fact.pitchfork_reed.clone_from(piles);
        self.advance()
    }

    pub(crate) fn collect_pitchfork_reed(
        &mut self,
        player: usize,
        fact: &FarmFact,
        cost: &Inventory,
    ) -> Result<(), RuleError> {
        if fact.pitchfork_reed.is_empty() {
            return Ok(());
        }
        let invalid = || {
            RuleError::InvalidDecision(
                "the selected board reed must fund this house payment".into(),
            )
        };
        if !supports(&fact.plan)
            || self
                .state
                .card_table
                .physical_rule_source(player, CardId::Pitchfork)
                .is_none()
        {
            return Err(invalid());
        }
        let amount = fact
            .pitchfork_reed
            .iter()
            .try_fold(0u32, |sum, (id, &count)| {
                if count == 0
                    || !self
                        .pitchfork_piles()
                        .any(|(pile, stock)| pile == id && stock >= count)
                {
                    return Err(invalid());
                }
                sum.checked_add(count).ok_or_else(invalid)
            })?;
        if amount > cost.get(&Good::Reed).copied().unwrap_or(0) {
            return Err(invalid());
        }
        for space in &mut self.state.spaces {
            if let Some(&count) = fact.pitchfork_reed.get(&space.id) {
                farm_actions::pay_inventory(
                    &mut space.accumulation,
                    &goods(&[(Good::Reed, count)]),
                )?;
            }
        }
        let stock = self.state.players[player]
            .inventory
            .entry(Good::Reed)
            .or_default();
        *stock = stock.checked_add(amount).ok_or_else(invalid)?;
        Ok(())
    }
}
