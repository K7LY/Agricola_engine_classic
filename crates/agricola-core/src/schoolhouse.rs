use crate::card_table::CardPlayHistory;
use crate::{Command, Game, Pending, RuleError, Stage, cards};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchoolReplacement {
    pub source: CardPlayHistory,
    pub opportunity: cards::ImprovementOpportunity,
}

impl Game {
    fn school_source(&self, player: usize) -> Option<CardPlayHistory> {
        let card = cards::CardId::Schoolhouse;
        if !self
            .state
            .card_table
            .active_owned(player)
            .ok()?
            .contains(&card)
        {
            return None;
        }
        let activation = self.state.card_table.activation(card)?;
        Some(CardPlayHistory {
            card,
            owner: player,
            event_id: activation.event_id,
            round: activation.round,
        })
    }
    pub(crate) fn school_source_live(&self, pending: &Pending) -> bool {
        pending.school_replacement.is_none_or(|replacement| {
            self.school_source(pending.player) == Some(replacement.source)
                && Self::school_opportunity(pending) == Some(replacement.opportunity)
                && self.original_improvement_source_live(pending)
                && match pending.completion {
                    crate::PendingCompletion::TimingEffect { frame_id, key } => {
                        self.granted_timing_source_owned(pending.player, frame_id, key)
                    }
                    _ => true,
                }
        })
    }
    pub(crate) fn school_occupation_fee(&self, pending: &Pending) -> Option<u32> {
        (pending.school_replacement.is_some() && self.school_source_live(pending)).then_some(1)
    }
    fn school_opportunity(pending: &Pending) -> Option<cards::ImprovementOpportunity> {
        use cards::ImprovementOpportunity as I;
        if let Some(action) = pending.granted_action.as_ref() {
            return Self::school_action_opportunity(action);
        }
        match pending.space.as_str() {
            "starting_player" => Some(I::Minor),
            "major_or_minor" => Some(I::MajorOrMinor { major_food_cost: 0 }),
            "family_growth_then_minor" if pending.progress.may_minor() => Some(I::Minor),
            "renovate_then_improvement" if pending.progress.may_improve() => {
                Some(I::MajorOrMinor { major_food_cost: 0 })
            }
            _ => None,
        }
    }
    pub(crate) fn school_action_opportunity(
        action: &cards::GrantedAction,
    ) -> Option<cards::ImprovementOpportunity> {
        use cards::{GrantedAction as A, ImprovementOpportunity as I};
        match action.base_action() {
            A::PlayCard {
                allow_minor: true, ..
            } => Some(I::Minor),
            A::PlayImprovement { opportunity, .. } => Some(*opportunity),
            A::PlayMajorImprovement { major_food_cost } => Some(I::Major {
                major_food_cost: *major_food_cost,
            }),
            A::OriginalImprovementSequence {
                opportunities,
                index,
            }
            | A::AdditionalImprovementSequence {
                opportunities,
                index,
            } => opportunities.get(*index).copied(),
            _ => None,
        }
    }
    pub(crate) fn school_granted_choice(
        &self,
        player: usize,
        action: &cards::GrantedAction,
        stock: &crate::Inventory,
    ) -> bool {
        Self::school_action_opportunity(action).is_some()
            && self.school_source(player).is_some()
            && (self.random_occupation_candidates(player).is_some()
                || !self
                    .granted_card_choices_for_stock(player, &Self::school_card_action(), stock)
                    .is_empty())
    }
    pub(crate) fn school_structural_granted_choice(
        &self,
        player: usize,
        action: &cards::GrantedAction,
    ) -> bool {
        Self::school_action_opportunity(action).is_some()
            && self.school_source(player).is_some()
            && (self.random_occupation_candidates(player).is_some()
                || self.has_structural_granted_card_choice(player, &Self::school_card_action()))
    }
    pub(crate) fn school_card_action() -> cards::GrantedAction {
        cards::GrantedAction::PlayCard {
            occupation_food_cost: 1,
            allow_occupation: true,
            allow_minor: false,
        }
    }
    pub(crate) fn school_choices(&self, player: usize) -> Vec<Command> {
        let Some(pending) = self.state.pending.as_ref().filter(|p| {
            p.player == player && p.stage == Stage::ActionChoice && p.school_replacement.is_none()
        }) else {
            return vec![];
        };
        let Some(opportunity) = Self::school_opportunity(pending) else {
            return vec![];
        };
        let Some(source) = self.school_source(player) else {
            return vec![];
        };
        let mut forecast = self.clone();
        forecast.state.pending.as_mut().unwrap().school_replacement = Some(SchoolReplacement {
            source,
            opportunity,
        });
        if forecast.card_choices(player).iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard { .. } | Command::ChooseRandomOccupation { .. }
            )
        }) {
            vec![Command::UseSchoolhouse { player }]
        } else {
            vec![]
        }
    }
    pub(crate) fn use_schoolhouse(&mut self, player: usize) -> Result<(), RuleError> {
        crate::check_player(player)?;
        if !self.state.lifecycle.is_empty()
            || !self
                .school_choices(player)
                .contains(&Command::UseSchoolhouse { player })
        {
            return Err(RuleError::InvalidDecision(
                "Schoolhouse requires a live improvement opportunity and occupation choice".into(),
            ));
        }
        let source = self.school_source(player).unwrap();
        let pending = self.state.pending.as_mut().unwrap();
        pending.school_replacement = Some(SchoolReplacement {
            source,
            opportunity: Self::school_opportunity(pending).unwrap(),
        });
        Ok(())
    }
    pub(crate) fn has_school_occupation(&self, player: usize) -> bool {
        self.school_source(player).is_some()
            && (self.random_occupation_candidates(player).is_some()
                || !self
                    .granted_card_choices(player, &Self::school_card_action())
                    .is_empty())
    }
}
