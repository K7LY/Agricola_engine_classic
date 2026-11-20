//! One real harvest owns the qualifying crop and birth results; card food has
//! one source balance and enters ordinary stock only through its actual receipt.
use super::*;
use crate::card_table::CardPlayHistory;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum HarvestScope {
    Full { event_id: u64 },
    Almanac { source: CardPlayHistory },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BountifulHarvestFacts {
    pub scope: HarvestScope,
    pub resources: u32,
    pub births: u32,
    pub rewarded: bool,
}
impl BountifulHarvestFacts {
    pub(crate) fn qualifies(self) -> bool {
        self.resources >= 2 && self.births >= 1 && !self.rewarded
    }
}
impl Game {
    pub(crate) fn bountiful_harvest_facts(
        &self,
        player: usize,
        operation: &OperationRef,
    ) -> Option<BountifulHarvestFacts> {
        if !matches!(
            operation.target.as_str(),
            "harvest-field" | "harvest-breeding" | "crop-harvest"
        ) || self
            .state
            .card_table
            .rule_source(player, CardId::BountifulHarvest)
            .is_none()
        {
            return None;
        }
        let mut operations = std::collections::HashMap::new();
        for op in self
            .state
            .lifecycle_trace
            .iter()
            .map(|event| &event.operation)
            .chain(
                self.state
                    .trace
                    .iter()
                    .filter_map(|event| event.operation.as_ref()),
            )
            .chain(
                self.state
                    .lifecycle
                    .iter()
                    .map(|step| &step.event.operation),
            )
            .chain(
                self.state
                    .timing_frames
                    .iter()
                    .flat_map(|frame| frame.suspended_operations()),
            )
        {
            operations.entry(op.event_id).or_insert(op);
        }
        let almanacs: std::collections::HashMap<_, _> = self
            .state
            .card_table
            .successful_plays()
            .filter(|source| source.card == CardId::Almanac)
            .map(|source| (source.event_id, source))
            .collect();
        let find_scope = |operation: &OperationRef| {
            let mut current = operation;
            loop {
                if current.target == "harvest" {
                    return Some(HarvestScope::Full {
                        event_id: current.event_id,
                    });
                }
                if current.target == "card-play"
                    && let Some(&source) = almanacs.get(&current.event_id)
                {
                    return Some(HarvestScope::Almanac { source });
                }
                current = operations.get(&current.parent_event_id?).copied()?;
            }
        };
        let scope = find_scope(operation)?;
        let mut facts = BountifulHarvestFacts {
            scope,
            resources: 0,
            births: 0,
            rewarded: false,
        };
        for event in self
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none() && event.round == self.state.round)
        {
            if matches!(event.result,Some(LifecycleResult::StoredGoodChange{source,change:stored_goods::StoredGoodChange::HarvestDeposit{harvest,..},..}) if source.owner==player&&source.card==CardId::BountifulHarvest&&harvest==scope)
            {
                facts.rewarded = true;
            }
            if event.actor != Some(player)
                || !matches!(
                    event.result,
                    Some(LifecycleResult::CropHarvest { .. } | LifecycleResult::Breeding { .. })
                )
                || find_scope(&event.operation) != Some(scope)
            {
                continue;
            }
            match &event.result {
                Some(LifecycleResult::CropHarvest { goods, .. }) => {
                    facts.resources = facts
                        .resources
                        .checked_add(goods.values().sum())
                        .expect("finite harvested crop quantity")
                }
                Some(LifecycleResult::Breeding { offspring, .. }) => {
                    facts.births = facts
                        .births
                        .checked_add(*offspring)
                        .expect("finite livestock births")
                }
                _ => {}
            }
        }
        Some(facts)
    }
    pub(crate) fn personal_supply_card_food(&self, player: usize) -> u32 {
        self.stored_good_source(player, CardId::BountifulHarvest)
            .map_or(0, |source| self.stored_good_remaining(source, Good::Food))
    }
    pub(crate) fn bountiful_harvest_points(&self, player: usize) -> i32 {
        self.personal_supply_card_food(player)
            .try_into()
            .expect("finite harvest reward points")
    }
}
