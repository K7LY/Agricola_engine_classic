use crate::{rounds::LifecycleEffect, *};
use std::collections::VecDeque;

impl Game {
    pub(crate) fn flemish_first_used_space(&self, player: usize, event_id: u64) -> Option<&str> {
        self.state.trace[self.state.round_context.work_trace_start..]
            .iter()
            .find(|entry| {
                entry.actor == player
                    && entry.stage == Stage::ActionUseBefore
                    && self
                        .state
                        .spaces
                        .iter()
                        .any(|space| space.id == entry.space)
            })
            .filter(|entry| {
                entry
                    .operation
                    .as_ref()
                    .is_some_and(|operation| operation.event_id == event_id)
            })
            .map(|entry| entry.space.as_str())
    }

    fn flemish_food_sites(&self, source: &AbilityReceiptSource) -> Vec<String> {
        let Some(origin) =
            self.flemish_first_used_space(source.source.user(), source.trigger_event_id)
        else {
            return vec![];
        };
        let position = |id: &str| {
            cards::action_space_position(id, &self.round_order, self.green_action_layout())
        };
        let Some((board, column, _)) = position(origin) else {
            return vec![];
        };
        self.state
            .spaces
            .iter()
            .filter(|space| {
                space.id != origin
                    && self
                        .scheduled_space_round(&space.id)
                        .is_none_or(|round| round <= self.state.round)
                    && position(&space.id).is_some_and(|(candidate_board, candidate_column, _)| {
                        candidate_board == board && candidate_column == column
                    })
                    && self.space_occupants(&space.id).is_empty()
            })
            .map(|space| space.id.clone())
            .collect()
    }

    pub(crate) fn queue_flemish_food_placements(
        &mut self,
        source: &AbilityReceiptSource,
        award: &OperationRef,
    ) -> Result<(), RuleError> {
        let mut steps = VecDeque::new();
        for space in self.flemish_food_sites(source) {
            let operation = self.operation("action-space-goods-place", Some(award.event_id))?;
            let first = steps.len();
            Self::queue_operation(
                &mut steps,
                self.state.phase,
                self.state.round,
                &operation,
                Some(source.source.user()),
                LifecycleEffect::PlaceFlemishFood {
                    source: source.clone(),
                    space: space.clone(),
                },
            );
            for step in steps.iter_mut().skip(first) {
                step.event.subject = Some(LifecycleSubject::ActionSpaceGoodsPlacement {
                    source_card: CardId::FlemishPatriot,
                    goods: goods(&[(Good::Food, 1)]),
                    space: space.clone(),
                });
            }
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }

    pub(crate) fn place_flemish_food(
        &mut self,
        source: &AbilityReceiptSource,
        operation: &OperationRef,
        space: &str,
    ) -> Result<bool, RuleError> {
        if source.card() != CardId::FlemishPatriot
            || !self.state.lifecycle_trace.iter().any(|event| {
                Some(event.operation.event_id) == operation.parent_event_id
                    && event.boundary.is_none()
                    && matches!(&event.result, Some(LifecycleResult::AbilityReceipt {
                        source: awarded, goods: reward, ..
                    }) if awarded == source && *reward == goods(&[(Good::Food, 1)]))
            })
        {
            return Err(RuleError::InvalidDecision(
                "Flemish Patriot requires its completed food receipt".into(),
            ));
        }
        if !self
            .flemish_food_sites(source)
            .iter()
            .any(|site| site == space)
        {
            return Ok(false);
        }
        let stock = self
            .state
            .next_visitor_food
            .entry(space.to_owned())
            .or_default();
        *stock = stock
            .checked_add(1)
            .ok_or_else(|| RuleError::InvalidDecision("action space food overflow".into()))?;
        Ok(true)
    }
}
