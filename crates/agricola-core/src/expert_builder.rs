//! Completed extensions route one paid item to stock reserved for later house costs.
use crate::card_animals::{CardAnimalHolding, CardAnimalMovement};
use crate::occupation_sources::RuleSource;
use crate::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ExpertBuilderMaterials {
    pub wood: u32,
    pub clay: u32,
    pub reed: u32,
    pub stone: u32,
}

impl ExpertBuilderMaterials {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn from_inventory(inventory: &Inventory) -> Self {
        let amount = |good| inventory.get(&good).copied().unwrap_or(0);
        Self {
            wood: amount(Good::Wood),
            clay: amount(Good::Clay),
            reed: amount(Good::Reed),
            stone: amount(Good::Stone),
        }
    }

    pub(crate) fn goods(self) -> Inventory {
        goods(&[
            (Good::Wood, self.wood),
            (Good::Clay, self.clay),
            (Good::Reed, self.reed),
            (Good::Stone, self.stone),
        ])
    }

    pub(crate) fn checked_sub(self, cost: Self) -> Option<Self> {
        Some(Self {
            wood: self.wood.checked_sub(cost.wood)?,
            clay: self.clay.checked_sub(cost.clay)?,
            reed: self.reed.checked_sub(cost.reed)?,
            stone: self.stone.checked_sub(cost.stone)?,
        })
    }

    fn bounded_by(self, cost: Self) -> Self {
        Self {
            wood: self.wood.min(cost.wood),
            clay: self.clay.min(cost.clay),
            reed: self.reed.min(cost.reed),
            stone: self.stone.min(cost.stone),
        }
    }

    fn saturating_add(self, other: Self) -> Self {
        Self {
            wood: self.wood.saturating_add(other.wood),
            clay: self.clay.saturating_add(other.clay),
            reed: self.reed.saturating_add(other.reed),
            stone: self.stone.saturating_add(other.stone),
        }
    }
}

pub(crate) fn selected_materials(
    rooms: &[cards::RoomCostChoice],
    renovation: Option<cards::HouseCostPlan>,
) -> ExpertBuilderMaterials {
    rooms
        .iter()
        .map(|choice| choice.expert_builder())
        .chain(renovation.map(|plan| plan.expert_builder))
        .fold(
            ExpertBuilderMaterials::default(),
            ExpertBuilderMaterials::saturating_add,
        )
}

fn invalid() -> RuleError {
    RuleError::InvalidDecision("Expert Builder payment or stock no longer matches".into())
}

impl Game {
    fn expert_builder_state(&self, source: RuleSource) -> Option<&Inventory> {
        self.state.card_animal_states.iter().find_map(|state| {
            if state.source == source
                && let CardAnimalHolding::StoredGoods { goods } = &state.holding
            {
                return Some(goods);
            }
            None
        })
    }

    pub(crate) fn expert_builder_balance(&self, player: usize) -> ExpertBuilderMaterials {
        if !self
            .state
            .card_table
            .effect_is_active(CardId::ExpertBuilder)
        {
            return ExpertBuilderMaterials::default();
        }
        self.state
            .card_table
            .rule_source(player, CardId::ExpertBuilder)
            .and_then(|source| self.expert_builder_state(source))
            .map_or_else(
                ExpertBuilderMaterials::default,
                ExpertBuilderMaterials::from_inventory,
            )
    }

    pub(crate) fn expert_builder_allocations(
        &self,
        player: usize,
        cost: &Inventory,
        pelt_roof_reed: u32,
    ) -> Vec<ExpertBuilderMaterials> {
        let mut cost = ExpertBuilderMaterials::from_inventory(cost);
        cost.reed = cost.reed.saturating_sub(pelt_roof_reed);
        let maximum = self.expert_builder_balance(player).bounded_by(cost);
        let mut allocations = vec![];
        for wood in 0..=maximum.wood {
            for clay in 0..=maximum.clay {
                for reed in 0..=maximum.reed {
                    for stone in 0..=maximum.stone {
                        let allocation = ExpertBuilderMaterials {
                            wood,
                            clay,
                            reed,
                            stone,
                        };
                        if !allocation.is_empty() {
                            allocations.push(allocation);
                        }
                    }
                }
            }
        }
        allocations
    }

