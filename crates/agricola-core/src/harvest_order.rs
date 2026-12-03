//! Full-harvest order and the consumed-newborn allowance belong to actual phase ancestry.
use super::*;
use crate::card_actions::card_error;
use crate::livestock::recommend_housing;
use crate::occupation_sources::RuleSource;
use crate::rounds::{
    BreedingScope, LifecycleEffect, LifecycleResult, LifecycleStep, LifecycleSubject,
};
use std::collections::VecDeque;

impl Game {
    pub(crate) fn plan_early_harvest_breeding(
        &mut self,
        harvest: &OperationRef,
    ) -> Result<(), RuleError> {
        if harvest.target != "harvest"
            || self.state.round_context.harvest_id != Some(harvest.event_id)
            || !self
                .state
                .lifecycle_trace
                .iter()
                .any(|event| event.operation == *harvest && event.boundary == Some(Boundary::Start))
        {
            return Err(RuleError::InvalidDecision(
                "early breeding requires the current full harvest".into(),
            ));
        }
        if self
            .state
            .lifecycle_trace
            .iter()
            .chain(self.state.lifecycle.iter().map(|step| &step.event))
            .any(|event| {
                event.operation.parent_event_id == Some(harvest.event_id)
                    && matches!(
                        event.subject,
                        Some(LifecycleSubject::EarlyHarvestBreeding { .. })
                    )
            })
        {
            return Ok(());
        }
        let mut steps = VecDeque::new();
        for offset in 0..PLAYER_COUNT {
            let player = (self.state.round_starting_player + offset) % PLAYER_COUNT;
            if self.harvest_phases_skipped(player, harvest.event_id)
                || !self.harvest_participates(player, harvest)
            {
                continue;
            }
            let source = self
                .state
                .card_table
                .rule_cards(player)
                .map_err(card_error)?
                .iter()
                .copied()
                .find(|&card| {
                    cards::card(card).is_ok_and(|definition| {
                        definition
                            .modifiers
                            .contains(&cards::Modifier::BreedingBeforeField)
                    })
                })
                .and_then(|card| self.state.card_table.rule_source(player, card));
            let Some(source) =
                source.filter(|source| self.state.card_table.rule_source_live(*source))
            else {
                continue;
            };
            self.state.lifecycle.retain(|step| {
                !(step.event.operation.target == "harvest-breeding"
                    && step.event.operation.parent_event_id == Some(harvest.event_id)
                    && step.event.actor == Some(player)
                    && (matches!(
                        step.effect,
                        LifecycleEffect::AwaitBreeding {
                            scope: BreedingScope::Normal,
                            ..
                        }
                    ) || step.event.boundary == Some(Boundary::During)
                        && matches!(step.effect, LifecycleEffect::None)))
            });
            let operation = self.operation("harvest-breeding", Some(harvest.event_id))?;
            for boundary in [Boundary::Before, Boundary::Start, Boundary::During] {
                let mut step = LifecycleStep::new(
                    Phase::Harvest,
                    self.state.round,
                    &operation,
                    Some(boundary),
                    Some(player),
                    LifecycleEffect::None,
                );
                step.event.subject = Some(LifecycleSubject::EarlyHarvestBreeding { source });
                steps.push_back(step);
            }
            steps.push_back(LifecycleStep::new(
                Phase::Harvest,
                self.state.round,
                &operation,
                None,
                Some(player),
                LifecycleEffect::AwaitBreeding {
                    player,
                    scope: BreedingScope::EarlyNormal { source },
                },
            ));
            let mut end = LifecycleStep::new(
                Phase::Harvest,
                self.state.round,
                &operation,
                Some(Boundary::End),
                Some(player),
                LifecycleEffect::None,
            );
            end.event.subject = Some(LifecycleSubject::EarlyHarvestBreeding { source });
            steps.push_back(end);
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }
    pub(crate) fn breeding_order_participates(
        &self,
        player: usize,
        operation: &OperationRef,
    ) -> bool {
        if operation.target != "harvest-breeding" {
            return true;
        }
        let policy = self
            .state
            .lifecycle_trace
            .iter()
            .chain(self.state.lifecycle.iter().map(|step| &step.event))
            .filter_map(|event| match event.subject {
                Some(LifecycleSubject::EarlyHarvestBreeding { source }) => {
                    Some((source, &event.operation))
                }
                _ => None,
            });
        for (source, early) in policy {
            if early.event_id == operation.event_id {
                return source.user() == player;
            }
            if source.user() == player && early.parent_event_id == operation.parent_event_id {
                return false;
            }
        }
        true
    }
    fn early_harvest_phase_started(&self, operation: &OperationRef, source: RuleSource) -> bool {
        operation.target == "harvest-breeding"
            && (self.state.round_context.harvest_id.is_some()
                && operation.parent_event_id == self.state.round_context.harvest_id
                || self.state.card_table.successful_plays().any(|play| {
                    play.card == CardId::Almanac
                        && play.owner == source.user()
                        && Some(play.event_id) == operation.parent_event_id
                }))
            && cards::card(source.card()).is_ok_and(|definition| {
                definition
                    .modifiers
                    .contains(&cards::Modifier::BreedingBeforeField)
            })
            && self.state.lifecycle_trace.iter().any(|event| {
                event.operation == *operation
                    && event.boundary == Some(Boundary::Start)
                    && event.subject == Some(LifecycleSubject::EarlyHarvestBreeding { source })
                    && event.actor == Some(source.user())
            })
    }
    fn operation_descends_from(&self, operation: &OperationRef, ancestor: u64) -> bool {
        let mut current = Some(operation.event_id);
        let mut seen = BTreeSet::new();
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            if !seen.insert(id) {
                return false;
            }
            current = self
                .state
                .lifecycle_trace
                .iter()
                .map(|event| &event.operation)
                .chain(
                    self.state
                        .lifecycle
                        .iter()
                        .map(|step| &step.event.operation),
                )
                .find(|operation| operation.event_id == id)
                .and_then(|operation| operation.parent_event_id);
        }
        false
    }
    /// Only successful birth receipts minus successful animal inputs create this allowance.
    fn early_newborn_release_options(&self, player: usize) -> Option<Vec<Inventory>> {
        if !self
            .state
            .card_table
            .successful_plays()
            .any(|play| play.card == CardId::EarlyRiser)
        {
            return None;
        }
        let current = &self.state.lifecycle.front()?.event.operation;
        let ancestor = self
            .pending_early_breeding_ends(player)
            .into_iter()
            .find_map(|(operation, source)| {
                (self.early_harvest_phase_started(&operation, source)
                    && self.operation_descends_from(current, operation.event_id))
                .then_some(operation.event_id)
            })?;
        if self.state.lifecycle_trace.iter().any(|event| {
            event.boundary.is_none()
                && event.actor == Some(player)
                && event.operation.target == "animal-reallocate"
                && event.operation.parent_event_id == Some(ancestor)
                && matches!(event.result, Some(LifecycleResult::Housing { .. }))
        }) {
            return None;
        }
        let available = self.retained_offspring(player, ancestor);
        Some(self.minimal_newborn_releases(
            player,
            &available,
            &self.state.players[player].inventory,
        ))
    }

