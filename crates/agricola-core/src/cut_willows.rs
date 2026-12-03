use super::*;
use crate::{card_table::PreparedPlay, stored_goods::StoredGoodChange};

impl Game {
    pub(crate) fn willow_stock(&self, player: usize, pending: Option<&Pending>) -> u32 {
        let Some(source) = self.stored_good_source(player, CardId::CutWillows) else {
            return 0;
        };
        let person_acts = match pending {
            Some(p) => {
                p.player == player
                    && p.worker_action().is_some_and(|action| {
                        action.player == player
                            && matches!(action.worker, WorkerRef::Family { .. })
                            && (action.action_use.placement.is_some()
                                || action.action_use.movement.is_some())
                    })
            }
            None => {
                self.state.phase == Phase::Work
                    && self.state.current_player == Some(player)
                    && self.has_available_family(player)
            }
        };
        if person_acts && self.state.card_table.effect_is_active(source.card) {
            self.stored_good_remaining(source, Good::Wood)
        } else {
            0
        }
    }

    pub(crate) fn paid_willow_wood(&self, payer: usize, payment: Option<u64>) -> bool {
        let Some(payment) = payment else {
            return false;
        };
        self.state
            .lifecycle_trace
            .iter()
            .rev()
            .take_while(|event| {
                event.round == self.state.round
                    && !(event.operation.event_id == payment
                        && event.boundary == Some(Boundary::Before))
            })
            .any(|event| {
                event.actor == Some(payer)
                    && event.boundary.is_none()
                    && matches!(
                    &event.result, Some(LifecycleResult::StoredGoodChange {
                        source, good: Good::Wood, amount: 1,
                        change: StoredGoodChange::TriggeredSupplyReturn { trigger_event_id, .. },
                    }) if source.card == CardId::CutWillows && *trigger_event_id == payment)
            })
    }

    pub(crate) fn willow_offer(&self, player: usize, event_id: u64) -> Option<bool> {
        let pending = self.state.pending.as_ref()?;
        if self.willow_stock(player, Some(pending)) == 0
            || self.paid_willow_wood(player, Some(event_id))
        {
            return None;
        }
        let (mut cost, _) =
            self.current_material_payment(player, pending, event_id, CardId::CutWillows)?;
        self.apply_village_school_discount(player, Some(event_id), &mut cost)
            .ok()?;
        if cost.get(&Good::Wood).copied().unwrap_or(0) == 0 {
            return None;
        }
        let funded = self.pitchfork_stock(
            player,
            &self.state.players[player].inventory,
            pending
                .farm_fact()
                .is_some_and(|fact| crate::pitchfork::supports(&fact.plan)),
        );
        let held = funded.as_ref();
        let can_skip = farm_actions::affordable(held, &cost)
            && self.following_farm_payments_fit(
                pending,
                held,
                &cost,
                self.willow_stock(player, Some(pending)),
                self.village_school_source(player, Some(pending), None)
                    .is_some(),
            );
        Some(!can_skip)
    }

    pub(crate) fn personal_wood_payment(
        &self,
        player: usize,
        payment: Option<u64>,
        mut cost: Inventory,
    ) -> Result<Inventory, RuleError> {
        if self.paid_willow_wood(player, payment) && !village_school::reduce(&mut cost, Good::Wood)
        {
            return Err(RuleError::InvalidDecision(
                "stored wood has no matching payment".into(),
            ));
        }
        Ok(cost)
    }
}

/// Only the requested Wood debit changes. Possession prerequisites and the recorded price
/// still use the family’s actual supply and the improvement’s full quote.
pub(crate) fn personal_card_quote(
    plan: &PreparedPlay,
    willow: bool,
) -> std::borrow::Cow<'_, PreparedPlay> {
    if willow && plan.quote().pay.contains_key(&Good::Wood) {
        let mut personal = plan.clone();
        personal.use_stored_wood_for_stock_check();
        std::borrow::Cow::Owned(personal)
    } else {
        std::borrow::Cow::Borrowed(plan)
    }
}

pub(crate) fn project_material_payment(
    stock: &Inventory,
    cost: &mut Inventory,
    willow: &mut u32,
    school: &mut bool,
) -> bool {
    if *willow > 0 && cost.get(&Good::Wood).copied().unwrap_or(0) > 0 {
        village_school::reduce(cost, Good::Wood);
        *willow -= 1;
    }
    if *school && let Some(good) = village_school::fund_one_shortage(stock, cost) {
        village_school::reduce(cost, good);
        *school = false;
    }
    farm_actions::affordable(stock, cost)
}
