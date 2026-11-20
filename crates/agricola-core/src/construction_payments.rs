//! A selected construction payment binds its activation while public replay rebinds it.
use crate::{
    cards,
    farm::FarmPlan,
    farm_actions::{FarmChoice, FarmCostContext},
    *,
};
use std::num::NonZeroU32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConstructionPayment {
    pub source: occupation_sources::RuleSource,
    pub covered_wood: NonZeroU32,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConstructionPaymentReference {
    pub source_card: CardId,
    pub covered_wood: NonZeroU32,
}
impl From<ConstructionPayment> for ConstructionPaymentReference {
    fn from(payment: ConstructionPayment) -> Self {
        Self {
            source_card: payment.source.card(),
            covered_wood: payment.covered_wood,
        }
    }
}
impl ConstructionPaymentReference {
    pub(crate) fn resolve(
        self,
        game: &Game,
        player: usize,
    ) -> Result<ConstructionPayment, RuleError> {
        let payment = game.construction_payment(player, self.covered_wood.get())?;
        if payment.source.card() != self.source_card {
            return Err(RuleError::InvalidDecision(
                "construction payment source differs from record".into(),
            ));
        }
        Ok(payment)
    }
}
pub(crate) fn supports(plan: &FarmPlan) -> bool {
    matches!(plan, FarmPlan::Fence { .. })
        || matches!(plan, FarmPlan::Build { stables, .. } if !stables.is_empty())
}
impl Game {
    pub(crate) fn construction_payment_source(
        &self,
        player: usize,
    ) -> Option<occupation_sources::RuleSource> {
        self.state
            .card_table
            .rule_cards(player)
            .ok()?
            .into_iter()
            .find_map(|card| {
                cards::card(card)
                    .ok()?
                    .modifiers
                    .contains(&cards::Modifier::WoodStoneConstructionPayment)
                    .then(|| self.state.card_table.rule_source(player, card))
                    .flatten()
            })
    }
    pub fn construction_payment(
        &self,
        player: usize,
        covered_wood: u32,
    ) -> Result<ConstructionPayment, RuleError> {
        check_player(player)?;
        let covered_wood = NonZeroU32::new(covered_wood).ok_or_else(|| {
            RuleError::InvalidDecision("substitute positive construction Wood".into())
        })?;
        let source = self.construction_payment_source(player).ok_or_else(|| {
            RuleError::InvalidDecision(
                "construction substitution requires its active source".into(),
            )
        })?;
        Ok(ConstructionPayment {
            source,
            covered_wood,
        })
    }
    pub(crate) fn validate_construction_payment(
        &self,
        player: usize,
        payment: Option<ConstructionPayment>,
    ) -> Result<(), RuleError> {
        if let Some(payment) = payment
            && (self.construction_payment_source(player) != Some(payment.source)
                || !self.state.card_table.rule_source_live(payment.source))
        {
            return Err(RuleError::InvalidDecision(
                "stale construction payment source".into(),
            ));
        }
        Ok(())
    }
    fn construction_wood_cost(
        &self,
        player: usize,
        farm: &farm::Farm,
        plan: &FarmPlan,
        context: FarmCostContext<'_>,
        discount: Option<wood_carver::FarmDiscount>,
    ) -> Result<u32, RuleError> {
        let construction = match plan {
            FarmPlan::Build { stables, .. } if !stables.is_empty() => FarmPlan::Build {
                rooms: vec![],
                stables: stables.clone(),
            },
            FarmPlan::Fence { .. } => plan.clone(),
            _ => {
                return Err(RuleError::InvalidDecision(
                    "Stone substitution requires a stable or fence build".into(),
                ));
            }
        };
        let discount = discount.filter(|scope| scope.matches(&construction, farm.material()));
        Ok(self
            .quote_farm_discounted(player, farm, &construction, &[], None, context, discount)?
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0))
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn quote_farm_payment(
        &self,
        player: usize,
        farm: &farm::Farm,
        plan: &FarmPlan,
        room_costs: &[cards::RoomCostChoice],
        renovation_cost: Option<cards::HouseCostPlan>,
        context: FarmCostContext<'_>,
        discount: Option<wood_carver::FarmDiscount>,
        payment: Option<ConstructionPayment>,
    ) -> Result<Inventory, RuleError> {
        self.validate_construction_payment(player, payment)?;
        let mut cost = self.quote_farm_discounted(
            player,
            farm,
            plan,
            room_costs,
            renovation_cost,
            context,
            discount,
        )?;
        if let Some(payment) = payment {
            let covered = payment.covered_wood.get();
            let eligible = self.construction_wood_cost(player, farm, plan, context, discount)?;
            if covered > eligible {
                return Err(RuleError::InvalidDecision(
                    "substitution exceeds the remaining construction Wood cost".into(),
                ));
            }
            let wood = cost
                .get_mut(&Good::Wood)
                .ok_or_else(|| RuleError::InvalidDecision("no construction Wood remains".into()))?;
            *wood -= covered;
            let stone = cost
                .get(&Good::Stone)
                .copied()
                .unwrap_or(0)
                .checked_add(covered.div_ceil(2))
                .ok_or_else(|| {
                    RuleError::InvalidDecision("construction payment overflow".into())
                })?;
            cost.insert(Good::Stone, stone);
            cost.retain(|_, amount| *amount > 0);
        }
        Ok(cost)
    }
    pub(crate) fn with_construction_payment_choices(
        &self,
        player: usize,
        farm: &farm::Farm,
        mut choices: Vec<FarmChoice>,
        grant: Option<&cards::GrantedAction>,
    ) -> Vec<FarmChoice> {
        let Some(source) = self.construction_payment_source(player) else {
            return choices;
        };
        let extra: Vec<_> = choices
            .iter()
            .filter(|choice| choice.construction_payment.is_none() && supports(&choice.plan))
            .flat_map(|choice| {
                let context = FarmCostContext {
                    grant,
                    work_turn: self.farm_work_turn(),
                    decline_hedge_keeper: choice.decline_hedge_keeper,
                    wood_substitution: choice.wood_substitution,
                };
                let wood = self
                    .construction_wood_cost(player, farm, &choice.plan, context, choice.wood_carver)
                    .unwrap_or(0);
                (1..=wood)
                    .map(|covered| {
                        let mut selected = choice.clone();
                        selected.construction_payment = Some(ConstructionPayment {
                            source,
                            covered_wood: NonZeroU32::new(covered).expect("positive coverage"),
                        });
                        selected
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        choices.extend(extra);
        choices
    }
}