    pub(crate) fn retained_offspring(&self, player: usize, ancestor: u64) -> Inventory {
        let mut available = Inventory::new();
        for event in self.state.lifecycle_trace.iter().filter(|event| {
            event.round == self.state.round
                && event.boundary.is_none()
                && event.actor == Some(player)
                && self.operation_descends_from(&event.operation, ancestor)
        }) {
            match &event.result {
                Some(LifecycleResult::AnimalReceipt {
                    goods,
                    cause_event_id,
                    ..
                }) if self.state.lifecycle_trace.iter().any(|birth| {
                    birth.operation.event_id == *cause_event_id
                        && birth.boundary.is_none()
                        && matches!(birth.result, Some(LifecycleResult::Breeding { .. }))
                }) =>
                {
                    add_goods(&mut available, goods)
                }
                Some(
                    LifecycleResult::CardConversion { input, .. }
                    | LifecycleResult::CardConversionBatch { input, .. }
                    | LifecycleResult::AbilityConversion { input, .. }
                    | LifecycleResult::TableConversion { input, .. },
                ) => {
                    for (&good, &amount) in input {
                        if let Some(remaining) = available.get_mut(&good) {
                            *remaining = remaining.saturating_sub(amount);
                        }
                    }
                }
                _ => {}
            }
        }
        available.retain(|good, amount| {
            *amount > 0 && matches!(good, Good::Sheep | Good::Boar | Good::Cattle)
        });
        available
    }

