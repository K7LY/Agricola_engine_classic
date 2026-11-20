//! Secret commitments share one scheduled lot; goods move after all bids reveal.
use crate::{
    card_table::ReservationStatus, occupation_sources::RuleSource, rounds::LifecycleEffect, *,
};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuctionRef {
    pub reservation_id: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Auction {
    pub reservation_id: u64,
    pub bids: [Option<u32>; PLAYER_COUNT],
}

impl Auction {
    pub(crate) fn new(reservation_id: u64) -> Self {
        Self {
            reservation_id,
            bids: [None; PLAYER_COUNT],
        }
    }
    pub(crate) fn actor(&self, starting_player: usize) -> Option<usize> {
        (0..PLAYER_COUNT)
            .map(|offset| (starting_player + offset) % PLAYER_COUNT)
            .find(|&player| self.bids[player].is_none())
    }
    fn winner(&self, starting_player: usize) -> Option<usize> {
        if self.bids.iter().any(Option::is_none) {
            return None;
        }
        let high = self.bids.iter().flatten().copied().max()?;
        (0..PLAYER_COUNT)
            .map(|offset| (starting_player + offset) % PLAYER_COUNT)
            .find(|&player| self.bids[player] == Some(high))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuctionObservation {
    pub auction: AuctionRef,
    pub source_card: CardId,
    pub owner: usize,
    pub goods: Inventory,
    pub submitted: [bool; PLAYER_COUNT],
    pub player: usize,
    pub own_bid: Option<u32>,
    pub maximum_bid: u32,
}

fn invalid(message: &str) -> RuleError {
    RuleError::InvalidDecision(message.into())
}

impl Game {
    pub(crate) fn pending_secret_bid(&self, decision: Option<&RecordDecision>) -> bool {
        let Some(step) = self.state.lifecycle.front() else {
            return false;
        };
        let (LifecycleEffect::AwaitAuction { auction }
        | LifecycleEffect::CompleteAuction { auction }) = &step.effect
        else {
            return false;
        };
        let Some(reservation) = self
            .state
            .card_table
            .reservations()
            .find(|r| r.id == auction.reservation_id)
        else {
            return false;
        };
        matches!(decision, Some(RecordDecision::BidAuction { source_card, source_schedule_ordinal, target_round, .. }) if *source_card == reservation.source && *source_schedule_ordinal == reservation.source_schedule_ordinal && *target_round == reservation.round)
    }
    pub(crate) fn secret_auction_waiting(&self) -> bool {
        self.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                LifecycleEffect::AwaitAuction { .. } | LifecycleEffect::CompleteAuction { .. }
            )
        })
    }
    pub(crate) fn active_auction(&self) -> Option<&Auction> {
        match &self.state.lifecycle.front()?.effect {
            LifecycleEffect::AwaitAuction { auction } => Some(auction),
            _ => None,
        }
    }
    pub(crate) fn auction_observation(&self, viewer: usize) -> Option<AuctionObservation> {
        let auction = self.active_auction()?;
        let reservation = self
            .state
            .card_table
            .reservations()
            .find(|r| r.id == auction.reservation_id)?;
        Some(AuctionObservation {
            auction: AuctionRef {
                reservation_id: auction.reservation_id,
            },
            source_card: reservation.source,
            owner: reservation.owner,
            goods: reservation.goods.clone(),
            submitted: auction.bids.map(|bid| bid.is_some()),
            player: auction.actor(self.state.round_starting_player)?,
            own_bid: auction.bids[viewer],
            maximum_bid: self.auction_available_food(viewer),
        })
    }
    pub(crate) fn auction_choices(&self) -> Vec<Command> {
        let Some(auction) = self.active_auction() else {
            return vec![];
        };
        let Some(player) = auction.actor(self.state.round_starting_player) else {
            return vec![];
        };
        let food = self.auction_available_food(player);
        (0..=food)
            .map(|food| Command::BidAuction {
                player,
                auction: AuctionRef {
                    reservation_id: auction.reservation_id,
                },
                food,
            })
            .collect()
    }
    pub(crate) fn bid_auction(
        &mut self,
        player: usize,
        reference: AuctionRef,
        food: u32,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let auction = self
            .active_auction()
            .ok_or_else(|| invalid("auction is not awaiting bids"))?;
        if auction.reservation_id != reference.reservation_id
            || auction.actor(self.state.round_starting_player) != Some(player)
        {
            return Err(invalid("stale auction or wrong bidder"));
        }
        if food > self.auction_available_food(player) {
            return Err(RuleError::InsufficientGoods);
        }
        self.begin_attempt(player);
        let LifecycleEffect::AwaitAuction { auction } =
            &mut self.state.lifecycle.front_mut().unwrap().effect
        else {
            unreachable!()
        };
        auction.bids[player] = Some(food);
        if auction.bids.iter().all(Option::is_some) {
            let auction = auction.clone();
            self.state.lifecycle.front_mut().unwrap().effect =
                LifecycleEffect::CompleteAuction { auction };
        }
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn valid_auction_receipt(
        &self,
        player: usize,
        source: &AbilityReceiptSource,
        from: &GoodsSource,
        goods: &Inventory,
    ) -> bool {
        let abilities::BoundaryKey::Reservation { id } = source.key else {
            return false;
        };
        let Some(reservation) = self.state.card_table.reservations().find(|r| {
            r.id == id
                && r.round == self.state.round
                && r.status == ReservationStatus::Completed
                && r.resolution == cards::ReservationResolution::Auction
                && source.source
                    == (RuleSource::Physical {
                        source: crate::occupation_sources::PhysicalRuleSource {
                            card: r.source,
                            owner: r.owner,
                            activation_event_id: r.source_activation_event_id,
                        },
                    })
        }) else {
            return false;
        };
        self.state.lifecycle_trace.iter().any(|event| {
            let Some(LifecycleResult::Auction {
                reservation_id,
                bids,
                winner,
                owner,
                goods: lot,
            }) = &event.result else {
                return false;
            };
            if event.boundary.is_some()
                || event.operation.event_id != source.trigger_event_id
                || *reservation_id != id
                || *winner >= PLAYER_COUNT
                || *owner != reservation.owner
                || *lot != reservation.goods
            {
                return false;
            }
            let price = bids[*winner];
            let payment = crate::goods(&[(Good::Food, price)]);
            let paid = price == 0 || self.state.lifecycle_trace.iter().any(|payment_event| {
                payment_event.boundary.is_none()
                    && payment_event.operation.parent_event_id == Some(source.trigger_event_id)
                    && payment_event.actor == Some(*winner)
                    && matches!(&payment_event.result, Some(LifecycleResult::Payment { goods }) if *goods == payment)
            });
            paid && ((player == *winner && *from == GoodsSource::GeneralStock && *goods == *lot)
                || (*winner != *owner
                    && player == *owner
                    && price > 0
                    && *from == (GoodsSource::PlayerStock { player: *winner })
                    && *goods == payment))
        })
    }

    pub(crate) fn complete_auction(
        &mut self,
        auction: Auction,
        operation: &OperationRef,
    ) -> Result<LifecycleResult, RuleError> {
        let winner = auction
            .winner(self.state.round_starting_player)
            .ok_or_else(|| invalid("auction needs all bids"))?;
        let reservation = self
            .state
            .card_table
            .reservations()
            .find(|r| {
                r.id == auction.reservation_id
                    && r.round == self.state.round
                    && r.status == ReservationStatus::Pending
                    && r.resolution == cards::ReservationResolution::Auction
            })
            .cloned()
            .ok_or_else(|| invalid("auction lost its scheduled lot"))?;
        let bids = auction.bids.map(|bid| bid.expect("all bids committed"));
        let cost = if bids[winner] == 0 {
            Inventory::new()
        } else {
            goods(&[(Good::Food, bids[winner])])
        };
        if bids[winner] > self.auction_available_food(winner) {
            return Err(RuleError::InsufficientGoods);
        }
        let source = AbilityReceiptSource {
            key: abilities::BoundaryKey::Reservation { id: reservation.id },
            source: self
                .state
                .card_table
                .rule_source(reservation.owner, reservation.source)
                .ok_or_else(|| invalid("auction lost its physical source"))?,
            trigger_event_id: operation.event_id,
        };
        self.undo = None;
        let mut steps = VecDeque::new();
        if !cost.is_empty() {
            let pay = self.operation("goods-pay", Some(operation.event_id))?;
            Self::queue_operation(
                &mut steps,
                self.state.phase,
                self.state.round,
                &pay,
                Some(winner),
                LifecycleEffect::PayAuction {
                    reservation_id: reservation.id,
                    player: winner,
                    goods: cost.clone(),
                },
            );
        }
        let receipts = [
            (
                reservation.owner,
                cost,
                GoodsSource::PlayerStock { player: winner },
            ),
            (winner, reservation.goods.clone(), GoodsSource::GeneralStock),
        ];
        for (player, goods, from) in receipts {
            if goods.is_empty()
                || (player == reservation.owner
                    && from == (GoodsSource::PlayerStock { player: winner })
                    && winner == reservation.owner)
            {
                continue;
            }
            let receive = self.operation("goods-receive", Some(operation.event_id))?;
            let bundle_id = self.allocate_id()?;
            let first = steps.len();
            Self::queue_operation(
                &mut steps,
                self.state.phase,
                self.state.round,
                &receive,
                Some(player),
                LifecycleEffect::ReceiveAbility {
                    from: from.clone(),
                    player,
                    bundle_id,
                    source: source.clone(),
                    goods: goods.clone(),
                },
            );
            for step in steps.iter_mut().skip(first) {
                step.event.subject = Some(rounds::LifecycleSubject::AbilityReceipt {
                    bundle_id,
                    source: source.clone(),
                    from: from.clone(),
                    goods: goods.clone(),
                });
            }
        }
        self.state
            .card_table
            .complete_reservation(reservation.id, self.state.round)
            .map_err(|e| invalid(&e.to_string()))?;
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(LifecycleResult::Auction {
            reservation_id: reservation.id,
            bids,
            winner,
            owner: reservation.owner,
            goods: reservation.goods,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn g_auctioneer_ties_follow_round_start_order_including_zero_bids() {
        for start in 0..PLAYER_COUNT {
            let mut auction = Auction::new(1);
            assert_eq!(auction.actor(start), Some(start));
            assert_eq!(auction.winner(start), None);
            auction.bids = [Some(0); PLAYER_COUNT];
            assert_eq!(auction.winner(start), Some(start));
            auction.bids = [Some(2), Some(3), Some(1), Some(3), Some(2)];
            assert_eq!(
                auction.winner(start),
                Some(if start == 2 || start == 3 { 3 } else { 1 })
            );
        }
    }
}
