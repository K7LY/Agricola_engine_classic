//! The marked space follows the physical improvement's placement and move history.
use crate::{occupation_sources::PhysicalRuleSource, *};

impl Game {
    pub(crate) fn badger_initial_spaces(&self) -> impl Iterator<Item = &str> {
        self.state
            .spaces
            .iter()
            .filter(|space| space.implementation.usable())
            .map(|space| space.id.as_str())
    }

    fn badger_marker(&self) -> Option<(PhysicalRuleSource, &str)> {
        let activation = self.state.card_table.activation(CardId::Badger)?;
        let table = &self.state.card_table;
        let owner = table
            .successful_plays()
            .find(|played| played.card == CardId::Badger && played.event_id == activation.event_id)?
            .owner;
        let source = table.physical_rule_source(owner, CardId::Badger)?;
        self.state.lifecycle_trace.iter().rev().find_map(|entry| {
            if entry.boundary.is_some() || entry.actor != Some(source.owner) {
                return None;
            }
            match entry.result.as_ref()? {
                LifecycleResult::MoveBadgerMarker {
                    source: moved,
                    space,
                } if moved == &source => Some((source, space.as_str())),
                LifecycleResult::ImmediateCardChoice {
                    source_card: CardId::Badger,
                    option: ImmediateCardOption::MarkActionSpace { space },
                } if entry.operation.event_id == source.activation_event_id => {
                    Some((source, space))
                }
                _ => None,
            }
        })
    }

    pub(crate) fn badger_move_spaces(&self, owner: usize) -> Vec<String> {
        let Some((source, previous)) = self.badger_marker() else {
            return vec![];
        };
        if source.owner != owner {
            return vec![];
        }
        let default_layout = board_layout::GREEN_ACTIONS.map(str::to_owned);
        let green = self.green_action_layout().unwrap_or(&default_layout);
        self.badger_initial_spaces()
            .filter(|&space| cards::topology_edge(previous, space, &self.round_order, Some(green)))
            .map(str::to_owned)
            .collect()
    }

    pub(crate) fn queue_badger_food(&mut self, pending: &Pending) -> Result<(), RuleError> {
        let Some((source, space)) = self.badger_marker() else {
            return Ok(());
        };
        if pending.space != space {
            return Ok(());
        }
        self.queue_card_receipts(
            source.card,
            source.activation_event_id,
            pending.action_event_id,
            vec![(pending.player, goods(&[(Good::Food, 1)]))],
            pending.action_cause(),
        )
    }
}
