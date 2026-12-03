//! Printed table-wide offers belong to each recipient's actual decision.
use crate::{
    rounds::{LifecycleEffect, LifecycleStep},
    *,
};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableConversionRef {
    pub opportunity_event_id: u64,
    pub source: action_spaces::CardActionSpaceRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableConversionObservation {
    pub player: usize,
    pub offer: TableConversionRef,
    pub input: Inventory,
    pub output: Inventory,
    pub bonus_points: u32,
}

impl Game {
    pub(crate) fn table_conversion_observation(&self) -> Option<TableConversionObservation> {
        let step = self.state.lifecycle.front()?;
        let LifecycleEffect::AwaitTableConversion { offer } = &step.effect else {
            return None;
        };
        Some((**offer).clone())
    }

    pub(crate) fn resolve_table_conversion(
        &self,
        card: CardId,
    ) -> Result<TableConversionRef, RuleError> {
        self.table_conversion_observation()
            .filter(|offer| offer.offer.source.card == card)
            .map(|offer| offer.offer)
            .ok_or_else(|| RuleError::InvalidDecision("no matching table offer".into()))
    }

    pub(crate) fn table_conversion_choices(&self) -> Vec<Command> {
        let Some(offer) = self.table_conversion_observation() else {
            return vec![];
        };
        let mut choices = vec![Command::ChooseTableConversion {
            player: offer.player,
            offer: offer.offer,
            accept: false,
        }];
        let mut inventory = self.state.players[offer.player].inventory.clone();
        if self.conversion_permitted(offer.player, &offer.input, &offer.output)
            && farm_actions::pay_inventory(&mut inventory, &offer.input).is_ok()
        {
            choices.push(Command::ChooseTableConversion {
                player: offer.player,
                offer: offer.offer,
                accept: true,
            });
        }
        choices.extend(self.raw_conversion_candidates(offer.player));
        choices.extend(self.card_conversion_candidates(offer.player));
        choices
    }

    pub(crate) fn queue_table_conversion(
        &mut self,
        source: action_spaces::CardActionSpaceRef,
        input: Inventory,
        output: Inventory,
        bonus_points: u32,
    ) -> Result<(), RuleError> {
        let mut queue = VecDeque::new();
        for offset in 0..PLAYER_COUNT {
            let player = (source.owner + offset) % PLAYER_COUNT;
            let operation =
                self.operation("table-conversion-offer", Some(source.activation_event_id))?;
            let offer = TableConversionObservation {
                player,
                offer: TableConversionRef {
                    opportunity_event_id: operation.event_id,
                    source,
                },
                input: input.clone(),
                output: output.clone(),
                bonus_points,
            };
            queue.push_back(LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &operation,
                None,
                Some(player),
                LifecycleEffect::AwaitTableConversion {
                    offer: Box::new(offer),
                },
            ));
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        self.refresh_lifecycle_state();
        Ok(())
    }

    pub(crate) fn queue_selected_table_conversion(
        &mut self,
        offer: TableConversionObservation,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let operation = self.operation("goods-convert", Some(offer.offer.opportunity_event_id))?;
        let subject = LifecycleSubject::TableConversion {
            source: offer.offer.source,
            input: offer.input.clone(),
            output: offer.output.clone(),
        };
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(offer.player),
            LifecycleEffect::CompleteTableConversion {
                offer: Box::new(offer),
            },
        );
        for queued in &mut queue {
            queued.event.subject = Some(subject.clone());
            queued.event.action_cause = action_cause;
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        Ok(())
    }

    pub(crate) fn choose_table_conversion(
        &mut self,
        player: usize,
        reference: TableConversionRef,
        accept: bool,
    ) -> Result<(), RuleError> {
        if !self
            .table_conversion_choices()
            .contains(&Command::ChooseTableConversion {
                player,
                offer: reference,
                accept,
            })
        {
            return Err(RuleError::InvalidDecision(
                "stale or unavailable table offer".into(),
            ));
        }
        let offer = self
            .table_conversion_observation()
            .expect("validated offer");
        self.begin_conversion_attempt(player);
        let mut step = self.state.lifecycle.pop_front().expect("validated offer");
        if accept {
            step.event.subject = Some(LifecycleSubject::TableConversion {
                source: reference.source,
                input: offer.input.clone(),
                output: offer.output.clone(),
            });
            self.state.lifecycle_trace.push(step.event);
            self.queue_selected_table_conversion(offer, None)?;
        } else {
            step.event.result = Some(LifecycleResult::TableConversionDeclined {
                source: reference.source,
            });
            self.state.lifecycle_trace.push(step.event);
        }
        self.refresh_lifecycle_state();
        Ok(())
    }
}
