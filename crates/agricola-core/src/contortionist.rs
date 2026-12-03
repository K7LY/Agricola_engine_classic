use super::*;
use crate::occupation_sources::RuleSource;

impl Game {
    pub(crate) fn initialize_contortionist(&mut self, source: RuleSource) {
        if source.card() == CardId::Contortionist && self.stored_goods_for_source(source).is_none()
        {
            self.state.card_animal_states.push(CardAnimalState {
                source,
                holding: card_animals::CardAnimalHolding::StoredGoods {
                    goods: goods(&[
                        (Good::Wood, 4),
                        (Good::Clay, 3),
                        (Good::Reed, 2),
                        (Good::Stone, 2),
                    ]),
                },
            });
        }
    }

    pub(crate) fn draw_contortionist_resources(
        &mut self,
        source: &AbilityReceiptSource,
        draw: &OperationRef,
        cause: Option<ActionUseCause>,
    ) -> Result<Inventory, RuleError> {
        let invalid =
            || RuleError::InvalidDecision("the Contortionist draw needs its current bag".into());
        let player = source.source.user();
        if source.card() != CardId::Contortionist
            || !self.ability_payment_active(player, source)
            || draw.parent_event_id != Some(source.trigger_event_id)
        {
            return Err(invalid());
        }
        let state = self
            .state
            .card_animal_states
            .iter_mut()
            .find(|s| s.source == source.source)
            .ok_or_else(invalid)?;
        let card_animals::CardAnimalHolding::StoredGoods { goods: bag } = &mut state.holding else {
            return Err(invalid());
        };
        let total = bag
            .values()
            .try_fold(0u32, |n, v| n.checked_add(*v))
            .ok_or_else(invalid)?;
        let indices = self
            .state
            .card_random
            .draw_indices(total, total.min(2) as u8)?;
        let mut drawn = Inventory::new();
        for mut index in indices {
            let good = bag
                .iter()
                .find_map(|(&good, &count)| {
                    if index < count {
                        Some(good)
                    } else {
                        index -= count;
                        None
                    }
                })
                .ok_or_else(invalid)?;
            *drawn.entry(good).or_default() += 1;
        }
        farm_actions::pay_inventory(bag, &drawn)?;
        self.undo = None;
        if drawn.len() == 1 {
            self.receive_contortionist_resources(source, draw, drawn.clone())?;
        } else {
            let options = drawn
                .keys()
                .map(|&good| ImmediateCardOption::KeepDrawnResource { good })
                .collect();
            let mut choice = rounds::LifecycleStep::new(
                self.state.phase,
                self.state.round,
                draw,
                None,
                Some(player),
                rounds::LifecycleEffect::AwaitImmediateCardChoice {
                    player,
                    source_card: source.card(),
                    activation_event_id: source.activation_event_id(),
                    options,
                },
            );
            choice.event.action_cause = cause;
            let after = self
                .state
                .lifecycle
                .iter()
                .take_while(|s| s.event.operation == *draw)
                .count();
            self.state.lifecycle.insert(after, choice);
        }
        Ok(drawn)
    }

    pub(crate) fn keep_contortionist_resource(
        &mut self,
        player: usize,
        draw: &OperationRef,
        good: Good,
    ) -> Result<(), RuleError> {
        let source = self
            .state
            .lifecycle_trace
            .iter()
            .rev()
            .find_map(|event| {
                if event.operation != *draw
                    || event.boundary.is_some()
                    || event.actor != Some(player)
                {
                    return None;
                }
                match &event.result {
                    Some(LifecycleResult::ContortionistDraw { source, drawn })
                        if drawn.len() == 2 && drawn.contains_key(&good) =>
                    {
                        Some(source.clone())
                    }
                    _ => None,
                }
            })
            .ok_or_else(|| RuleError::InvalidDecision("select a resource from this draw".into()))?;
        if !self.ability_payment_active(player, &source) {
            return Err(RuleError::InvalidDecision(
                "Contortionist draw has expired".into(),
            ));
        }
        self.receive_contortionist_resources(&source, draw, goods(&[(good, 1)]))
    }

    fn receive_contortionist_resources(
        &mut self,
        source: &AbilityReceiptSource,
        draw: &OperationRef,
        stock: Inventory,
    ) -> Result<(), RuleError> {
        let bag = source.source.stock();
        self.queue_follow_up_receipt(
            source.source.user(),
            source.clone(),
            stock,
            GoodsSource::CardStock {
                card: bag.card,
                activation_event_id: bag.activation_event_id,
            },
            draw,
        )
    }
}
