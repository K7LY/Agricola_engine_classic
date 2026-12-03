//! Stored crops are successful source operations, separate from cultivation and personal stock.
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredCropObservation {
    pub owner: usize,
    pub card: CardId,
    pub activation_event_id: u64,
    pub crops: Inventory,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StoredCropConversionMethod {
    Raw,
    Equipment {
        equipment_source: crate::mooch::ConversionSource,
        recipe_index: usize,
        target: cards::Target,
        opportunity_id: Option<u64>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredCropConversionQuote {
    pub method: StoredCropConversionMethod,
    pub input: Inventory,
    pub output: Inventory,
}

pub(crate) fn stored_crop_bonus(card: CardId, crops: &Inventory) -> i32 {
    cards::card(card).map_or(0, |definition| {
        definition
            .modifiers
            .iter()
            .filter_map(|rule| {
                if let cards::Modifier::StoredCropEndBonus { crop, points } = rule {
                    (crops.get(&crop.good()).copied().unwrap_or(0) > 0).then_some(*points as i32)
                } else {
                    None
                }
            })
            .sum()
    })
}

impl Game {
    pub(crate) fn has_remaining_stock_crop_storage(&self, owner: usize) -> bool {
        self.state
            .card_table
            .active_owned(owner)
            .is_ok_and(|owned| {
                owned.iter().any(|&card| {
                    let Some(activation) = self.state.card_table.activation(card) else {
                        return false;
                    };
                    let Ok(definition) = cards::card(card) else {
                        return false;
                    };
                    definition.abilities.iter().any(|ability| {
                        let cards::AbilityEffect::StoreStockCrop { maximum, .. } = ability.effect
                        else {
                            return false;
                        };
                        // Another ongoing card effect can first supply the crop. Explicitly
                        // finishing the current window also closes an unfunded opportunity.
                        ability.trigger.target == cards::Target::Game
                            && ability.trigger.boundary == Boundary::During
                            && self.source_uses(AbilityUseKey::Physical {
                                activation_event_id: activation.event_id,
                            }) < maximum
                            && !self.source_used_in_round(AbilityUseKey::Physical {
                                activation_event_id: activation.event_id,
                            })
                    })
                })
            })
    }

    pub(crate) fn stored_crop_observations(&self) -> Vec<StoredCropObservation> {
        (0..PLAYER_COUNT)
            .flat_map(|owner| {
                [CardId::PumpkinOil, CardId::GiantPumpkin]
                    .into_iter()
                    .filter_map(move |card| {
                        let activation = self.state.card_table.activation(card)?;
                        let crops = self.stored_crop_for(owner, card);
                        (!crops.is_empty()).then_some(StoredCropObservation {
                            owner,
                            card,
                            activation_event_id: activation.event_id,
                            crops,
                        })
                    })
            })
            .collect()
    }

    pub(crate) fn stored_crop_goods(&self, owner: usize) -> Inventory {
        let mut goods = self.stored_crop_for(owner, CardId::PumpkinOil);
        add_goods(
            &mut goods,
            &self.stored_crop_for(owner, CardId::GiantPumpkin),
        );
        goods
    }

    pub(crate) fn stored_crop_for(&self, owner: usize, card: CardId) -> Inventory {
        if !self
            .state
            .card_table
            .active_owned(owner)
            .unwrap()
            .contains(&card)
        {
            return Inventory::new();
        }
        let Some(activation) = self.state.card_table.activation(card) else {
            return Inventory::new();
        };
        let used = self.source_uses(AbilityUseKey::Physical {
            activation_event_id: activation.event_id,
        });
        let amount = if card == CardId::PumpkinOil {
            used
        } else if card == CardId::GiantPumpkin {
            let initial = self.state.trace.iter().any(|event| {
                event.actor == owner
                    && event.stage == Stage::CardBody
                    && event
                        .operation
                        .as_ref()
                        .is_some_and(|op| op.event_id == activation.event_id)
                    && event.card.as_ref().is_some_and(|fact| {
                        fact.card == card
                            && fact.result.is_some()
                            && fact.payment.get(&Good::Vegetable) == Some(&1)
                    })
            });
            u32::from(initial).saturating_sub(used)
        } else {
            0
        };
        if amount > 0 {
            goods(&[(Good::Vegetable, amount)])
        } else {
            Inventory::new()
        }
    }

    pub(crate) fn stored_crop_conversion_quotes(
        &self,
        owner: usize,
        storage: CardId,
    ) -> Vec<StoredCropConversionQuote> {
        let raw = self
            .quote_stored_crop_conversion(owner, storage, &StoredCropConversionMethod::Raw)
            .ok();
        raw.into_iter()
            .chain(
                self.conversion_cards(owner)
                    .unwrap()
                    .iter()
                    .flat_map(|&equipment| {
                        (0..cards::card(equipment).unwrap().conversions.len()).filter_map(
                            move |recipe_index| {
                                self.quote_stored_crop_equipment_conversion(
                                    owner,
                                    storage,
                                    equipment,
                                    recipe_index,
                                )
                                .ok()
                            },
                        )
                    }),
            )
            .collect()
    }

    pub(crate) fn has_remaining_stored_crop_withdrawal(&self, owner: usize) -> bool {
        self.state
            .card_table
            .active_owned(owner)
            .is_ok_and(|owned| {
                owned.iter().any(|&card| {
                    cards::card(card).is_ok_and(|definition| {
                        definition.abilities.iter().any(|ability| {
                            matches!(ability.effect, cards::AbilityEffect::WithdrawStoredCrop)
                        }) && !self.stored_crop_for(owner, card).is_empty()
                    })
                })
            })
    }

    fn quote_stored_crop_conversion(
        &self,
        owner: usize,
        storage: CardId,
        method: &StoredCropConversionMethod,
    ) -> Result<StoredCropConversionQuote, RuleError> {
        let quote = match method {
            StoredCropConversionMethod::Raw => {
                if storage != CardId::GiantPumpkin
                    || self.stored_crop_for(owner, storage) != goods(&[(Good::Vegetable, 1)])
                {
                    return Err(RuleError::InsufficientGoods);
                }
                if self.state.players[owner]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0)
                    == u32::MAX
                {
                    return Err(RuleError::InvalidDecision(
                        "stored crop conversion output overflow".into(),
                    ));
                }
                StoredCropConversionQuote {
                    method: StoredCropConversionMethod::Raw,
                    input: goods(&[(Good::Vegetable, 1)]),
                    output: goods(&[(Good::Food, 1)]),
                }
            }
            StoredCropConversionMethod::Equipment {
                equipment_source,
                recipe_index,
                ..
            } => self.quote_stored_crop_equipment_conversion(
                owner,
                storage,
                equipment_source.card(),
                *recipe_index,
            )?,
        };
        if quote.method != *method {
            return Err(RuleError::InvalidDecision(
                "stored crop conversion equipment changed".into(),
            ));
        }
        Ok(quote)
    }

    fn quote_stored_crop_equipment_conversion(
        &self,
        owner: usize,
        storage: CardId,
        equipment: CardId,
        recipe_index: usize,
    ) -> Result<StoredCropConversionQuote, RuleError> {
        if storage != CardId::GiantPumpkin
            || self.stored_crop_for(owner, storage) != goods(&[(Good::Vegetable, 1)])
        {
            return Err(RuleError::InsufficientGoods);
        }
        let (target, opportunity_id) =
            self.card_conversion_period(owner, equipment, recipe_index)?;
        let (owner_cards, cards_in_play) = self.conversion_owned_cards(owner)?;
        let definition =
            cards::card(equipment).map_err(|e| RuleError::InvalidDecision(e.to_string()))?;
        let recipe = &definition.conversions[recipe_index];
        let mut available = self.conversion_input_stock(owner);
        let vegetables = available.entry(Good::Vegetable).or_default();
        *vegetables = vegetables.saturating_add(1);
        let quote = cards::quote_conversion_with_reserved_inputs(
            equipment,
            recipe_index,
            1,
            &cards::ConversionContext {
                inventory: &self.state.players[owner].inventory,
                forbid_animal_to_food: self.vegetarian_animal_food_forbidden(owner),
                vegetable_food_reduction: self.vegetable_food_reduction(owner),
                owner_cards: &owner_cards,
                cards_in_play: &cards_in_play,
                target,
                boundary: Boundary::During,
                breeding: self.resolving_breeding(),
                birth_settlement: self.resolving_birth_settlement(),
                used_input: self.conversion_used_input(
                    self.conversion_source(owner, equipment, recipe_index)?,
                    recipe_index,
                    recipe.limit,
                    opportunity_id,
                ),
            },
            &available,
            false,
        )
        .map_err(|e| RuleError::InvalidDecision(e.to_string()))?;
        if quote.input.get(&Good::Vegetable).copied().unwrap_or(0) == 0
            || quote.output.len() != 1
            || quote.output.get(&Good::Food).copied().unwrap_or(0) == 0
        {
            return Err(RuleError::InvalidDecision(
                "stored crop must immediately become food using owned equipment".into(),
            ));
        }
        let mut personal_input = quote.input.clone();
        crate::farm_actions::pay_inventory(&mut personal_input, &goods(&[(Good::Vegetable, 1)]))?;
        if self.state.players[owner]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            .checked_sub(personal_input.get(&Good::Food).copied().unwrap_or(0))
            .and_then(|food| food.checked_add(quote.output[&Good::Food]))
            .is_none()
        {
            return Err(RuleError::InvalidDecision(
                "stored crop conversion output overflow".into(),
            ));
        }
        Ok(StoredCropConversionQuote {
            method: StoredCropConversionMethod::Equipment {
                equipment_source: self.conversion_source(owner, equipment, recipe_index)?,
                recipe_index,
                target,
                opportunity_id,
            },
            input: quote.input,
            output: quote.output,
        })
    }

    pub(crate) fn commit_stored_crop_conversion(
        &mut self,
        owner: usize,
        source: &AbilityReceiptSource,
        quote: &StoredCropConversionQuote,
    ) -> Result<(), RuleError> {
        if source.source.user() != owner
            || !self.state.card_table.rule_source_live(source.source)
            || source.card() != CardId::GiantPumpkin
            || self.quote_stored_crop_conversion(owner, source.card(), &quote.method)? != *quote
        {
            return Err(RuleError::InvalidDecision(
                "stored crop or conversion equipment changed".into(),
            ));
        }
        let mut personal_input = quote.input.clone();
        crate::farm_actions::pay_inventory(&mut personal_input, &goods(&[(Good::Vegetable, 1)]))?;
        crate::farm_actions::pay_inventory(
            &mut self.state.players[owner].inventory,
            &personal_input,
        )?;
        if let StoredCropConversionMethod::Equipment {
            equipment_source,
            recipe_index,
            opportunity_id,
            ..
        } = &quote.method
        {
            let limit =
                cards::card(equipment_source.card()).unwrap().conversions[*recipe_index].limit;
            self.record_conversion_usage(
                *equipment_source,
                *recipe_index,
                limit,
                *opportunity_id,
                1,
            )?;
        }
        self.record_source_use(source.use_key(), None)?;
        add_goods(&mut self.state.players[owner].inventory, &quote.output);
        Ok(())
    }

    /// A claim reserves the window; only actual payment creates stored crops.
    pub(crate) fn validate_crop_storage_payment(
        &self,
        owner: usize,
        source: &AbilityReceiptSource,
        payment: &Inventory,
    ) -> Result<bool, RuleError> {
        let BoundaryKey::Ability { ability_index, .. } = source.key else {
            return Ok(false);
        };
        let definition =
            cards::card(source.card()).map_err(|e| RuleError::InvalidDecision(e.to_string()))?;
        let Some(cards::Ability {
            effect:
                cards::AbilityEffect::StoreStockCrop {
                    crop,
                    maximum,
                    food,
                },
            ..
        }) = definition.abilities.get(usize::from(ability_index))
        else {
            return Ok(false);
        };
        if !self
            .state
            .card_table
            .active_owned(owner)
            .unwrap()
            .contains(&source.card())
            || self
                .state
                .card_table
                .activation(source.card())
                .is_none_or(|a| a.event_id != source.activation_event_id())
            || self.source_uses(AbilityUseKey::Physical {
                activation_event_id: source.activation_event_id(),
            }) >= *maximum
            || self.source_used_in_round(AbilityUseKey::Physical {
                activation_event_id: source.activation_event_id(),
            })
            || payment != &BTreeMap::from([(crop.good(), 1)])
            || self.state.players[owner]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                .checked_add(*food)
                .is_none()
        {
            return Err(RuleError::InvalidDecision(
                "crop storage source or payment changed".into(),
            ));
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn apply(game: &mut Game, command: Command) {
        game.apply(
            &format!("oil-window-{}", game.ledger.len()),
            command.clone(),
        )
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
    }

    fn settle(game: &mut Game, stop: impl Fn(&Game) -> bool) {
        for _ in 0..300 {
            if stop(game) {
                return;
            }
            let command = if let Some(window) = game.timing_observation() {
                Command::FinishTiming {
                    player: window.player,
                }
            } else {
                game.recommend().unwrap_or(Command::Advance)
            };
            apply(game, command);
        }
        panic!("crop storage continuation did not settle");
    }

    #[test]
    fn z_pumpkin_oil_reusing_a_grocer_window_gets_an_independent_undo() {
        let mut game = Game::new(317, 0).unwrap();
        game.state.card_table = CardTable::new(std::array::from_fn(|owner| {
            if owner == 0 {
                vec![CardId::PumpkinOil, CardId::Grocer]
            } else {
                vec![]
            }
        }))
        .unwrap();
        let cell = farm::CellId::new(4, 2).unwrap();
        let (farm, _) = game.state.players[0]
            .farm
            .plan(farm::FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell],
            })
            .unwrap();
        game.state.players[0].farm = farm
            .plan(farm::FarmPlan::Sow {
                plantings: vec![farm::Planting {
                    site: cell.into(),
                    crop: farm::Crop::Vegetable,
                }],
            })
            .unwrap()
            .0;
        game.state.players[0].inventory = goods(&[(Good::Food, 10), (Good::Vegetable, 1)]);
        for card in [CardId::PumpkinOil, CardId::Grocer] {
            let quote = game
                .state
                .card_table
                .prepare_play_with_conditions(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
                    game.card_play_conditions(0, (card == CardId::Grocer).then_some(0)),
                    1,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            let facts = game.card_farm_facts(0);
            game.state
                .card_table
                .commit_play_with_farm(quote, event, facts, cards::CardPlayTiming::Ordinary)
                .unwrap();
        }
        settle(&mut game, |game| {
            game.state.phase == Phase::Work && game.state.lifecycle.is_empty()
        });
        let grocer = game
            .state
            .card_table
            .activation(CardId::Grocer)
            .unwrap()
            .event_id;
        let oil = game
            .state
            .card_table
            .activation(CardId::PumpkinOil)
            .unwrap()
            .event_id;
        let key = game
            .during_ability_sources()
            .into_iter()
            .find(|(_, card, _)| *card == CardId::Grocer)
            .unwrap()
            .2;
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        settle(&mut game, |game| {
            game.source_uses(AbilityUseKey::Physical {
                activation_event_id: grocer,
            }) == 1
                && game.timing_observation().is_some()
        });
        let key = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::PumpkinOil)
            .expect("storage shares the completed Grocer purchase's existing window")
            .key;
        let before = game.state.clone();
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        settle(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(
            game.source_uses(AbilityUseKey::Physical {
                activation_event_id: grocer
            }),
            1
        );
        assert_eq!(
            game.source_uses(AbilityUseKey::Physical {
                activation_event_id: oil
            }),
            1
        );
        assert_eq!(game.state.players[0].inventory[&Good::Food], 12);
        apply(&mut game, Command::Undo { player: 0 });
        assert!(
            game.state == before,
            "undoing storage preserves the completed Grocer purchase and its open window"
        );
    }

    #[test]
    fn z_giant_pumpkin_requires_actual_on_play_vegetable_without_printed_cost() {
        let giant = CardId::try_from(103323).unwrap();
        let definition = cards::card(giant).unwrap();
        assert_eq!(definition.printed_points, 0);
        assert_eq!(
            definition.cost,
            cards::CardCost::Resources {
                goods: Inventory::new()
            }
        );
        assert_eq!(
            definition.additional_play_cost,
            goods(&[(Good::Vegetable, 1)])
        );
        assert!(definition.conversions.is_empty());
        let table = CardTable::new(std::array::from_fn(|owner| {
            if owner == 0 { vec![giant] } else { vec![] }
        }))
        .unwrap();
        assert!(
            table
                .prepare_play(0, giant, &Inventory::new(), CostChoice::Resources, None, 1)
                .is_err()
        );
        assert_eq!(
            table
                .prepare_play(
                    0,
                    giant,
                    &goods(&[(Good::Vegetable, 1)]),
                    CostChoice::Resources,
                    None,
                    1
                )
                .unwrap()
                .quote()
                .pay,
            goods(&[(Good::Vegetable, 1)])
        );
    }

    #[test]
    fn z_pumpkin_oil_definition_prerequisite_and_limits() {
        let definition = cards::card(CardId::PumpkinOil).unwrap();
        assert_eq!(
            definition.cost,
            cards::CardCost::Resources {
                goods: Inventory::new()
            }
        );
        assert_eq!(definition.printed_points, 0);
        assert_eq!(
            definition.prerequisite,
            cards::Prerequisite::VegetableFields { minimum: 1 }
        );
        assert!(definition.conversions.is_empty());
        assert_eq!(definition.abilities[0].limit, cards::Limit::OncePerRound);
        assert_eq!(
            definition.abilities[0].effect,
            cards::AbilityEffect::StoreStockCrop {
                crop: farm::Crop::Vegetable,
                food: 3,
                maximum: 3
            }
        );
        let mut game = Game::new(6, 0).unwrap();
        game.state.card_table = CardTable::new(std::array::from_fn(|owner| {
            if owner == 0 {
                vec![CardId::PumpkinOil, CardId::Beanfield]
            } else {
                vec![]
            }
        }))
        .unwrap();
        game.state.players[0].inventory = BTreeMap::from([(Good::Wood, 1)]);
        let card_fields = cards::FarmFacts {
            card_vegetable_fields: 1,
            ..Default::default()
        };
        let conditions = crate::card_table::CardPlayConditions {
            farm: card_fields,
            ..game.card_play_conditions(0, None)
        };
        assert!(
            game.state
                .card_table
                .prepare_play_with_conditions(
                    0,
                    CardId::PumpkinOil,
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
                    conditions,
                    1
                )
                .is_ok()
        );
        assert!(
            game.state
                .card_table
                .prepare_play_with_conditions(
                    0,
                    CardId::PumpkinOil,
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
                    game.card_play_conditions(0, None),
                    1
                )
                .is_err()
        );
    }
}
