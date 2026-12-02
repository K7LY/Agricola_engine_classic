//! Scheduled vegetables belong to their future round until the owner converts them.
use crate::card_table::{ReservationBatch, ReservationStatus};
use crate::cards::{ReservationResolution, ScheduleRepeat, ScheduledReceipt};
use crate::*;

pub(crate) fn future_wine_rounds(round: u8) -> std::ops::RangeInclusive<u8> {
    round.saturating_add(1)..=14
}

pub(crate) fn wine_payload_valid(card: CardId, goods: &Inventory) -> bool {
    card == CardId::WineCloset
        && goods.len() == 1
        && matches!(goods.get(&Good::Vegetable), Some(1 | 2))
}

pub(crate) fn wine_conversion(vegetables: u32, bonus_points: u32) -> (Inventory, Inventory) {
    (
        goods(&[(Good::Vegetable, vegetables)]),
        goods(&[(Good::Food, 2 * (vegetables - bonus_points))]),
    )
}

fn invalid() -> RuleError {
    RuleError::InvalidDecision("Wine Closet reservation changed".into())
}

impl Game {
    pub(crate) fn schedule_wine(
        &mut self,
        player: usize,
        due: u8,
        source: &AbilityReceiptSource,
        operation: &OperationRef,
    ) -> Result<LifecycleResult, RuleError> {
        if source.card() != CardId::WineCloset
            || !self.ability_payment_active(player, source)
            || !future_wine_rounds(self.state.round).contains(&due)
            || operation.target != "wine-reserve"
            || operation.parent_event_id != Some(source.trigger_event_id)
        {
            return Err(invalid());
        }
        let vegetables = if due - self.state.round >= 5 { 2 } else { 1 };
        let mut stock = self.state.players[player].inventory.clone();
        farm_actions::pay_inventory(&mut stock, &goods(&[(Good::Vegetable, 1)]))?;
        let ids = self
            .state
            .card_table
            .create_reservations(ReservationBatch {
                owner: player,
                source: source.card(),
                source_activation_event_id: source.activation_event_id(),
                cause_event_id: operation.event_id,
                created_round: self.state.round,
                receipts: vec![ScheduledReceipt {
                    round: due,
                    goods: goods(&[(Good::Vegetable, vegetables)]),
                    resolution: ReservationResolution::MatureWine,
                }],
                repeat: ScheduleRepeat::PerTrigger,
            })
            .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
        let [reservation_id] = ids.as_slice() else {
            return Err(invalid());
        };
        self.state.players[player].inventory = stock;
        Ok(LifecycleResult::WineScheduled {
            reservation_id: *reservation_id,
            due,
            vegetables,
        })
    }

    pub(crate) fn mature_wine(
        &mut self,
        player: usize,
        source: AbilityReceiptSource,
        bonus_points: u32,
        operation: &OperationRef,
    ) -> Result<LifecycleResult, RuleError> {
        let BoundaryKey::Reservation { id } = source.key else {
            return Err(invalid());
        };
        if source.card() != CardId::WineCloset
            || !self.ability_payment_active(player, &source)
            || self.state.round_context.round_id != source.trigger_event_id
            || operation.target != "goods-convert"
            || operation.parent_event_id != Some(source.trigger_event_id)
        {
            return Err(invalid());
        }
        let reservation = self
            .state
            .card_table
            .reservations()
            .find(|reservation| {
                reservation.id == id
                    && reservation.resolution == ReservationResolution::MatureWine
                    && reservation.status == ReservationStatus::Pending
                    && reservation.round == self.state.round
                    && wine_payload_valid(reservation.source, &reservation.goods)
            })
            .ok_or_else(invalid)?;
        let vegetables = reservation.goods[&Good::Vegetable];
        if bonus_points > vegetables {
            return Err(invalid());
        }
        let (input, output) = wine_conversion(vegetables, bonus_points);
        let mut stock = self.state.players[player].inventory.clone();
        if let Some(&food) = output.get(&Good::Food) {
            let held = stock.entry(Good::Food).or_default();
            *held = held.checked_add(food).ok_or_else(invalid)?;
        }
        self.state
            .card_table
            .complete_reservation(id, self.state.round)
            .map_err(|error| RuleError::InvalidDecision(error.to_string()))?
            .ok_or_else(invalid)?;
        self.state.players[player].inventory = stock;
        Ok(LifecycleResult::AbilityConversion {
            bonus_points,
            source,
            input,
            output,
            transfer_target: GoodsSource::GeneralStock,
        })
    }
}