    fn newborn_releases(
        &self,
        player: usize,
        newborns: &Inventory,
        owned: &Inventory,
    ) -> Vec<Inventory> {
        let mut releases = vec![Inventory::new()];
        for good in [Good::Sheep, Good::Boar, Good::Cattle] {
            let max = newborns
                .get(&good)
                .copied()
                .unwrap_or(0)
                .min(owned.get(&good).copied().unwrap_or(0));
            releases = releases
                .into_iter()
                .flat_map(|release| {
                    (0..=max).map(move |count| {
                        let mut next = release.clone();
                        if count > 0 {
                            next.insert(good, count);
                        }
                        next
                    })
                })
                .collect();
        }
        let capacities = self.effective_animal_capacities(player);
        releases
            .into_iter()
            .filter(|release| {
                let mut remaining = owned.clone();
                crate::farm_actions::pay_inventory(&mut remaining, release).is_ok()
                    && recommend_housing(&capacities, &remaining)
                        .is_ok_and(|plan| plan.released.is_empty())
            })
            .collect()
    }

    fn minimal_newborn_releases(
        &self,
        player: usize,
        newborns: &Inventory,
        owned: &Inventory,
    ) -> Vec<Inventory> {
        let releases = self.newborn_releases(player, newborns, owned);
        releases
            .iter()
            .filter(|release| {
                !releases.iter().any(|other| {
                    other != *release
                        && [Good::Sheep, Good::Boar, Good::Cattle].iter().all(|good| {
                            other.get(good).copied().unwrap_or(0)
                                <= release.get(good).copied().unwrap_or(0)
                        })
                })
            })
            .cloned()
            .collect()
    }

    pub(crate) fn early_newborn_budget(&self, player: usize) -> Option<Inventory> {
        let mut result = Inventory::new();
        for release in self.early_newborn_release_options(player)? {
            for (good, amount) in release {
                let maximum = result.entry(good).or_insert(0);
                *maximum = (*maximum).max(amount);
            }
        }
        Some(result)
    }

    pub(crate) fn validate_early_newborn_conversion(
        &self,
        player: usize,
        input: &Inventory,
    ) -> Result<(), RuleError> {
        let animals = [Good::Sheep, Good::Boar, Good::Cattle];
        if animals
            .iter()
            .all(|good| input.get(good).copied().unwrap_or(0) == 0)
        {
            return Ok(());
        }
        let Some(releases) = self.early_newborn_release_options(player) else {
            return Ok(());
        };
        if releases.iter().any(|release| {
            animals.iter().all(|good| {
                input.get(good).copied().unwrap_or(0) <= release.get(good).copied().unwrap_or(0)
            })
        }) {
            Ok(())
        } else {
            Err(RuleError::InvalidDecision(
                "only unhoused newborn animals may be cooked".into(),
            ))
        }
    }

