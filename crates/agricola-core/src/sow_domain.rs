//! Player-visible input domain for compacted sowing choices.
use crate::{Game, Inventory, Stage, cards, crop_fields::SowCandidate, farm::FarmPlan};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SowDomain {
    /// The listed actions may omit valid combinations of these sites.
    pub truncated: bool,
    pub sites: Vec<SowCandidate>,
    pub inventory: Inventory,
    pub grant: Option<cards::GrantedAction>,
    /// A live Smallholder exists; the chosen plan must still meet its conditions.
    pub smallholder_active: bool,
    /// A live Scarecrow exists; the chosen plan must still meet its conditions.
    pub scarecrow_active: bool,
}

impl Game {
    pub(crate) fn sow_domain(&self, viewer: usize) -> Option<SowDomain> {
        let pending = self.state.pending.as_ref().filter(|pending| {
            pending.player == viewer
                && pending.stage == Stage::ActionChoice
                && self.state.lifecycle.is_empty()
        })?;
        let grant = pending.granted_action.as_ref();
        let accepts_sowing = grant.map_or_else(
            || matches!(pending.space.as_str(), "sow_and_bake" | "plow_and_sow"),
            |action| {
                matches!(
                    action.base_action(),
                    cards::GrantedAction::Sow { .. }
                        | cards::GrantedAction::SowFiveYearPlan
                        | cards::GrantedAction::SowReducedGrain
                )
            },
        );
        if !accepts_sowing
            || !pending
                .progress
                .allows_farm(&FarmPlan::Sow { plantings: vec![] })
        {
            return None;
        }
        if matches!(
            grant.map(cards::GrantedAction::base_action),
            Some(cards::GrantedAction::Sow {
                maximum_plantings: Some(0),
                ..
            })
        ) {
            return None;
        }
        let sites = self.sow_candidates(viewer, grant);
        if sites.len() <= 5 {
            return None;
        }
        let inventory = &self.state.players[viewer].inventory;
        if !sites.iter().any(|site| {
            site.crops
                .iter()
                .any(|crop| inventory.get(&crop.good()).copied().unwrap_or(0) > 0)
        }) {
            return None;
        }
        Some(SowDomain {
            truncated: true,
            sites,
            inventory: inventory.clone(),
            grant: grant.cloned(),
            smallholder_active: self
                .state
                .card_table
                .rule_source(viewer, cards::CardId::Smallholder)
                .is_some(),
            scarecrow_active: self
                .state
                .card_table
                .rule_source(viewer, cards::CardId::Scarecrow)
                .is_some(),
        })
    }
}
