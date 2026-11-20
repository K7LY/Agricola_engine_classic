//! Ordinary occupation fees stay separate from printed extra Food and grant costs.
use super::*;

impl Game {
    pub(crate) fn occupation_cost_choices(&self, fee: u32) -> Vec<cards::CostChoice> {
        let mut choices = vec![cards::CostChoice::Resources];
        if fee == 0 {
            return choices;
        }
        for source in (0..self.state.players.len())
            .filter_map(|owner| {
                self.state
                    .card_table
                    .rule_source(owner, CardId::TeacherOfNations)
            })
            .filter(|source| self.state.card_table.rule_source_live(*source))
        {
            choices.push(cards::CostChoice::OccupationFeeDiscount { source });
        }
        choices.sort_by_key(|choice| {
            matches!(
                choice,
                cards::CostChoice::OccupationFeeDiscount {
                    source: crate::occupation_sources::RuleSource::Borrowed { .. }
                }
            )
        });
        choices
    }
}
