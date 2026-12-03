//! A Vegetable Seller debt stays with the borrower through scoring.
use super::*;
use crate::occupation_sources::RuleSource;
use crate::rounds::LifecycleEffect;
use std::collections::VecDeque;
use std::num::NonZeroU32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum VegetableLoanAction {
    Borrow,
    Repay { amount: NonZeroU32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum VegetableLoanChange {
    Borrow { source: RuleSource },
    Repay { amount: NonZeroU32 },
    Overdue { amount: NonZeroU32 },
}

fn invalid() -> RuleError {
    RuleError::InvalidDecision("Vegetable Seller loan or deadline changed".into())
}

impl Game {
    fn vegetable_loan_balance(&self, player: usize) -> u32 {
        self.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.actor == Some(player) && event.boundary.is_none())
            .filter_map(|event| match event.result {
                Some(LifecycleResult::VegetableLoan { change, .. }) => Some(change),
                _ => None,
            })
            .fold(0u32, |balance, change| {
                match change {
                    VegetableLoanChange::Borrow { .. } => balance.checked_add(1),
                    VegetableLoanChange::Repay { amount }
                    | VegetableLoanChange::Overdue { amount } => balance.checked_sub(amount.get()),
                }
                .expect("committed loan movements preserve their balance")
            })
    }

    fn vegetable_loan_before_scoring(&self) -> bool {
        self.state.lifecycle.front().is_some_and(|step| {
            step.event.operation.target == "final-scoring"
                && step.event.boundary == Some(Boundary::Before)
        })
    }

    fn vegetable_loan_available(&self, player: usize) -> bool {
        self.state.phase != Phase::GameComplete
            && self
                .state
                .card_table
                .played_cards()
                .any(|card| card == CardId::VegetableSeller)
            && !self.state.lifecycle_trace.iter().rev().any(|event| {
                event.operation.target == "final-scoring"
                    && event.boundary == Some(Boundary::Before)
            })
            && !self
                .state
                .lifecycle
                .iter()
                .any(|step| matches!(step.effect, LifecycleEffect::ChangeVegetableLoan { .. }))
            && (self.raw_conversion_allowed(player)
                || self.vegetable_loan_before_scoring()
                || (self.state.phase == Phase::Work
                    && self.state.pending.is_none()
                    && self.state.lifecycle.is_empty()))
    }

    fn vegetable_loan_food(&self, player: usize) -> u32 {
        2_u32.saturating_sub(self.vegetable_food_reduction(player))
    }

    pub(crate) fn vegetable_loan_choices(&self, player: usize) -> Vec<Command> {
        if player >= PLAYER_COUNT || !self.vegetable_loan_available(player) {
            return vec![];
        }
        let balance = self.vegetable_loan_balance(player);
        let inventory = &self.state.players[player].inventory;
        let available = inventory.get(&Good::Vegetable).copied().unwrap_or(0);
        let can_borrow = self
            .state
            .card_table
            .rule_source(player, CardId::VegetableSeller)
            .is_some()
            && balance < u32::MAX
            && inventory.get(&Good::Food).copied().unwrap_or(0)
                <= u32::MAX - self.vegetable_loan_food(player);
        std::iter::once(VegetableLoanAction::Borrow)
            .filter(|_| can_borrow)
            .chain(
                (1..=balance.min(available))
                    .filter_map(NonZeroU32::new)
                    .map(|amount| VegetableLoanAction::Repay { amount }),
            )
            .map(|action| Command::VegetableSellerLoan { player, action })
            .collect()
    }

    pub(crate) fn choose_vegetable_loan(
        &mut self,
        player: usize,
        action: VegetableLoanAction,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if !self
            .vegetable_loan_choices(player)
            .contains(&Command::VegetableSellerLoan { player, action })
        {
            return Err(invalid());
        }
        let change = match action {
            VegetableLoanAction::Borrow => VegetableLoanChange::Borrow {
                source: self
                    .state
                    .card_table
                    .rule_source(player, CardId::VegetableSeller)
                    .ok_or_else(invalid)?,
            },
            VegetableLoanAction::Repay { amount } => VegetableLoanChange::Repay { amount },
        };
        let mut steps = VecDeque::new();
        self.queue_vegetable_loan(&mut steps, player, None, change)?;
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        self.refresh_lifecycle_state();
        Ok(())
    }

    fn queue_vegetable_loan(
        &mut self,
        steps: &mut VecDeque<LifecycleStep>,
        player: usize,
        parent: Option<u64>,
        change: VegetableLoanChange,
    ) -> Result<(), RuleError> {
        let name = match change {
            VegetableLoanChange::Borrow { .. } => "goods-convert",
            VegetableLoanChange::Repay { .. } => "goods-pay",
            VegetableLoanChange::Overdue { .. } => "begging-receive",
        };
        let operation = self.operation(name, parent)?;
        Self::queue_operation(
            steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::ChangeVegetableLoan { player, change },
        );
        Ok(())
    }

    pub(crate) fn queue_overdue_vegetable_loans(
        &mut self,
        scoring: &OperationRef,
    ) -> Result<(), RuleError> {
        if !self
            .state
            .card_table
            .played_cards()
            .any(|card| card == CardId::VegetableSeller)
        {
            return Ok(());
        }
        let mut steps = VecDeque::new();
        for offset in 0..PLAYER_COUNT {
            let player = (self.state.round_starting_player + offset) % PLAYER_COUNT;
            if let Some(amount) = NonZeroU32::new(self.vegetable_loan_balance(player)) {
                self.queue_vegetable_loan(
                    &mut steps,
                    player,
                    Some(scoring.event_id),
                    VegetableLoanChange::Overdue { amount },
                )?;
            }
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }

    pub(crate) fn change_vegetable_loan(
        &mut self,
        player: usize,
        change: VegetableLoanChange,
        operation: &OperationRef,
    ) -> Result<Option<u32>, RuleError> {
        check_player(player)?;
        let balance = self.vegetable_loan_balance(player);
        match change {
            VegetableLoanChange::Borrow { source } => {
                if source.user() != player
                    || source.card() != CardId::VegetableSeller
                    || !self.state.card_table.rule_source_live(source)
                    || balance == u32::MAX
                    || operation.target != "goods-convert"
                {
                    return Err(invalid());
                }
                let food = self.vegetable_loan_food(player);
                self.state.players[player]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0)
                    .checked_add(food)
                    .ok_or_else(invalid)?;
                if food > 0 {
                    self.queue_card_receipts(
                        source.card(),
                        source.activation_event_id(),
                        operation.event_id,
                        vec![(player, goods(&[(Good::Food, food)]))],
                        None,
                    )?;
                }
                return Ok(Some(food));
            }
            VegetableLoanChange::Repay { amount } => {
                if amount.get() > balance || operation.target != "goods-pay" {
                    return Err(invalid());
                }
                farm_actions::pay_inventory(
                    &mut self.state.players[player].inventory,
                    &goods(&[(Good::Vegetable, amount.get())]),
                )?;
            }
            VegetableLoanChange::Overdue { amount } => {
                let deadline = self.state.lifecycle_trace.iter().any(|event| {
                    Some(event.operation.event_id) == operation.parent_event_id
                        && event.operation.target == "final-scoring"
                        && event.boundary == Some(Boundary::Before)
                });
                if operation.target != "begging-receive" || !deadline || amount.get() != balance {
                    return Err(invalid());
                }
                self.receive_begging(player, BeggingOrigin::Other, amount.get())?;
            }
        }
        Ok(None)
    }
}
