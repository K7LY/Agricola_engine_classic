use crate::farm::{FarmPlan, Planting};
use crate::farm_actions::{FarmStep, affordable};
use crate::{Game, OperationRef, RuleError, Stage};

impl Game {
    pub(crate) fn farm_cart_choices(
        &self,
        player: usize,
        operation: &OperationRef,
    ) -> Vec<Planting> {
        let Some(pending) = self.state.pending.as_ref().filter(|pending| {
            pending.player == player
                && pending.stage == Stage::FarmBody
                && pending.farm_trace_operation().as_ref() == Some(operation)
        }) else {
            return vec![];
        };
        let Some(FarmStep::Operation { fact, .. }) =
            pending.farm_steps.get(pending.farm_step_index)
        else {
            return vec![];
        };
        let Some(plantings) = fact.plan.sow_plantings() else {
            return vec![];
        };
        // A fully specified plan already binds its mixed field in the before fact.
        if self.farm_cart_site(player, plantings) != Ok(None) {
            return vec![];
        }
        let grant = pending.granted_action.as_ref();
        let actor = &self.state.players[player];
        self.sow_candidates(player, grant)
            .into_iter()
            .filter_map(|site| {
                let crop = self.companion_crop(player, site.site)?;
                if !site.crops.contains(&crop)
                    || plantings
                        .iter()
                        .any(|p| p.site.cultivation_site() == site.site)
                {
                    return None;
                }
                let planting = Planting {
                    site: site.site,
                    crop,
                };
                let plan = add_planting(&fact.plan, &planting);
                if grant
                    .is_some_and(|action| !self.granted_farm_plan_matches(player, action, &plan))
                {
                    return None;
                }
                let (_, cost, _) = self
                    .plan_farm_crop_body(player, &actor.farm, &plan, grant)
                    .ok()?;
                affordable(&actor.inventory, &cost).then_some(planting)
            })
            .collect()
    }

    pub(crate) fn commit_farm_cart_planting(
        &mut self,
        player: usize,
        planting: &Planting,
    ) -> Result<(), RuleError> {
        let pending = self.state.pending.as_ref().expect("current sowing window");
        let FarmStep::Operation { fact, .. } = &pending.farm_steps[pending.farm_step_index] else {
            unreachable!("sow operation")
        };
        let plan = add_planting(&fact.plan, planting);
        let (_, cost, _) = self.plan_farm_crop_body(
            player,
            &self.state.players[player].farm,
            &plan,
            pending.granted_action.as_ref(),
        )?;
        let sources = self.sow_sources(player, &plan);
        let pending = self.state.pending.as_mut().expect("current sowing window");
        let FarmStep::Operation { fact, .. } = &mut pending.farm_steps[pending.farm_step_index]
        else {
            unreachable!("sow operation")
        };
        fact.plan = plan;
        fact.cost = cost;
        fact.sow_sources = sources;
        Ok(())
    }
}

fn add_planting(plan: &FarmPlan, planting: &Planting) -> FarmPlan {
    let mut plan = plan.clone();
    plan.sow_plantings_mut()
        .expect("sow plan")
        .push(planting.clone());
    plan
}
