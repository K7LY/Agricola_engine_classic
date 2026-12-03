//! Returning personal goods is a source-authorized payment at an existing decision.
use crate::occupation_sources::RuleSource;
use crate::rounds::{LifecycleEffect, LifecycleSubject};
use crate::*;
use std::collections::VecDeque;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalReturnDomain {
    pub player: usize,
    pub source: RuleSource,
    pub maximums: Inventory,
    pub truncated: bool,
}
fn returnable_goods(card: CardId) -> &'static [Good] {
    match card {
        CardId::Pilgrim => &[
            Good::Wood,
            Good::Clay,
            Good::Reed,
            Good::Stone,
            Good::Grain,
            Good::Vegetable,
        ],
        CardId::Stockpile => &[Good::Food],
        _ => &[],
    }
}

impl Game {
    pub(crate) fn personal_return_window(&self, actions: &[Command]) -> bool {
        if self.state.phase == Phase::GameComplete
            || !(0..PLAYER_COUNT).any(|player| {
                self.personal_return_sources(player).next().is_some()
                    || self.choir_boy_return_source(player).is_some()
            })
            || self.state.lifecycle.iter().any(|step| {
                matches!(
                    step.effect,
                    LifecycleEffect::ReturnPersonalGood { .. }
                        | LifecycleEffect::ReturnChoirBoyResource { .. }
                )
            })
            || self
                .state
                .lifecycle
                .front()
                .is_some_and(|step| step.event.operation.target == "goods-pay")
            || {
                let mut pending = self.state.pending.as_ref();
                let mut payment = false;
                while let Some(action) = pending {
                    payment |= matches!(
                        action.stage,
                        Stage::PaymentBefore
                            | Stage::PaymentBody
                            | Stage::PaymentAfter
                            | Stage::CardPaymentBefore
                            | Stage::CardPaymentBody
                            | Stage::CardPaymentAfter
                    );
                    pending = action.suspended_pending.as_deref();
                }
                payment
            }
            || self.personal_return_payment_timing_active()
            || self.resolving_breeding()
        {
            return false;
        }
        if !matches!(actions, [] | [Command::Advance]) {
            return true;
        }
        self.state.phase == Phase::RoundStart
            && self.state.lifecycle.front().is_some_and(|step| {
                step.event.operation.target == "round"
                    && (step.event.boundary == Some(Boundary::Start)
                        || step.event.boundary == Some(Boundary::Before)
                            && (0..PLAYER_COUNT).any(|player| {
                                self.state
                                    .card_table
                                    .rule_source(player, CardId::Stockpile)
                                    .is_some()
                            }))
            })
    }
    fn personal_return_sources(&self, player: usize) -> impl Iterator<Item = RuleSource> + '_ {
        [CardId::Pilgrim, CardId::Stockpile]
            .into_iter()
            .filter_map(move |card| {
                let source = self.state.card_table.rule_source(player, card)?;
                self.state
                    .card_table
                    .rule_source_live(source)
                    .then_some(source)
            })
    }
    fn personal_return_available(&self, player: usize, good: Good) -> u32 {
        if good == Good::Food {
            return self.unreserved_action_food(player);
        }
        let stock = self.state.players[player]
            .inventory
            .get(&good)
            .copied()
            .unwrap_or(0);
        if good == Good::Grain {
            stock.saturating_sub(self.reserved_forced_baking_grain(player))
        } else {
            stock
        }
    }
    fn personal_return_payment(
        &self,
        player: usize,
        source: RuleSource,
        good: Good,
        amount: u32,
    ) -> bool {
        amount > 0
            && returnable_goods(source.card()).contains(&good)
            && self
                .personal_return_sources(player)
                .any(|candidate| candidate == source)
            && self.personal_return_available(player, good) >= amount
    }
    pub(crate) fn personal_return_choices(&self, player: usize, window: bool) -> Vec<Command> {
        if !window || self.state.card_table.owned(player).is_err() {
            return vec![];
        }
        let mut choices = Vec::new();
        for source in self.personal_return_sources(player) {
            for &good in returnable_goods(source.card()) {
                let count = self.personal_return_available(player, good);
                let amounts: Vec<u32> = if count <= 8 {
                    (1..=count).collect()
                } else if good == Good::Food {
                    vec![1, count - 5, count - 3, count - 1, count]
                } else {
                    vec![1, count]
                };
                choices.extend(
                    amounts
                        .into_iter()
                        .map(|amount| Command::ReturnPersonalGood {
                            player,
                            source,
                            good,
                            amount,
                        }),
                );
            }
        }
        choices
    }
    pub(crate) fn personal_return_domain(
        &self,
        viewer: usize,
        actions: &[Command],
    ) -> Option<PersonalReturnDomain> {
        let source = actions.iter().find_map(|action| match action {
            Command::ReturnPersonalGood { player, source, .. } if *player == viewer => {
                Some(*source)
            }
            _ => None,
        })?;
        let maximums: Inventory = returnable_goods(source.card())
            .iter()
            .copied()
            .filter_map(|good| {
                let count = self.personal_return_available(viewer, good);
                (count > 0 && self.personal_return_payment(viewer, source, good, count))
                    .then_some((good, count))
            })
            .collect();
        let truncated = maximums.values().any(|&amount| amount > 8);
        Some(PersonalReturnDomain {
            player: viewer,
            source,
            maximums,
            truncated,
        })
    }
    fn choir_boy_return_source(&self, player: usize) -> Option<Option<RuleSource>> {
        let card = CardId::ChoirBoy;
        if let Some(source) = self.state.card_table.rule_source(player, card) {
            Some(Some(source))
        } else {
            self.state
                .card_table
                .hand(player)
                .ok()?
                .contains(&card)
                .then_some(None)
        }
    }

    pub(crate) fn choir_boy_return_choices(&self, player: usize, window: bool) -> Vec<Command> {
        if !window || self.choir_boy_return_source(player).is_none() {
            return vec![];
        }
        [Good::Wood, Good::Clay, Good::Reed, Good::Stone]
            .into_iter()
            .flat_map(|good| {
                let count = self.personal_return_available(player, good);
                let amounts: Vec<_> = if count > 8 {
                    vec![1, count]
                } else {
                    (1..=count).collect()
                };
                amounts
                    .into_iter()
                    .map(move |amount| Command::ReturnChoirBoyResource {
                        player,
                        good,
                        amount,
                    })
            })
            .collect()
    }

    pub(crate) fn return_choir_boy_resource(
        &mut self,
        player: usize,
        good: Good,
        amount: u32,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let source = self.choir_boy_return_source(player).ok_or_else(|| {
            RuleError::InvalidDecision("Choir Boy is unavailable to this player".into())
        })?;
        if !self.personal_return_window(&self.active_decision_actions())
            || !cards::is_building_resource(good)
            || amount == 0
            || self.personal_return_available(player, good) < amount
        {
            return Err(RuleError::InvalidDecision(
                "building material return is unavailable".into(),
            ));
        }
        self.begin_conversion_attempt(player);
        let operation = self.operation("goods-pay", source.map(RuleSource::activation_event_id))?;
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::ReturnChoirBoyResource {
                player,
                source,
                good,
                amount,
            },
        );
        if self.state.lifecycle.is_empty() && self.state.pending.is_none() {
            queue.push_back(LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &operation,
                None,
                None,
                LifecycleEffect::RestoreDecisionPlayer {
                    player: self.state.current_player,
                },
            ));
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        self.refresh_lifecycle_state();
        Ok(())
    }

    pub(crate) fn return_choir_boy_resource_body(
        &mut self,
        player: usize,
        source: Option<RuleSource>,
        good: Good,
        amount: u32,
    ) -> Result<Inventory, RuleError> {
        if self.choir_boy_return_source(player) != Some(source)
            || !cards::is_building_resource(good)
            || amount == 0
        {
            return Err(RuleError::InvalidDecision(
                "building material return source changed".into(),
            ));
        }
        let payment = goods(&[(good, amount)]);
        farm_actions::pay_inventory(&mut self.state.players[player].inventory, &payment)?;
        Ok(payment)
    }

    pub(crate) fn return_personal_good(
        &mut self,
        player: usize,
        source: RuleSource,
        good: Good,
        amount: u32,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if !self.personal_return_window(&self.active_decision_actions())
            || !self.personal_return_payment(player, source, good, amount)
        {
            return Err(RuleError::InvalidDecision(
                "personal-stock return is unavailable".into(),
            ));
        }
        self.begin_conversion_attempt(player);
        let operation = self.operation("goods-pay", Some(source.physical().activation_event_id))?;
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::ReturnPersonalGood {
                player,
                source,
                good,
                amount,
            },
        );
        for step in &mut queue {
            step.event.subject = Some(LifecycleSubject::PersonalStockReturn {
                source,
                goods: goods(&[(good, amount)]),
            });
        }
        if self.state.lifecycle.is_empty() && self.state.pending.is_none() {
            queue.push_back(LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &operation,
                None,
                None,
                LifecycleEffect::RestoreDecisionPlayer {
                    player: self.state.current_player,
                },
            ));
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn return_personal_good_body(
        &mut self,
        player: usize,
        source: RuleSource,
        good: Good,
        amount: u32,
        _operation: &OperationRef,
    ) -> Result<(), RuleError> {
        if !self.personal_return_payment(player, source, good, amount) {
            return Err(RuleError::InvalidDecision(
                "personal-stock return source or payment changed".into(),
            ));
        }
        let returned = goods(&[(good, amount)]);
        farm_actions::pay_inventory(&mut self.state.players[player].inventory, &returned)?;
        Ok(())
    }
}