    pub(crate) fn can_settle_early_births(
        &self,
        player: usize,
        births: &Inventory,
        owned: &Inventory,
    ) -> bool {
        self.minimal_newborn_releases(player, births, owned)
            .iter()
            .any(|release| self.can_cook_newborns(player, births, release))
    }
    pub(crate) fn early_breeding_scope(&self, player: usize) -> Option<RuleSource> {
        match self.state.lifecycle.front()?.effect {
            LifecycleEffect::AwaitBreeding {
                player: owner,
                scope: BreedingScope::EarlyNormal { source },
            } if owner == player
                && source.user() == player
                && self.early_harvest_phase_started(
                    &self.state.lifecycle.front()?.event.operation,
                    source,
                ) =>
            {
                Some(source)
            }
            _ => None,
        }
    }
    pub(crate) fn can_cook_newborns(
        &self,
        player: usize,
        births: &Inventory,
        released: &Inventory,
    ) -> bool {
        if released
            .iter()
            .any(|(good, amount)| *amount > births.get(good).copied().unwrap_or(0))
        {
            return false;
        }
        let Ok((owned, in_play)) = self.conversion_owned_cards(player) else {
            return false;
        };
        let mut inventory = self.state.players[player].inventory.clone();
        for (&good, &amount) in births {
            let Some(total) = inventory
                .get(&good)
                .copied()
                .unwrap_or(0)
                .checked_add(amount)
            else {
                return false;
            };
            inventory.insert(good, total);
        }
        fn search(
            game: &Game,
            player: usize,
            owned: &[CardId],
            in_play: &[CardId],
            inventory: &Inventory,
            remaining: &Inventory,
            uses: &[(CardId, crate::card_actions::ConversionUsageScope, u32)],
        ) -> bool {
            if remaining.values().all(|&count| count == 0) {
                return true;
            }
            for &card in owned {
                let Ok(definition) = cards::card(card) else {
                    continue;
                };
                for (index, recipe) in definition.conversions.iter().enumerate() {
                    let Ok(source) = game.conversion_source(player, card, index) else {
                        continue;
                    };
                    let animal_input: Inventory = recipe
                        .input_per_unit
                        .iter()
                        .filter_map(|(&good, &count)| {
                            (matches!(good, Good::Sheep | Good::Boar | Good::Cattle) && count > 0)
                                .then_some((good, count))
                        })
                        .collect();
                    if animal_input.is_empty()
                        || animal_input
                            .iter()
                            .any(|(good, count)| *count > remaining.get(good).copied().unwrap_or(0))
                    {
                        continue;
                    }
                    let Ok((target, opportunity)) =
                        game.card_conversion_period(player, card, index)
                    else {
                        continue;
                    };
                    let scope =
                        crate::card_actions::ConversionUsageScope::for_recipe(index, recipe.limit);
                    if scope.is_some() && opportunity.is_none() {
                        continue;
                    }
                    let added = scope.map_or(0, |scope| {
                        uses.iter()
                            .find(|(used_card, used_scope, _)| {
                                *used_card == card && *used_scope == scope
                            })
                            .map_or(0, |(_, _, count)| *count)
                    });
                    let Some(used_input) = game
                        .conversion_used_input(source, index, recipe.limit, opportunity)
                        .checked_add(added)
                    else {
                        continue;
                    };
                    let Ok(quote) = cards::quote_conversion(
                        card,
                        index,
                        1,
                        &cards::ConversionContext {
                            inventory,
                            forbid_animal_to_food: game.vegetarian_animal_food_forbidden(player),
                            vegetable_food_reduction: game.vegetable_food_reduction(player),
                            owner_cards: owned,
                            cards_in_play: in_play,
                            target,
                            boundary: Boundary::During,
                            breeding: false,
                            birth_settlement: false,
                            used_input,
                        },
                    ) else {
                        continue;
                    };
                    if quote.output.get(&Good::Food).copied().unwrap_or(0) == 0 {
                        continue;
                    }
                    let mut next_inventory = inventory.clone();
                    if crate::farm_actions::pay_inventory(&mut next_inventory, &quote.input)
                        .is_err()
                    {
                        continue;
                    }
                    let mut overflow = false;
                    for (&good, &amount) in &quote.output {
                        if let Some(total) = next_inventory
                            .get(&good)
                            .copied()
                            .unwrap_or(0)
                            .checked_add(amount)
                        {
                            next_inventory.insert(good, total);
                        } else {
                            overflow = true;
                            break;
                        }
                    }
                    if overflow {
                        continue;
                    }
                    let mut next_remaining = remaining.clone();
                    if crate::farm_actions::pay_inventory(&mut next_remaining, &animal_input)
                        .is_err()
                    {
                        continue;
                    }
                    let mut next_uses = uses.to_vec();
                    if let Some(scope) = scope {
                        if let Some((_, _, count)) =
                            next_uses.iter_mut().find(|(used_card, used_scope, _)| {
                                *used_card == card && *used_scope == scope
                            })
                        {
                            *count += 1;
                        } else {
                            next_uses.push((card, scope, 1));
                        }
                    }
                    if search(
                        game,
                        player,
                        owned,
                        in_play,
                        &next_inventory,
                        &next_remaining,
                        &next_uses,
                    ) {
                        return true;
                    }
                }
            }
            false
        }
        search(self, player, &owned, &in_play, &inventory, released, &[])
    }
}
