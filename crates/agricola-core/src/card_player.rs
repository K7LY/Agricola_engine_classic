use super::*;
use crate::occupation_sources::RuleSource;

pub(crate) const MATERIALS: [Good; 4] = [Good::Wood, Good::Clay, Good::Reed, Good::Stone];

impl Game {
    pub(crate) fn rotate_card_player(&mut self) -> Result<(), RuleError> {
        let table = &self.state.card_table;
        let card = CardId::CardPlayer;
        if table.effect_is_active(card)
            && let Some(source) =
                (0..PLAYER_COUNT).find_map(|owner| table.physical_rule_source(owner, card))
        {
            self.record_source_use(RuleSource::Physical { source }.use_key(), None)?;
        }
        Ok(())
    }

    fn card_player_sides(&self, player: usize) -> Option<(RuleSource, Good, Good)> {
        let table = &self.state.card_table;
        if !table.effect_is_active(CardId::CardPlayer) {
            return None;
        }
        let source = table.rule_source(player, CardId::CardPlayer)?;
        let physical = RuleSource::Physical {
            source: source.physical(),
        };
        let top = self.source_uses(physical.use_key()) as usize % MATERIALS.len();
        Some((
            source,
            MATERIALS[top],
            MATERIALS[(top + MATERIALS.len() - 1) % MATERIALS.len()],
        ))
    }

    pub(crate) fn reduce_card_player_board_receipt(
        &self,
        pending: &mut Pending,
        received: &mut Inventory,
    ) -> Result<(), RuleError> {
        let Some((_, _, bottom)) = self.card_player_sides(pending.player) else {
            return Ok(());
        };
        if received.get(&bottom).copied().unwrap_or(0) > 0 {
            let unit = goods(&[(bottom, 1)]);
            farm_actions::pay_inventory(received, &unit)?;
            farm_actions::pay_inventory(&mut pending.bundles[pending.receive_index].goods, &unit)?;
        }
        Ok(())
    }

    pub(crate) fn card_player_extra(
        &mut self,
        player: usize,
        receipt: &Inventory,
        cause: Option<ActionUseCause>,
        parent: u64,
    ) -> Result<(), RuleError> {
        let Some((source, top, _)) = self.card_player_sides(player) else {
            return Ok(());
        };
        if receipt.get(&top).copied().unwrap_or(0) > 0 {
            self.queue_card_receipts(
                CardId::CardPlayer,
                source.physical().activation_event_id,
                parent,
                vec![(player, goods(&[(top, 1)]))],
                cause,
            )?;
        }
        Ok(())
    }

    pub(crate) fn card_player_board_bonus(&mut self, pending: &Pending) -> Result<(), RuleError> {
        if !self.state.card_table.effect_is_active(CardId::CardPlayer) {
            return Ok(());
        }
        let operation = pending.bundles[pending.receive_index].receive_event_id;
        let goods = self
            .state
            .trace
            .iter()
            .rev()
            .find(|entry| {
                entry.stage == Stage::GoodsReceiveBody
                    && entry
                        .operation
                        .as_ref()
                        .is_some_and(|op| op.event_id == operation)
            })
            .and_then(|entry| entry.goods.first())
            .map(|bundle| bundle.goods.clone());
        if let Some(goods) = goods {
            self.card_player_extra(pending.player, &goods, pending.action_cause(), operation)?;
        }
        Ok(())
    }

    pub(crate) fn reduce_card_player_lifecycle_receipt(
        &mut self,
        event: &LifecycleEvent,
        received_before: Option<&(Inventory, Option<ActionAdvanceStatus>)>,
    ) -> Result<(), RuleError> {
        let Some(player) = event.actor else {
            return Ok(());
        };
        let Some((source, _, bottom)) = self.card_player_sides(player) else {
            return Ok(());
        };
        let Some(receipt) = event.receipt_fact() else {
            return Ok(());
        };
        if matches!(
            receipt.cause,
            cards::GoodsReceiptCause::Card {
                card: CardId::CardPlayer
            }
        ) || receipt.goods.get(&bottom).copied().unwrap_or(0) == 0
        {
            return Ok(());
        }
        let unit = goods(&[(bottom, 1)]);
        farm_actions::pay_inventory(&mut self.state.players[player].inventory, &unit)?;
        if let Some((previous, advance_before)) = received_before
            && let Some(action) = self
                .state
                .pending
                .as_mut()
                .and_then(Pending::worker_action_mut)
            && action.player == player
            && action.action_cause() == event.action_cause
            && action
                .action_use
                .received
                .get(&bottom)
                .copied()
                .unwrap_or(0)
                > previous.get(&bottom).copied().unwrap_or(0)
        {
            farm_actions::pay_inventory(&mut action.action_use.received, &unit)?;
            if let (Some(ActionAdvanceStatus::Provisional { .. }), Some(advance)) =
                (advance_before, &mut action.receipt_advance)
                && ![Good::Wood, Good::Reed, Good::Clay]
                    .iter()
                    .any(|good| action.action_use.received.get(good) > previous.get(good))
            {
                advance.status = advance_before.expect("previous provisional advance");
            }
        }
        let operation = self.operation("material-return", Some(event.operation.event_id))?;
        self.state.lifecycle_trace.push(LifecycleEvent {
            action_cause: event.action_cause,
            operation,
            boundary: None,
            round: event.round,
            actor: Some(player),
            subject: None,
            result: Some(LifecycleResult::CardPlayerReturn {
                source,
                good: bottom,
            }),
        });
        Ok(())
    }

    pub(crate) fn returned_receipt_material(&self, operation: u64) -> Option<Good> {
        if self
            .state
            .card_table
            .activation(CardId::CardPlayer)
            .is_none()
        {
            return None;
        }
        self.state.lifecycle_trace.iter().rev().find_map(|event| {
            if event.operation.parent_event_id != Some(operation) {
                return None;
            }
            match event.result {
                Some(LifecycleResult::CardPlayerReturn { good, .. }) => Some(good),
                _ => None,
            }
        })
    }
}
