use crate::{
    ActionUseCause, CardId, Game, Good, GoodsSource, RuleError,
    card_actions::card_error,
    card_animals::{CardAnimalHolding, CardAnimalState},
    goods,
};
use std::num::NonZeroU32;

impl Game {
    pub(crate) fn mark_baking_powder_grain(&mut self, player: usize) -> Result<(), RuleError> {
        let table = &self.state.card_table;
        let Some(source) = table.rule_source(player, CardId::BakingPowder) else {
            return Ok(());
        };
        let owned = table.owned(player).map_err(card_error)?;
        let majors = CardId::MAJORS
            .into_iter()
            .filter(|major| owned.contains(major));
        let mut markers = self
            .state
            .card_animal_states
            .iter()
            .find(|stock| stock.source == source)
            .and_then(|stock| match &stock.holding {
                CardAnimalHolding::GrainOnImprovements { markers } => Some(markers.clone()),
                _ => None,
            })
            .unwrap_or_default();
        for major in majors {
            if let Some(amount) = markers.get_mut(&major) {
                *amount = amount.checked_add(1).ok_or_else(|| {
                    RuleError::InvalidDecision("improvement grain marker overflow".into())
                })?;
            } else {
                markers.insert(major, NonZeroU32::MIN);
            }
        }
        if markers.is_empty() {
            return Ok(());
        }
        let holding = CardAnimalHolding::GrainOnImprovements { markers };
        if let Some(stock) = self
            .state
            .card_animal_states
            .iter_mut()
            .find(|stock| stock.source == source)
        {
            stock.holding = holding;
        } else {
            self.state
                .card_animal_states
                .push(CardAnimalState { source, holding });
        }
        Ok(())
    }

    pub(crate) fn clear_returned_improvement_grain(&mut self, card: CardId) {
        if !CardId::MAJORS.contains(&card) {
            return;
        }
        for stock in &mut self.state.card_animal_states {
            if let CardAnimalHolding::GrainOnImprovements { markers } = &mut stock.holding {
                markers.remove(&card);
            }
        }
    }

    pub(crate) fn collect_baking_powder_grain(
        &mut self,
        player: usize,
        occupation: u64,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let Some(source) = self
            .state
            .card_table
            .rule_source(player, CardId::BakingPowder)
        else {
            return Ok(());
        };
        let Some(CardAnimalHolding::GrainOnImprovements { markers }) = self
            .state
            .card_animal_states
            .iter_mut()
            .find(|stock| stock.source == source)
            .map(|stock| &mut stock.holding)
        else {
            return Ok(());
        };
        let source = source.physical();
        let receipts = std::mem::take(markers).into_iter().map(|(card, amount)| {
            (
                player,
                goods(&[(Good::Grain, amount.get())]),
                GoodsSource::MajorImprovementMarker { source, card },
            )
        });
        self.queue_card_receipts_from(
            source.card,
            source.activation_event_id,
            occupation,
            receipts,
            action_cause,
        )
    }
}
