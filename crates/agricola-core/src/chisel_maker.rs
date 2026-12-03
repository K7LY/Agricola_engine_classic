use super::*;
use crate::occupation_sources::PhysicalRuleSource;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChiselArrow {
    pub source: PhysicalRuleSource,
    pub space: String,
    pub facing: Option<usize>,
}

impl Game {
    pub(crate) fn live_chisel_arrow(&self) -> Option<&ChiselArrow> {
        let arrow = self.state.chisel_arrow.as_ref()?;
        (self
            .state
            .card_table
            .physical_rule_source(arrow.source.owner, CardId::ChiselMaker)
            == Some(arrow.source))
        .then_some(arrow)
    }

    pub(crate) fn place_chisel_arrow(
        &mut self,
        player: usize,
        activation: u64,
        space: String,
    ) -> Result<(), RuleError> {
        let source = self
            .state
            .card_table
            .physical_rule_source(player, CardId::ChiselMaker)
            .filter(|source| source.activation_event_id == activation)
            .ok_or_else(|| {
                RuleError::InvalidDecision("the arrow needs its active Chisel Maker".into())
            })?;
        if self.scheduled_space_round(&space).is_none()
            || !self.state.spaces.iter().any(|s| s.id == space)
        {
            return Err(RuleError::InvalidDecision(
                "choose a revealed round card".into(),
            ));
        }
        self.state.chisel_arrow = Some(ChiselArrow {
            source,
            space,
            facing: None,
        });
        Ok(())
    }

    pub(crate) fn point_chisel_arrow(&mut self, pending: &Pending) -> Result<(), RuleError> {
        let Some(arrow) = self
            .live_chisel_arrow()
            .filter(|arrow| arrow.space == pending.space)
        else {
            return Ok(());
        };
        let first = arrow.facing.is_none();
        let source = arrow.source;
        self.state.chisel_arrow.as_mut().expect("live arrow").facing = Some(pending.player);
        if first {
            self.queue_card_receipts(
                CardId::ChiselMaker,
                source.activation_event_id,
                pending.action_event_id,
                vec![(pending.player, goods(&[(Good::Stone, 1)]))],
                pending.action_cause(),
            )?;
        }
        Ok(())
    }

    pub(crate) fn chisel_arrow_recipient(&self, owner: usize, card: CardId) -> Option<usize> {
        if card != CardId::ChiselMaker {
            return None;
        }
        self.live_chisel_arrow()
            .filter(|arrow| arrow.source.owner == owner)?
            .facing
    }
}
