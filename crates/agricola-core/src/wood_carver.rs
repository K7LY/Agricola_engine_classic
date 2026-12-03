//! The selected payment owns the discount; the played source owns its round use.
use super::*;
use crate::farm::{CellId, FarmPlan, HouseMaterial};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FarmDiscount {
    Room { cell: CellId },
    Stables {},
    Fences {},
}
impl FarmDiscount {
    pub(crate) fn matches(self, plan: &FarmPlan, material: HouseMaterial) -> bool {
        match (self, plan) {
            (Self::Room { cell }, FarmPlan::Build { rooms, .. }) => {
                material == HouseMaterial::Wood && rooms.contains(&cell)
            }
            (Self::Stables {}, FarmPlan::Build { stables, .. }) => !stables.is_empty(),
            (Self::Fences {}, FarmPlan::Fence { edges }) => !edges.is_empty(),
            _ => false,
        }
    }
}
impl Game {
    pub(crate) fn wood_carver_available(
        &self,
        player: usize,
    ) -> Option<crate::occupation_sources::RuleSource> {
        self.state
            .card_table
            .rule_source(player, CardId::WoodCarver)
            .filter(|source| !self.source_used_in_round(source.use_key()))
    }
    pub(crate) fn validate_selected_wood_carver(
        &self,
        player: usize,
        activation: Option<crate::occupation_sources::RuleSource>,
    ) -> Result<(), RuleError> {
        if activation
            .is_some_and(|activation| self.wood_carver_available(player) != Some(activation))
        {
            return Err(RuleError::InvalidDecision(
                "selected Wood Carver activation is unavailable".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn validate_wood_carver_choice(
        &self,
        player: usize,
        cost: &cards::CostChoice,
    ) -> Result<(), RuleError> {
        if cost.uses_wood_carver() && self.wood_carver_available(player).is_none() {
            return Err(RuleError::InvalidDecision(
                "Wood Carver is unavailable this round".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn card_cost_choices(
        &self,
        player: usize,
        card: CardId,
        owned: &[CardId],
    ) -> Vec<cards::CostChoice> {
        let mut choices = cards::play_cost_choices(card, owned, self.card_farm_facts(player))
            .expect("supported card");
        if self.wood_carver_available(player).is_some()
            && cards::metadata(card).kind != cards::CardKind::Occupation
        {
            choices.extend(
                choices
                    .clone()
                    .into_iter()
                    .map(|base| cards::CostChoice::WoodCarver {
                        base: Box::new(base),
                    }),
            );
        }
        if cards::metadata(card).kind == cards::CardKind::Occupation {
            choices.extend(self.occupation_cost_choices(1).into_iter().skip(1));
        }
        self.extend_material_card_choices(player, card, &mut choices);
        choices
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn quote_farm_discounted(
        &self,
        player: usize,
        farm: &crate::farm::Farm,
        plan: &FarmPlan,
        room_costs: &[cards::RoomCostChoice],
        renovation_cost: Option<cards::HouseCostPlan>,
        context: crate::farm_actions::FarmCostContext<'_>,
        discount: Option<FarmDiscount>,
    ) -> Result<Inventory, RuleError> {
        let mut cost =
            self.quote_farm_cost(player, farm, plan, room_costs, renovation_cost, context)?;
        if let Some(discount) = discount {
            if !discount.matches(plan, farm.material())
                || self.wood_carver_available(player).is_none()
            {
                return Err(RuleError::InvalidDecision(
                    "invalid Wood Carver cost selection".into(),
                ));
            }
            let scope_cost = match discount {
                FarmDiscount::Room { cell } => {
                    let FarmPlan::Build { rooms, .. } = plan else {
                        unreachable!()
                    };
                    let index = rooms
                        .iter()
                        .position(|&room| room == cell)
                        .expect("matched selected room");
                    context
                        .grant
                        .and_then(cards::GrantedAction::fixed_cost)
                        .cloned()
                        .map(Ok)
                        .unwrap_or_else(|| {
                            self.room_build_cost(player, farm, room_costs[index], context.grant)
                        })?
                }
                FarmDiscount::Stables {} => {
                    let FarmPlan::Build { stables, .. } = plan else {
                        unreachable!()
                    };
                    let child = FarmPlan::Build {
                        rooms: vec![],
                        stables: stables.clone(),
                    };
                    self.quote_farm_cost(player, farm, &child, &[], None, context)?
                }
                FarmDiscount::Fences {} => cost.clone(),
            };
            if scope_cost.get(&Good::Wood).copied().unwrap_or(0) == 0 {
                return Err(RuleError::InvalidDecision(
                    "Wood Carver requires a positive wood cost in its selected scope".into(),
                ));
            }
            *cost
                .get_mut(&Good::Wood)
                .expect("positive selected wood payment") -= 1;
            cost.retain(|_, amount| *amount > 0);
        }
        Ok(cost)
    }
}
