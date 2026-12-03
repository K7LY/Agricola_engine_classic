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
fn center_three() -> [CellId; 3] {
    [1, 2, 3].map(|x| CellId::new(x, 1).expect("physical interior farm cell"))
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

pub(crate) fn exact_plow_plans(farm: &Farm, fields: usize) -> Vec<FarmPlan> {
    card_plow_plans(farm, PlowSource::Ordinary, fields)
        .into_iter()
        .filter(|plan| matches!(plan, FarmPlan::Plow { cells, .. } if cells.len() == fields))
        .collect()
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
                let farm = &self.state.players[player].farm;
                let plough = PlowSource::Card { card: source.card };
                if source.card == CardId::ThreshingMachinePlow {
                    let plan = FarmPlan::Plow {
                        source: plough,
                        cells: center_three().to_vec(),
                    };
                    return farm
                        .plan(plan.clone())
                        .is_ok()
                        .then_some(plan)
                        .into_iter()
                        .collect();
                }
                card_plow_plans(farm, plough, rule.maximum_fields as usize)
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
                if *card == CardId::ThreshingMachinePlow
                    && (cells.len() != 3
                        || !center_three().into_iter().all(|cell| cells.contains(&cell)))
                {
                    return Err(invalid(
                        "Threshing Machine Plow requires the three interior cells",
                    ));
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

/// A round position identifies a board location without disclosing its card.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PickaxeSlot {
    Fixed { space: String },
    Round { round: u8 },
}

impl Game {
    pub(crate) fn pickaxe_neighbors(&self, source: &str) -> Vec<PickaxeSlot> {
        let default_layout = crate::board_layout::GREEN_ACTIONS.map(str::to_owned);
        let green = self.green_action_layout().unwrap_or(&default_layout);
        let adjacent = |space: &str| {
            crate::cards::topology_edge(source, space, &self.round_order, Some(green))
        };
        self.state
            .spaces
            .iter()
            .filter(|space| {
                space.implementation.usable()
                    && matches!(space.source, crate::action_spaces::ActionSpaceSource::Board)
                    && !self.round_order.contains(&space.id)
                    && adjacent(&space.id)
            })
            .map(|space| PickaxeSlot::Fixed {
                space: space.id.clone(),
            })
            .chain(
                self.round_order
                    .iter()
                    .enumerate()
                    .filter(|(_, space)| adjacent(space))
                    .map(|(index, _)| PickaxeSlot::Round {
                        round: index as u8 + 1,
                    }),
            )
            .collect()
    }

    fn pickaxe_marker_on(&self, slot: &PickaxeSlot, space: &str) -> bool {
        match slot {
            PickaxeSlot::Fixed { space: fixed } => fixed == space,
            PickaxeSlot::Round { round } => self
                .round_order
                .get(usize::from(round.saturating_sub(1)))
                .is_some_and(|revealed| revealed == space),
        }
    }

    pub(crate) fn queue_pickaxe_wood(&mut self, pending: &crate::Pending) -> Result<(), RuleError> {
        if !self
            .state
            .ground_pickaxe_wood
            .iter()
            .any(|slot| self.pickaxe_marker_on(slot, &pending.space))
        {
            return Ok(());
        }
        let operation = self.operation("goods-receive", Some(pending.action_event_id))?;
        let mut steps = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(pending.player),
            crate::rounds::LifecycleEffect::TakeGroundPickaxeWood {
                player: pending.player,
                space: pending.space.clone(),
            },
        );
        for step in &mut steps {
            step.event.action_cause = pending.action_cause();
        }
        self.state.lifecycle.extend(steps);
        Ok(())
    }

    pub(crate) fn take_pickaxe_wood(
        &mut self,
        player: usize,
        space: &str,
        cause: Option<crate::ActionUseCause>,
    ) -> Result<u32, RuleError> {
        if self.state.pending.as_ref().is_none_or(|pending| {
            pending.player != player || pending.space != space || pending.action_cause() != cause
        }) {
            return Err(invalid("Ground Pickaxe Plow receipt lost its actual visit"));
        }
        let mut stock = std::mem::take(&mut self.state.ground_pickaxe_wood);
        let previous = stock.len();
        stock.retain(|slot| !self.pickaxe_marker_on(slot, space));
        let wood = (previous - stock.len()) as u32;
        if wood == 0 {
            return Err(invalid("Ground Pickaxe Plow marker has already been taken"));
        }
        self.state.ground_pickaxe_wood = stock;
        let inventory = &mut self.state.players[player].inventory;
        let balance = inventory.entry(crate::Good::Wood).or_default();
        *balance = balance
            .checked_add(wood)
            .ok_or_else(|| invalid("Ground Pickaxe Plow receipt overflows"))?;
        self.record_action_receipt(cause, player, &crate::goods(&[(crate::Good::Wood, wood)]));
        Ok(wood)
    }
}
