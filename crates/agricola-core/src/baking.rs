//! One bread-baking opportunity owns every selected baking conversion and its
//! per-equipment limits. Offering an optional opportunity does not begin it.
use super::*;
use crate::cards::{ConversionContext, Target};
use crate::rounds::LifecycleEffect;
use std::collections::VecDeque;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BakingSource {
    CropReceipt {
        source: CropStackRef,
        grain: u32,
    },
    ActionSpace {
        space: String,
    },
    Card {
        card: CardId,
    },
    MarkedActionSpace {
        source: crate::occupation_sources::PhysicalRuleSource,
        space: String,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BakingEquipment {
    Card { card: CardId, recipe_index: usize },
    RawGrain,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BakedConversion {
    pub operation: OperationRef,
    pub equipment: BakingEquipment,
    pub grain: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BakingObservation {
    pub player: usize,
    pub source: BakingSource,
    pub cause: OperationRef,
    /// None is an optional offer; no bread-bake event exists until BeginBake.
    pub operation: Option<OperationRef>,
    pub baked_grain: u32,
    pub conversions: Vec<BakedConversion>,
    pub may_decline: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BakingContext {
    pub(crate) current: BakingOpportunity,
    // Recursive parents would make legal repeated offers exceed JSON nesting limits.
    suspended: Vec<BakingOpportunity>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BakingOpportunity {
    pub(crate) player: usize,
    source: BakingSource,
    cause: OperationRef,
    pub(crate) operation: Option<OperationRef>,
    conversions: Vec<BakedConversion>,
}
impl BakingOpportunity {
    fn forced_remaining(&self) -> Option<u32> {
        let BakingSource::CropReceipt { grain, .. } = self.source else {
            return None;
        };
        Some(
            grain.saturating_sub(
                self.conversions
                    .iter()
                    .fold(0u32, |sum, conversion| sum.saturating_add(conversion.grain)),
            ),
        )
    }
    fn baked_grain(&self) -> u32 {
        self.conversions
            .iter()
            .filter(|c| matches!(c.equipment, BakingEquipment::Card { .. }))
            .map(|c| c.grain)
            .sum()
    }
}
pub(crate) fn validate_oven_mode(
    source: crate::mooch::ConversionSource,
    recipe_index: usize,
    opportunity_id: Option<u64>,
    usage: &[crate::card_actions::ConversionUsage],
) -> Result<(), RuleError> {
    use crate::card_actions::ConversionUsageScope;

    if matches!(source.card(), CardId::ClayOven | CardId::StoneOven)
        && usage.iter().any(|usage| {
            usage.source.use_key() == source.use_key()
                && Some(usage.opportunity_id) == opportunity_id
                && matches!(usage.scope, ConversionUsageScope::Recipe { recipe_index: used } if used != recipe_index)
        })
    {
        return Err(RuleError::InvalidDecision(
            "one oven must keep its mode for this baking opportunity".into(),
        ));
    }
    Ok(())
}

impl Game {
    pub(crate) fn baking_observation(&self) -> Option<BakingObservation> {
        let LifecycleEffect::AwaitBake { player } = self.state.lifecycle.front()?.effect else {
            return None;
        };
        let context = &self.state.baking.as_ref()?.current;
        Some(BakingObservation {
            player,
            source: context.source.clone(),
            cause: context.cause.clone(),
            operation: context.operation.clone(),
            baked_grain: context.baked_grain(),
            conversions: context.conversions.clone(),
            may_decline: context.operation.is_none()
                && context.source
                    != (BakingSource::Card {
                        card: CardId::KitchenTable,
                    }),
        })
    }
    pub(crate) fn offer_oven_bake(
        &mut self,
        player: usize,
        card: CardId,
        cause: OperationRef,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let opportunity = BakingOpportunity {
            player,
            source: BakingSource::Card { card },
            cause: cause.clone(),
            operation: None,
            conversions: vec![],
        };
        match &mut self.state.baking {
            Some(context) => {
                let parent = std::mem::replace(&mut context.current, opportunity);
                context.suspended.push(parent);
            }
            slot @ None => {
                *slot = Some(BakingContext {
                    current: opportunity,
                    suspended: vec![],
                });
            }
        }
        let mut marker = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &cause,
            None,
            Some(player),
            LifecycleEffect::AwaitBake { player },
        );
        marker.event.action_cause = action_cause;
        self.state.lifecycle.push_front(marker);
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn offer_marked_action_bake(
        &mut self,
        player: usize,
        marker: crate::marked_baking::BakingActionMarker,
        cause: OperationRef,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        if self.state.card_table.baking_marker() != Some(&marker) {
            return Ok(());
        }
        self.offer_oven_bake(player, marker.source.card, cause, action_cause)?;
        let context = self.state.baking.as_mut().expect("new marked baking offer");
        context.current.source = BakingSource::MarkedActionSpace {
            source: marker.source,
            space: marker.space,
        };
        Ok(())
    }
    fn first_bake_quote(
        &self,
        player: usize,
        card: CardId,
        recipe_index: usize,
        units: u32,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if !Self::supported_card(card)
            || !self
                .conversion_cards(player)
                .expect("known player")
                .contains(&card)
        {
            return Err(RuleError::InvalidDecision(
                "baking requires an owned supported improvement".into(),
            ));
        }
        if cards::metadata(card).kind == cards::CardKind::Occupation {
            return Err(RuleError::InvalidDecision(
                "baking requires an improvement".into(),
            ));
        }
        let definition =
            cards::card(card).map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
        if definition
            .conversions
            .get(recipe_index)
            .is_none_or(|r| r.trigger.target != Target::BreadBake)
        {
            return Err(RuleError::InvalidDecision(
                "BeginBake requires a bread-baking recipe".into(),
            ));
        }
        self.conversion_source(player, card, recipe_index)?;
        let (owner_cards, cards_in_play) = self.conversion_owned_cards(player)?;
        let quote = cards::quote_conversion(
            card,
            recipe_index,
            units,
            &ConversionContext {
                inventory: &self.state.players[player].inventory,
                forbid_animal_to_food: self.vegetarian_animal_food_forbidden(player),
                vegetable_food_reduction: self.vegetable_food_reduction(player),
                owner_cards: &owner_cards,
                cards_in_play: &cards_in_play,
                target: Target::BreadBake,
                boundary: Boundary::During,
                breeding: false,
                birth_settlement: false,
                used_input: 0,
            },
        )
        .map_err(|e| RuleError::InvalidDecision(format!("card: {e}")))?;
        self.require_academy_conversion(player, &quote.input, &quote.output, &quote.deferred_output)
    }
    pub(crate) fn begin_bake_candidates(&self, player: usize) -> Vec<Command> {
        self.conversion_cards(player)
            .expect("known player")
            .iter()
            .flat_map(|&card| {
                (0..cards::card(card)
                    .expect("owned card has an executable definition")
                    .conversions
                    .len())
                    .flat_map(move |recipe_index| {
                        (1..=self.card_conversion_unit_bound(player, card, recipe_index))
                            .filter_map(move |units| {
                                self.first_bake_quote(player, card, recipe_index, units)
                                    .ok()
                                    .map(|_| Command::BeginBake {
                                        player,
                                        card,
                                        recipe_index,
                                        units,
                                    })
                            })
                    })
            })
            .collect()
    }
    pub(crate) fn begin_bake(
        &mut self,
        player: usize,
        card: CardId,
        recipe_index: usize,
        units: u32,
    ) -> Result<(), RuleError> {
        self.first_bake_quote(player, card, recipe_index, units)?;
        let (operation, action_cause, mut steps) = self.start_baking_operation(player)?;
        let mut conversions = self.card_conversion_steps(
            player,
            card,
            recipe_index,
            units,
            Target::BreadBake,
            Some(operation.event_id),
            Some(operation.event_id),
        )?;
        for step in &mut conversions {
            step.event.action_cause = action_cause;
        }
        steps.append(&mut conversions);
        self.queue_first_bake(player, &operation, steps);
        Ok(())
    }
    pub(crate) fn begin_bake_batch(
        &mut self,
        player: usize,
        selections: &[CardConversionSelection],
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if !selections.iter().any(|s| {
            cards::card(s.card)
                .ok()
                .and_then(|d| d.conversions.get(s.recipe_index).cloned())
                .is_some_and(|r| r.trigger.target == Target::BreadBake && s.units > 0)
        }) {
            return Err(RuleError::InvalidDecision(
                "BeginBakeBatch requires a positive bread-baking recipe".into(),
            ));
        }
        let (operation, action_cause, mut steps) = self.start_baking_operation(player)?;
        let prepared =
            self.prepare_conversion_batch(player, selections, Some(operation.event_id))?;
        self.quote_conversion_batch(player, &prepared)?;
        let mut conversions =
            self.conversion_batch_steps(player, prepared, Some(operation.event_id))?;
        for step in &mut conversions {
            step.event.action_cause = action_cause;
        }
        steps.append(&mut conversions);
        self.queue_first_bake(player, &operation, steps);
        Ok(())
    }
    pub(crate) fn marked_baking_permission_live(&self) -> bool {
        self.state
            .baking
            .as_ref()
            .is_none_or(|context| match &context.current.source {
                BakingSource::MarkedActionSpace { source, space } => self
                    .state
                    .card_table
                    .baking_marker()
                    .is_some_and(|marker| marker.source == *source && marker.space == *space),
                _ => true,
            })
    }
    pub(crate) fn start_baking_operation(
        &mut self,
        player: usize,
    ) -> Result<
        (
            OperationRef,
            Option<ActionUseCause>,
            VecDeque<LifecycleStep>,
        ),
        RuleError,
    > {
        if !self.marked_baking_permission_live() {
            return Err(RuleError::InvalidDecision(
                "marked baking source expired".into(),
            ));
        }
        let action_cause = self.active_action_conversion_cause(player);
        if let Some(offer) = self.baking_observation() {
            if offer.player != player {
                return Err(RuleError::WrongPlayer {
                    expected: offer.player,
                    actual: player,
                });
            }
            if offer.operation.is_some() {
                return Err(RuleError::InvalidDecision(
                    "baking opportunity already begun; use ConvertCard".into(),
                ));
            }
            self.state.lifecycle.pop_front();
        } else {
            if !self.state.lifecycle.is_empty() || self.state.baking.is_some() {
                return Err(RuleError::ResolutionPending);
            }
            let pending = self
                .state
                .pending
                .as_ref()
                .ok_or(RuleError::NoResolutionPending)?;
            if pending.player != player {
                return Err(RuleError::WrongPlayer {
                    expected: pending.player,
                    actual: player,
                });
            }
            if pending.space != "sow_and_bake"
                || pending.stage != Stage::ActionChoice
                || !pending.progress.may_bake()
            {
                return Err(RuleError::InvalidDecision(
                    "no unused baking branch is available".into(),
                ));
            }
            self.state.baking = Some(BakingContext {
                current: BakingOpportunity {
                    player,
                    source: BakingSource::ActionSpace {
                        space: pending.space.clone(),
                    },
                    cause: OperationRef {
                        event_id: pending.action_event_id,
                        parent_event_id: Some(pending.worker_event_id),
                        target: "action-use".into(),
                    },
                    operation: None,
                    conversions: vec![],
                },
                suspended: vec![],
            });
        }
        let cause = self
            .state
            .baking
            .as_ref()
            .expect("bake context")
            .current
            .cause
            .event_id;
        let operation = self.operation("bread-bake", Some(cause))?;
        self.state
            .baking
            .as_mut()
            .expect("bake context")
            .current
            .operation = Some(operation.clone());
        let mut steps = VecDeque::new();
        for boundary in [Boundary::Before, Boundary::Start, Boundary::During] {
            let mut step = LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &operation,
                Some(boundary),
                Some(player),
                LifecycleEffect::None,
            );
            step.event.action_cause = action_cause;
            steps.push_back(step);
        }
        Ok((operation, action_cause, steps))
    }
    fn queue_first_bake(
        &mut self,
        player: usize,
        operation: &OperationRef,
        mut steps: VecDeque<LifecycleStep>,
    ) {
        let action_cause = steps.front().and_then(|step| step.event.action_cause);
        let mut marker = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            operation,
            Some(Boundary::During),
            Some(player),
            LifecycleEffect::AwaitBake { player },
        );
        marker.event.action_cause = action_cause;
        steps.push_back(marker);
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        self.refresh_lifecycle_state();
    }
    pub(crate) fn kitchen_table_required_bake_pending(&self) -> bool {
        self.baking_observation().is_some_and(|offer| {
            offer.operation.is_none()
                && offer.source
                    == (BakingSource::Card {
                        card: CardId::KitchenTable,
                    })
        })
    }

    pub(crate) fn can_store_kitchen_food(&self, player: usize) -> bool {
        self.stored_good_source(player, CardId::KitchenTable)
            .is_some()
            && self.state.card_table.effect_is_active(CardId::KitchenTable)
            && self.state.players[player]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                > 0
    }

    pub(crate) fn kitchen_storage_choice(player: usize) -> Command {
        Command::ChooseImmediateCardEffect {
            player,
            source_card: CardId::KitchenTable,
            option: ImmediateCardOption::StoreKitchenTableFood,
        }
    }

    pub(crate) fn store_food_instead_of_baking(&mut self, player: usize) -> Result<(), RuleError> {
        if !self.can_store_kitchen_food(player) {
            return Err(RuleError::InvalidDecision(
                "Kitchen Table needs one personal Food".into(),
            ));
        }
        let source = self
            .stored_good_source(player, CardId::KitchenTable)
            .expect("live Kitchen Table");
        let action_cause = self.active_action_conversion_cause(player);
        let parent = if let Some(offer) = self.baking_observation() {
            if offer.player != player
                || !offer.may_decline
                || offer.operation.is_some()
                || matches!(offer.source, BakingSource::CropReceipt { .. })
            {
                return Err(RuleError::InvalidDecision(
                    "no replaceable baking opportunity".into(),
                ));
            }
            self.state.lifecycle.pop_front();
            self.finish_current_bake();
            offer.cause.event_id
        } else {
            if !self.state.lifecycle.is_empty() || self.state.baking.is_some() {
                return Err(RuleError::ResolutionPending);
            }
            let pending = self
                .state
                .pending
                .as_mut()
                .filter(|pending| {
                    pending.player == player
                        && pending.space == "sow_and_bake"
                        && pending.stage == Stage::ActionChoice
                        && pending.progress.may_bake()
                })
                .ok_or_else(|| RuleError::InvalidDecision("no unused baking branch".into()))?;
            pending.progress.complete_bake();
            pending.action_event_id
        };
        let choice = self.operation("bake-substitution", Some(parent))?;
        self.state.lifecycle_trace.push(LifecycleEvent {
            round: self.state.round,
            actor: Some(player),
            operation: choice.clone(),
            action_cause,
            boundary: None,
            subject: None,
            result: Some(LifecycleResult::ImmediateCardChoice {
                source_card: CardId::KitchenTable,
                option: ImmediateCardOption::StoreKitchenTableFood,
            }),
        });
        let payment = self.operation("goods-pay", Some(choice.event_id))?;
        let mut steps = VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &payment,
            Some(player),
            LifecycleEffect::ChangeStoredGood {
                source,
                good: Good::Food,
                amount: 1,
                change: crate::stored_goods::StoredGoodChange::BakingSubstitution {
                    choice: choice.event_id,
                },
            },
        );
        for step in &mut steps {
            step.event.action_cause = action_cause;
            step.event.subject = Some(LifecycleSubject::StoredGoodPayment {
                source,
                good: Good::Food,
                amount: 1,
                from: GoodsSource::PlayerStock { player },
                to: GoodsSource::CardStock {
                    card: source.card,
                    activation_event_id: source.event_id,
                },
            });
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        self.refresh_lifecycle_state();
        Ok(())
    }

    pub(crate) fn baking_choices(&self, player: usize) -> Vec<Command> {
        let offer = self.baking_observation().expect("baking choice");
        let mut actions = if offer.operation.is_none() {
            self.begin_bake_candidates(player)
        } else {
            vec![]
        };
        if self.kitchen_table_required_bake_pending() {
            if actions.is_empty() {
                actions.push(Command::FinishBake { player });
            }
            return actions;
        }
        if offer.may_decline && self.can_store_kitchen_food(player) {
            actions.push(Self::kitchen_storage_choice(player));
        }
        actions.extend(self.card_conversion_candidates(player));
        actions.extend(self.raw_conversion_candidates(player));
        if let Some(remaining) = self.forced_baking_remaining(player) {
            if remaining > 0 && self.forced_grain_fallback_quote(player, 1).is_ok() {
                actions.extend(
                    (1..=remaining)
                        .filter(|&amount| self.forced_grain_fallback_quote(player, amount).is_ok())
                        .map(|amount| Command::ConvertForcedGrain { player, amount }),
                );
            }
            if remaining == 0 {
                actions.push(Command::FinishBake { player });
            }
        } else {
            actions.push(Command::FinishBake { player });
        }
        actions
    }
    pub(crate) fn finish_bake(&mut self, player: usize) -> Result<(), RuleError> {
        let offer = self
            .baking_observation()
            .ok_or(RuleError::DecisionRequired)?;
        if offer.player != player {
            return Err(RuleError::WrongPlayer {
                expected: offer.player,
                actual: player,
            });
        }
        if self.kitchen_table_required_bake_pending()
            && !self.begin_bake_candidates(player).is_empty()
        {
            return Err(RuleError::InvalidDecision(
                "redeeming Kitchen Table requires a bake".into(),
            ));
        }
        if self
            .forced_baking_remaining(player)
            .is_some_and(|remaining| remaining > 0)
        {
            return Err(RuleError::InvalidDecision(
                "Baking Field grain must all be baked before finishing".into(),
            ));
        }
        let action_cause = self.active_action_conversion_cause(player);
        self.state.lifecycle.pop_front();
        if let Some(operation) = offer.operation {
            if offer.baked_grain == 0 && !matches!(offer.source, BakingSource::CropReceipt { .. }) {
                return Err(RuleError::InvalidDecision(
                    "baking must include a positive bread conversion".into(),
                ));
            }
            let mut steps = VecDeque::new();
            for boundary in [Boundary::End, Boundary::After] {
                let mut step = LifecycleStep::new(
                    self.state.phase,
                    self.state.round,
                    &operation,
                    Some(boundary),
                    Some(player),
                    if boundary == Boundary::After {
                        LifecycleEffect::CompleteBake { player }
                    } else {
                        LifecycleEffect::None
                    },
                );
                step.event.action_cause = action_cause;
                step.event.result = Some(LifecycleResult::Baking {
                    source: offer.source.clone(),
                    grain: offer.baked_grain,
                    conversions: offer.conversions.clone(),
                });
                steps.push_back(step);
            }
            steps.append(&mut self.state.lifecycle);
            self.state.lifecycle = steps;
        } else {
            self.finish_current_bake();
        }
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn complete_bake(&mut self, player: usize) {
        let context = self.finish_current_bake();
        if matches!(context.source, BakingSource::ActionSpace { .. }) {
            let pending = self.state.pending.as_mut().expect("baking parent action");
            debug_assert_eq!(pending.player, player);
            pending.progress.complete_bake();
        }
    }
    fn finish_current_bake(&mut self) -> BakingOpportunity {
        let context = self.state.baking.take().expect("active baking context");
        let BakingContext {
            current,
            mut suspended,
        } = context;
        self.state.baking = suspended.pop().map(|parent| BakingContext {
            current: parent,
            suspended,
        });
        current
    }
    pub(crate) fn record_baking_conversion(
        &mut self,
        operation: OperationRef,
        card: CardId,
        recipe_index: usize,
        grain: u32,
    ) {
        self.state
            .baking
            .as_mut()
            .expect("open baking conversion")
            .current
            .conversions
            .push(BakedConversion {
                operation,
                equipment: BakingEquipment::Card { card, recipe_index },
                grain,
            });
    }
}

impl Game {
    pub(crate) fn forced_baking_remaining(&self, player: usize) -> Option<u32> {
        let context = &self.state.baking.as_ref()?.current;
        (context.player == player)
            .then(|| context.forced_remaining())
            .flatten()
    }
    pub(crate) fn reserved_forced_baking_grain(&self, player: usize) -> u32 {
        self.state.baking.as_ref().map_or(0, |context| {
            std::iter::once(&context.current)
                .chain(&context.suspended)
                .filter(|opportunity| opportunity.player == player)
                .filter_map(BakingOpportunity::forced_remaining)
                .fold(0u32, u32::saturating_add)
        })
    }
    fn validate_forced_baking_receipt(
        &self,
        player: usize,
        source: CropStackRef,
        grain: u32,
        receipt: &OperationRef,
    ) -> Result<(), RuleError> {
        if grain == 0
            || !matches!(
                source,
                CropStackRef::Card {
                    card: CardId::BakingField,
                    ..
                }
            )
            || receipt.target != "goods-receive"
            || !self.state.lifecycle_trace.iter().any(|event| {
                event.operation == *receipt
                    && event.boundary.is_none()
                    && event.actor == Some(player)
                    && match &event.result {
                        Some(LifecycleResult::FieldReceipt {
                            from:
                                GoodsSource::CropField {
                                    player: owner,
                                    source: stack,
                                },
                            goods,
                            ..
                        }) => {
                            *owner == player
                                && *stack == source
                                && goods == &crate::goods(&[(Good::Grain, grain)])
                        }
                        Some(LifecycleResult::CropWithdrawalReceipt {
                            player: owner,
                            withdrawals,
                            goods,
                            ..
                        }) => {
                            *owner == player
                                && withdrawals.iter().any(|withdrawal| {
                                    withdrawal.source == source && withdrawal.amount == grain
                                })
                                && goods.get(&Good::Grain).copied().unwrap_or(0) >= grain
                        }
                        _ => false,
                    }
            })
        {
            return Err(RuleError::InvalidDecision(
                "forced baking has no matching actual Baking Field receipt".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn queue_forced_baking_receipt(
        &mut self,
        player: usize,
        source: CropStackRef,
        goods: &Inventory,
        receipt: OperationRef,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        if !matches!(
            source,
            CropStackRef::Card {
                card: CardId::BakingField,
                ..
            }
        ) {
            return Ok(());
        }
        let grain = goods
            .get(&Good::Grain)
            .copied()
            .filter(|&amount| amount > 0)
            .ok_or_else(|| {
                RuleError::InvalidDecision("Baking Field receipt has no grain".into())
            })?;
        let mut marker = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &receipt,
            None,
            Some(player),
            LifecycleEffect::BeginForcedBake {
                player,
                source,
                grain,
                receipt: receipt.clone(),
            },
        );
        marker.event.action_cause = cause;
        self.state.lifecycle.push_front(marker);
        Ok(())
    }
    pub(crate) fn begin_forced_bake(
        &mut self,
        player: usize,
        source: CropStackRef,
        grain: u32,
        receipt: OperationRef,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        self.validate_forced_baking_receipt(player, source, grain, &receipt)?;
        let operation = self.operation("bread-bake", Some(receipt.event_id))?;
        let opportunity = BakingOpportunity {
            player,
            source: BakingSource::CropReceipt { source, grain },
            cause: receipt,
            operation: Some(operation.clone()),
            conversions: vec![],
        };
        match &mut self.state.baking {
            Some(context) => {
                let parent = std::mem::replace(&mut context.current, opportunity);
                context.suspended.push(parent);
            }
            slot @ None => {
                *slot = Some(BakingContext {
                    current: opportunity,
                    suspended: vec![],
                })
            }
        }
        let mut queue = VecDeque::new();
        for boundary in [Boundary::Before, Boundary::Start, Boundary::During] {
            let mut step = LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &operation,
                Some(boundary),
                Some(player),
                LifecycleEffect::None,
            );
            step.event.action_cause = cause;
            queue.push_back(step);
        }
        self.queue_first_bake(player, &operation, queue);
        Ok(())
    }
    pub(crate) fn validate_forced_baking_conversion(
        &self,
        player: usize,
        target: Target,
        opportunity_id: Option<u64>,
        input: &Inventory,
    ) -> Result<(), RuleError> {
        let Some(remaining) = self.forced_baking_remaining(player) else {
            return Ok(());
        };
        let context = &self
            .state
            .baking
            .as_ref()
            .expect("forced baking context")
            .current;
        let BakingSource::CropReceipt { source, grain } = context.source else {
            unreachable!()
        };
        self.validate_forced_baking_receipt(player, source, grain, &context.cause)?;
        if target != Target::BreadBake
            || opportunity_id
                != context
                    .operation
                    .as_ref()
                    .map(|operation| operation.event_id)
            || input.len() != 1
            || input
                .get(&Good::Grain)
                .is_none_or(|&amount| amount == 0 || amount > remaining)
        {
            return Err(RuleError::InvalidDecision(
                "forced baking uses only the remaining received grain".into(),
            ));
        }
        Ok(())
    }
    fn forced_equipment_can_bake(&self, player: usize) -> Result<bool, RuleError> {
        let remaining = self
            .forced_baking_remaining(player)
            .ok_or(RuleError::DecisionRequired)?;
        let (owner_cards, _) = self.conversion_owned_cards(player)?;
        for card in owner_cards {
            let definition =
                cards::card(card).map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
            for (recipe_index, recipe) in definition.conversions.iter().enumerate() {
                let grain = recipe
                    .input_per_unit
                    .get(&Good::Grain)
                    .copied()
                    .unwrap_or(0);
                if recipe.trigger.target == Target::BreadBake
                    && recipe.input_per_unit.len() == 1
                    && grain > 0
                    && grain <= remaining
                    && self
                        .card_conversion_quote(player, card, recipe_index, 1)
                        .is_ok()
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
    pub(crate) fn forced_grain_fallback_quote(
        &self,
        player: usize,
        amount: u32,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let opportunity = self
            .state
            .baking
            .as_ref()
            .and_then(|context| context.current.operation.as_ref())
            .map(|operation| operation.event_id);
        self.validate_forced_baking_conversion(
            player,
            Target::BreadBake,
            opportunity,
            &goods(&[(Good::Grain, amount)]),
        )?;
        if self.forced_baking_remaining(player).is_none()
            || self.forced_equipment_can_bake(player)?
        {
            return Err(RuleError::InvalidDecision(
                "grain fallback requires an unavoidable Baking Field remainder".into(),
            ));
        }
        let mut available = self.conversion_input_stock(player);
        farm_actions::pay_inventory(&mut available, &goods(&[(Good::Grain, amount)]))?;
        self.quote_pieceworker_conversion(player, &goods(&[(Good::Grain, amount)]))?;
        self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            .checked_add(amount)
            .ok_or_else(|| RuleError::InvalidDecision("fallback food overflow".into()))?;
        Ok(())
    }
    pub(crate) fn choose_forced_grain_fallback(
        &mut self,
        player: usize,
        amount: u32,
    ) -> Result<(), RuleError> {
        let observation = self
            .baking_observation()
            .filter(|observation| observation.player == player)
            .ok_or(RuleError::DecisionRequired)?;
        self.forced_grain_fallback_quote(player, amount)?;
        let opportunity_id = observation
            .operation
            .expect("forced baking already begun")
            .event_id;
        let operation = self.operation("goods-convert", Some(opportunity_id))?;
        let cause = self.active_action_conversion_cause(player);
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::ConvertForcedGrain {
                player,
                amount,
                opportunity_id,
            },
        );
        for step in &mut queue {
            step.event.action_cause = cause;
            step.event.result = Some(LifecycleResult::Conversion {
                input: goods(&[(Good::Grain, amount)]),
                output: goods(&[(Good::Food, amount)]),
                transfer_target: GoodsSource::GeneralStock,
            });
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn commit_forced_grain_fallback(
        &mut self,
        player: usize,
        amount: u32,
        opportunity_id: u64,
        operation: OperationRef,
    ) -> Result<LifecycleResult, RuleError> {
        if self
            .state
            .baking
            .as_ref()
            .and_then(|context| context.current.operation.as_ref())
            .is_none_or(|actual| actual.event_id != opportunity_id)
        {
            return Err(RuleError::InvalidDecision(
                "forced baking opportunity changed".into(),
            ));
        }
        self.forced_grain_fallback_quote(player, amount)?;
        let input = goods(&[(Good::Grain, amount)]);
        let output = goods(&[(Good::Food, amount)]);
        self.record_pieceworker_conversion(player, &input, &output)?;
        farm_actions::pay_inventory(&mut self.state.players[player].inventory, &input)?;
        add_goods(&mut self.state.players[player].inventory, &output);
        self.state
            .baking
            .as_mut()
            .expect("forced baking")
            .current
            .conversions
            .push(BakedConversion {
                operation,
                equipment: BakingEquipment::RawGrain,
                grain: amount,
            });
        Ok(LifecycleResult::Conversion {
            input,
            output,
            transfer_target: GoodsSource::GeneralStock,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::farm::{CellId, Crop, FarmPlan, Planting};
    fn apply(game: &mut Game, command: Command) {
        if let Command::Place { space, .. } = &command
            && matches!(space.as_str(), "sow_and_bake" | "major_or_minor")
        {
            crate::schedule_round_space_for_test(game, space);
        }
        let id = format!("baking-{}", game.ledger.len());
        game.apply(&id, command).unwrap();
    }
    fn advance_to_choice(game: &mut Game) {
        for _ in 0..80 {
            if game.state.lifecycle.is_empty() {
                if game
                    .state
                    .pending
                    .as_ref()
                    .is_none_or(|p| p.stage == Stage::ActionChoice)
                {
                    return;
                }
            } else if game
                .lifecycle_observation()
                .is_some_and(|o| o.requires_choice)
            {
                return;
            }
            apply(game, Command::Advance);
        }
        panic!("baking did not reach a finite choice");
    }
    fn fixture(owned: &[CardId], grain: u32) -> Game {
        let seed = (0..100)
            .find(|&seed| shuffled_round_order(seed)[0] == "sow_and_bake")
            .unwrap();
        let mut game = Game::new(seed, 0).unwrap();
        let mut hands = std::array::from_fn(|_| vec![]);
        hands[0] = owned
            .iter()
            .copied()
            .filter(|&card| cards::metadata(card).kind != cards::CardKind::MajorImprovement)
            .collect();
        game.state.card_table = crate::card_table::CardTable::new(hands).unwrap();
        if !game.state.spaces.iter().any(|s| s.id == "major_or_minor") {
            game.state.spaces.push(round_space("major_or_minor"));
        }
        game.state.round = ["sow_and_bake", "major_or_minor"]
            .into_iter()
            .filter_map(|space| game.scheduled_space_round(space))
            .max()
            .unwrap();
        game.state.players[0].inventory = goods(&[
            (Good::Clay, 20),
            (Good::Stone, 20),
            (Good::Grain, grain),
            (Good::Vegetable, 1),
        ]);
        for &card in owned {
            let occupation_food_cost =
                (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
                    occupation_food_cost,
                    1,
                )
                .unwrap();
            let activation_id = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, activation_id)
                .unwrap();
        }
        game
    }
    #[test]
    fn master_baker_foreign_oven_grant_resumes_sibling_receipt_after_child() {
        let mut game = fixture(
            &[CardId::MasterBaker, CardId::BreadSeller, CardId::Fireplace3],
            1,
        );
        game.state.current_player = Some(1);
        game.state.players[1].inventory =
            goods(&[(Good::Stone, 4), (Good::Clay, 4), (Good::Grain, 2)]);
        let prepared = game
            .state
            .card_table
            .prepare_play(
                1,
                CardId::StoneOven,
                &game.state.players[1].inventory,
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
        apply(
            &mut game,
            Command::Place {
                player: 1,
                worker: 0,
                space: "major_or_minor".into(),
            },
        );
        advance_to_choice(&mut game);
        apply(
            &mut game,
            Command::ChooseCard {
                player: 1,
                card: CardId::ClayOven,
                cost: CostChoice::Resources,
            },
        );
        advance_to_choice(&mut game);
        assert_eq!(
            game.baking_observation().unwrap().source,
            BakingSource::Card {
                card: CardId::ClayOven
            }
        );
        apply(
            &mut game,
            Command::BeginBake {
                player: 1,
                card: CardId::StoneOven,
                recipe_index: 0,
                units: 2,
            },
        );
        advance_to_choice(&mut game);
        let parent = game.baking_observation().unwrap().operation.unwrap();
        let parent_cause = game.state.pending.as_ref().unwrap().action_cause();
        let received_before_child = game.action_receipt_facts().unwrap().goods.received.clone();
        apply(&mut game, Command::FinishBake { player: 1 });
        advance_to_choice(&mut game);
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation, parent);
        assert_eq!(timing.choices.len(), 2);
        let key = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::MasterBaker)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        begin(&mut game, CardId::Fireplace3, 4, 1);
        let child_operation = game.baking_observation().unwrap().operation.unwrap();
        assert_eq!(
            game.state.lifecycle.front().unwrap().event.action_cause,
            parent_cause
        );

        apply(&mut game, Command::FinishBake { player: 0 });
        advance_to_choice(&mut game);
        let child_timing = game.timing_observation().unwrap();
        assert_ne!(child_timing.operation.event_id, parent.event_id);
        assert_eq!(child_timing.choices.len(), 1);
        assert_eq!(child_timing.choices[0].source_card, CardId::BreadSeller);
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: child_timing.choices[0].key,
            },
        );
        advance_to_choice(&mut game);
        assert!(game.state.lifecycle_trace.iter().filter(|event| event.operation == child_operation || matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::BreadSeller && source.trigger_event_id == child_operation.event_id)).all(|event| event.action_cause == parent_cause));
        assert_eq!(
            game.action_receipt_facts().unwrap().goods.received,
            received_before_child,
            "foreign child receipts do not count toward the original worker"
        );
        let resumed = game.timing_observation().unwrap();
        assert_eq!(resumed.operation, parent);
        assert_eq!(resumed.choices.len(), 1);
        assert_eq!(resumed.choices[0].source_card, CardId::BreadSeller);
        let saved = serde_json::to_string(&game).unwrap();
        game = serde_json::from_str(&saved).unwrap();
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: resumed.choices[0].key,
            },
        );
        advance_to_choice(&mut game);
        assert!(game.state.baking.is_none());
        assert!(game.timing_observation().is_none());
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&5));
        assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&8));
        assert_eq!(
            game.state
                .conversion_usage
                .iter()
                .find(|usage| usage.opportunity_id == parent.event_id
                    && usage.card() == CardId::StoneOven)
                .unwrap()
                .used_input,
            2
        );
    }

    #[test]
    fn master_baker_foreign_opportunity_resumes_parent_timing_after_child() {
        let master = CardId::try_from(101149).unwrap();
        let mut game = fixture(&[master, CardId::ClayOven], 1);
        game.state.current_player = Some(1);
        game.state.players[1].inventory =
            goods(&[(Good::Stone, 3), (Good::Clay, 1), (Good::Grain, 2)]);
        let prepared = game
            .state
            .card_table
            .prepare_play(
                1,
                CardId::StoneOven,
                &game.state.players[1].inventory,
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        let activation_id = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation_id)
            .unwrap();
        apply(
            &mut game,
            Command::Place {
                player: 1,
                worker: 0,
                space: "sow_and_bake".into(),
            },
        );
        advance_to_choice(&mut game);
        apply(
            &mut game,
            Command::BeginBake {
                player: 1,
                card: CardId::StoneOven,
                recipe_index: 0,
                units: 1,
            },
        );
        advance_to_choice(&mut game);
        let parent = game.state.baking.clone().unwrap();
        let parent_id = parent.current.operation.as_ref().unwrap().event_id;
        apply(&mut game, Command::FinishBake { player: 1 });
        advance_to_choice(&mut game);
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.event_id, parent_id);
        let key = timing
            .choices
            .iter()
            .find(|c| c.source_card == master)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        let child = game.baking_observation().unwrap();
        assert_eq!(child.player, 0);
        assert_eq!(child.source, BakingSource::Card { card: master });
        assert_eq!(child.cause.event_id, parent_id);
        let saved = serde_json::to_string(&game).unwrap();
        game = serde_json::from_str(&saved).unwrap();
        assert_eq!(game.baking_observation().unwrap(), child);
        let chosen = game.clone();
        let selection_id = format!("baking-{}", game.ledger.len() - 1);
        game.apply(&selection_id, Command::ChooseEffect { player: 0, key })
            .unwrap();
        assert_eq!(game, chosen);
        apply(
            &mut game,
            Command::BeginBake {
                player: 0,
                card: CardId::ClayOven,
                recipe_index: 0,
                units: 1,
            },
        );
        advance_to_choice(&mut game);
        apply(&mut game, Command::FinishBake { player: 0 });
        advance_to_choice(&mut game);
        assert!(game.state.baking.is_none());
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&5));
        assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&4));
        assert!(!game.state.pending.as_ref().unwrap().progress.may_bake());
    }

    #[test]
    fn master_baker_own_completed_bake_adds_food_once_and_undo_reverts_it() {
        let mut game = fixture(
            &[CardId::MasterBaker, CardId::ClayOven, CardId::StoneOven],
            3,
        );
        crate::schedule_round_space_for_test(&mut game, "sow_and_bake");
        let before = game.state.clone();
        start(&mut game, "sow_and_bake");
        begin(&mut game, CardId::ClayOven, 0, 1);
        convert(&mut game, CardId::StoneOven, 0, 2);
        apply(&mut game, Command::FinishBake { player: 0 });
        advance_to_choice(&mut game);
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::MasterBaker);
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: timing.choices[0].key,
            },
        );
        advance_to_choice(&mut game);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 14);
        apply(&mut game, Command::FinishAction { player: 0 });
        advance_to_choice(&mut game);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
        assert!(game.record().commands.is_empty());
    }

    #[test]
    fn master_baker_own_oven_purchase_bake_keeps_the_grant_source_and_food_bonus() {
        let mut game = fixture(&[CardId::MasterBaker, CardId::StoneOven], 1);
        start(&mut game, "major_or_minor");
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::ClayOven,
                cost: CostChoice::Resources,
            },
        );
        advance_to_choice(&mut game);
        assert_eq!(
            game.baking_observation().unwrap().source,
            BakingSource::Card {
                card: CardId::ClayOven
            }
        );
        begin(&mut game, CardId::StoneOven, 0, 1);
        apply(&mut game, Command::FinishBake { player: 0 });
        advance_to_choice(&mut game);
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::MasterBaker);
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: timing.choices[0].key,
            },
        );
        advance_to_choice(&mut game);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 5);
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::ClayOven)
        );
        assert!(game.state.baking.is_none());
    }

    #[test]
    fn master_baker_decline_does_not_begin_bread_or_block_the_parent_action() {
        let mut game = fixture(&[CardId::MasterBaker, CardId::ClayOven], 1);
        let cause = game.operation("bread-bake", None).unwrap();
        let mut event = crate::rounds::LifecycleEvent {
            action_cause: None,
            operation: cause.clone(),
            boundary: Some(Boundary::After),
            round: 1,
            actor: Some(1),
            subject: None,
            result: Some(crate::rounds::LifecycleResult::Baking {
                source: BakingSource::ActionSpace {
                    space: "sow_and_bake".into(),
                },
                grain: 1,
                conversions: vec![],
            }),
        };
        game.enter_timing(crate::rule_actions::TimingContext::from_lifecycle(&event).unwrap())
            .unwrap();
        let timing = game.timing_observation().unwrap();
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: timing.choices[0].key,
            },
        );
        assert!(game.baking_observation().unwrap().may_decline);
        apply(&mut game, Command::FinishBake { player: 0 });
        advance_to_choice(&mut game);
        assert!(game.state.baking.is_none());
        assert!(game.timing_observation().is_none());
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .all(|e| e.operation.target != "bread-bake")
        );
        // An unused sow-and-bake opportunity does not open another response.
        event.result = Some(crate::rounds::LifecycleResult::Baking {
            source: BakingSource::ActionSpace {
                space: "sow_and_bake".into(),
            },
            grain: 0,
            conversions: vec![],
        });
        game.enter_timing(crate::rule_actions::TimingContext::from_lifecycle(&event).unwrap())
            .unwrap();
        assert!(game.timing_observation().is_none());
    }

    fn start(game: &mut Game, space: &str) {
        apply(
            game,
            Command::Place {
                player: 0,
                worker: 0,
                space: space.into(),
            },
        );
        advance_to_choice(game);
    }
    fn begin(game: &mut Game, card: CardId, recipe_index: usize, units: u32) {
        apply(
            game,
            Command::BeginBake {
                player: 0,
                card,
                recipe_index,
                units,
            },
        );
        advance_to_choice(game);
    }
    fn convert(game: &mut Game, card: CardId, recipe_index: usize, units: u32) {
        apply(
            game,
            Command::ConvertCard {
                player: 0,
                card,
                recipe_index,
                units,
            },
        );
        advance_to_choice(game);
    }
    fn sow() -> FarmPlan {
        FarmPlan::Sow {
            plantings: vec![Planting {
                site: (CellId::try_from(2).unwrap()).into(),
                crop: Crop::Grain,
            }],
        }
    }
    #[test]
    fn worker_conversion_lineage_immediate_oven_offer_uses_detached_pending() {
        let mut game = fixture(&[CardId::Fireplace2, CardId::BreadSeller], 2);
        start(&mut game, "major_or_minor");
        let cause = game.state.pending.as_ref().unwrap().action_cause().unwrap();
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::ClayOven,
                cost: CostChoice::Resources,
            },
        );
        advance_to_choice(&mut game);
        assert!(game.baking_observation().unwrap().may_decline);
        assert_eq!(
            game.state.lifecycle.front().unwrap().event.action_cause,
            Some(cause)
        );
        begin(&mut game, CardId::ClayOven, 0, 1);
        assert_eq!(
            game.state.lifecycle.front().unwrap().event.action_cause,
            Some(cause)
        );
        let received = game.action_receipt_facts().unwrap().goods.received.clone();
        apply(&mut game, Command::FinishBake { player: 0 });
        advance_to_choice(&mut game);
        let timing = game.timing_observation().unwrap();
        let choice = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::BreadSeller)
            .unwrap();
        apply(
            &mut game,
            Command::ChooseEffect {
                player: timing.player,
                key: choice.key,
            },
        );
        let mut expected = received;
        add_goods(&mut expected, &goods(&[(Good::Food, 1)]));
        for _ in 0..80 {
            if game.action_receipt_facts().unwrap().goods.received == expected {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        assert_eq!(
            game.action_receipt_facts().unwrap().goods.received,
            expected
        );
        assert!(game.state.lifecycle_trace.iter().filter(|event| event.operation.target == "bread-bake" || matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::BreadSeller)).all(|event| event.action_cause == Some(cause)));
    }

    #[test]
    fn worker_conversion_lineage_baking_window_and_actual_receipt_are_preserved() {
        for independent in [false, true] {
            for batch in [false, true] {
                let mut game = fixture(&[CardId::Fireplace2, CardId::GypsyCrock], 2);
                game.state.players[0].inventory.insert(Good::Vegetable, 2);
                start(&mut game, "sow_and_bake");
                let worker_cause = game.state.pending.as_ref().unwrap().action_cause().unwrap();
                let cause = if independent {
                    let operation = game.operation("card-play", None).unwrap();
                    game.offer_oven_bake(0, CardId::Fireplace2, operation, None)
                        .unwrap();
                    None
                } else {
                    Some(worker_cause)
                };
                if batch {
                    apply(
                        &mut game,
                        Command::BeginBakeBatch {
                            player: 0,
                            selections: vec![CardConversionSelection {
                                card: CardId::Fireplace2,
                                recipe_index: 4,
                                units: 1,
                            }],
                        },
                    );
                    advance_to_choice(&mut game);
                } else {
                    begin(&mut game, CardId::Fireplace2, 4, 1);
                }
                assert_eq!(
                    game.state.lifecycle.front().unwrap().event.action_cause,
                    cause,
                    "the continued bake window must retain the worker cause"
                );
                let received = game.action_receipt_facts().unwrap().goods.received.clone();
                let start_index = game.state.lifecycle_trace.len();
                let command = if batch {
                    Command::ConvertCardBatch {
                        player: 0,
                        selections: vec![CardConversionSelection {
                            card: CardId::Fireplace2,
                            recipe_index: 0,
                            units: 2,
                        }],
                    }
                } else {
                    Command::ConvertCard {
                        player: 0,
                        card: CardId::Fireplace2,
                        recipe_index: 0,
                        units: 2,
                    }
                };
                apply(&mut game, command);
                advance_to_choice(&mut game);
                let timing = game.timing_observation().unwrap();
                let choice = timing
                    .choices
                    .iter()
                    .find(|choice| choice.source_card == CardId::GypsyCrock)
                    .unwrap();
                apply(
                    &mut game,
                    Command::ChooseEffect {
                        player: timing.player,
                        key: choice.key,
                    },
                );
                advance_to_choice(&mut game);
                let mut expected = received;
                if !independent {
                    add_goods(&mut expected, &goods(&[(Good::Food, 1)]));
                }
                assert_eq!(
                    game.action_receipt_facts().unwrap().goods.received,
                    expected
                );
                assert!(game.state.lifecycle_trace[start_index..].iter().filter(|event| event.operation.target == "goods-convert" || matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::GypsyCrock)).all(|event| event.action_cause == cause));
                apply(&mut game, Command::FinishBake { player: 0 });
                advance_to_choice(&mut game);
                assert!(
                    game.state
                        .lifecycle_trace
                        .iter()
                        .filter(|event| event.operation.target == "bread-bake")
                        .all(|event| event.action_cause == cause)
                );
            }
        }
    }

    #[test]
    fn empty_action_zero_bake_and_non_baking_first_recipe_are_atomic_rejections() {
        let mut no_means = fixture(&[], 2);
        let before = no_means.clone();
        assert!(
            no_means
                .apply(
                    "invalid-place",
                    Command::Place {
                        player: 0,
                        worker: 0,
                        space: "sow_and_bake".into()
                    }
                )
                .is_err()
        );
        assert_eq!(no_means, before);
        let mut game = fixture(&[CardId::Fireplace2], 2);
        start(&mut game, "sow_and_bake");
        for command in [
            Command::FinishAction { player: 0 },
            Command::FinishBake { player: 0 },
            Command::BeginBake {
                player: 0,
                card: CardId::Fireplace2,
                recipe_index: 4,
                units: 0,
            },
            Command::BeginBake {
                player: 0,
                card: CardId::Fireplace2,
                recipe_index: 0,
                units: 1,
            },
        ] {
            let before = game.clone();
            assert!(game.apply("bad", command).is_err());
            assert_eq!(game, before);
        }
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .all(|e| e.operation.target != "bread-bake")
        );
    }

    #[test]
    fn begin_bake_candidates_include_every_affordable_batch_size() {
        let mut game = fixture(&[CardId::Fireplace2], 3);
        start(&mut game, "sow_and_bake");
        let units: Vec<_> = game
            .begin_bake_candidates(0)
            .into_iter()
            .filter_map(|command| match command {
                Command::BeginBake {
                    card: CardId::Fireplace2,
                    recipe_index: 4,
                    units,
                    ..
                } => Some(units),
                _ => None,
            })
            .collect();
        assert_eq!(units, vec![1, 2, 3]);
    }

    #[test]
    fn supported_minor_improvement_with_bread_recipe_can_begin_bake() {
        let mut game = fixture(&[CardId::SimpleFireplace], 1);
        let cause = OperationRef {
            event_id: 91,
            parent_event_id: None,
            target: "card-play".into(),
        };
        game.offer_oven_bake(0, CardId::BreadPaddle, cause, None)
            .unwrap();
        game.begin_bake(0, CardId::SimpleFireplace, 4, 1).unwrap();
        assert!(
            game.state
                .baking
                .as_ref()
                .is_some_and(|bake| bake.current.operation.is_some())
        );
    }
    #[test]
    fn fl_speculoos_bakery_buys_one_same_round_guest_after_board_baking() {
        let card = CardId::SpeculoosBakery;
        let mut game = fixture(&[], 3);
        game.state.card_table =
            crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                .unwrap();
        game.state.players[0].inventory.insert(Good::Wood, 2);
        for id in [CardId::ClayOven, card] {
            let play = game
                .state
                .card_table
                .prepare_play(
                    0,
                    id,
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
                    None,
                    1,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(play, event).unwrap();
        }
        game.state.players[0].inventory.remove(&Good::Wood);
        let settle = |game: &mut Game| {
            for _ in 0..80 {
                if game.state.lifecycle.is_empty() && game.state.pending.is_none() {
                    return;
                }
                let command = game.recommend().expect("baking continuation");
                apply(game, command);
            }
            panic!("baking did not settle");
        };

        let mut card_bake = game.clone();
        let cause = card_bake.operation("card-play", None).unwrap();
        card_bake
            .offer_oven_bake(0, CardId::Baker, cause, None)
            .unwrap();
        begin(&mut card_bake, CardId::ClayOven, 0, 1);
        apply(&mut card_bake, Command::FinishBake { player: 0 });
        settle(&mut card_bake);
        assert!(card_bake.state.players[0].guest_workers.is_empty());
        assert_eq!(card_bake.state.players[0].inventory[&Good::Grain], 2);

        start(&mut game, "sow_and_bake");
        begin(&mut game, CardId::ClayOven, 0, 1);
        apply(&mut game, Command::FinishBake { player: 0 });
        advance_to_choice(&mut game);
        let window = game.timing_observation().unwrap();
        let key = window
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        settle(&mut game);
        assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
        assert_eq!(game.state.players[0].guest_workers.len(), 1);
        assert_eq!(
            game.state.players[0].guest_workers[0].round,
            game.state.round
        );
        assert_eq!(game.calculate_outcome().scores[0].cards, 3);

        game.state.current_player = Some(0);
        apply(
            &mut game,
            Command::PlaceGuest {
                player: 0,
                guest: 0,
                space: "forest".into(),
            },
        );
        settle(&mut game);
        assert!(game.space_occupants("forest").is_empty());
        assert!(
            !game
                .person_availability(0, WorkerRef::Guest { index: 0 })
                .unwrap()
                .is_available()
        );
        assert_eq!(game.state.players[0].inventory[&Good::Wood], 3);
    }

    #[test]
    fn fl_rough_baker_feeds_its_own_bake_and_exchanges_each_oven_mode_once() {
        let card = CardId::RoughBaker;
        let mut game = fixture(&[], 3);
        game.state.card_table =
            crate::card_table::CardTable::new([vec![card], vec![], vec![], vec![], vec![]])
                .unwrap();
        for oven in [CardId::ClayOven, CardId::StoneOven] {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    oven,
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
                    None,
                    1,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, event).unwrap();
        }
        assert!(game.first_bake_quote(0, CardId::ClayOven, 1, 1).is_err());
        start(&mut game, "occupation");
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card,
                cost: CostChoice::Resources,
            },
        );
        advance_to_choice(&mut game);
        assert_eq!(
            game.baking_observation().unwrap().source,
            BakingSource::Card { card }
        );
        assert_eq!(game.state.players[0].inventory[&Good::Grain], 4);
        let before = game.clone();
        assert!(
            game.apply(
                "mixed-oven-modes",
                Command::BeginBakeBatch {
                    player: 0,
                    selections: [0, 1]
                        .map(|recipe_index| crate::CardConversionSelection {
                            card: CardId::ClayOven,
                            recipe_index,
                            units: 1,
                        })
                        .to_vec(),
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        begin(&mut game, CardId::ClayOven, 1, 2);
        convert(&mut game, CardId::StoneOven, 1, 1);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 13);
        assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
        for oven in [CardId::ClayOven, CardId::StoneOven] {
            assert!(game.legal_actions().iter().all(
                |command| !matches!(command, Command::ConvertCard { card, .. } if *card == oven)
            ));
        }
    }

    #[test]
    fn shared_opportunity_has_per_oven_limits_and_counts_only_bread_conversions() {
        let mut game = fixture(
            &[CardId::ClayOven, CardId::StoneOven, CardId::Fireplace2],
            6,
        );
        start(&mut game, "sow_and_bake");
        let trace_start = game.state.lifecycle_trace.len();
        begin(&mut game, CardId::ClayOven, 0, 1);
        let opportunity = game.baking_observation().unwrap().operation.unwrap();
        convert(&mut game, CardId::StoneOven, 0, 1);
        convert(&mut game, CardId::StoneOven, 0, 1);
        for card in [CardId::ClayOven, CardId::StoneOven] {
            let before = game.clone();
            assert!(
                game.apply(
                    "over-limit",
                    Command::ConvertCard {
                        player: 0,
                        card,
                        recipe_index: 0,
                        units: 1
                    }
                )
                .is_err()
            );
            assert_eq!(game, before);
        }
        convert(&mut game, CardId::Fireplace2, 4, 1);
        // game.during remains available inside bread-bake.during.
        convert(&mut game, CardId::Fireplace2, 0, 1);
        apply(
            &mut game,
            Command::ConvertRaw {
                player: 0,
                good: Good::Grain,
                amount: 2,
            },
        );
        advance_to_choice(&mut game);
        assert_eq!(game.baking_observation().unwrap().baked_grain, 4);
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), None);
        apply(&mut game, Command::FinishBake { player: 0 });
        advance_to_choice(&mut game);
        let completed = game
            .state
            .lifecycle_trace
            .iter()
            .find(|e| e.operation.target == "bread-bake" && e.boundary == Some(Boundary::After))
            .unwrap();
        let Some(LifecycleResult::Baking {
            grain, conversions, ..
        }) = &completed.result
        else {
            panic!("immutable bake result missing")
        };
        assert_eq!(*grain, 4);
        assert_eq!(conversions.len(), 4);
        assert!(
            conversions
                .iter()
                .all(|c| c.operation.parent_event_id == Some(opportunity.event_id))
        );
        assert_eq!(game.state.conversion_usage.len(), 2);
        assert!(
            game.state
                .conversion_usage
                .iter()
                .all(|u| u.opportunity_id == opportunity.event_id)
        );
        assert!(
            game.state.lifecycle_trace[trace_start..]
                .iter()
                .all(|e| !matches!(e.operation.target.as_str(), "goods-pay" | "goods-receive"))
        );
        assert_eq!(
            game.state
                .lifecycle_trace
                .iter()
                .filter(|e| e.operation.target == "bread-bake")
                .map(|e| e.boundary.unwrap())
                .collect::<Vec<_>>(),
            vec![
                Boundary::Before,
                Boundary::Start,
                Boundary::During,
                Boundary::End,
                Boundary::After
            ]
        );
        assert!(
            game.legal_actions()
                .contains(&Command::FinishAction { player: 0 })
        );
        assert!(
            !game
                .legal_actions()
                .iter()
                .any(|c| matches!(c, Command::BeginBake { .. }))
        );
    }
    #[test]
    fn millstone_receives_once_from_the_completed_bread_bake_result() {
        let mut game = fixture(&[CardId::ClayOven, CardId::StoneOven, CardId::Millstone], 3);
        start(&mut game, "sow_and_bake");
        begin(&mut game, CardId::ClayOven, 0, 1);
        convert(&mut game, CardId::StoneOven, 0, 2);
        apply(&mut game, Command::FinishBake { player: 0 });
        advance_to_choice(&mut game);

        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "bread-bake");
        assert_eq!(timing.boundary, Boundary::After);
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::Millstone);
        assert_eq!(
            timing.choices[0].effect,
            TimingEffect::Receive {
                goods: goods(&[(Good::Food, 2)])
            }
        );

        let saved = serde_json::to_string(&game).unwrap();
        let mut game = serde_json::from_str::<Game>(&saved).unwrap();
        assert_eq!(game.timing_observation().unwrap(), timing);
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: timing.choices[0].key,
            },
        );
        advance_to_choice(&mut game);

        assert_eq!(game.state.players[0].inventory[&Good::Food], 15);
        let receipts: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none())
            .filter_map(|event| match &event.result {
                Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                    if source.card() == CardId::Millstone =>
                {
                    Some((event, goods))
                }
                _ => None,
            })
            .collect();
        assert_eq!(receipts.len(), 1);
        assert_eq!(receipts[0].1, &goods(&[(Good::Food, 2)]));
        assert_eq!(
            receipts[0].0.operation.parent_event_id,
            Some(timing.operation.event_id)
        );
        let completed = game
            .state
            .lifecycle_trace
            .iter()
            .find(|event| {
                event.operation == timing.operation && event.boundary == Some(Boundary::After)
            })
            .unwrap();
        assert!(matches!(
            completed.result,
            Some(LifecycleResult::Baking {
                grain: 3,
                ref conversions,
                ..
            }) if conversions.len() == 2
        ));
    }
    #[test]
    fn cookies_mark_one_room_per_grain_and_share_rooms_with_other_marks() {
        let mut game = fixture(
            &[
                CardId::Woodcutter,
                CardId::Attic,
                CardId::Cookies,
                CardId::StoneOven,
            ],
            2,
        );
        let rooms = [0, 1, 2].map(|cell| CellId::try_from(cell).unwrap());
        let attic = game.state.card_table.rule_source(0, CardId::Attic).unwrap();
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![rooms[2]],
                stables: vec![],
            })
            .unwrap()
            .0
            .mark_room(crate::farm::RoomMarker {
                room: rooms[0],
                source: attic.physical(),
            })
            .unwrap();
        let points_before = game.calculate_outcome().scores[0].cards;

        start(&mut game, "sow_and_bake");
        begin(&mut game, CardId::StoneOven, 0, 2);
        assert!(game.timing_observation().is_none());
        apply(&mut game, Command::FinishBake { player: 0 });
        advance_to_choice(&mut game);
        for used in 0..2 {
            let timing = game.timing_observation().unwrap();
            assert_eq!(timing.operation.target, "bread-bake");
            assert_eq!(timing.boundary, Boundary::After);
            let choice = &timing.choices[0];
            assert_eq!(choice.source_card, CardId::Cookies);
            assert_eq!(
                choice.effect,
                TimingEffect::PlaceRoomMarker {
                    material: Good::Food,
                    rooms: rooms[used..].to_vec()
                },
            );
            apply(
                &mut game,
                Command::ChooseEffectOption {
                    player: 0,
                    key: choice.key,
                    option: crate::rule_actions::EffectOption::PlaceRoomMarker {
                        room: rooms[used],
                    },
                },
            );
            advance_to_choice(&mut game);
        }
        assert!(game.timing_observation().is_none());
        assert_eq!(game.state.players[0].inventory[&Good::Food], 6);
        let markers = game.state.players[0].farm.room_markers();
        assert_eq!(
            markers
                .iter()
                .filter(|marker| marker.room == rooms[0])
                .count(),
            2
        );
        assert_eq!(markers.len(), 3);
        assert_eq!(game.calculate_outcome().scores[0].cards, points_before + 2);
    }

    #[test]
    fn bread_seller_receives_food_for_each_grain_baked() {
        let mut game = fixture(&[CardId::StoneOven, CardId::BreadSeller], 2);
        start(&mut game, "sow_and_bake");
        begin(&mut game, CardId::StoneOven, 0, 2);
        apply(&mut game, Command::FinishBake { player: 0 });
        advance_to_choice(&mut game);

        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "bread-bake");
        assert_eq!(timing.boundary, Boundary::After);
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::BreadSeller);
        assert_eq!(
            timing.choices[0].effect,
            TimingEffect::Receive {
                goods: goods(&[(Good::Food, 2)])
            }
        );

        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: timing.choices[0].key,
            },
        );
        advance_to_choice(&mut game);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 10);
    }
    #[test]
    fn sow_and_bake_accepts_either_order_once_and_undo_restores_parent_action() {
        for bake_first in [true, false] {
            let mut game = fixture(&[CardId::ClayOven], 2);
            crate::schedule_round_space_for_test(&mut game, "sow_and_bake");
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells: vec![CellId::try_from(2).unwrap()],
                })
                .unwrap()
                .0;
            let before = game.state.clone();
            start(&mut game, "sow_and_bake");
            if !bake_first {
                apply(
                    &mut game,
                    Command::ChooseFarm {
                        decline_hedge_keeper: false,
                        construction_payment: None,
                        wood_substitution: None,
                        wood_carver: None,
                        renovation_cost: None,
                        room_costs: match &sow() {
                            crate::farm::FarmPlan::Build { rooms, .. } => {
                                vec![crate::cards::RoomCostChoice::Ordinary; rooms.len()]
                            }
                            _ => vec![],
                        },
                        player: 0,
                        plan: sow(),
                    },
                );
                advance_to_choice(&mut game);
            }
            begin(&mut game, CardId::ClayOven, 0, 1);
            apply(&mut game, Command::FinishBake { player: 0 });
            advance_to_choice(&mut game);
            if bake_first {
                apply(
                    &mut game,
                    Command::ChooseFarm {
                        decline_hedge_keeper: false,
                        construction_payment: None,
                        wood_substitution: None,
                        wood_carver: None,
                        renovation_cost: None,
                        room_costs: match &sow() {
                            crate::farm::FarmPlan::Build { rooms, .. } => {
                                vec![crate::cards::RoomCostChoice::Ordinary; rooms.len()]
                            }
                            _ => vec![],
                        },
                        player: 0,
                        plan: sow(),
                    },
                );
                advance_to_choice(&mut game);
            }
            let duplicate = game.clone();
            assert!(
                game.apply(
                    "repeat-sow",
                    Command::ChooseFarm {
                        decline_hedge_keeper: false,
                        construction_payment: None,
                        wood_substitution: None,
                        wood_carver: None,
                        renovation_cost: None,
                        room_costs: match &sow() {
                            crate::farm::FarmPlan::Build { rooms, .. } =>
                                vec![crate::cards::RoomCostChoice::Ordinary; rooms.len()],
                            _ => vec![],
                        },
                        player: 0,
                        plan: sow()
                    }
                )
                .is_err()
            );
            assert_eq!(game, duplicate);
            assert!(
                game.apply(
                    "repeat-bake",
                    Command::BeginBake {
                        player: 0,
                        card: CardId::ClayOven,
                        recipe_index: 0,
                        units: 1
                    }
                )
                .is_err()
            );
            assert_eq!(game, duplicate);
            apply(&mut game, Command::FinishAction { player: 0 });
            advance_to_choice(&mut game);
            assert!(game.state.pending.is_none());
            assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 3);
            assert_eq!(game.state.players[0].inventory.get(&Good::Grain), None);
            apply(&mut game, Command::Undo { player: 0 });
            assert_eq!(game.state, before);
            assert!(game.record().commands.is_empty());
        }
    }
    #[test]
    fn oven_offer_can_be_declined_without_bread_event_or_use_all_owned_ovens() {
        for decline in [true, false] {
            let mut game = fixture(&[CardId::StoneOven], 3);
            crate::schedule_round_space_for_test(&mut game, "major_or_minor");
            let before = game.state.clone();
            start(&mut game, "major_or_minor");
            apply(
                &mut game,
                Command::ChooseCard {
                    player: 0,
                    card: CardId::ClayOven,
                    cost: CostChoice::Resources,
                },
            );
            advance_to_choice(&mut game);
            let offer = game.baking_observation().unwrap();
            assert!(offer.may_decline);
            assert!(offer.operation.is_none());
            assert!(
                game.state
                    .card_table
                    .owned(0)
                    .unwrap()
                    .contains(&CardId::ClayOven)
            );
            assert!(!game.state.trace.iter().any(|e| {
                e.operation
                    .as_ref()
                    .is_some_and(|op| op.target == "card-play")
                    && e.boundary == Some(Boundary::After)
            }));
            if !decline {
                begin(&mut game, CardId::StoneOven, 0, 2);
                convert(&mut game, CardId::ClayOven, 0, 1);
            }
            apply(&mut game, Command::FinishBake { player: 0 });
            advance_to_choice(&mut game);
            assert!(game.state.pending.is_none());
            assert_eq!(
                game.state
                    .lifecycle_trace
                    .iter()
                    .filter(|e| e.operation.target == "bread-bake"
                        && e.boundary == Some(Boundary::After))
                    .count(),
                usize::from(!decline)
            );
            assert!(game.state.trace.iter().any(|e| {
                e.operation
                    .as_ref()
                    .is_some_and(|op| op.target == "card-play")
                    && e.boundary == Some(Boundary::After)
            }));
            apply(&mut game, Command::Undo { player: 0 });
            assert_eq!(game.state, before);
            assert!(game.record().commands.is_empty());
        }
    }
    #[test]
    fn baking_cooking_housing_child_resumes_period_and_preserves_action_undo() {
        let mut game = fixture(&[CardId::Fireplace2, CardId::StoneOven], 3);
        game.state.players[0].inventory.insert(Good::Sheep, 1);
        game.state.players[0].housing = vec![crate::farm::AnimalPlacement {
            pen: crate::farm::AnimalPen::House {},
            animal: crate::farm::Animal::Sheep,
            count: 1,
        }];
        crate::schedule_round_space_for_test(&mut game, "sow_and_bake");
        let before = game.state.clone();
        start(&mut game, "sow_and_bake");
        begin(&mut game, CardId::StoneOven, 0, 1);
        let opportunity = game.baking_observation().unwrap().operation;
        convert(&mut game, CardId::Fireplace2, 1, 1);
        assert!(game.housing_observation().is_some());
        // Bread-bake remains open through child housing, and baking children
        // belong to that opportunity even while another choice is suspended.
        convert(&mut game, CardId::StoneOven, 0, 1);
        assert!(game.housing_observation().is_some());
        let context = &game.state.baking.as_ref().unwrap().current;
        assert_eq!(context.baked_grain(), 2);
        assert!(
            context
                .conversions
                .iter()
                .all(|conversion| conversion.operation.parent_event_id
                    == opportunity.as_ref().map(|operation| operation.event_id))
        );
        assert_eq!(
            game.state
                .conversion_usage
                .iter()
                .find(|usage| usage.card() == CardId::StoneOven)
                .unwrap()
                .used_input,
            2
        );
        let before_rejection = game.clone();
        assert!(
            game.apply(
                "nested-over-limit",
                Command::ConvertCard {
                    player: 0,
                    card: CardId::StoneOven,
                    recipe_index: 0,
                    units: 1
                }
            )
            .is_err()
        );
        assert_eq!(game, before_rejection);
        apply(
            &mut game,
            Command::ChooseHousing {
                player: 0,
                plan: livestock::HousingPlan {
                    placements: vec![],
                    released: Inventory::new(),
                },
            },
        );
        advance_to_choice(&mut game);
        assert_eq!(game.baking_observation().unwrap().operation, opportunity);
        apply(&mut game, Command::FinishBake { player: 0 });
        advance_to_choice(&mut game);
        apply(&mut game, Command::FinishAction { player: 0 });
        advance_to_choice(&mut game);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
        assert!(game.record().commands.is_empty());
    }
    #[test]
    fn unopened_oven_offer_can_use_last_grain_without_starting_bread_baking() {
        let mut game = fixture(&[CardId::Fireplace2], 1);
        crate::schedule_round_space_for_test(&mut game, "major_or_minor");
        let before = game.state.clone();
        start(&mut game, "major_or_minor");
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::ClayOven,
                cost: CostChoice::Resources,
            },
        );
        advance_to_choice(&mut game);
        let source = game.baking_observation().unwrap().cause;
        convert(&mut game, CardId::Fireplace2, 0, 1);
        apply(
            &mut game,
            Command::ConvertRaw {
                player: 0,
                good: Good::Grain,
                amount: 1,
            },
        );
        advance_to_choice(&mut game);
        let offer = game.baking_observation().unwrap();
        assert!(offer.operation.is_none());
        assert!(offer.may_decline);
        assert_eq!(
            game.legal_actions(),
            vec![Command::FinishBake { player: 0 }]
        );
        let conversion_ops: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|e| e.operation.target == "goods-convert")
            .collect();
        assert_eq!(conversion_ops.len(), 6);
        assert!(
            conversion_ops
                .iter()
                .all(|e| e.operation.parent_event_id == Some(source.event_id))
        );
        apply(&mut game, Command::FinishBake { player: 0 });
        advance_to_choice(&mut game);
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .all(|e| e.operation.target != "bread-bake")
        );
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
        assert!(game.record().commands.is_empty());
    }
}
