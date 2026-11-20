//! A shared claim changes occupancy permission while each action keeps its ordinary rules.
use crate::{action_spaces::CardActionSpaceRef, *};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionSpaceClaim {
    pub source: CardActionSpaceRef,
    pub round: u8,
    pub space: String,
}

impl Game {
    pub(crate) fn claimable_action_space_ids(&self) -> Vec<String> {
        self.state
            .spaces
            .iter()
            .filter(|space| {
                space.implementation.usable()
                    && !self
                        .scheduled_space_round(&space.id)
                        .is_some_and(|round| round > self.state.round)
                    && (space.refill.is_empty()
                        || !space.immediate.is_empty()
                        || Self::compound_space(&space.id))
            })
            .map(|space| space.id.clone())
            .collect()
    }

    pub(crate) fn active_action_space_claim(&self, space: &str) -> Option<&ActionSpaceClaim> {
        self.state
            .round_context
            .action_space_claim
            .as_ref()
            .filter(|claim| {
                claim.round == self.state.round
                    && claim.space == space
                    && !matches!(self.state.phase, Phase::RoundEnd | Phase::GameComplete)
            })
    }

    pub(crate) fn public_action_space_claim(&self) -> Option<ActionSpaceClaim> {
        let claim = self.state.round_context.action_space_claim.as_ref()?;
        self.active_action_space_claim(&claim.space).cloned()
    }

    pub(crate) fn claimed_space_used(&self, player: usize, space: &str) -> bool {
        self.active_action_space_claim(space).is_some()
            && self
                .state
                .trace
                .iter()
                .skip(self.state.round_context.work_trace_start)
                .any(|entry| {
                    entry.actor == player
                        && entry.space == space
                        && matches!(entry.stage, Stage::WorkerPlaceBody | Stage::WorkerMoveBody)
                })
    }

    pub(crate) fn claim_action_space(
        &mut self,
        player: usize,
        source: AbilityReceiptSource,
        space: String,
    ) -> Result<ActionSpaceClaim, RuleError> {
        if source.card() != CardId::OpinionLeader
            || self.state.round_context.action_space_claim.is_some()
            || !self
                .state
                .card_table
                .active_owned(player)
                .map_err(card_actions::card_error)?
                .contains(&source.card())
            || !self
                .state
                .card_table
                .activation(source.card())
                .is_some_and(|a| a.event_id == source.activation_event_id())
            || !self.claimable_action_space_ids().contains(&space)
        {
            return Err(RuleError::InvalidDecision(
                "inactive or unavailable action-space claim".into(),
            ));
        }
        let claim = ActionSpaceClaim {
            source: CardActionSpaceRef {
                card: source.card(),
                owner: player,
                activation_event_id: source.activation_event_id(),
            },
            round: self.state.round,
            space,
        };
        self.state.round_context.action_space_claim = Some(claim.clone());
        Ok(claim)
    }
}
