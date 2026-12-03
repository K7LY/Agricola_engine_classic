//! Direct seed transfers bind to the successful plow's immutable farm snapshot.
use super::*;
use crate::{
    farm::{Cell, CellId, Crop, FarmPlan, Planting},
    occupation_sources::RuleSource,
    rounds::{LifecycleEffect, LifecycleStep},
};
use std::collections::VecDeque;
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IrrigationSeed {
    pub from: CellId,
    pub stack_index: usize,
    pub to: CellId,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IrrigationChoice {
    pub seeds: Vec<IrrigationSeed>,
    pub smallholder: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IrrigationSeedSource {
    pub seed: IrrigationSeed,
    pub source: CropStackRef,
    pub crop: Crop,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IrrigationQuote {
    pub source: RuleSource,
    pub plow: OperationRef,
    pub seeds: Vec<IrrigationSeedSource>,
    pub smallholder: bool,
}
impl IrrigationQuote {
    fn plan(&self) -> FarmPlan {
        let plantings = self
            .seeds
            .iter()
            .map(|seed| Planting {
                site: seed.seed.to.into(),
                crop: seed.crop,
            })
            .collect();
        if self.smallholder {
            FarmPlan::SowWithSmallholder { plantings }
        } else {
            FarmPlan::Sow { plantings }
        }
    }
    fn goods(&self) -> Inventory {
        let mut goods = Inventory::new();
        for seed in &self.seeds {
            *goods.entry(seed.crop.good()).or_default() += 1;
        }
        goods
    }
}
fn invalid(message: &str) -> RuleError {
    RuleError::InvalidDecision(message.into())
}
impl Game {
    fn irrigation_plow(
        &self,
        player: usize,
        operation: &OperationRef,
    ) -> Option<&farm_actions::FarmResult> {
        if operation.target != "field-plow" {
            return None;
        }
        self.state
            .trace
            .iter()
            .rev()
            .find(|event| {
                event.actor == player
                    && event.boundary == Some(Boundary::After)
                    && event.operation.as_ref() == Some(operation)
            })
            .and_then(|event| event.farm.as_ref()?.result.as_deref())
    }
    pub(crate) fn quote_irrigation(
        &self,
        player: usize,
        operation: &OperationRef,
        choice: &IrrigationChoice,
    ) -> Result<IrrigationQuote, RuleError> {
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::IrrigationCanal)
            .ok_or_else(|| invalid("irrigation source is absent"))?;
        let plow = self
            .irrigation_plow(player, operation)
            .ok_or_else(|| invalid("irrigation needs an actual completed plow"))?;
        if choice.seeds.is_empty() {
            return Err(invalid("irrigation requires a seed"));
        }
        let mut seen = BTreeSet::new();
        let mut used = BTreeMap::<(CellId, usize), u32>::new();
        let mut seeds = vec![];
        for seed in &choice.seeds {
            if !seen.insert(seed.to)
                || !matches!(plow.before.cell(seed.to), Cell::Empty)
                || !matches!(plow.after.cell(seed.to), Cell::Field { .. })
                || !self.state.players[player]
                    .farm
                    .empty_fields()
                    .contains(&seed.to)
                || !plow.after.neighbors(seed.to).any(|cell| cell == seed.from)
            {
                return Err(invalid(
                    "irrigation requires a distinct new adjacent empty field",
                ));
            }
            let Cell::Field { id: field, stacks } = plow.before.cell(seed.from) else {
                return Err(invalid("irrigation donor did not exist before plowing"));
            };
            let stack = stacks
                .get(seed.stack_index)
                .filter(|stack| matches!(stack.crop, Crop::Grain | Crop::Vegetable))
                .ok_or_else(|| invalid("irrigation donor was not planted with a food crop"))?;
            let crop_source = CropStackRef::Farm {
                cell: seed.from,
                field: *field,
                stack: stack.id,
            };
            self.validate_crop_source(player, crop_source)?;
            let live = self.state.players[player]
                .farm
                .field_stacks(seed.from)
                .iter()
                .find(|current| current.id == stack.id)
                .ok_or_else(|| invalid("irrigation donor is absent"))?
                .count;
            let count = used.entry((seed.from, seed.stack_index)).or_default();
            *count += 1;
            if *count > stack.count.min(live) {
                return Err(invalid("irrigation donor has too few crops"));
            }
            seeds.push(IrrigationSeedSource {
                seed: seed.clone(),
                source: crop_source,
                crop: stack.crop,
            });
        }
        let quote = IrrigationQuote {
            source,
            plow: operation.clone(),
            seeds,
            smallholder: choice.smallholder,
        };
        self.plan_irrigated_sow_body(player, &self.state.players[player].farm, &quote.plan())?;
        Ok(quote)
    }
    fn irrigation_candidates(
        &self,
        player: usize,
        operation: &OperationRef,
    ) -> Vec<Vec<IrrigationSeed>> {
        if self
            .state
            .card_table
            .rule_source(player, CardId::IrrigationCanal)
            .is_none()
        {
            return vec![];
        }
        let Some(plow) = self.irrigation_plow(player, operation) else {
            return vec![];
        };
        let new = plow
            .after
            .fields()
            .into_iter()
            .filter(|&cell| {
                matches!(plow.before.cell(cell), Cell::Empty)
                    && self.state.players[player]
                        .farm
                        .empty_fields()
                        .contains(&cell)
            })
            .collect::<Vec<_>>();
        let mut candidates = Vec::new();
        for to in new {
            let donors = plow
                .after
                .neighbors(to)
                .flat_map(|from| {
                    plow.before
                        .field_stacks(from)
                        .iter()
                        .enumerate()
                        .filter_map(move |(stack_index, stack)| {
                            matches!(stack.crop, Crop::Grain | Crop::Vegetable).then_some(
                                IrrigationSeed {
                                    from,
                                    stack_index,
                                    to,
                                },
                            )
                        })
                })
                .collect::<Vec<_>>();
            candidates.push(donors);
        }
        candidates
    }

    pub(crate) fn has_irrigation_choice(&self, player: usize, operation: &OperationRef) -> bool {
        self.irrigation_candidates(player, operation)
            .into_iter()
            .flatten()
            .any(|seed| {
                self.quote_irrigation(
                    player,
                    operation,
                    &IrrigationChoice {
                        seeds: vec![seed],
                        smallholder: false,
                    },
                )
                .is_ok()
            })
    }

    pub(crate) fn irrigation_choices(
        &self,
        player: usize,
        operation: &OperationRef,
    ) -> Vec<IrrigationChoice> {
        let candidates = self.irrigation_candidates(player, operation);
        fn collect(
            game: &Game,
            player: usize,
            operation: &OperationRef,
            candidates: &[Vec<IrrigationSeed>],
            index: usize,
            seeds: &mut Vec<IrrigationSeed>,
            result: &mut Vec<IrrigationChoice>,
        ) {
            if index == candidates.len() {
                if !seeds.is_empty() {
                    for smallholder in [false, true] {
                        let choice = IrrigationChoice {
                            seeds: seeds.clone(),
                            smallholder,
                        };
                        if game.quote_irrigation(player, operation, &choice).is_ok() {
                            result.push(choice);
                        }
                    }
                }
                return;
            }
            collect(
                game,
                player,
                operation,
                candidates,
                index + 1,
                seeds,
                result,
            );
            for seed in &candidates[index] {
                seeds.push(seed.clone());
                collect(
                    game,
                    player,
                    operation,
                    candidates,
                    index + 1,
                    seeds,
                    result,
                );
                seeds.pop();
            }
        }
        let mut result = vec![];
        collect(
            self,
            player,
            operation,
            &candidates,
            0,
            &mut vec![],
            &mut result,
        );
        result
    }
    pub(crate) fn queue_irrigation(
        &mut self,
        ability: AbilityReceiptSource,
        frame_id: u64,
        plow: OperationRef,
        action_cause: Option<ActionUseCause>,
        choice: IrrigationChoice,
    ) -> Result<(), RuleError> {
        let player = ability.source.user();
        if ability.card() != CardId::IrrigationCanal
            || !self.granted_timing_source_owned(player, frame_id, ability.key)
            || ability.trigger_event_id != plow.event_id
        {
            return Err(invalid("irrigation lost its live plow source"));
        }
        let quote = self.quote_irrigation(player, &plow, &choice)?;
        if quote.source != ability.source {
            return Err(invalid("irrigation source changed"));
        }
        let sow = self.operation("crop-sow", Some(plow.event_id))?;
        let transfer = self.operation("crop-transfer", Some(sow.event_id))?;
        let mut queue = VecDeque::new();
        queue.push_back(LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &sow,
            Some(Boundary::Before),
            Some(player),
            LifecycleEffect::None,
        ));
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &transfer,
            Some(player),
            LifecycleEffect::TransferIrrigationSeeds {
                quote: quote.clone(),
            },
        );
        queue.push_back(LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &sow,
            None,
            Some(player),
            LifecycleEffect::SowIrrigation { quote },
        ));
        queue.push_back(LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &sow,
            Some(Boundary::After),
            Some(player),
            LifecycleEffect::None,
        ));
        for step in &mut queue {
            step.event.action_cause = action_cause;
        }
        queue.push_back(LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &plow,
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
    pub(crate) fn transfer_irrigation_seeds(
        &mut self,
        quote: &IrrigationQuote,
    ) -> Result<LifecycleResult, RuleError> {
        let player = quote.source.user();
        let choice = IrrigationChoice {
            seeds: quote.seeds.iter().map(|s| s.seed.clone()).collect(),
            smallholder: quote.smallholder,
        };
        if self.quote_irrigation(player, &quote.plow, &choice)? != *quote {
            return Err(invalid("irrigation seed quote changed"));
        }
        let before = self.state.players[player].farm.clone();
        let mut after = before.clone();
        for seed in &quote.seeds {
            let CropStackRef::Farm { stack, .. } = seed.source else {
                return Err(invalid("irrigation requires physical donors"));
            };
            let removed = after
                .withdraw_crop_stack(stack, 1)
                .map_err(|e| invalid(&e.to_string()))?;
            if removed != goods(&[(seed.crop.good(), 1)]) {
                return Err(invalid("irrigation seed crop changed"));
            }
        }
        self.state.players[player].farm = after.clone();
        Ok(LifecycleResult::IrrigationSeedTransfer {
            quote: quote.clone(),
            before: Box::new(before),
            after: Box::new(after),
            goods: quote.goods(),
        })
    }
    pub(crate) fn sow_irrigation(
        &mut self,
        quote: &IrrigationQuote,
        operation: &OperationRef,
    ) -> Result<LifecycleResult, RuleError> {
        let player = quote.source.user();
        if !self.state.card_table.rule_source_live(quote.source)||operation.target!="crop-sow"||operation.parent_event_id!=Some(quote.plow.event_id)||!self.state.lifecycle_trace.iter().any(|event|event.boundary.is_none()&&event.operation.parent_event_id==Some(operation.event_id)&&matches!(&event.result,Some(LifecycleResult::IrrigationSeedTransfer{quote:actual,..})if actual==quote)) {return Err(invalid("irrigation sow requires its actual transferred seeds"));}
        let before = self.state.players[player].farm.clone();
        let (after, cost, outcome) =
            self.plan_irrigated_sow_body(player, &before, &quote.plan())?;
        if cost != quote.goods() {
            return Err(invalid(
                "irrigation sow seed debit differs from its transfer",
            ));
        }
        let outcome = outcome.ok_or_else(|| invalid("irrigation did not sow"))?;
        self.state.players[player].farm = after.clone();
        self.state.players[player].card_crops = outcome.card_crops;
        Ok(LifecycleResult::IrrigationSow {
            quote: quote.clone(),
            before: Box::new(before),
            after: Box::new(after),
            sow: Box::new(outcome.result),
            seeds: cost,
        })
    }
}
