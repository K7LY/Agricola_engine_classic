//! One selected plough upgrades an ordinary action; granted ploughs are separate.
use crate::cards::CardId;
use crate::farm::{CellId, Farm, FarmPlan};
use crate::{Game, RuleError};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlowSource {
    #[default]
    Ordinary,
    Card {
        card: CardId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlowSpaces {
    PlowField,
    Both,
}
impl PlowSpaces {
    fn allows(self, space: &str) -> bool {
        space == "plow_field" || (self == Self::Both && space == "plow_and_sow")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PlowUpgradeRule {
    pub allowed_spaces: PlowSpaces,
    pub other_player_food_fee: Option<u32>,
    pub maximum_fields: u32,
    pub maximum_uses: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlowUseRef {
    pub card: CardId,
    pub owner: usize,
    pub acting_player: usize,
    pub food_fee: u32,
    pub activation_event_id: u64,
}

fn upgrade(card: CardId) -> Option<PlowUpgradeRule> {
    crate::cards::card(card)
        .ok()?
        .modifiers
        .into_iter()
        .find_map(|modifier| match modifier {
            crate::cards::Modifier::PlowUpgrade { rule } => Some(rule),
            _ => None,
        })
}
fn invalid(message: &str) -> RuleError {
    RuleError::InvalidFarmPlan(message.into())
}

/// Canonical cell sets. Farm remains the sole geometry validator, including
/// cells connected through other cells selected in this same operation.
pub(crate) fn card_plow_plans(farm: &Farm, source: PlowSource, maximum: usize) -> Vec<FarmPlan> {
    fn collect(
        farm: &Farm,
        empty: &[CellId],
        from: usize,
        maximum: usize,
        source: PlowSource,
        cells: &mut Vec<CellId>,
        out: &mut Vec<FarmPlan>,
    ) {
        if !cells.is_empty() {
            let plan = FarmPlan::Plow {
                cells: cells.clone(),
                source,
            };
            if farm.plan(plan.clone()).is_ok() {
                out.push(plan);
            }
        }
        if cells.len() == maximum {
            return;
        }
        for index in from..empty.len() {
            cells.push(empty[index]);
            collect(farm, empty, index + 1, maximum, source, cells, out);
            cells.pop();
        }
    }
    let mut result = vec![];
    collect(
        farm,
        &farm.construction_empty_cells(),
        0,
        maximum,
        source,
        &mut vec![],
        &mut result,
    );
    result
}

impl Game {
    fn available_ploughs(&self, player: usize) -> Vec<(PlowUseRef, PlowUpgradeRule)> {
        self.state
            .players
            .iter()
            .enumerate()
            .flat_map(|(owner, _)| {
                self.state
                    .card_table
                    .active_owned(owner)
                    .expect("known player")
                    .into_iter()
                    .filter_map(move |card| {
                        let rule = upgrade(card)?;
                        let food_fee = if owner == player {
                            0
                        } else {
                            rule.other_player_food_fee?
                        };
                        let stock = self.state.players[player]
                            .inventory
                            .get(&crate::Good::Food)
                            .copied()
                            .unwrap_or(0);
                        let recipient = self.state.players[owner]
                            .inventory
                            .get(&crate::Good::Food)
                            .copied()
                            .unwrap_or(0);
                        if stock < food_fee || recipient.checked_add(food_fee).is_none() {
                            return None;
                        }
                        let activation_event_id = self.state.card_table.activation(card)?.event_id;
                        let used = self
                            .state
                            .plow_uses
                            .get(&activation_event_id)
                            .and_then(|uses| uses.get(&player))
                            .copied()
                            .unwrap_or(0);
                        rule.maximum_uses
                            .is_none_or(|limit| used < limit)
                            .then_some((
                                PlowUseRef {
                                    card,
                                    owner,
                                    acting_player: player,
                                    food_fee,
                                    activation_event_id,
                                },
                                rule,
                            ))
                    })
            })
            .collect()
    }
    pub(crate) fn upgraded_plow_plans(&self, player: usize, space: &str) -> Vec<FarmPlan> {
        if !matches!(space, "plow_field" | "plow_and_sow") {
            return vec![];
        }
        self.available_ploughs(player)
            .into_iter()
            .filter(|(_, rule)| rule.allowed_spaces.allows(space))
            .flat_map(|(source, rule)| {
                card_plow_plans(
                    &self.state.players[player].farm,
                    PlowSource::Card { card: source.card },
                    rule.maximum_fields as usize,
                )
            })
            .collect()
    }
    pub(crate) fn validate_plow_source(
        &self,
        player: usize,
        space: &str,
        granted: bool,
        plan: &FarmPlan,
    ) -> Result<Option<PlowUseRef>, RuleError> {
        let FarmPlan::Plow { source, cells } = plan else {
            return Ok(None);
        };
        match source {
            PlowSource::Ordinary if granted || cells.len() == 1 => Ok(None),
            PlowSource::Ordinary => Err(invalid("ordinary ploughing requires exactly one field")),
            PlowSource::Card { card } => {
                if granted || !matches!(space, "plow_field" | "plow_and_sow") {
                    return Err(invalid("plough upgrade requires its ordinary action space"));
                }
                let (source, rule) = self
                    .available_ploughs(player)
                    .into_iter()
                    .find(|(s, _)| s.card == *card)
                    .ok_or_else(|| invalid("plough is unowned or exhausted"))?;
                if !rule.allowed_spaces.allows(space) {
                    return Err(invalid("plough does not allow this action space"));
                }
                if cells.is_empty() || cells.len() > rule.maximum_fields as usize {
                    return Err(invalid("plough field maximum exceeded"));
                }
                Ok(Some(source))
            }
        }
    }
    pub(crate) fn commit_plow_use(&mut self, source: PlowUseRef) -> Result<(), RuleError> {
        let fee = crate::goods(&[(crate::Good::Food, source.food_fee)]);
        crate::farm_actions::pay_inventory(
            &mut self.state.players[source.acting_player].inventory,
            &fee,
        )?;
        if source.food_fee > 0 {
            crate::add_goods(&mut self.state.players[source.owner].inventory, &fee);
        }
        let used = self
            .state
            .plow_uses
            .entry(source.activation_event_id)
            .or_default()
            .entry(source.acting_player)
            .or_default();
        *used = used
            .checked_add(1)
            .ok_or_else(|| invalid("plough usage overflow"))?;
        Ok(())
    }
}