    pub(crate) fn expert_builder_payment(
        &self,
        player: usize,
        materials: ExpertBuilderMaterials,
        personal_cost: &mut Inventory,
    ) -> Result<Option<RuleSource>, RuleError> {
        if materials.is_empty() {
            return Ok(None);
        }
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::ExpertBuilder)
            .ok_or_else(invalid)?;
        let cost = materials.goods();
        if self
            .expert_builder_state(source)
            .is_none_or(|stock| !farm_actions::affordable(stock, &cost))
        {
            return Err(invalid());
        }
        farm_actions::pay_inventory(personal_cost, &cost).map_err(|_| invalid())?;
        Ok(Some(source))
    }

    pub(crate) fn pay_expert_builder(
        &mut self,
        source: RuleSource,
        materials: ExpertBuilderMaterials,
    ) -> Result<(), RuleError> {
        let stock = self
            .state
            .card_animal_states
            .iter_mut()
            .find(|state| state.source == source)
            .ok_or_else(invalid)?;
        let CardAnimalHolding::StoredGoods { goods } = &mut stock.holding else {
            return Err(invalid());
        };
        farm_actions::pay_inventory(goods, &materials.goods()).map_err(|_| invalid())
    }

    pub(crate) fn extension_materials(&self, player: usize, operation: &OperationRef) -> Inventory {
        if operation.target != "house-extend" {
            return Inventory::new();
        }
        let Some(farm) = self.state.trace[self.state.round_context.work_trace_start..]
            .iter()
            .rev()
            .find(|entry| {
                entry.actor == player
                    && entry.stage == Stage::FarmBoundary
                    && entry.boundary == Some(Boundary::After)
                    && entry.operation.as_ref() == Some(operation)
            })
            .and_then(|entry| entry.farm.as_ref())
            .filter(|farm| farm.result.is_some())
        else {
            return Inventory::new();
        };
        let mut available = ExpertBuilderMaterials::from_inventory(&farm.cost).goods();
        for event in &self.state.lifecycle_trace {
            if event.boundary.is_none()
                && let Some(LifecycleResult::CardAnimals {
                    source,
                    movement: CardAnimalMovement::StorePaidBuildingResource { good },
                }) = &event.result
                && source.trigger_event_id == operation.event_id
                && let Some(amount) = available.get_mut(good)
            {
                *amount = amount.saturating_sub(1);
            }
        }
        available.retain(|_, amount| *amount > 0);
        available
    }

    pub(crate) fn store_expert_builder_resource(
        &self,
        player: usize,
        source: &AbilityReceiptSource,
        good: Good,
    ) -> Result<CardAnimalHolding, RuleError> {
        let operation = self.state.trace[self.state.round_context.work_trace_start..]
            .iter()
            .rev()
            .filter_map(|entry| entry.operation.as_ref())
            .find(|operation| operation.event_id == source.trigger_event_id)
            .ok_or_else(invalid)?;
        if source.card() != CardId::ExpertBuilder
            || !self
                .extension_materials(player, operation)
                .contains_key(&good)
            || self.state.lifecycle_trace.iter().any(|event| {
                matches!(&event.result, Some(LifecycleResult::CardAnimals {
                    source: previous,
                    movement: CardAnimalMovement::StorePaidBuildingResource { .. },
                }) if previous == source)
            })
        {
            return Err(invalid());
        }
        let mut goods = self
            .expert_builder_state(source.source)
            .cloned()
            .unwrap_or_default();
        let amount = goods.entry(good).or_default();
        *amount = amount.checked_add(1).ok_or_else(invalid)?;
        Ok(CardAnimalHolding::StoredGoods { goods })
    }
}
