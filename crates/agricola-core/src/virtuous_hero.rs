//! A fence remains a physical piece of its owner while an opponent holds it.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum VirtuousFenceChange {
    Distribute,
    Reclaim { holder: usize, good: Good },
}

fn invalid() -> RuleError {
    RuleError::InvalidDecision("Virtuous Hero fence transfer changed".into())
}

impl Game {
    pub(crate) fn held_virtuous_fences(&self, owner: usize) -> u32 {
        self.state
            .virtuous_hero_fences
            .get(&owner)
            .map_or(0, |holders| holders.len() as u32)
    }

    pub(crate) fn can_distribute_virtuous_fences(&self, owner: usize) -> bool {
        self.held_virtuous_fences(owner) == 0
            && self.available_fence_pieces(owner, None) >= (PLAYER_COUNT - 1) as u32
    }

    pub(crate) fn distribute_virtuous_fences(
        &mut self,
        source: &AbilityReceiptSource,
        operation: &OperationRef,
    ) -> Result<(), RuleError> {
        let owner = source.source.user();
        if source.card() != CardId::VirtuousHero
            || operation.parent_event_id != Some(source.trigger_event_id)
            || !self.ability_payment_active(owner, source)
            || !self.can_distribute_virtuous_fences(owner)
        {
            return Err(invalid());
        }
        let holders = (0..PLAYER_COUNT)
            .filter(|&player| player != owner)
            .collect();
        self.state.virtuous_hero_fences.insert(owner, holders);
        Ok(())
    }

    pub(crate) fn reclaim_virtuous_fence(
        &mut self,
        source: &AbilityReceiptSource,
        holder: usize,
        good: Good,
        operation: &OperationRef,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let owner = source.source.user();
        if source.card() != CardId::VirtuousHero
            || operation.parent_event_id != Some(source.trigger_event_id)
            || !self.ability_payment_active(owner, source)
            || !self.virtuous_fence_return_live(source, holder, good)
        {
            return Err(invalid());
        }
        let holders = self
            .state
            .virtuous_hero_fences
            .get_mut(&owner)
            .ok_or_else(invalid)?;
        if !holders.remove(&holder) {
            return Err(invalid());
        }
        if holders.is_empty() {
            self.state.virtuous_hero_fences.remove(&owner);
        }
        self.queue_card_receipts(
            source.card(),
            source.activation_event_id(),
            operation.event_id,
            vec![
                (owner, goods(&[(Good::Food, 1)])),
                (holder, goods(&[(good, 1)])),
            ],
            cause,
        )
    }
}
