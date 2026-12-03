//! The grain belongs to the Returnee user and stays distinct from the space's pile.
use crate::action_spaces::ActionSpaceSource;
use crate::occupation_sources::RuleSource;
use crate::rounds::LifecycleEffect;
use crate::*;
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReturneeGrain {
    pub space: String,
    space_source: ActionSpaceSource,
    source: RuleSource,
    pub due_round: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReservedGrain {
    pub owner: usize,
    pub due_round: u8,
}

impl Game {
    fn returnee_last_action(&self, player: usize) -> Option<(&ActionSpace, u64)> {
        self.state.trace[self.state.round_context.work_trace_start..]
            .iter()
            .rev()
            .find_map(|event| {
                if event.stage != Stage::ActionUseBefore || event.actor != player {
                    return None;
                }
                let space = self
                    .state
                    .spaces
                    .iter()
                    .find(|space| event.space == space.id)?;
                Some((space, event.operation.as_ref()?.event_id))
            })
    }

    pub(crate) fn queue_returnee_grain_placements(
        &mut self,
        steps: &mut VecDeque<LifecycleStep>,
        work: &OperationRef,
    ) -> Result<(), RuleError> {
        let Some(due_round) = self.state.round.checked_add(1).filter(|round| *round <= 14) else {
            return Ok(());
        };
        for player in 0..PLAYER_COUNT {
            let Some(source) = self.state.card_table.rule_source(player, CardId::Returnee) else {
                continue;
            };
            let Some((space, action_event_id)) = self.returnee_last_action(player) else {
                continue;
            };
            let marker = ReturneeGrain {
                source,
                due_round,
                space: space.id.clone(),
                space_source: space.source,
            };
            let before = steps.len();
            let operation = self.operation("action-space-goods-place", Some(work.event_id))?;
            Self::queue_operation(
                steps,
                Phase::WorkPhaseComplete,
                self.state.round,
                &operation,
                Some(player),
                LifecycleEffect::PlaceReturneeGrain {
                    marker: marker.clone(),
                    action_event_id,
                },
            );
            for step in steps.iter_mut().skip(before) {
                step.event.subject = Some(LifecycleSubject::ActionSpaceGoodsPlacement {
                    source_card: CardId::Returnee,
                    goods: goods(&[(Good::Grain, 1)]),
                    space: marker.space.clone(),
                });
            }
        }
        Ok(())
    }

    pub(crate) fn place_returnee_grain(
        &mut self,
        operation: &OperationRef,
        marker: ReturneeGrain,
        action_event_id: u64,
    ) -> Result<(), RuleError> {
        if marker.source.card() != CardId::Returnee
            || operation.parent_event_id != Some(self.state.round_context.work_id)
            || marker.due_round != self.state.round + 1
            || !self.state.trace[self.state.round_context.work_trace_start..]
                .iter()
                .any(|event| {
                    event
                        .operation
                        .as_ref()
                        .is_some_and(|operation| operation.event_id == action_event_id)
                        && event.stage == Stage::ActionUseBefore
                        && event.actor == marker.source.user()
                        && event.space == marker.space
                })
            || !self
                .state
                .spaces
                .iter()
                .any(|space| marker.space == space.id && marker.space_source == space.source)
            || self.state.returnee_grain.iter().any(|existing| {
                existing.source.user() == marker.source.user()
                    && existing.due_round == marker.due_round
            })
        {
            return Err(RuleError::InvalidDecision(
                "Returnee marker lost its completed work action".into(),
            ));
        }
        self.state.returnee_grain.push(marker);
        Ok(())
    }

    fn returnee_grain_index(&self, player: usize, space_id: &str) -> Option<usize> {
        if self.state.returnee_grain.is_empty() {
            return None;
        }
        let space = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == space_id)?;
        self.state.returnee_grain.iter().position(|marker| {
            marker.source.user() == player
                && marker.space == space.id
                && marker.space_source == space.source
                && marker.due_round == self.state.round
        })
    }

    pub(crate) fn returnee_grain_projection(&self, player: usize, space: &str) -> Option<Game> {
        let index = self.returnee_grain_index(player, space)?;
        let mut projection = self.clone();
        projection.state.returnee_grain.remove(index);
        crate::shared_conversions::checked_receive(
            &mut projection.state.players[player].inventory,
            &goods(&[(Good::Grain, 1)]),
        )
        .ok()?;
        Some(projection)
    }

    pub(crate) fn returnee_grain_observations(&self, space: &ActionSpace) -> Vec<ReservedGrain> {
        self.state
            .returnee_grain
            .iter()
            .filter(|marker| marker.space == space.id && marker.space_source == space.source)
            .map(|marker| ReservedGrain {
                owner: marker.source.user(),
                due_round: marker.due_round,
            })
            .collect()
    }

    pub(crate) fn queue_returnee_grain_receipt(
        &mut self,
        pending: &Pending,
    ) -> Result<(), RuleError> {
        let Some(index) = self.returnee_grain_index(pending.player, &pending.space) else {
            return Ok(());
        };
        let marker = &self.state.returnee_grain[index];
        self.queue_card_receipts_from(
            CardId::Returnee,
            marker.source.activation_event_id(),
            pending.action_event_id,
            [(
                pending.player,
                goods(&[(Good::Grain, 1)]),
                GoodsSource::ActionSpace {
                    space: pending.space.clone(),
                },
            )],
            pending.action_cause(),
        )
    }

    pub(crate) fn take_returnee_grain(
        &mut self,
        player: usize,
        activation_event_id: u64,
        operation: &OperationRef,
        receipt_goods: &Inventory,
    ) -> Result<GoodsSource, RuleError> {
        let pending = self
            .state
            .pending
            .as_ref()
            .filter(|pending| {
                pending.player == player
                    && operation.parent_event_id == Some(pending.action_event_id)
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("Returnee grain lost its matching action".into())
            })?;
        let index = self
            .returnee_grain_index(player, &pending.space)
            .filter(|&index| {
                self.state.returnee_grain[index]
                    .source
                    .activation_event_id()
                    == activation_event_id
            })
            .filter(|_| receipt_goods == &goods(&[(Good::Grain, 1)]))
            .ok_or_else(|| RuleError::InvalidDecision("Returnee grain receipt changed".into()))?;
        let marker = self.state.returnee_grain.remove(index);
        Ok(GoodsSource::ActionSpace {
            space: marker.space,
        })
    }
}
