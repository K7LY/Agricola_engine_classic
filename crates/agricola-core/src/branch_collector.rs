use crate::{CardId, Game, Good, Inventory, Stage, farm::FarmPlan, rounds::LifecycleResult};
use std::borrow::Cow;

pub(crate) fn uses_clay_or_stone(payment: &Inventory) -> bool {
    [Good::Clay, Good::Stone]
        .iter()
        .any(|good| payment.get(good).is_some_and(|&amount| amount > 0))
}

pub(crate) fn for_improvement(card: CardId, payment: &Inventory) -> bool {
    crate::cards::metadata(card).kind != crate::cards::CardKind::Occupation
        && uses_clay_or_stone(payment)
}

pub(crate) fn for_farm_plan(plan: &FarmPlan, payment: &Inventory) -> bool {
    farm_construction(plan) && uses_clay_or_stone(payment)
}

pub(crate) fn farm_construction(plan: &FarmPlan) -> bool {
    matches!(plan, FarmPlan::Renovate { .. })
        || matches!(plan, FarmPlan::Build { rooms, .. } if !rooms.is_empty())
}

pub(crate) fn supply_wood(stock: &mut Inventory) {
    let available = stock.entry(Good::Wood).or_default();
    *available = available.saturating_add(1);
}

pub(crate) fn projected_stock(stock: &Inventory, earns_wood: bool) -> Cow<'_, Inventory> {
    if earns_wood {
        let mut adjusted = stock.clone();
        supply_wood(&mut adjusted);
        Cow::Owned(adjusted)
    } else {
        Cow::Borrowed(stock)
    }
}

impl Game {
    pub(crate) fn branch_collector_active(&self, player: usize) -> bool {
        self.state
            .card_table
            .rule_source(player, CardId::BranchCollector)
            .is_some()
    }

    pub(crate) fn project_branch_collector<'a>(
        &self,
        player: usize,
        stock: &'a Inventory,
        eligible: bool,
    ) -> Cow<'a, Inventory> {
        projected_stock(stock, eligible && self.branch_collector_active(player))
    }

    pub(crate) fn branch_collector_paid_wood(&self, payment_event_id: Option<u64>) -> bool {
        payment_event_id.is_some_and(|payment| {
            self.state.lifecycle_trace.iter().rev().take_while(|event| event.round == self.state.round)
                .any(|event| {
                    event.operation.parent_event_id == Some(payment)
                        && matches!(event.result, Some(LifecycleResult::AbilityReceipt { ref source, .. })
                            if source.card() == CardId::BranchCollector)
                })
        })
    }

    pub(crate) fn branch_collector_payment_ready(&self, player: usize, event_id: u64) -> bool {
        self.branch_collector_active(player)
            && self.state.pending.as_ref().is_some_and(|pending| {
                pending.player == player
                    && match pending.stage {
                        Stage::CardPaymentBody => pending.card_payment_event_id == Some(event_id),
                        Stage::PaymentBody => {
                            pending
                                .farm_trace_operation()
                                .is_some_and(|op| op.event_id == event_id)
                                && !pending
                                    .prior_farm_payments()
                                    .any(|id| self.branch_collector_paid_wood(Some(id)))
                        }
                        _ => false,
                    }
            })
    }
}
