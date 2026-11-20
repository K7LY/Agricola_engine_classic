//! Price markers are derived from successful returns, never personal funds.
use crate::AbilityUseKey;
use crate::cards::CardId;
use crate::rounds::LifecycleResult;
use crate::{AbilityReceiptSource, BoundaryKey, Game, Good, Inventory, RuleError};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PriceMarkerFacts {
    pub remaining: u8,
    pub return_due: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriceMarkerObservation {
    pub owner: usize,
    pub card: CardId,
    pub activation_event_id: u64,
    pub remaining: u8,
    pub used: bool,
}
impl Game {
    pub(crate) fn price_marker_facts(
        &self,
        owner: usize,
        card: CardId,
        activation: Option<u64>,
    ) -> Option<PriceMarkerFacts> {
        if card != CardId::StyrianOak
            || !self
                .state
                .card_table
                .active_owned(owner)
                .ok()?
                .contains(&card)
        {
            return None;
        }
        let played = self.state.card_table.activation(card)?;
        if Some(played.event_id) != activation {
            return None;
        }
        let mut remaining = 5;
        let mut returned_this_round = false;
        for event in &self.state.lifecycle_trace {
            if event.boundary.is_some() || event.actor != Some(owner) {
                continue;
            }
            if let Some(LifecycleResult::PriceMarkerReturn {
                source,
                remaining_before,
            }) = &event.result
                && source.card() == card
                && source.activation_event_id() == played.event_id
            {
                if *remaining_before != remaining || remaining == 0 {
                    return None;
                }
                remaining -= 1;
                returned_this_round |= event.round == self.state.round;
            }
        }
        Some(PriceMarkerFacts {
            remaining,
            return_due: remaining > 0 && self.state.round > played.round && !returned_this_round,
        })
    }

    pub(crate) fn price_marker_observations(&self) -> Vec<PriceMarkerObservation> {
        (0..crate::PLAYER_COUNT)
            .filter_map(|owner| {
                let activation = self
                    .state
                    .card_table
                    .activation(CardId::StyrianOak)?
                    .event_id;
                let markers =
                    self.price_marker_facts(owner, CardId::StyrianOak, Some(activation))?;
                Some(PriceMarkerObservation {
                    owner,
                    card: CardId::StyrianOak,
                    activation_event_id: activation,
                    remaining: markers.remaining,
                    used: self.source_uses(AbilityUseKey::Physical {
                        activation_event_id: activation,
                    }) > 0,
                })
            })
            .collect()
    }

    pub(crate) fn validate_price_marker_return(
        &self,
        player: usize,
        source: &AbilityReceiptSource,
        remaining: u8,
    ) -> Result<(), RuleError> {
        let eligible =
            self.price_marker_facts(player, source.card(), Some(source.activation_event_id()));
        if !self.ability_payment_active(player, source)
            || source.key
                != (BoundaryKey::Ability {
                    instance_id: source.activation_event_id(),
                    ability_index: 0,
                })
            || eligible.is_none_or(|markers| !markers.return_due || markers.remaining != remaining)
        {
            return Err(RuleError::InvalidDecision(
                "price-marker return no longer has its live source or price".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn validate_oak_payment(
        &self,
        player: usize,
        source: &AbilityReceiptSource,
        payment: &Inventory,
    ) -> Result<bool, RuleError> {
        if source.card() != CardId::StyrianOak {
            return Ok(false);
        }
        let remaining = self
            .price_marker_facts(player, source.card(), Some(source.activation_event_id()))
            .ok_or_else(|| RuleError::InvalidDecision("Oak price lost its source".into()))?
            .remaining;
        let expected = if remaining == 0 {
            Inventory::new()
        } else {
            crate::goods(&[(Good::Food, u32::from(remaining))])
        };
        if source.key
            != (BoundaryKey::Ability {
                instance_id: source.activation_event_id(),
                ability_index: 1,
            })
            || self.state.players[player]
                .inventory
                .get(&Good::Wood)
                .copied()
                .unwrap_or(0)
                .checked_add(6)
                .is_none()
            || payment != &expected
            || self.source_uses(AbilityUseKey::Physical {
                activation_event_id: source.activation_event_id(),
            }) != 0
        {
            return Err(RuleError::InvalidDecision(
                "Oak purchase no longer has its current unused price".into(),
            ));
        }
        Ok(true)
    }
}
