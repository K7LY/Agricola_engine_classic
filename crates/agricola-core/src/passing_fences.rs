//! Passing fence-card payments retain the successful physical play source.
use super::*;
use crate::card_table::CardPlayHistory;
use crate::rounds::{LifecycleEffect, LifecycleSubject};
use std::collections::VecDeque;
impl Game {
    fn fenced_opponents(&self, owner: usize) -> Vec<usize> {
        self.state
            .players
            .iter()
            .enumerate()
            .filter_map(|(player, state)| {
                (player != owner && !state.farm.fences().is_empty()).then_some(player)
            })
            .collect()
    }
    pub(crate) fn immediate_player_fees_affordable(
        &self,
        player: usize,
        card: CardId,
        stock: &Inventory,
        card_cost: &Inventory,
        village_school: bool,
        willow: u32,
    ) -> bool {
        if card != CardId::Hammer {
            return true;
        }
        let mut remaining = stock.clone();
        let recipients = self.fenced_opponents(player).len() as u32;
        let fees = goods(&[(Good::Wood, recipients.saturating_sub(willow))]);
        farm_actions::pay_inventory(&mut remaining, card_cost).is_ok()
            && (farm_actions::affordable(&remaining, &fees)
                || village_school
                    && crate::village_school::fund_one_shortage(&remaining, &fees).is_some())
    }
    pub(crate) fn validate_immediate_player_transfer(
        &self,
        source: CardPlayHistory,
        recipient: usize,
    ) -> Result<(), RuleError> {
        check_player(recipient)?;
        if source.card != CardId::Hammer
            || source.owner == recipient
            || !self
                .state
                .card_table
                .successful_plays()
                .any(|played| played == source)
            || self
                .state
                .card_table
                .rule_source(source.owner, source.card)
                .is_none_or(|active| active.activation_event_id() != source.event_id)
        {
            return Err(RuleError::InvalidDecision(
                "immediate player payment lost its actual play source".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn queue_fenced_opponent_payments(
        &mut self,
        source: CardPlayHistory,
        pending: &Pending,
    ) -> Result<(), RuleError> {
        let recipients = self.fenced_opponents(source.owner);
        let amount = goods(&[(Good::Wood, 1)]);
        if !self.immediate_player_fees_affordable(
            source.owner,
            source.card,
            &self.state.players[source.owner].inventory,
            &Inventory::new(),
            self.village_school_source(source.owner, Some(pending), None)
                .is_some(),
            self.willow_stock(source.owner, Some(pending)),
        ) {
            return Err(RuleError::InsufficientGoods);
        }
        let mut steps = VecDeque::new();
        for recipient in recipients {
            self.validate_immediate_player_transfer(source, recipient)?;
            let payment = self.operation("goods-pay", Some(source.event_id))?;
            let begin = steps.len();
            Self::queue_operation(
                &mut steps,
                self.state.phase,
                self.state.round,
                &payment,
                Some(source.owner),
                LifecycleEffect::PayImmediateCardPlayer {
                    source,
                    recipient,
                    goods: amount.clone(),
                },
            );
            for step in steps.iter_mut().skip(begin) {
                step.event.action_cause = pending.action_cause();
                step.event.subject = Some(LifecycleSubject::ImmediateCardPlayerPayment {
                    source,
                    recipient,
                    goods: amount.clone(),
                });
            }
            let receive = self.operation("goods-receive", Some(payment.event_id))?;
            let bundle_id = self.allocate_id()?;
            let begin = steps.len();
            Self::queue_operation(
                &mut steps,
                self.state.phase,
                self.state.round,
                &receive,
                Some(recipient),
                LifecycleEffect::ReceiveImmediateCardPlayer {
                    source,
                    recipient,
                    goods: amount.clone(),
                    bundle_id,
                },
            );
            for step in steps.iter_mut().skip(begin) {
                step.event.action_cause = pending.action_cause();
                step.event.subject = Some(LifecycleSubject::ImmediateCardReceipt {
                    bundle_id,
                    card: source.card,
                    activation_event_id: source.event_id,
                    from: GoodsSource::PlayerStock {
                        player: source.owner,
                    },
                    goods: amount.clone(),
                });
            }
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        self.refresh_lifecycle_state();
        Ok(())
    }
}
