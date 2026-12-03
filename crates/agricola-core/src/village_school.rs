//! A private hand discard reduces one current payment within the acting family's turn.
use crate::occupation_sources::RuleSource;
use crate::rounds::LifecycleEffect;
use crate::*;

pub(crate) const MATERIALS: [Good; 4] = [Good::Wood, Good::Clay, Good::Reed, Good::Stone];

pub(crate) fn reduce(cost: &mut Inventory, resource: Good) -> bool {
    if !cards::is_building_resource(resource) || cost.get(&resource).copied().unwrap_or(0) == 0 {
        return false;
    }
    farm_actions::pay_inventory(cost, &goods(&[(resource, 1)]))
        .expect("a positive requested resource was checked");
    true
}

pub(crate) fn fund_one_shortage(stock: &Inventory, cost: &Inventory) -> Option<Good> {
    let mut deficit = None;
    for (&good, &cost) in cost {
        let missing = cost.saturating_sub(stock.get(&good).copied().unwrap_or(0));
        if missing > 0 {
            if missing != 1 || deficit.is_some() || !cards::is_building_resource(good) {
                return None;
            }
            deficit = Some(good);
        }
    }
    deficit
}

pub(crate) fn eligible_farm_payment(plan: &farm::FarmPlan) -> bool {
    matches!(
        plan,
        farm::FarmPlan::Build { .. }
            | farm::FarmPlan::Renovate { .. }
            | farm::FarmPlan::Fence { .. }
    )
}

fn invalid() -> RuleError {
    RuleError::InvalidDecision("Village School discount is unavailable".into())
}

impl Game {
    pub(crate) fn village_school_projected_farm_cost(
        &self,
        player: usize,
        plan: &farm::FarmPlan,
        stock: &Inventory,
        cost: &Inventory,
    ) -> bool {
        crate::cut_willows::project_material_payment(
            stock,
            &mut cost.clone(),
            &mut self.willow_stock(player, self.state.pending.as_ref()),
            &mut (eligible_farm_payment(plan)
                && self
                    .village_school_source(player, self.state.pending.as_ref(), None)
                    .is_some()),
        )
    }

    pub(crate) fn apply_village_school_discount(
        &self,
        player: usize,
        payment: Option<u64>,
        cost: &mut Inventory,
    ) -> Result<(), RuleError> {
        if let Some(resource) = self.village_school_discount(player, payment)
            && !reduce(cost, resource)
        {
            return Err(invalid());
        }
        Ok(())
    }

    pub(crate) fn can_discount_ability_payment(
        &self,
        player: usize,
        cause: Option<ActionUseCause>,
        cost: &Inventory,
    ) -> bool {
        let Some(pending) = self.state.pending.as_ref() else {
            return false;
        };
        pending.action_cause().is_some()
            && (cause == pending.action_cause()
                || cause.is_none() && self.state.phase == Phase::Work)
            && crate::cut_willows::project_material_payment(
                &self.state.players[player].inventory,
                &mut cost.clone(),
                &mut self.willow_stock(player, Some(pending)),
                &mut self
                    .village_school_source(player, Some(pending), None)
                    .is_some(),
            )
    }

