//! Turning an occupation preserves its physical identity and fee count.
use super::*;
use crate::card_actions::card_error;

impl Game {
    pub(crate) fn snitch_targets(&self, player: usize) -> Vec<CardId> {
        self.state
            .card_table
            .active_owned(player)
            .expect("known player")
            .into_iter()
            .filter(|&card| card != CardId::Snitch && cards::counts_as_occupation(card))
            .collect()
    }
    pub(crate) fn commit_snitch(
        &mut self,
        player: usize,
        source: &AbilityReceiptSource,
        target: CardId,
        target_activation: u64,
        reward: &Inventory,
        operation: &OperationRef,
    ) -> Result<(), RuleError> {
        let invalid =
            || RuleError::InvalidDecision("Snitch source, target or reward changed".into());
        let ability_index = match source.key {
            BoundaryKey::Ability { ability_index, .. }
            | BoundaryKey::BorrowedAbility { ability_index, .. } => ability_index,
            _ => return Err(invalid()),
        };
        if source.card() != CardId::Snitch
            || source.source.user() != player
            || !self.state.card_table.rule_source_live(source.source)
            || source.key != source.source.boundary_key(ability_index)
            || cards::card(source.card())
                .map_err(card_error)?
                .abilities
                .get(usize::from(ability_index))
                .is_none_or(|ability| ability.effect != cards::AbilityEffect::DeactivateOccupation)
            || operation.target != "goods-receive"
            || operation.parent_event_id != Some(source.trigger_event_id)
            || !self.ability_payment_active(player, source)
            || !self.snitch_targets(player).contains(&target)
            || !(reward == &goods(&[(Good::Food, 5)]) || reward == &goods(&[(Good::Cattle, 1)]))
        {
            return Err(invalid());
        }
        let mut inventory = self.state.players[player].inventory.clone();
        for (&good, &amount) in reward {
            let n = inventory
                .get(&good)
                .copied()
                .unwrap_or(0)
                .checked_add(amount)
                .ok_or_else(invalid)?;
            inventory.insert(good, n);
        }
        self.state
            .card_table
            .deactivate_occupation(player, target, target_activation, operation.event_id)
            .map_err(card_error)?;
        self.state.players[player].inventory = inventory;
        self.invalidate_housing(player);
        Ok(())
    }
}
