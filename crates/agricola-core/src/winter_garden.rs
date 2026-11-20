//! The room cultivation site shares crop receipts, but has no field identity.
use super::*;
use crate::{
    occupation_sources::RuleSource,
    rounds::{LifecycleEffect, LifecycleStep, LifecycleSubject},
};
use std::collections::VecDeque;
impl Game {
    pub(crate) fn winter_room_source(&self, player: usize) -> Option<CropStackRef> {
        self.state
            .card_table
            .rule_source(player, CardId::WinterGarden)?;
        self.harvest_sources(player).into_iter().find(|source| {
            matches!(
                source,
                CropStackRef::Card {
                    card: CardId::WinterGarden,
                    ..
                }
            )
        })
    }
    fn winter_room_has_animal(&self, player: usize) -> bool {
        self.state.players[player]
            .housing
            .iter()
            .any(|placement| placement.pen == farm::AnimalPen::House {} && placement.count > 0)
            || self
                .state
                .card_table
                .rule_source(player, CardId::HouseGoat)
                .is_some()
    }
    pub(crate) fn queue_winter_room_discard(
        &mut self,
        player: usize,
        cause: u64,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let Some(source) = self
            .state
            .card_table
            .rule_source(player, CardId::WinterGarden)
        else {
            return Ok(());
        };
        if !self.winter_room_has_animal(player) || self.winter_room_source(player).is_none() {
            return Ok(());
        }
        if self.state.lifecycle.iter().any(|step|matches!(step.effect,LifecycleEffect::DiscardWinterRoom{source} if source.user()==player)) {return Ok(());}
        let operation = self.operation("crop-discard", Some(cause))?;
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::DiscardWinterRoom { source },
        );
        for step in &mut queue {
            step.event.action_cause = action_cause;
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        Ok(())
    }
    pub(crate) fn discard_winter_room(
        &mut self,
        source: RuleSource,
    ) -> Result<LifecycleResult, RuleError> {
        let player = source.user();
        if source.card() != CardId::WinterGarden
            || !self.state.card_table.rule_source_live(source)
            || !self.winter_room_has_animal(player)
        {
            return Err(RuleError::InvalidDecision(
                "room crop discard lost its live animal or cultivation source".into(),
            ));
        }
        let crops = &mut self.state.players[player].card_crops;
        let before = crops.clone();
        let goods = crops
            .stacks()
            .get(&CardId::WinterGarden)
            .into_iter()
            .flat_map(|slots| slots.values())
            .map(|stack| (stack.crop.good(), stack.count))
            .collect();
        crops.remove(CardId::WinterGarden);
        Ok(LifecycleResult::WinterRoomDiscard {
            source,
            before: Box::new(before),
            after: Box::new(crops.clone()),
            goods,
            to: GoodsSource::GeneralStock,
        })
    }
    pub(crate) fn queue_winter_room_harvest(
        &mut self,
        ability: AbilityReceiptSource,
        frame_id: u64,
        trigger: OperationRef,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let player = ability.source.user();
        if !self.granted_timing_source_owned(player, frame_id, ability.key)
            || ability.card() != CardId::WinterGarden
            || !self.state.card_table.rule_source_live(ability.source)
            || ![6, 8, 10, 12].contains(&self.state.round)
        {
            return Err(RuleError::InvalidDecision(
                "extra room harvest requires its live source and printed round".into(),
            ));
        }
        let source = self
            .winter_room_source(player)
            .ok_or_else(|| RuleError::InvalidDecision("room crop is no longer planted".into()))?;
        let harvest = self.operation("crop-harvest", Some(trigger.event_id))?;
        let receive = self.operation("goods-receive", Some(harvest.event_id))?;
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &harvest,
            Some(player),
            LifecycleEffect::HarvestCrop {
                player,
                source,
                receive_id: receive.event_id,
            },
        );
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &receive,
            Some(player),
            LifecycleEffect::ReceiveHarvest { player },
        );
        for step in &mut queue {
            step.event.subject = Some(LifecycleSubject::CropStack { source });
            step.event.action_cause = action_cause;
        }
        queue.push_back(LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &trigger,
            None,
            Some(player),
            LifecycleEffect::CompleteTimingEffect {
                frame_id,
                key: ability.key,
            },
        ));
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        self.refresh_lifecycle_state();
        Ok(())
    }
}