    pub(crate) fn village_school_source(
        &self,
        player: usize,
        pending: Option<&Pending>,
        selected_card: Option<CardId>,
    ) -> Option<RuleSource> {
        if !self.state.card_table.may_discard_hand_cards(player) {
            return None;
        }
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::VillageSchool)?;
        if !self
            .state
            .card_table
            .hand(player)
            .ok()?
            .iter()
            .any(|&card| Some(card) != selected_card)
        {
            return None;
        }
        if let Some(pending) = pending {
            let action = pending.worker_action()?;
            let family_movement_fee =
                matches!(action.completion, PendingCompletion::WorkMovement { .. })
                    && action.stage == Stage::WorkerMoveBody;
            if pending.player != player
                || action.player != player
                || !matches!(action.worker, WorkerRef::Family { .. })
                || (action.action_use.placement.is_none()
                    && action.action_use.movement.is_none()
                    && !family_movement_fee)
                || self.source_used_in_turn(source.use_key(), Some(action.work_turn_event_id))
            {
                return None;
            }
        } else if self.state.phase != Phase::Work
            || self.state.current_player != Some(player)
            || !self.has_available_family(player)
        {
            return None;
        }
        Some(source)
    }

    pub(crate) fn village_school_discount(
        &self,
        player: usize,
        payment: Option<u64>,
    ) -> Option<Good> {
        let payment = payment?;
        self.state.lifecycle_trace.iter().rev().find_map(|event| {
            if event.actor != Some(player)
                || event.boundary.is_some()
                || event.operation.parent_event_id != Some(payment)
            {
                return None;
            }
            match &event.result {
                Some(LifecycleResult::VillageSchoolDiscount { resource, .. }) => Some(*resource),
                _ => None,
            }
        })
    }

    pub(crate) fn village_school_preserves_branch_payment(
        &self,
        player: usize,
        event_id: u64,
    ) -> bool {
        let Some(resource) = self.village_school_discount(player, Some(event_id)) else {
            return true;
        };
        let Some(pending) = self.state.pending.as_ref() else {
            return false;
        };
        let mut cost = if pending.stage == Stage::CardPaymentBody {
            pending
                .card_play
                .as_ref()
                .map(|play| play.quote().pay.clone())
        } else {
            pending.farm_fact().map(|fact| fact.cost)
        }
        .unwrap_or_default();
        reduce(&mut cost, resource) && crate::branch_collector::uses_clay_or_stone(&cost)
    }

    pub(crate) fn village_school_offer(
        &self,
        player: usize,
        event_id: u64,
    ) -> Option<(Vec<usize>, Vec<Good>, bool)> {
        let pending = self.state.pending.as_ref()?;
        let (cost, selected_play) =
            self.current_material_payment(player, pending, event_id, CardId::VillageSchool)?;
        let used_willow = self.paid_willow_wood(player, Some(event_id));
        let willow_available = used_willow || self.willow_stock(player, Some(pending)) > 0;
        let selected_card = selected_play.map(|play| play.card());
        self.village_school_source(player, Some(pending), selected_card)?;
        let positions = self
            .state
            .card_table
            .hand(player)
            .ok()?
            .iter()
            .enumerate()
            .filter_map(|(position, &card)| (Some(card) != selected_card).then_some(position))
            .collect();
        let inventory =
            self.fraudster_materials_stock(player, &self.state.players[player].inventory);
        let funded = self.pitchfork_stock(
            player,
            &inventory,
            pending
                .farm_fact()
                .is_some_and(|fact| crate::pitchfork::supports(&fact.plan)),
        );
        let held = funded.as_ref();
        let farm = (pending.stage == Stage::PaymentBody)
            .then(|| pending.farm_fact())
            .flatten();
        let actual = farm
            .as_ref()
            .map_or_else(|| cost.clone(), |fact| fact.cost.clone());
        let branch_funds = selected_play.map_or_else(
            || {
                farm.as_ref()
                    .is_some_and(|fact| crate::branch_collector::for_farm_plan(&fact.plan, &actual))
            },
            |plan| crate::branch_collector::for_improvement(plan.card(), &actual),
        );
        let branch_paid = self.branch_collector_paid_wood(Some(event_id));
        let branch_ready =
            branch_funds && !branch_paid && self.branch_collector_payment_ready(player, event_id);
        let projected = self.project_branch_collector(player, held, branch_ready);
        let validate_card_stock =
            |plan: &crate::card_table::PreparedPlay, willow, stock: &Inventory| {
                self.state
                    .card_table
                    .validate_prepared_play_stock(
                        &crate::cut_willows::personal_card_quote(plan, willow),
                        stock,
                        self.card_farm_facts_for_play(player, plan.card()),
                    )
                    .is_ok()
            };
        let personal = self
            .personal_wood_payment(player, Some(event_id), cost.clone())
            .ok()?;
        let required = selected_play.map_or_else(
            || {
                !farm_actions::affordable(&projected, &personal)
                    || !self.following_farm_payments_fit_with_branch(
                        pending,
                        &projected,
                        &personal,
                        self.willow_stock(player, Some(pending)),
                        true,
                        branch_ready,
                    )
            },
            |plan| !validate_card_stock(plan, used_willow, &projected),
        );
        let resources = MATERIALS
            .into_iter()
            .filter(|&material| {
                if used_willow
                    && material == Good::Wood
                    && cost.get(&material).copied().unwrap_or(0) < 2
                {
                    return false;
                }
                let mut discounted_actual = actual.clone();
                if !reduce(&mut discounted_actual, material) {
                    return false;
                }
                let branch_remains =
                    crate::branch_collector::uses_clay_or_stone(&discounted_actual);
                if branch_funds && branch_paid && !branch_remains {
                    return false;
                }
                let stock = if branch_remains { &*projected } else { held };
                if let Some(plan) = selected_play {
                    let mut discounted = plan.clone();
                    return discounted.apply_village_school_discount(material).is_ok()
                        && validate_card_stock(&discounted, willow_available, stock)
                        && self.immediate_player_fees_affordable(
                            player,
                            discounted.card(),
                            stock,
                            &crate::cut_willows::personal_card_quote(&discounted, willow_available)
                                .quote()
                                .pay,
                            false,
                            self.willow_stock(player, Some(pending))
                                .saturating_sub(u32::from(
                                    !used_willow
                                        && discounted.quote().pay.contains_key(&Good::Wood),
                                )),
                        );
                }
                let mut reduced = cost.clone();
                if !reduce(&mut reduced, material) {
                    return false;
                }
                let mut remaining_willow = self.willow_stock(player, Some(pending));
                if willow_available && reduce(&mut reduced, Good::Wood) && !used_willow {
                    remaining_willow -= 1;
                }
                farm_actions::affordable(stock, &reduced)
                    && self.following_farm_payments_fit_with_branch(
                        pending,
                        stock,
                        &reduced,
                        remaining_willow,
                        false,
                        branch_ready && branch_remains,
                    )
            })
            .collect::<Vec<_>>();
        (!resources.is_empty()).then_some((positions, resources, required))
    }

    pub(crate) fn current_material_payment<'a>(
        &self,
        player: usize,
        pending: &'a Pending,
        event_id: u64,
        funding_card: CardId,
    ) -> Option<(Inventory, Option<&'a crate::card_table::PreparedPlay>)> {
        Some(match pending.stage {
            Stage::CardPaymentBody if pending.card_payment_event_id == Some(event_id) => {
                let plan = pending.card_play.as_ref()?;
                (plan.quote().pay.clone(), Some(plan))
            }
            Stage::PaymentBody if pending.farm_trace_operation()?.event_id == event_id => {
                let fact = pending.farm_fact()?;
                let cost = self
                    .personal_farm_payment(
                        player,
                        &fact.room_costs,
                        fact.renovation_cost,
                        fact.cost.clone(),
                    )
                    .ok()?;
                if funding_card == CardId::VillageSchool && !eligible_farm_payment(&fact.plan) {
                    return None;
                }
                (cost, None)
            }
            _ => {
                let cost = self.lifecycle_material_fee(player, pending, event_id, funding_card)?;
                (cost, None)
            }
        })
    }

    fn lifecycle_material_fee(
        &self,
        player: usize,
        pending: &Pending,
        event_id: u64,
        funding_card: CardId,
    ) -> Option<Inventory> {
        self.state.lifecycle.iter().find_map(|step| {
            if step.event.operation.event_id != event_id
                || step.event.actor != Some(player)
                || step.event.boundary.is_some()
                || step.event.operation.target != "goods-pay"
                || pending.action_cause().is_none()
                || step
                    .event
                    .action_cause
                    .is_some_and(|cause| Some(cause) != pending.action_cause())
            {
                return None;
            }
            match &step.effect {
                LifecycleEffect::PayAbility {
                    player: payer,
                    source,
                    goods,
                } if *payer == player
                    && (funding_card == CardId::CutWillows || school_ability_fee(source))
                    && (step.event.action_cause.is_some() || self.state.phase == Phase::Work) =>
                {
                    Some(goods.clone())
                }
                LifecycleEffect::PayImmediateCardPlayer { source, goods, .. }
                    if source.owner == player && source.card == CardId::Hammer =>
                {
                    Some(goods.clone())
                }
                LifecycleEffect::PayWorkMovement {
                    source,
                    action_event_id,
                } if source.user() == player && *action_event_id == pending.action_event_id => {
                    crate::work_movements::movement_rule(source.card()).map(|rule| rule.payment())
                }
                _ => None,
            }
        })
    }

    pub(crate) fn following_farm_payments_fit(
        &self,
        pending: &Pending,
        stock: &Inventory,
        payment: &Inventory,
        willow: u32,
        school: bool,
    ) -> bool {
        self.following_farm_payments_fit_with_branch(pending, stock, payment, willow, school, false)
    }

    fn following_farm_payments_fit_with_branch(
        &self,
        pending: &Pending,
        stock: &Inventory,
        payment: &Inventory,
        mut willow: u32,
        mut school: bool,
        current_branch: bool,
    ) -> bool {
        use crate::farm_actions::FarmStep;
        if pending.stage != Stage::PaymentBody {
            return true;
        }
        let mut stock = stock.clone();
        if farm_actions::pay_inventory(&mut stock, payment).is_err() {
            return false;
        }
        let mut branch = self.branch_collector_active(pending.player)
            && !current_branch
            && !pending
                .prior_farm_payments()
                .any(|id| self.branch_collector_paid_wood(Some(id)))
            && !self
                .branch_collector_paid_wood(pending.farm_trace_operation().map(|op| op.event_id));
        for step in pending.farm_steps.iter().skip(pending.farm_step_index + 1) {
            let FarmStep::Operation {
                fact,
                payment: Some(_),
                ..
            } = step
            else {
                continue;
            };
            if branch && crate::branch_collector::for_farm_plan(&fact.plan, &fact.cost) {
                crate::branch_collector::supply_wood(&mut stock);
                branch = false;
            }
            let Ok(cost) = self.personal_farm_payment(
                pending.player,
                &fact.room_costs,
                fact.renovation_cost,
                fact.cost.clone(),
            ) else {
                return false;
            };
            let mut cost = cost;
            crate::cut_willows::project_material_payment(
                &stock,
                &mut cost,
                &mut willow,
                &mut school,
            );
            if farm_actions::pay_inventory(&mut stock, &cost).is_err() {
                return false;
            }
        }
        true
    }

    pub(crate) fn commit_village_school_discount(
        &mut self,
        player: usize,
        source: AbilityReceiptSource,
        position: usize,
        resource: Good,
        operation: &OperationRef,
    ) -> Result<LifecycleResult, RuleError> {
        if source.card() != CardId::VillageSchool
            || operation.target != "discard-hand-card"
            || operation.parent_event_id != Some(source.trigger_event_id)
            || !self.ability_payment_active(player, &source)
            || self
                .village_school_discount(player, Some(source.trigger_event_id))
                .is_some()
        {
            return Err(invalid());
        }
        let (positions, resources, _) = self
            .village_school_offer(player, source.trigger_event_id)
            .ok_or_else(invalid)?;
        if !positions.contains(&position) || !resources.contains(&resource) {
            return Err(invalid());
        }
        let work_turn = self
            .state
            .pending
            .as_ref()
            .and_then(Pending::worker_action)
            .map(|action| action.work_turn_event_id)
            .ok_or_else(invalid)?;
        self.record_source_use(source.source.use_key(), Some(work_turn))?;
        self.state
            .card_table
            .archive_hand_card(player, position)
            .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
        Ok(LifecycleResult::VillageSchoolDiscount { source, resource })
    }
}

fn school_ability_fee(source: &AbilityReceiptSource) -> bool {
    let Some(index) = source.key.ability_index() else {
        return false;
    };
    cards::card(source.card()).is_ok_and(|definition| {
        definition
            .abilities
            .get(usize::from(index))
            .is_some_and(|ability| {
                matches!(
                    ability.effect,
                    cards::AbilityEffect::ChoosePayOrReceive { .. }
                        | cards::AbilityEffect::PayThenReceive { .. }
                        | cards::AbilityEffect::PayForPointsWithGoods { .. }
                        | cards::AbilityEffect::BuyCardStock { .. }
                        | cards::AbilityEffect::FarmCardAction {
                            action: crate::z_animal_fences::FarmCardAction::PlaceWagonFort
                                | crate::z_animal_fences::FarmCardAction::PlaceHopsField,
                        }
                )
            })
    })
}
