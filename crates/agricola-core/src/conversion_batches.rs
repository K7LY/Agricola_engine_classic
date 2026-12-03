//! One simultaneous conversion owns every input and its equipment provenance.
use super::*;
use crate::card_actions::ConversionUsageScope;
use crate::cards::{ConversionContext, Target};
use crate::rounds::{LifecycleEffect, LifecycleSubject};
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardConversionSelection {
    pub card: CardId,
    pub recipe_index: usize,
    pub units: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversionDraftMode {
    Convert,
    BeginBake,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConversionDraftObservation {
    pub player: usize,
    pub mode: ConversionDraftMode,
    pub selections: Vec<CardConversionSelection>,
    /// Positive additional amounts; repeated recipes merge into their selected row.
    pub choices: Vec<CardConversionSelection>,
    pub can_finish: bool,
}

/// Actual goods converted by one equipment recipe within a simultaneous body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConversionContribution {
    pub source: crate::mooch::ConversionSource,
    pub deferred_output: Inventory,
    pub bonus_points: u32,
    pub card: CardId,
    pub recipe_index: usize,
    pub units: u32,
    pub opportunity_id: Option<u64>,
    pub input: Inventory,
    pub output: Inventory,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PreparedCardConversion {
    source: crate::mooch::ConversionSource,
    selection: CardConversionSelection,
    target: Target,
    opportunity_id: Option<u64>,
}

pub(crate) struct ConversionBatchQuote {
    material_payment: Option<crate::cards::CardMaterialPayment>,
    pub(crate) input: Inventory,
    pub(crate) output: Inventory,
    pub(crate) contributions: Vec<ConversionContribution>,
    after: Inventory,
    usage: Vec<ConversionUsage>,
}

fn invalid_owned(error: impl std::fmt::Display) -> RuleError {
    RuleError::InvalidDecision(format!("card: {error}"))
}

fn invalid(message: &str) -> RuleError {
    RuleError::InvalidDecision(message.into())
}
fn add_checked(total: &mut Inventory, goods: &Inventory) -> Result<(), RuleError> {
    for (&good, &amount) in goods {
        let value = total
            .get(&good)
            .copied()
            .unwrap_or(0)
            .checked_add(amount)
            .ok_or_else(|| invalid("simultaneous conversion quantity overflow"))?;
        if value > 0 {
            total.insert(good, value);
        }
    }
    Ok(())
}

impl Game {
    /// Compose one conversion without changing stock, history, or opportunity IDs.
    /// Inputs and quotas are reserved from the original state; outputs cannot
    /// fund another selection. Final stock headroom is checked only at finish.
    pub fn conversion_draft(
        &self,
        player: usize,
        mode: ConversionDraftMode,
        selections: &[CardConversionSelection],
    ) -> Result<ConversionDraftObservation, RuleError> {
        let prospective = self.conversion_draft_context(player, mode)?;
        let (game, operation) = prospective
            .as_ref()
            .map_or((self, None), |(game, id)| (game, Some(*id)));
        let prepared = if selections.is_empty() {
            vec![]
        } else {
            game.prepare_conversion_batch(player, selections, operation)?
        };
        let reservation = game.quote_conversion_batch_reserved(player, &prepared, false)?;
        let mut choices = vec![];
        for &card in &game.conversion_cards(player).map_err(invalid_owned)? {
            let definition = cards::card(card).map_err(invalid_owned)?;
            for (recipe_index, recipe) in definition.conversions.iter().enumerate() {
                let first = CardConversionSelection {
                    card,
                    recipe_index,
                    units: 1,
                };
                let Ok(next) = game.prepare_conversion_batch(player, &[first], operation) else {
                    continue;
                };
                let next = next.into_iter().next().expect("one prepared selection");
                let mut bound = game.card_conversion_unit_bound(player, card, recipe_index);
                for (&good, &amount) in &recipe.input_per_unit {
                    if let Some(input_bound) = reservation
                        .after
                        .get(&good)
                        .copied()
                        .unwrap_or(0)
                        .checked_div(amount)
                    {
                        bound = bound.min(input_bound);
                    }
                }
                if let Some(maximum) = recipe.limit.input_maximum() {
                    let scope = ConversionUsageScope::for_recipe(recipe_index, recipe.limit);
                    let used = reservation
                        .usage
                        .iter()
                        .find(|usage| {
                            usage.source.use_key()
                                == game
                                    .conversion_source(player, card, recipe_index)
                                    .expect("live conversion source")
                                    .use_key()
                                && Some(usage.scope) == scope
                                && Some(usage.opportunity_id) == next.opportunity_id
                        })
                        .map_or(0, |usage| usage.used_input);
                    bound = bound.min(maximum.saturating_sub(used));
                }
                for units in 1..=bound {
                    let mut next = next.clone();
                    next.selection.units = units;
                    let mut extended = prepared.clone();
                    if let Some(selected) = extended.iter_mut().find(|item| {
                        item.selection.card == card && item.selection.recipe_index == recipe_index
                    }) {
                        let Some(combined) = selected.selection.units.checked_add(units) else {
                            continue;
                        };
                        selected.selection.units = combined;
                    } else {
                        extended.push(next);
                    }
                    if game
                        .quote_conversion_batch_reserved(player, &extended, false)
                        .is_ok()
                    {
                        choices.push(CardConversionSelection {
                            card,
                            recipe_index,
                            units,
                        });
                    }
                }
            }
        }
        let has_bread = prepared
            .iter()
            .any(|item| item.target == Target::BreadBake && item.selection.units > 0);
        let can_finish = !selections.is_empty()
            && (mode == ConversionDraftMode::Convert || has_bread)
            && game.quote_conversion_batch(player, &prepared).is_ok();
        Ok(ConversionDraftObservation {
            player,
            mode,
            selections: selections.to_vec(),
            choices,
            can_finish,
        })
    }

    /// Validate a final vector without executing it or enumerating combinations.
    pub fn validate_conversion_batch_command(&self, command: &Command) -> Result<(), RuleError> {
        let (player, mode, selections) = match command {
            Command::ConvertCardBatch { player, selections } => {
                (*player, ConversionDraftMode::Convert, selections)
            }
            Command::BeginBakeBatch { player, selections } => {
                (*player, ConversionDraftMode::BeginBake, selections)
            }
            _ => return Err(invalid("expected a conversion batch command")),
        };
        let prospective = self.conversion_draft_context(player, mode)?;
        let (game, operation) = prospective
            .as_ref()
            .map_or((self, None), |(game, id)| (game, Some(*id)));
        let prepared = game.prepare_conversion_batch(player, selections, operation)?;
        if mode == ConversionDraftMode::BeginBake
            && !prepared
                .iter()
                .any(|item| item.target == Target::BreadBake && item.selection.units > 0)
        {
            return Err(invalid(
                "BeginBakeBatch requires a positive bread-baking recipe",
            ));
        }
        game.quote_conversion_batch(player, &prepared)?;
        Ok(())
    }

    fn conversion_draft_context(
        &self,
        player: usize,
        mode: ConversionDraftMode,
    ) -> Result<Option<(Game, u64)>, RuleError> {
        check_player(player)?;
        if mode == ConversionDraftMode::BeginBake {
            let mut game = self.clone();
            let (operation, _, _) = game.start_baking_operation(player)?;
            return Ok(Some((game, operation.event_id)));
        }
        if !self.raw_conversion_allowed(player) {
            if let Some(expected) = self
                .state
                .current_player
                .filter(|&expected| expected != player)
            {
                return Err(RuleError::WrongPlayer {
                    expected,
                    actual: player,
                });
            }
            return Err(invalid(
                "conversion draft requires an open conversion decision",
            ));
        }
        Ok(None)
    }

    /// The same empty-draft opportunity test without enumerating quantities.
    /// Every quantity-dependent restriction is an upper bound, so an available
    /// positive selection implies that one unit is available.
    pub(crate) fn has_conversion_draft_opportunity(&self, player: usize) -> bool {
        for mode in [ConversionDraftMode::Convert, ConversionDraftMode::BeginBake] {
            let Ok(prospective) = self.conversion_draft_context(player, mode) else {
                continue;
            };
            let (game, operation) = prospective
                .as_ref()
                .map_or((self, None), |(game, id)| (game, Some(*id)));
            for &card in &game.conversion_cards(player).expect("checked player") {
                let definition = cards::card(card).expect("enabled owned card");
                for (recipe_index, recipe) in definition.conversions.iter().enumerate() {
                    if (mode == ConversionDraftMode::BeginBake
                        && recipe.trigger.target != Target::BreadBake)
                        || game.card_conversion_unit_bound(player, card, recipe_index) == 0
                    {
                        continue;
                    }
                    let selection = CardConversionSelection {
                        card,
                        recipe_index,
                        units: 1,
                    };
                    if let Ok(prepared) =
                        game.prepare_conversion_batch(player, &[selection], operation)
                        && game
                            .quote_conversion_batch_reserved(player, &prepared, false)
                            .is_ok()
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Empty draft descriptors for this player's currently open decisions.
    /// Beginning a bake is offered only when positive bread input is available.
    /// This does not enumerate farm plans or simultaneous recipe combinations.
    pub fn conversion_draft_observations(&self, player: usize) -> Vec<ConversionDraftObservation> {
        [ConversionDraftMode::Convert, ConversionDraftMode::BeginBake]
            .into_iter()
            .filter_map(|mode| self.conversion_draft(player, mode, &[]).ok())
            .filter(|draft| {
                !draft.choices.is_empty()
                    && (draft.mode == ConversionDraftMode::Convert
                        || draft.choices.iter().any(|choice| {
                            cards::card(choice.card).ok().is_some_and(|d| {
                                d.conversions[choice.recipe_index].trigger.target
                                    == Target::BreadBake
                            })
                        }))
            })
            .collect()
    }

    pub(crate) fn prepare_conversion_batch(
        &self,
        player: usize,
        selections: &[CardConversionSelection],
        first_baking_operation: Option<u64>,
    ) -> Result<Vec<PreparedCardConversion>, RuleError> {
        check_player(player)?;
        if selections.is_empty() {
            return Err(invalid("conversion batch must contain a recipe"));
        }
        if first_baking_operation.is_none() && !self.raw_conversion_allowed(player) {
            return Err(invalid(
                "conversion batch requires an open conversion decision",
            ));
        }
        let mut seen = BTreeSet::new();
        selections
            .iter()
            .map(|selection| {
                if !seen.insert((selection.card, selection.recipe_index)) {
                    return Err(invalid(
                        "combine repeated recipe selections into one units value",
                    ));
                }
                let (target, opportunity_id) = if let Some(operation) = first_baking_operation {
                    let recipe = cards::card(selection.card)
                        .map_err(|e| invalid(&e.to_string()))?
                        .conversions
                        .get(selection.recipe_index)
                        .cloned()
                        .ok_or_else(|| invalid("unknown conversion recipe"))?;
                    if recipe.trigger.target == Target::BreadBake {
                        (Target::BreadBake, Some(operation))
                    } else {
                        self.card_conversion_period(player, selection.card, selection.recipe_index)?
                    }
                } else {
                    self.card_conversion_period(player, selection.card, selection.recipe_index)?
                };
                Ok(PreparedCardConversion {
                    source: self.conversion_source(
                        player,
                        selection.card,
                        selection.recipe_index,
                    )?,
                    selection: selection.clone(),
                    target,
                    opportunity_id,
                })
            })
            .collect()
    }

    pub(crate) fn quote_conversion_batch(
        &self,
        player: usize,
        prepared: &[PreparedCardConversion],
    ) -> Result<ConversionBatchQuote, RuleError> {
        self.quote_conversion_batch_reserved(player, prepared, true)
    }

    fn quote_conversion_batch_reserved(
        &self,
        player: usize,
        prepared: &[PreparedCardConversion],
        check_headroom: bool,
    ) -> Result<ConversionBatchQuote, RuleError> {
        if prepared.iter().any(|item| item.target == Target::BreadBake)
            && !self.marked_baking_permission_live()
        {
            return Err(invalid("marked baking source expired"));
        }
        let (owner_cards, cards_in_play) = self.conversion_owned_cards(player)?;
        let before = &self.state.players[player].inventory;
        let mut input = Inventory::new();
        let mut inputs = Vec::new();
        for item in prepared {
            let s = &item.selection;
            if item.source.user() != player
                || item.source.card() != s.card
                || !Self::supported_card(s.card)
                || !owner_cards.contains(&s.card)
            {
                return Err(invalid("conversion card is no longer owned"));
            }
            if s.units == 0 {
                return Err(invalid("conversion units must be positive"));
            }
            let definition = cards::card(s.card).map_err(|e| invalid(&e.to_string()))?;
            let recipe = definition
                .conversions
                .get(s.recipe_index)
                .ok_or_else(|| invalid("unknown conversion recipe"))?;
            let recipe_input = recipe
                .input_per_unit
                .iter()
                .map(|(&good, &amount)| {
                    amount
                        .checked_mul(s.units)
                        .map(|value| (good, value))
                        .ok_or_else(|| invalid("conversion input overflow"))
                })
                .collect::<Result<Inventory, RuleError>>()?;
            add_checked(&mut input, &recipe_input)?;
            inputs.push((recipe_input, recipe.limit));
        }
        self.validate_early_newborn_conversion(player, &input)?;
        if self.forced_baking_remaining(player).is_some() {
            for item in prepared {
                self.validate_forced_baking_conversion(
                    player,
                    item.target,
                    item.opportunity_id,
                    &input,
                )?;
            }
        }
        let mut available_after = self.conversion_input_stock(player);
        farm_actions::pay_inventory(&mut available_after, &input)?;
        let mut after = before.clone();
        let (personal, material_payment) = self.split_fraudster_materials(player, &input);
        farm_actions::pay_inventory(&mut after, &personal)?;
        let mut output = Inventory::new();
        let mut contributions = Vec::new();
        let mut usage = self.state.conversion_usage.clone();
        for (item, (recipe_input, limit)) in prepared.iter().zip(inputs) {
            let s = &item.selection;
            let source = item.source;
            self.validate_conversion_source(player, s.card, s.recipe_index, source)?;
            crate::baking::validate_oven_mode(source, s.recipe_index, item.opportunity_id, &usage)?;
            // Other inputs are reserved; outputs from siblings are unavailable.
            let mut reserved = available_after.clone();
            add_checked(&mut reserved, &recipe_input)?;
            let scope = ConversionUsageScope::for_recipe(s.recipe_index, limit);
            let used_input = usage
                .iter()
                .find(|u| {
                    u.source.use_key() == source.use_key()
                        && Some(u.scope) == scope
                        && Some(u.opportunity_id) == item.opportunity_id
                })
                .map_or(0, |u| u.used_input);
            if s.card == CardId::Barbecue {
                self.validate_barbecue_quantity(player, item.opportunity_id, used_input, s.units)?;
            }
            let quote = cards::quote_conversion_with_reserved_inputs(
                s.card,
                s.recipe_index,
                s.units,
                &ConversionContext {
                    inventory: before,
                    forbid_animal_to_food: self.vegetarian_animal_food_forbidden(player),
                    vegetable_food_reduction: self.vegetable_food_reduction(player),
                    owner_cards: &owner_cards,
                    cards_in_play: &cards_in_play,
                    target: item.target,
                    boundary: Boundary::During,
                    breeding: self.resolving_breeding()
                        && self.early_newborn_budget(player).is_none(),
                    birth_settlement: self.resolving_birth_settlement()
                        && self.early_newborn_budget(player).is_none(),
                    used_input,
                },
                &reserved,
                check_headroom,
            )
            .map_err(|e| invalid(&format!("card: {e}")))?;
            if self.forced_baking_remaining(player).is_none() {
                self.require_academy_conversion(
                    player,
                    &quote.input,
                    &quote.output,
                    &quote.deferred_output,
                )?;
            }
            if crate::animal_actions::has_animals(&quote.input)
                && self.early_newborn_budget(player).is_some()
                && quote.output.get(&Good::Food).copied().unwrap_or(0) == 0
            {
                return Err(invalid("newborn animals may only be cooked"));
            }
            if let Some(scope) = scope {
                let opportunity_id = item
                    .opportunity_id
                    .ok_or_else(|| invalid("missing conversion opportunity"))?;
                if let Some(u) = usage.iter_mut().find(|u| {
                    u.source.use_key() == source.use_key()
                        && u.scope == scope
                        && u.opportunity_id == opportunity_id
                }) {
                    u.used_input += s.units;
                } else {
                    usage.push(ConversionUsage {
                        source,
                        scope,
                        opportunity_id,
                        used_input: s.units,
                    });
                }
            }
            add_checked(&mut output, &quote.output)?;
            contributions.push(ConversionContribution {
                source,
                deferred_output: quote.deferred_output,
                bonus_points: quote.bonus_points,
                card: s.card,
                recipe_index: s.recipe_index,
                units: s.units,
                opportunity_id: item.opportunity_id,
                input: quote.input,
                output: quote.output,
            });
        }
        self.quote_pieceworker_conversion(player, &input)?;
        if check_headroom {
            self.quote_action_advance_conversion(player, &input, &output)?;
            add_checked(&mut after, &output)?;
        }
        Ok(ConversionBatchQuote {
            material_payment,
            input,
            output,
            contributions,
            after,
            usage,
        })
    }

    pub(crate) fn commit_conversion_batch(
        &mut self,
        player: usize,
        prepared: &[PreparedCardConversion],
    ) -> Result<ConversionBatchQuote, RuleError> {
        let quote = self.quote_conversion_batch(player, prepared)?;
        self.record_pieceworker_conversion(player, &quote.input, &quote.output)?;
        if let Some(payment) = &quote.material_payment {
            self.pay_card_materials(player, payment)?;
        }
        self.state.players[player].inventory = quote.after.clone();
        self.state.conversion_usage = quote.usage.clone();
        Ok(quote)
    }

    pub(crate) fn conversion_batch_steps(
        &mut self,
        player: usize,
        prepared: Vec<PreparedCardConversion>,
        parent: Option<u64>,
    ) -> Result<VecDeque<LifecycleStep>, RuleError> {
        let action_cause = self.active_action_conversion_cause(player);
        let operation = self.operation("goods-convert", parent)?;
        let subject = LifecycleSubject::CardConversionBatch {
            selections: prepared.iter().map(|item| item.selection.clone()).collect(),
        };
        let mut steps = VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::ConvertCardBatch { player, prepared },
        );
        for step in &mut steps {
            step.event.action_cause = action_cause;
            step.event.subject = Some(subject.clone());
        }
        Ok(steps)
    }

    pub(crate) fn choose_conversion_batch(
        &mut self,
        player: usize,
        selections: &[CardConversionSelection],
    ) -> Result<(), RuleError> {
        let prepared = self.prepare_conversion_batch(player, selections, None)?;
        self.quote_conversion_batch(player, &prepared)?;
        self.begin_conversion_attempt(player);
        let parent = prepared
            .iter()
            .find(|item| item.target == Target::BreadBake)
            .and_then(|item| item.opportunity_id)
            .or_else(|| {
                self.state
                    .lifecycle
                    .front()
                    .map(|step| step.event.operation.event_id)
            })
            .or(Some(self.state.round_context.work_id));
        let mut steps = self.conversion_batch_steps(player, prepared, parent)?;
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        self.refresh_lifecycle_state();
        Ok(())
    }

    pub(crate) fn resolve_conversion_batch(
        &mut self,
        player: usize,
        prepared: &[PreparedCardConversion],
        operation: &OperationRef,
        action_cause: Option<ActionUseCause>,
    ) -> Result<LifecycleResult, RuleError> {
        let survivalist_food = prepared
            .iter()
            .any(|item| self.survivalist_fishing_due(item.source, item.opportunity_id));
        let quote = self.commit_conversion_batch(player, prepared)?;
        for (item, contribution) in prepared.iter().zip(&quote.contributions) {
            self.defer_conversion_output(
                player,
                contribution.card,
                contribution.recipe_index,
                &contribution.deferred_output,
                operation,
            )?;
            if item.target == Target::BreadBake {
                self.record_baking_conversion(
                    operation.clone(),
                    contribution.card,
                    contribution.recipe_index,
                    contribution.input.get(&Good::Grain).copied().unwrap_or(0),
                );
            }
        }
        let animal_input = crate::animal_actions::has_animals(&quote.input);
        let animal_output = crate::animal_actions::has_animals(&quote.output);
        if animal_input {
            self.state.players[player].housing_pending = true;
        }
        if animal_input || animal_output {
            self.open_housing(player, operation.clone(), 1, action_cause);
        }
        if survivalist_food {
            self.queue_survivalist_fishing_food(player, operation, action_cause)?;
        }
        Ok(LifecycleResult::CardConversionBatch {
            input: quote.input,
            output: quote.output,
            contributions: quote.contributions,
            transfer_target: GoodsSource::GeneralStock,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gypsy_crock_batch_reserves_all_inputs_before_any_outputs() {
        let mut game = Game::new(5, 0).unwrap();
        game.state.players[0].inventory = goods(&[
            (Good::Clay, 8),
            (Good::Wood, 8),
            (Good::Stone, 8),
            (Good::Vegetable, 2),
        ]);
        own(&mut game, CardId::CookingHearth4);
        let a = CardConversionSelection {
            card: CardId::CookingHearth4,
            recipe_index: 0,
            units: 1,
        };
        let mut b = a.clone();
        b.units = 2;
        assert!(
            game.prepare_conversion_batch(0, &[a.clone(), b], None)
                .is_err()
        );
        let prepared = game.prepare_conversion_batch(0, &[a], None).unwrap();
        let quote = game.quote_conversion_batch(0, &prepared).unwrap();
        assert_eq!(quote.input, goods(&[(Good::Vegetable, 1)]));
        assert_eq!(quote.output, goods(&[(Good::Food, 3)]));
        game.state.players[0].inventory.insert(Good::Vegetable, 0);
        let before = game.clone();
        assert!(game.commit_conversion_batch(0, &prepared).is_err());
        assert_eq!(game, before);
    }
    fn fixture(ids: &[CardId]) -> Game {
        let mut game = Game::new(5, 0).unwrap();
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[0] = ids
            .iter()
            .copied()
            .filter(|&id| cards::metadata(id).kind != cards::CardKind::MajorImprovement)
            .collect();
        game.state.card_table = CardTable::new(hands).unwrap();
        game.state.players[0].inventory = goods(&[
            (Good::Clay, 30),
            (Good::Stone, 30),
            (Good::Wood, 30),
            (Good::Reed, 30),
            (Good::Food, 10),
            (Good::Vegetable, 8),
            (Good::Grain, 8),
        ]);
        for &id in ids {
            own(&mut game, id);
        }
        game
    }
    fn apply(game: &mut Game, command: Command) {
        game.apply(&format!("crock-{}", game.ledger.len()), command)
            .unwrap();
    }
    fn drain(game: &mut Game) {
        for _ in 0..200 {
            if game.state.lifecycle.is_empty() || game.feeding_observation().is_some() {
                return;
            }
            if let Some(timing) = game.timing_observation() {
                if let Some(choice) = timing.choices.first() {
                    apply(
                        game,
                        Command::ChooseEffect {
                            player: timing.player,
                            key: choice.key,
                        },
                    );
                } else {
                    apply(
                        game,
                        Command::FinishTiming {
                            player: timing.player,
                        },
                    );
                }
            } else if game.housing_observation().is_some() {
                apply(game, game.recommend().expect("housing has a legal plan"));
            } else {
                apply(game, Command::Advance);
            }
        }
        panic!("conversion did not settle");
    }
    fn selection(card: CardId, recipe_index: usize, units: u32) -> CardConversionSelection {
        CardConversionSelection {
            card,
            recipe_index,
            units,
        }
    }
    fn food(game: &Game) -> u32 {
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
    }

    #[test]
    fn gypsy_crock_candidates_preserve_simultaneous_slaughter_reaction_counts() {
        let mut missing = Vec::new();
        for (has_crock, quantities) in [
            (true, [2, 2, 0]),
            (true, [1, 1, 1]),
            (false, [2, 2, 0]),
            (false, [1, 1, 1]),
        ] {
            let mut game = Game::new(5, 0).unwrap();
            game.state.card_table = CardTable::new([
                if has_crock {
                    vec![CardId::GypsyCrock]
                } else {
                    vec![]
                },
                vec![CardId::Slaughterman],
                vec![],
                vec![],
                vec![],
            ])
            .unwrap();
            game.state.players[0].inventory = goods(&[(Good::Clay, 10)]);
            if has_crock {
                own(&mut game, CardId::GypsyCrock);
            }
            own(&mut game, CardId::CookingHearth4);
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    1,
                    CardId::Slaughterman,
                    &game.state.players[1].inventory,
                    CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, activation)
                .unwrap();
            game.state.players[0].inventory = [Good::Sheep, Good::Boar, Good::Cattle]
                .into_iter()
                .zip(quantities)
                .filter(|(_, amount)| *amount > 0)
                .collect();
            // Keep the unconverted species while each scalar conversion settles
            // its ordinary housing child, so both routes consume the same stock.
            let edges: BTreeSet<_> = (2..=4)
                .flat_map(|x| farm::CellId::new(x, 2).unwrap().edges())
                .collect();
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(farm::FarmPlan::Fence {
                    edges: edges.into_iter().collect(),
                })
                .unwrap()
                .0;
            let selections: Vec<_> = quantities
                .into_iter()
                .enumerate()
                .filter(|(_, units)| *units > 0)
                .map(|(index, units)| selection(CardId::CookingHearth4, index + 1, units))
                .collect();
            let batch = Command::ConvertCardBatch {
                player: 0,
                selections: selections.clone(),
            };
            let foreign_before = game.state.players[1].inventory[&Good::Food];
            let mut simultaneous = game.clone();
            apply(&mut simultaneous, batch.clone());
            drain(&mut simultaneous);
            assert_eq!(
                simultaneous.state.players[1].inventory[&Good::Food] - foreign_before,
                1
            );
            let mut split = game.clone();
            for selected in &selections {
                apply(
                    &mut split,
                    Command::ConvertCard {
                        player: 0,
                        card: selected.card,
                        recipe_index: selected.recipe_index,
                        units: selected.units,
                    },
                );
                drain(&mut split);
            }
            assert_eq!(
                split.state.players[1].inventory[&Good::Food] - foreign_before,
                selections.len() as u32
            );
            let mut prefix = vec![];
            for selected in &selections {
                let draft = game
                    .conversion_draft(0, ConversionDraftMode::Convert, &prefix)
                    .unwrap();
                if !draft.choices.contains(selected) {
                    missing.push((has_crock, quantities));
                    break;
                }
                prefix.push(selected.clone());
            }
            if !game
                .conversion_draft(0, ConversionDraftMode::Convert, &selections)
                .unwrap()
                .can_finish
            {
                missing.push((has_crock, quantities));
            }
        }
        assert!(
            missing.is_empty(),
            "one simultaneous reaction is strategically distinct from multiple conversions; omitted batches: {missing:?}"
        );
    }

    #[test]
    fn conversion_draft_defers_stock_headroom_until_complete_batch() {
        let mut game = fixture(&[CardId::MountainCave, CardId::StoneCarver]);
        game.state.phase = Phase::Feeding;
        game.state.round_context.harvest_id = Some(8000);
        let op = game.operation("harvest-feeding", Some(8000)).unwrap();
        game.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Feeding,
            4,
            &op,
            None,
            Some(0),
            LifecycleEffect::AwaitFeed { player: 0 },
        ));
        game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Stone, u32::MAX)]);
        let before = game.clone();
        let first = selection(CardId::MountainCave, 0, 1);
        assert!(
            game.conversion_draft(0, ConversionDraftMode::Convert, &[])
                .unwrap()
                .choices
                .contains(&first)
        );
        let draft = game
            .conversion_draft(
                0,
                ConversionDraftMode::Convert,
                std::slice::from_ref(&first),
            )
            .unwrap();
        assert!(!draft.can_finish);
        let repair = selection(CardId::StoneCarver, 0, 1);
        assert!(draft.choices.contains(&repair));
        let selections = vec![first, repair];
        assert!(
            game.conversion_draft(0, ConversionDraftMode::Convert, &selections)
                .unwrap()
                .can_finish
        );
        game.validate_conversion_batch_command(&Command::ConvertCardBatch {
            player: 0,
            selections,
        })
        .unwrap();
        assert_eq!(game, before);
    }

    #[test]
    fn conversion_draft_reserves_original_inputs_and_shared_card_budget() {
        let mut game = fixture(&[CardId::Ministry, CardId::CookingHearth4]);
        game.state.players[0].inventory = goods(&[(Good::Grain, 1)]);
        let first = selection(CardId::Ministry, 1, 1);
        let sibling = selection(CardId::CookingHearth4, 0, 1);
        let before = game.clone();
        let draft = game
            .conversion_draft(
                0,
                ConversionDraftMode::Convert,
                std::slice::from_ref(&first),
            )
            .unwrap();
        assert!(!draft.choices.contains(&sibling));
        assert!(
            game.validate_conversion_batch_command(&Command::ConvertCardBatch {
                player: 0,
                selections: vec![first, sibling]
            })
            .is_err()
        );
        assert_eq!(game, before);

        let mut game = fixture(&[CardId::FeedPellets]);
        game.state.phase = Phase::Feeding;
        game.state.round_context.harvest_id = Some(8100);
        let op = game.operation("harvest-feeding", Some(8100)).unwrap();
        game.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Feeding,
            4,
            &op,
            None,
            Some(0),
            LifecycleEffect::AwaitFeed { player: 0 },
        ));
        game.state.players[0].inventory =
            goods(&[(Good::Vegetable, 2), (Good::Sheep, 1), (Good::Boar, 1)]);
        let first = selection(CardId::FeedPellets, 0, 1);
        let second = selection(CardId::FeedPellets, 1, 1);
        let before = game.clone();
        let draft = game
            .conversion_draft(
                0,
                ConversionDraftMode::Convert,
                std::slice::from_ref(&first),
            )
            .unwrap();
        assert!(draft.can_finish);
        assert!(!draft.choices.contains(&second));
        assert!(
            game.conversion_draft(0, ConversionDraftMode::Convert, &[first, second])
                .is_err()
        );
        assert_eq!(game, before);
    }

    #[test]
    fn conversion_draft_repeated_recipe_choices_use_remaining_input_and_quota() {
        let mut game = fixture(&[CardId::GypsyCrock, CardId::CookingHearth4]);
        game.state.players[0].inventory = goods(&[(Good::Vegetable, 3)]);
        let before = game.clone();
        let first = selection(CardId::CookingHearth4, 0, 1);
        let draft = game
            .conversion_draft(
                0,
                ConversionDraftMode::Convert,
                std::slice::from_ref(&first),
            )
            .unwrap();
        assert!(
            draft.choices.contains(&first),
            "ordinary choices may add another unit of the same recipe"
        );
        assert!(
            draft
                .choices
                .contains(&selection(CardId::CookingHearth4, 0, 2))
        );
        assert!(
            !draft
                .choices
                .contains(&selection(CardId::CookingHearth4, 0, 3))
        );
        let combined = vec![selection(CardId::CookingHearth4, 0, 2)];
        let draft = game
            .conversion_draft(0, ConversionDraftMode::Convert, &combined)
            .unwrap();
        assert!(draft.choices.contains(&first));
        assert!(draft.can_finish);
        game.validate_conversion_batch_command(&Command::ConvertCardBatch {
            player: 0,
            selections: combined,
        })
        .unwrap();
        assert_eq!(game, before);

        let mut game = fixture(&[CardId::ClayOven]);
        game.offer_oven_bake(
            0,
            CardId::ClayOven,
            OperationRef {
                event_id: 8300,
                parent_event_id: None,
                target: "card-play".into(),
            },
            None,
        )
        .unwrap();
        let selected = selection(CardId::ClayOven, 0, 1);
        let draft = game
            .conversion_draft(
                0,
                ConversionDraftMode::BeginBake,
                std::slice::from_ref(&selected),
            )
            .unwrap();
        assert!(draft.can_finish);
        assert!(
            !draft.choices.contains(&selected),
            "the oven's opportunity quota is reserved by the first choice"
        );
    }

    #[test]
    fn conversion_draft_baking_accepts_nonbread_prefix_and_requires_bread_to_finish() {
        let mut game = fixture(&[CardId::CookingHearth4, CardId::ClayOven]);
        game.offer_oven_bake(
            0,
            CardId::ClayOven,
            OperationRef {
                event_id: 8200,
                parent_event_id: None,
                target: "card-play".into(),
            },
            None,
        )
        .unwrap();
        let before = game.clone();
        let first = selection(CardId::CookingHearth4, 0, 1);
        let draft = game
            .conversion_draft(
                0,
                ConversionDraftMode::BeginBake,
                std::slice::from_ref(&first),
            )
            .unwrap();
        assert!(!draft.can_finish);
        let bread = selection(CardId::ClayOven, 0, 1);
        assert!(draft.choices.contains(&bread));
        let selections = vec![first, bread];
        assert!(
            game.conversion_draft(0, ConversionDraftMode::BeginBake, &selections)
                .unwrap()
                .can_finish
        );
        game.validate_conversion_batch_command(&Command::BeginBakeBatch {
            player: 0,
            selections,
        })
        .unwrap();
        assert_eq!(game, before);
        assert!(
            game.observe(0)
                .unwrap()
                .conversion_drafts
                .iter()
                .any(|draft| draft.mode == ConversionDraftMode::BeginBake)
        );
        assert!(
            game.observe_bot(0)
                .unwrap()
                .conversion_drafts
                .iter()
                .any(|draft| draft.mode == ConversionDraftMode::BeginBake)
        );
        assert!(game.observe(1).unwrap().conversion_drafts.is_empty());
    }

    #[test]
    fn conversion_draft_wrong_owner_and_invalid_player_leave_core_unchanged() {
        let game = fixture(&[CardId::CookingHearth4]);
        let before = game.clone();
        assert!(matches!(
            game.conversion_draft(1, ConversionDraftMode::Convert, &[]),
            Err(RuleError::WrongPlayer {
                expected: 0,
                actual: 1
            })
        ));
        assert!(matches!(
            game.conversion_draft(PLAYER_COUNT, ConversionDraftMode::Convert, &[]),
            Err(RuleError::InvalidPlayer(_))
        ));
        assert!(
            game.validate_conversion_batch_command(&Command::ConvertCardBatch {
                player: 1,
                selections: vec![selection(CardId::CookingHearth4, 0, 1)]
            })
            .is_err()
        );
        assert!(
            game.validate_conversion_batch_command(&Command::Advance)
                .is_err()
        );
        assert!(game.observe(1).unwrap().conversion_drafts.is_empty());
        assert!(
            game.observe_state_only(0)
                .unwrap()
                .conversion_drafts
                .is_empty()
        );
        assert_eq!(game, before);
    }

    #[test]
    fn gypsy_crock_single_pairs_and_split_remainders() {
        for units in [1, 2, 4, 6] {
            let mut game = fixture(&[CardId::GypsyCrock, CardId::CookingHearth4]);
            let initial = food(&game);
            apply(
                &mut game,
                Command::ConvertCard {
                    player: 0,
                    card: CardId::CookingHearth4,
                    recipe_index: 0,
                    units,
                },
            );
            drain(&mut game);
            assert_eq!(food(&game) - initial, 3 * units + units / 2);
        }
        let mut game = fixture(&[CardId::GypsyCrock, CardId::CookingHearth4]);
        let initial = food(&game);
        for _ in 0..2 {
            apply(
                &mut game,
                Command::ConvertCard {
                    player: 0,
                    card: CardId::CookingHearth4,
                    recipe_index: 0,
                    units: 1,
                },
            );
            drain(&mut game);
        }
        assert_eq!(food(&game) - initial, 6);
    }

    #[test]
    fn gypsy_crock_multiple_equipment_is_one_convert_with_actual_contributions() {
        let mut game = fixture(&[
            CardId::GypsyCrock,
            CardId::Spices,
            CardId::CookingHearth4,
            CardId::Fireplace2,
        ]);
        let initial = food(&game);
        let selections = vec![
            selection(CardId::CookingHearth4, 0, 1),
            selection(CardId::Fireplace2, 0, 1),
        ];
        assert!(
            game.conversion_draft(0, ConversionDraftMode::Convert, &[])
                .unwrap()
                .choices
                .contains(&selections[0])
        );
        assert!(
            game.conversion_draft(0, ConversionDraftMode::Convert, &selections[..1])
                .unwrap()
                .choices
                .contains(&selections[1])
        );
        assert!(
            game.conversion_draft(0, ConversionDraftMode::Convert, &selections)
                .unwrap()
                .can_finish
        );
        apply(
            &mut game,
            Command::ConvertCardBatch {
                player: 0,
                selections,
            },
        );
        drain(&mut game);
        assert_eq!(food(&game) - initial, 3 + 2 + 1 + 2);
        let bodies: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|e| {
                e.boundary.is_none()
                    && matches!(e.result, Some(LifecycleResult::CardConversionBatch { .. }))
            })
            .collect();
        assert_eq!(bodies.len(), 1);
        let Some(LifecycleResult::CardConversionBatch {
            input,
            contributions,
            ..
        }) = &bodies[0].result
        else {
            unreachable!()
        };
        assert_eq!(input, &goods(&[(Good::Vegetable, 2)]));
        assert_eq!(contributions.len(), 2);
        assert_eq!(contributions[0].card, CardId::CookingHearth4);
        assert_eq!(contributions[1].card, CardId::Fireplace2);
    }

    #[test]
    fn gypsy_crock_bread_and_cooking_are_simultaneous_and_nonpan_oven_is_excluded() {
        for (bread, bread_rate, expected_bonus) in
            [(CardId::CookingHearth4, 3, 1), (CardId::ClayOven, 5, 0)]
        {
            let mut game = fixture(&[
                CardId::GypsyCrock,
                CardId::Spices,
                CardId::CookingHearth4,
                CardId::ClayOven,
            ]);
            let initial = food(&game);
            let operation = OperationRef {
                event_id: 9999,
                parent_event_id: None,
                target: "card-play".into(),
            };
            game.offer_oven_bake(0, CardId::ClayOven, operation, None)
                .unwrap();
            let selections = vec![
                selection(
                    bread,
                    if bread == CardId::CookingHearth4 {
                        4
                    } else {
                        0
                    },
                    1,
                ),
                selection(CardId::CookingHearth4, 0, 1),
            ];
            apply(
                &mut game,
                Command::BeginBakeBatch {
                    player: 0,
                    selections,
                },
            );
            for _ in 0..100 {
                if game.baking_observation().is_some() {
                    break;
                }
                if let Some(t) = game.timing_observation() {
                    if let Some(c) = t.choices.first() {
                        apply(
                            &mut game,
                            Command::ChooseEffect {
                                player: t.player,
                                key: c.key,
                            },
                        );
                    } else {
                        apply(&mut game, Command::FinishTiming { player: t.player });
                    }
                } else {
                    apply(&mut game, Command::Advance);
                }
            }
            let baking = game.baking_observation().unwrap();
            assert_eq!(baking.baked_grain, 1);
            assert_eq!(baking.conversions.len(), 1);
            assert_eq!(food(&game) - initial, bread_rate + 3 + expected_bonus + 1);
            apply(&mut game, Command::FinishBake { player: 0 });
            drain(&mut game);
        }
    }

    #[test]
    fn gypsy_crock_nonpan_vegetables_do_not_count_for_spices_or_pairs() {
        let mut game = fixture(&[
            CardId::GypsyCrock,
            CardId::Spices,
            CardId::CookingHearth4,
            CardId::SchnapsDistillery,
        ]);
        game.state.phase = Phase::Feeding;
        game.state.round_context.harvest_id = Some(9999);
        let operation = game.operation("harvest-feeding", Some(9999)).unwrap();
        game.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Feeding,
            1,
            &operation,
            Some(Boundary::During),
            Some(0),
            LifecycleEffect::AwaitFeed { player: 0 },
        ));
        let initial = food(&game);
        let selections = vec![
            selection(CardId::CookingHearth4, 0, 1),
            selection(CardId::SchnapsDistillery, 0, 1),
        ];
        let prepared = game.prepare_conversion_batch(0, &selections, None).unwrap();
        let quote = game.quote_conversion_batch(0, &prepared).unwrap();
        assert_eq!(quote.input.get(&Good::Vegetable), Some(&2));
        apply(
            &mut game,
            Command::ConvertCardBatch {
                player: 0,
                selections,
            },
        );
        drain(&mut game);
        assert_eq!(food(&game) - initial, 3 + 4 + 1);
    }

    #[test]
    fn gypsy_crock_invalid_batch_and_stale_body_are_atomic_and_strict() {
        let mut game = fixture(&[CardId::GypsyCrock, CardId::CookingHearth4]);
        for selections in [
            vec![],
            vec![selection(CardId::CookingHearth4, 0, 0)],
            vec![
                selection(CardId::CookingHearth4, 0, 1),
                selection(CardId::CookingHearth4, 0, 1),
            ],
            vec![selection(CardId::Fireplace2, 0, 1)],
            vec![selection(CardId::CookingHearth4, 0, 9)],
        ] {
            let before = game.clone();
            assert!(
                game.apply(
                    "invalid",
                    Command::ConvertCardBatch {
                        player: 0,
                        selections
                    }
                )
                .is_err()
            );
            assert_eq!(game, before);
        }
        assert!(serde_json::from_str::<Command>(r#"{"type":"convert_card_batch","player":0,"selections":[{"card":"000004","recipe_index":0,"units":1,"input":{"vegetable":1}}]}"#).is_err());
        apply(
            &mut game,
            Command::ConvertCardBatch {
                player: 0,
                selections: vec![selection(CardId::CookingHearth4, 0, 1)],
            },
        );
        apply(&mut game, Command::Advance);
        game.state.players[0].inventory.remove(&Good::Vegetable);
        let before = game.clone();
        assert!(game.apply("stale", Command::Advance).is_err());
        assert_eq!(game, before);
    }
    #[test]
    fn gypsy_crock_three_sources_and_animals_count_only_food_contributions() {
        let mut game = fixture(&[
            CardId::GypsyCrock,
            CardId::CookingHearth4,
            CardId::Fireplace2,
            CardId::StoneKitchen,
        ]);
        let before = food(&game);
        apply(
            &mut game,
            Command::ConvertCardBatch {
                player: 0,
                selections: vec![
                    selection(CardId::CookingHearth4, 0, 1),
                    selection(CardId::Fireplace2, 0, 1),
                    selection(CardId::StoneKitchen, 0, 4),
                ],
            },
        );
        drain(&mut game);
        assert_eq!(food(&game) - before, 3 + 2 + 16 + 3);

        let mut game = fixture(&[
            CardId::GypsyCrock,
            CardId::SausageGrinder,
            CardId::CookingHearth4,
            CardId::Ministry,
        ]);
        game.state.players[0].inventory.insert(Good::Boar, 1);
        let before = food(&game);
        apply(
            &mut game,
            Command::ConvertCardBatch {
                player: 0,
                selections: vec![
                    selection(CardId::CookingHearth4, 0, 2),
                    selection(CardId::Ministry, 2, 1),
                ],
            },
        );
        drain(&mut game);
        assert_eq!(
            food(&game) - before,
            6 + 1,
            "Boar turned into Cattle is neither cooked nor a Crock input"
        );
    }

    #[test]
    fn gypsy_crock_batch_cannot_reuse_outputs_or_overflow_and_rechecks_ownership() {
        let mut game = fixture(&[CardId::GypsyCrock, CardId::CookingHearth4, CardId::Ministry]);
        game.state.players[0].inventory.remove(&Good::Vegetable);
        let before = game.clone();
        assert!(
            game.apply(
                "outputs-cannot-fund-input",
                Command::ConvertCardBatch {
                    player: 0,
                    selections: vec![
                        selection(CardId::Ministry, 1, 1),
                        selection(CardId::CookingHearth4, 0, 1)
                    ]
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        game.state.players[0].inventory.insert(Good::Vegetable, 2);
        game.state.players[0]
            .inventory
            .insert(Good::Food, u32::MAX - 3);
        let before = game.clone();
        assert!(
            game.apply(
                "aggregate-output-overflow",
                Command::ConvertCardBatch {
                    player: 0,
                    selections: vec![selection(CardId::CookingHearth4, 0, 2)]
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        game.state.players[0].inventory.remove(&Good::Food);
        apply(
            &mut game,
            Command::ConvertCardBatch {
                player: 0,
                selections: vec![selection(CardId::CookingHearth4, 0, 1)],
            },
        );
        apply(&mut game, Command::Advance);
        game.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
        let before = game.clone();
        assert!(
            game.apply("owner-changed-before-body", Command::Advance)
                .is_err()
        );
        assert_eq!(game, before);
    }

    #[test]
    fn gypsy_crock_baking_batch_shares_equipment_limit_after_save() {
        let mut game = fixture(&[CardId::GypsyCrock, CardId::CookingHearth4, CardId::ClayOven]);
        let operation = OperationRef {
            event_id: 9000,
            parent_event_id: None,
            target: "card-play".into(),
        };
        game.offer_oven_bake(0, CardId::ClayOven, operation, None)
            .unwrap();
        apply(
            &mut game,
            Command::BeginBakeBatch {
                player: 0,
                selections: vec![
                    selection(CardId::ClayOven, 0, 1),
                    selection(CardId::CookingHearth4, 0, 1),
                ],
            },
        );
        for _ in 0..40 {
            if game.baking_observation().is_some() {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        let mut restored: Game =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        let before = restored.clone();
        assert!(
            restored
                .apply(
                    "second-oven-grain",
                    Command::ConvertCardBatch {
                        player: 0,
                        selections: vec![selection(CardId::ClayOven, 0, 1)]
                    }
                )
                .is_err()
        );
        assert_eq!(restored, before);
        let malformed = Command::BeginBakeBatch {
            player: 0,
            selections: vec![selection(CardId::CookingHearth4, 0, 1)],
        };
        assert!(restored.apply("no-bread", malformed).is_err());
        assert_eq!(restored, before);
    }
    #[test]
    fn gypsy_crock_batch_preserves_preconversion_conditions_and_card_shared_limit() {
        let mut game = fixture(&[
            CardId::GypsyCrock,
            CardId::FeedPellets,
            CardId::CookingHearth4,
        ]);
        game.state.phase = Phase::Feeding;
        game.state.round_context.harvest_id = Some(9900);
        let operation = game.operation("harvest-feeding", Some(9900)).unwrap();
        game.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Feeding,
            1,
            &operation,
            Some(Boundary::During),
            Some(0),
            LifecycleEffect::AwaitFeed { player: 0 },
        ));
        game.state.players[0].inventory.insert(Good::Sheep, 1);
        game.state.players[0].inventory.insert(Good::Boar, 1);
        let before = game.clone();
        let too_many = vec![
            selection(CardId::FeedPellets, 0, 1),
            selection(CardId::FeedPellets, 1, 1),
        ];
        assert!(
            game.apply(
                "two-species-one-shared-opportunity",
                Command::ConvertCardBatch {
                    player: 0,
                    selections: too_many
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        let mixed = vec![
            selection(CardId::FeedPellets, 0, 1),
            selection(CardId::CookingHearth4, 1, 1),
        ];
        let prepared = game.prepare_conversion_batch(0, &mixed, None).unwrap();
        let quote = game
            .quote_conversion_batch(0, &prepared)
            .expect("the player owned one Sheep before either conversion");
        assert_eq!(
            quote.input,
            goods(&[(Good::Vegetable, 1), (Good::Sheep, 1)])
        );
        assert_eq!(quote.output, goods(&[(Good::Food, 2), (Good::Sheep, 1)]));
        assert_eq!(
            quote
                .usage
                .iter()
                .filter(|u| u.card() == CardId::FeedPellets)
                .count(),
            1
        );
    }
    #[test]
    fn gypsy_crock_plane_observes_only_its_designated_food_equipment() {
        let mut game = fixture(&[
            CardId::GypsyCrock,
            CardId::Plane,
            CardId::Joinery,
            CardId::CookingHearth4,
        ]);
        game.state.phase = Phase::Feeding;
        game.state.round_context.harvest_id = Some(9800);
        let operation = game.operation("harvest-feeding", Some(9800)).unwrap();
        game.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Feeding,
            1,
            &operation,
            Some(Boundary::During),
            Some(0),
            LifecycleEffect::AwaitFeed { player: 0 },
        ));
        let initial = food(&game);
        apply(
            &mut game,
            Command::ConvertCardBatch {
                player: 0,
                selections: vec![
                    selection(CardId::Joinery, 0, 1),
                    selection(CardId::CookingHearth4, 0, 1),
                ],
            },
        );
        for _ in 0..20 {
            if game.timing_observation().is_some() {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.choices.len(), 1);
        let choice = &timing.choices[0];
        assert_eq!(choice.source_card, CardId::Plane);
        assert!(matches!(
            choice.effect,
            TimingEffect::ChoosePayOrReceive { .. }
        ));
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key: choice.key,
                option: EffectOption::Receive {
                    goods: goods(&[(Good::Food, 1)]),
                },
            },
        );
        drain(&mut game);
        assert_eq!(food(&game) - initial, 2 + 3 + 1);
    }
    fn own(game: &mut Game, id: CardId) {
        let majors = cards::metadata(id).kind == cards::CardKind::MajorImprovement;
        if !majors && !game.state.card_table.hand(0).unwrap().contains(&id) {
            let mut hands = std::array::from_fn(|_| vec![]);
            hands[0].push(id);
            game.state.card_table = CardTable::new(hands).unwrap();
        }
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                id,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                (cards::metadata(id).kind == cards::CardKind::Occupation).then_some(1),
                1,
            )
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &prepared.quote().pay)
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    fn brush_mixed_conversion_frame() -> (Game, TimingChoice, AbilityReceiptSource, u32) {
        let mut game = fixture(&[
            CardId::GypsyCrock,
            CardId::BrushMaker,
            CardId::SausageGrinder,
            CardId::Fireplace2,
            CardId::Ministry,
        ]);
        game.state.players[0].inventory.insert(Good::Boar, 2);
        let initial_food = food(&game);
        apply(
            &mut game,
            Command::ConvertCardBatch {
                player: 0,
                selections: vec![
                    selection(CardId::Ministry, 2, 1),
                    selection(CardId::Fireplace2, 2, 1),
                    selection(CardId::Fireplace2, 0, 1),
                ],
            },
        );
        for _ in 0..40 {
            if let Some(timing) = game.timing_observation_for(0) {
                assert!(timing.choices.iter().any(|choice| {
                    choice.source_card == CardId::SausageGrinder
                        && choice.effect
                            == TimingEffect::Receive {
                                goods: goods(&[(Good::Food, 1)]),
                            }
                }));
                let choice = timing
                    .choices
                    .into_iter()
                    .find(|choice| choice.source_card == CardId::BrushMaker)
                    .unwrap();
                assert_eq!(
                    choice.effect,
                    TimingEffect::StoreConvertedAnimals {
                        animal: Good::Boar,
                        maximum: 1,
                    }
                );
                let source = AbilityReceiptSource {
                    key: choice.key,
                    source: crate::occupation_sources::RuleSource::Physical {
                        source: crate::occupation_sources::PhysicalRuleSource {
                            card: choice.source_card,
                            owner: timing.player,
                            activation_event_id: choice.source_activation_event_id.unwrap(),
                        },
                    },
                    trigger_event_id: timing.operation.event_id,
                };
                return (game, choice, source, initial_food);
            }
            apply(&mut game, Command::Advance);
        }
        panic!("batch after choices were not reached");
    }

    #[test]
    fn conversion_source_connection_allocator_rejects_nonfood_boar() {
        let (mut game, choice, source, _) = brush_mixed_conversion_frame();
        let before = game.clone();
        assert!(
            game.apply(
                "batch-brush-two",
                Command::ChooseEffectOption {
                    player: 0,
                    key: choice.key,
                    option: EffectOption::StoreConvertedAnimals { amount: 2 },
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        assert!(
            game.allocate_converted_animals(&source, Good::Boar, 2)
                .is_err()
        );
        assert_eq!(game, before);
        let mut stale = source.clone();
        if let crate::occupation_sources::RuleSource::Physical { source } = &mut stale.source {
            source.activation_event_id += 1;
        }
        assert!(
            game.allocate_converted_animals(&stale, Good::Boar, 1)
                .is_err()
        );
        assert_eq!(game, before);
        game.allocate_converted_animals(&source, Good::Boar, 1)
            .unwrap();
        let allocated = game.clone();
        assert!(
            game.allocate_converted_animals(&source, Good::Boar, 1)
                .is_err()
        );
        assert_eq!(game, allocated);
    }

    #[test]
    fn conversion_source_connection_child_rejects_nonfood_boar_and_preserves_source() {
        use crate::card_animals::{CardAnimalHolding, CardAnimalMovement};
        let (mut game, choice, source, initial_food) = brush_mixed_conversion_frame();
        game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let command = Command::ChooseEffectOption {
            player: 0,
            key: choice.key,
            option: EffectOption::StoreConvertedAnimals { amount: 1 },
        };
        let transition = game.apply("batch-brush-one", command.clone()).unwrap();
        let accepted = game.clone();
        assert_eq!(game.apply("batch-brush-one", command).unwrap(), transition);
        assert_eq!(game, accepted);
        for _ in 0..20 {
            if matches!(
                game.state.lifecycle.front().map(|step| &step.effect),
                Some(LifecycleEffect::CardAnimals { .. })
            ) {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        let mut tampered = game.clone();
        if let LifecycleEffect::CardAnimals {
            movement: CardAnimalMovement::StoreConverted { amount, .. },
            ..
        } = &mut tampered.state.lifecycle.front_mut().unwrap().effect
        {
            *amount = 2;
        } else {
            panic!("expected stored-animal body");
        }
        let invalid = tampered.clone();
        assert!(
            tampered
                .apply("batch-brush-child-two", Command::Advance)
                .is_err()
        );
        assert_eq!(tampered, invalid);
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let transition = game.apply("batch-brush-body", Command::Advance).unwrap();
        let completed = game.clone();
        assert_eq!(
            game.apply("batch-brush-body", Command::Advance).unwrap(),
            transition
        );
        assert_eq!(game, completed);
        restored
            .apply("batch-brush-body", Command::Advance)
            .unwrap();
        assert_eq!(game, restored);
        drain(&mut game);
        drain(&mut restored);
        assert_eq!(game, restored);
        assert_eq!(game.state.card_animal_states.len(), 1);
        let holding = &game.state.card_animal_states[0];
        assert_eq!(holding.source, source.source);
        assert_eq!(
            holding.source.activation_event_id(),
            source.activation_event_id()
        );
        assert_eq!(
            holding.holding,
            CardAnimalHolding::StoredConverted {
                animals: goods(&[(Good::Boar, 1)]),
            }
        );
        assert_eq!(game.state.players[0].inventory.get(&Good::Boar), None);
        assert_eq!(game.state.players[0].inventory.get(&Good::Cattle), Some(&1));
        assert_eq!(food(&game) - initial_food, 6);
        let sausage_receipts = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none())
            .filter_map(|event| match &event.result {
                Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                    if source.card() == CardId::SausageGrinder =>
                {
                    Some(goods)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(sausage_receipts, vec![&goods(&[(Good::Food, 1)])]);
        let contributions = game
            .state
            .lifecycle_trace
            .iter()
            .find_map(|event| match &event.result {
                Some(LifecycleResult::CardConversionBatch { contributions, .. }) => {
                    Some(contributions)
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(contributions.len(), 3);
        assert_eq!(
            contributions
                .iter()
                .filter(|c| c.output.get(&Good::Food).copied().unwrap_or(0) > 0)
                .map(|c| c.input.get(&Good::Boar).copied().unwrap_or(0))
                .sum::<u32>(),
            1
        );
    }
    #[test]
    fn conversion_source_connection_nonfood_boar_does_not_offer_brush() {
        let mut game = fixture(&[
            CardId::GypsyCrock,
            CardId::BrushMaker,
            CardId::SausageGrinder,
            CardId::Fireplace2,
            CardId::Ministry,
        ]);
        game.state.players[0].inventory.insert(Good::Boar, 1);
        let initial = food(&game);
        apply(
            &mut game,
            Command::ConvertCardBatch {
                player: 0,
                selections: vec![
                    selection(CardId::Ministry, 2, 1),
                    selection(CardId::Fireplace2, 0, 2),
                ],
            },
        );
        for _ in 0..40 {
            if game.timing_observation_for(0).is_some() {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        let timing = game.timing_observation().unwrap();
        assert!(timing.choices.iter().all(|choice| !matches!(
            choice.source_card,
            CardId::BrushMaker | CardId::SausageGrinder
        )));
        assert!(
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::GypsyCrock)
        );
        drain(&mut game);
        assert!(game.state.card_animal_states.is_empty());
        assert_eq!(food(&game) - initial, 5);
        assert_eq!(game.state.players[0].inventory.get(&Good::Cattle), Some(&1));
    }
    fn advance_batch_key(game: &Game, card: CardId, index: u16) -> crate::abilities::BoundaryKey {
        crate::abilities::BoundaryKey::Ability {
            instance_id: game.state.card_table.activation(card).unwrap().event_id,
            ability_index: index,
        }
    }
    fn advance_batch_until(game: &mut Game, reached: impl Fn(&Game) -> bool) {
        for _ in 0..100 {
            if reached(game) {
                return;
            }
            apply(game, Command::Advance);
        }
        panic!("action advance conversion did not reach its boundary");
    }
    fn advance_batch_automatic(game: &mut Game) {
        for _ in 0..100 {
            if (game.state.pending.is_none() && game.state.lifecycle.is_empty())
                || !game.legal_actions().contains(&Command::Advance)
            {
                return;
            }
            apply(game, Command::Advance);
        }
        panic!("action advance conversion did not settle");
    }
    fn advance_batch_fixture(cards: &[CardId], inventory: Inventory) -> Game {
        let mut game = fixture(cards);
        game.state.players[0].inventory = inventory;
        crate::schedule_round_space_for_test(&mut game, "stone_1");
        game.state.spaces.push(crate::space(
            "stone_1",
            "Gather stone",
            &[(Good::Stone, 3)],
            &[],
            ImplementationStatus::Supported,
        ));
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "stone_1".into(),
            },
        );
        advance_batch_until(&mut game, |g| {
            g.state.pending.as_ref().is_some_and(|p| p.taken)
        });
        let key = advance_batch_key(&game, CardId::ClassicStoneCarrier, 0);
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        advance_batch_until(&mut game, |g| {
            g.action_receipt_facts().unwrap().advance.is_some()
                && (g.timing_observation().is_some() || g.state.lifecycle.is_empty())
        });
        game
    }
    fn advance_batch_finish(game: &mut Game) {
        for _ in 0..150 {
            if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
                return;
            }
            if let Some(timing) = game.timing_observation() {
                assert!(
                    timing
                        .choices
                        .iter()
                        .all(|c| c.execution == crate::abilities::Execution::Optional)
                );
                apply(
                    game,
                    Command::FinishTiming {
                        player: timing.player,
                    },
                );
            } else {
                apply(game, Command::Advance);
            }
        }
        panic!("worker action advance did not close");
    }
    fn unbacked_dock_batch() -> (Game, Vec<CardConversionSelection>) {
        let game = advance_batch_fixture(
            &[CardId::ClassicStoneCarrier, CardId::DockWorker],
            goods(&[(Good::Stone, 1), (Good::Clay, 2)]),
        );
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Stone, 2), (Good::Clay, 2)])
        );
        (
            game,
            vec![
                selection(CardId::DockWorker, 9, 1),
                selection(CardId::DockWorker, 4, 1),
            ],
        )
    }
    #[test]
    fn action_advance_batch_undo_restores_the_entire_worker_placement() {
        let mut game = advance_batch_fixture(
            &[CardId::ClassicStoneCarrier, CardId::DockWorker],
            goods(&[(Good::Stone, 1), (Good::Clay, 2), (Good::Food, 1)]),
        );
        let before_placement = game.undo.as_ref().unwrap().state.clone();
        assert!(game.state.lifecycle.is_empty());
        assert!(game.state.pending.is_some());
        apply(
            &mut game,
            Command::ConvertCardBatch {
                player: 0,
                selections: vec![
                    selection(CardId::DockWorker, 9, 1),
                    selection(CardId::DockWorker, 4, 1),
                ],
            },
        );
        advance_batch_finish(&mut game);
        assert!(game.state.pending.is_none());
        apply(&mut game, Command::Undo { player: 0 });
        assert!(
            game.state.pending.is_none(),
            "Undo must remove the worker placement"
        );
        assert_eq!(game.state, before_placement);
    }

    #[test]
    fn action_advance_batch_unbacked_quote_and_start_reject_atomically() {
        let (mut game, selections) = unbacked_dock_batch();
        assert!(
            game.card_conversion_quote(0, CardId::DockWorker, 9, 1)
                .is_err()
        );
        let prepared = game.prepare_conversion_batch(0, &selections, None).unwrap();
        let quote_rejected = game.quote_conversion_batch(0, &prepared).is_err();
        let before = game.clone();
        let start_rejected = game
            .apply(
                "unbacked-batch-start",
                Command::ConvertCardBatch {
                    player: 0,
                    selections,
                },
            )
            .is_err();
        assert!(
            quote_rejected && start_rejected,
            "quote rejected={quote_rejected}, start rejected={start_rejected}"
        );
        assert_eq!(game, before);
    }
    #[test]
    fn action_advance_batch_body_requotes_backing_without_mutation() {
        let (mut game, selections) = unbacked_dock_batch();
        game.state.players[0].inventory.insert(Good::Food, 1);
        let prepared = game.prepare_conversion_batch(0, &selections, None).unwrap();
        game.quote_conversion_batch(0, &prepared).unwrap();
        apply(
            &mut game,
            Command::ConvertCardBatch {
                player: 0,
                selections,
            },
        );
        advance_batch_until(&mut game, |g| {
            matches!(
                g.state.lifecycle.front().map(|s| &s.effect),
                Some(LifecycleEffect::ConvertCardBatch { .. })
            )
        });
        game.state.players[0].inventory.remove(&Good::Food);
        let before = game.clone();
        let mut direct = game.clone();
        assert!(direct.commit_conversion_batch(0, &prepared).is_err());
        assert_eq!(direct, before);
        assert!(game.apply("unbacked-batch-body", Command::Advance).is_err());
        assert_eq!(game, before);
    }
    #[test]
    fn action_advance_batch_quarryman_escrow_later_wood_save_and_retry() {
        let mut game = advance_batch_fixture(
            &[
                CardId::ClassicStoneCarrier,
                CardId::Quarryman,
                CardId::DockWorker,
                CardId::WoodCutter,
            ],
            goods(&[(Good::Clay, 2)]),
        );
        let selections = vec![
            selection(CardId::Quarryman, 0, 1),
            selection(CardId::DockWorker, 4, 1),
        ];
        let command = Command::ConvertCardBatch {
            player: 0,
            selections,
        };
        let first = game.apply("backed-batch-start", command.clone()).unwrap();
        let accepted = game.clone();
        assert_eq!(game.apply("backed-batch-start", command).unwrap(), first);
        assert_eq!(game, accepted);
        advance_batch_until(&mut game, |g| {
            matches!(
                g.state.lifecycle.front().map(|s| &s.effect),
                Some(LifecycleEffect::ConvertCardBatch { .. })
            )
        });
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let first = game.apply("backed-batch-body", Command::Advance).unwrap();
        let committed = game.clone();
        assert_eq!(
            game.apply("backed-batch-body", Command::Advance).unwrap(),
            first
        );
        assert_eq!(game, committed);
        assert_eq!(
            restored
                .apply("backed-batch-body", Command::Advance)
                .unwrap(),
            first
        );
        assert_eq!(game, restored);
        assert_eq!(game.state.pending.as_ref().unwrap().received_count, 0);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Food, 1), (Good::Reed, 1)])
        );
        assert_eq!(
            game.action_receipt_facts()
                .unwrap()
                .advance
                .unwrap()
                .escrowed_food(),
            1
        );
        advance_batch_automatic(&mut game);
        advance_batch_automatic(&mut restored);
        assert_eq!(game, restored);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[(Good::Stone, 3), (Good::Food, 1), (Good::Reed, 1)])
        );
        assert_eq!(game.state.pending.as_ref().unwrap().received_count, 1);
        let facts = game.action_receipt_facts().unwrap();
        assert_eq!(facts.advance.unwrap().escrowed_food(), 1);
        assert!(!facts.advance.unwrap().fee_due());
        assert_eq!(facts.goods.received.get(&Good::Stone), Some(&4));
        assert_eq!(facts.goods.received.get(&Good::Reed), None);
        assert_eq!(facts.goods.received.get(&Good::Food), None);
        let key = advance_batch_key(&game, CardId::WoodCutter, 0);
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        advance_batch_automatic(&mut game);
        assert!(
            game.action_receipt_facts()
                .unwrap()
                .advance
                .unwrap()
                .fee_due()
        );
        restored = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let command = Command::ChooseEffectOption {
            player: 0,
            key: advance_batch_key(&game, CardId::ClassicStoneCarrier, 1),
            option: EffectOption::SettleActionAdvance { pay_fee: true },
        };
        let first = game.apply("batch-advance-fee", command.clone()).unwrap();
        let accepted = game.clone();
        assert_eq!(
            game.apply("batch-advance-fee", command.clone()).unwrap(),
            first
        );
        assert_eq!(game, accepted);
        assert_eq!(
            restored
                .apply("batch-advance-fee", command.clone())
                .unwrap(),
            first
        );
        advance_batch_automatic(&mut game);
        advance_batch_automatic(&mut restored);
        assert_eq!(game, restored);
        assert_eq!(
            game.state
                .lifecycle_trace
                .iter()
                .filter(|event| {
                    event.boundary.is_none() && matches!(&event.subject, Some(LifecycleSubject::AbilityPayment { source, .. })
                if source.card() == CardId::ClassicStoneCarrier)
                        && matches!(&event.result, Some(LifecycleResult::Payment { goods: paid })
                    if *paid == goods(&[(Good::Food, 1)]))
                })
                .count(),
            1
        );
        let settled = game.clone();
        assert!(game.apply("batch-second-fee", command).is_err());
        assert_eq!(game, settled);
        advance_batch_finish(&mut game);
        advance_batch_finish(&mut restored);
        assert_eq!(game, restored);
        assert_eq!(
            game.state.players[0].inventory,
            goods(&[
                (Good::Stone, 3),
                (Good::Wood, 1),
                (Good::Reed, 1),
                (Good::Food, 1)
            ])
        );
    }

    #[test]
    fn action_advance_staged_prefix_can_extend_to_a_backed_final_batch() {
        let game = advance_batch_fixture(
            &[
                CardId::ClassicStoneCarrier,
                CardId::DockWorker,
                CardId::Fireplace2,
            ],
            goods(&[(Good::Stone, 1), (Good::Vegetable, 1)]),
        );
        let before = game.clone();
        let first = selection(CardId::DockWorker, 9, 1);
        let prefix = game
            .conversion_draft(
                0,
                ConversionDraftMode::Convert,
                std::slice::from_ref(&first),
            )
            .unwrap();
        assert!(!prefix.can_finish, "last Stone without Food cannot settle");
        assert!(
            prefix
                .choices
                .contains(&selection(CardId::Fireplace2, 0, 1))
        );
        let selections = vec![first, selection(CardId::Fireplace2, 0, 1)];
        assert!(
            game.conversion_draft(0, ConversionDraftMode::Convert, &selections)
                .unwrap()
                .can_finish
        );
        game.validate_conversion_batch_command(&Command::ConvertCardBatch {
            player: 0,
            selections,
        })
        .unwrap();
        assert_eq!(game, before, "composition and final validation are pure");
    }
    #[test]
    fn optional_continuation_staged_only_at_required_settlement_is_preserved() {
        let mut game = advance_batch_fixture(
            &[CardId::ClassicStoneCarrier, CardId::DockWorker],
            goods(&[(Good::Stone, 1)]),
        );
        // A settled ordinary material receipt made the fee due; the remaining
        // stock has only the two Stone needed by a partial Dock selection.
        let pending = game.state.pending.as_mut().unwrap();
        pending.stage = crate::Stage::ActionUseEnd;
        pending.action_use.received.insert(Good::Wood, 1);
        pending.receipt_advance.as_mut().unwrap().status = crate::ActionAdvanceStatus::FeeDue {
            backing: crate::AdvanceBacking::HeldStone,
        };
        let before = game.clone();
        assert!(
            game.action_receipt_facts()
                .unwrap()
                .advance
                .unwrap()
                .fee_due()
        );
        assert!(game.legal_actions().contains(&Command::Advance));
        assert!(!game.legal_actions().iter().any(|command| matches!(
            command,
            Command::ConvertRaw { .. }
                | Command::ConvertCard { .. }
                | Command::ConvertCardBatch { .. }
        )));
        let draft = game
            .conversion_draft(0, ConversionDraftMode::Convert, &[])
            .unwrap();
        assert!(!draft.choices.is_empty());
        assert!(!draft.can_finish);
        assert_eq!(game.optional_continuation_player(), Some(0));
        assert!(!game.automatic_advance_available());
        assert_eq!(
            game.record_decision(&Command::Advance).unwrap(),
            Some(crate::RecordDecision::Continue { player: 0 })
        );
        assert_eq!(game, before);
    }

    #[test]
    fn optional_continuation_staged_detection_matches_public_empty_drafts() {
        for cards in [
            vec![],
            vec![CardId::DockWorker],
            vec![CardId::Fireplace2],
            vec![CardId::ClayOven],
            vec![CardId::GypsyCrock, CardId::CookingHearth4],
        ] {
            for amount in 0..=3 {
                let mut game = fixture(&cards);
                game.state.players[0].inventory = goods(&[
                    (Good::Wood, amount),
                    (Good::Clay, amount),
                    (Good::Stone, amount),
                    (Good::Food, amount),
                    (Good::Grain, amount),
                    (Good::Sheep, amount),
                ]);
                let before = game.clone();
                for player in 0..=PLAYER_COUNT {
                    assert_eq!(
                        game.has_conversion_draft_opportunity(player),
                        !game.conversion_draft_observations(player).is_empty()
                    );
                }
                assert_eq!(game, before);
            }
        }
    }
}
