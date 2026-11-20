//! Crop-to-stock transfers have real stack provenance but create no harvest event.
use super::*;
use crate::{card_table::CardPlayHistory, rounds::LifecycleEffect};
use std::collections::{BTreeMap, VecDeque};

type WithdrawalChoices = Vec<(Vec<CropStackRef>, bool)>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CropWithdrawalCause {
    CardPlay { source: CardPlayHistory },
    Ability { source: AbilityReceiptSource },
}
impl CropWithdrawalCause {
    pub fn card(&self) -> CardId {
        match self {
            Self::CardPlay { source } => source.card,
            Self::Ability { source } => source.card(),
        }
    }
    fn event_id(&self) -> u64 {
        match self {
            Self::CardPlay { source } => source.event_id,
            Self::Ability { source } => source.trigger_event_id,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CropWithdrawalSelection {
    pub source: CropStackRef,
    pub amount: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CropWithdrawalStack {
    pub source: CropStackRef,
    pub maximum: u32,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CropWithdrawalObservation {
    pub cause: CropWithdrawalCause,
    pub player: usize,
    pub stacks: Vec<CropWithdrawalStack>,
    pub may_decline: bool,
}
impl Game {
    pub(crate) fn crop_stack_count(
        &self,
        player: usize,
        source: CropStackRef,
    ) -> Result<u32, RuleError> {
        self.validate_crop_source(player, source)?;
        Ok(match source {
            CropStackRef::Farm { cell, stack, .. } => {
                self.state.players[player]
                    .farm
                    .field_stacks(cell)
                    .iter()
                    .find(|live| live.id == stack)
                    .expect("validated crop")
                    .count
            }
            CropStackRef::Card { card, stack, .. } => {
                self.state.players[player].card_crops.stacks()[&card]
                    .values()
                    .find(|live| live.id == stack)
                    .expect("validated card crop")
                    .count
            }
        })
    }
    fn validate_crop_withdrawal_cause(
        &self,
        cause: &CropWithdrawalCause,
        player: usize,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let valid = match cause {
            CropWithdrawalCause::CardPlay { source } => {
                source.card == CardId::HarvestFeast
                    && self.stored_good_source(source.owner, source.card) == Some(*source)
            }
            CropWithdrawalCause::Ability { source } => {
                source.card() == CardId::FishFarm
                    && source.source.physical().owner == player
                    && source.key == source.source.boundary_key(0)
                    && self.state.card_table.rule_source_live(source.source)
                    && self.fish_farm_trigger_active(player, source)
            }
        };
        if !valid {
            return Err(RuleError::InvalidDecision(
                "crop withdrawal lost its actual live source".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn fish_farm_crop_sites(&self, player: usize) -> Vec<Vec<CropStackRef>> {
        let mut sites: BTreeMap<SowSite, Vec<CropStackRef>> = BTreeMap::new();
        for source in self.harvest_sources(player) {
            if matches!(
                self.crop_good(player, source),
                Ok(Good::Grain | Good::Vegetable)
            ) {
                sites
                    .entry(self.crop_site(player, source).expect("live source"))
                    .or_default()
                    .push(source);
            }
        }
        sites.into_values().collect()
    }
    fn queue_crop_withdrawal_choices(
        &mut self,
        cause: CropWithdrawalCause,
        opportunities: Vec<(usize, Vec<CropStackRef>, bool)>,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let mut queue = VecDeque::new();
        let mut groups: Vec<(usize, WithdrawalChoices)> = Vec::new();
        for (player, sources, optional) in opportunities {
            self.validate_crop_withdrawal_cause(&cause, player)?;
            if groups.last().is_none_or(|(owner, _)| *owner != player) {
                groups.push((player, Vec::new()));
            }
            groups
                .last_mut()
                .expect("group exists")
                .1
                .push((sources, optional));
        }
        for (player, choices) in groups {
            let batch = self.operation("crop-transfer", Some(cause.event_id()))?;
            for (sources, optional) in choices {
                let operation = self.operation("crop-withdrawal-choice", Some(batch.event_id))?;
                let mut marker = rounds::LifecycleStep::new(
                    self.state.phase,
                    self.state.round,
                    &operation,
                    None,
                    Some(player),
                    LifecycleEffect::AwaitCropWithdrawal {
                        cause: cause.clone(),
                        player,
                        sources,
                        optional,
                        batch_id: batch.event_id,
                    },
                );
                marker.event.action_cause = action_cause;
                queue.push_back(marker);
            }
            let mut commit = rounds::LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &batch,
                None,
                Some(player),
                LifecycleEffect::CommitCropWithdrawals {
                    cause: cause.clone(),
                    player,
                    withdrawals: Vec::new(),
                },
            );
            commit.event.action_cause = action_cause;
            queue.push_back(commit);
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn queue_harvest_feast(
        &mut self,
        source: CardPlayHistory,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let mut choices = vec![];
        for offset in 0..PLAYER_COUNT {
            let player = (source.owner + offset) % PLAYER_COUNT;
            for source in self.harvest_sources(player) {
                choices.push((player, vec![source], true));
            }
        }
        self.queue_crop_withdrawal_choices(
            CropWithdrawalCause::CardPlay { source },
            choices,
            action_cause,
        )
    }
    pub(crate) fn queue_fish_farm_crops(
        &mut self,
        source: AbilityReceiptSource,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let player = source.source.physical().owner;
        let choices = self
            .fish_farm_crop_sites(player)
            .into_iter()
            .map(|sources| (player, sources, false))
            .collect();
        self.queue_crop_withdrawal_choices(
            CropWithdrawalCause::Ability { source },
            choices,
            action_cause,
        )
    }
    pub(crate) fn crop_withdrawal_observation(&self) -> Option<CropWithdrawalObservation> {
        let LifecycleEffect::AwaitCropWithdrawal {
            cause,
            player,
            sources,
            optional,
            ..
        } = &self.state.lifecycle.front()?.effect
        else {
            return None;
        };
        self.validate_crop_withdrawal_cause(cause, *player).ok()?;
        let stacks: Vec<_> = sources
            .iter()
            .filter_map(|&source| {
                self.crop_stack_count(*player, source)
                    .ok()
                    .map(|maximum| CropWithdrawalStack {
                        source,
                        maximum: if *optional { maximum } else { 1 },
                    })
            })
            .collect();
        Some(CropWithdrawalObservation {
            cause: cause.clone(),
            player: *player,
            may_decline: *optional || stacks.is_empty(),
            stacks,
        })
    }
    pub(crate) fn choose_crop_withdrawal(
        &mut self,
        player: usize,
        source_card: CardId,
        source: Option<CropStackRef>,
        amount: u32,
    ) -> Result<(), RuleError> {
        let choice = self.crop_withdrawal_observation().ok_or_else(|| {
            RuleError::InvalidDecision("no crop withdrawal is awaiting a choice".into())
        })?;
        if choice.player != player {
            return Err(RuleError::WrongPlayer {
                expected: choice.player,
                actual: player,
            });
        }
        if choice.cause.card() != source_card
            || match source {
                None => !choice.may_decline || amount != 0,
                Some(source) => {
                    amount == 0
                        || !choice
                            .stacks
                            .iter()
                            .any(|stack| stack.source == source && amount <= stack.maximum)
                }
            }
        {
            return Err(RuleError::InvalidDecision(
                "crop withdrawal is unavailable".into(),
            ));
        }
        if let Some(source) = source {
            let good = self.crop_good(player, source)?;
            self.state.players[player]
                .inventory
                .get(&good)
                .copied()
                .unwrap_or(0)
                .checked_add(amount)
                .ok_or_else(|| RuleError::InvalidDecision("crop receipt overflow".into()))?;
        }
        let mut marker = self
            .state
            .lifecycle
            .pop_front()
            .expect("observed withdrawal marker");
        let LifecycleEffect::AwaitCropWithdrawal { batch_id, .. } = marker.effect else {
            unreachable!("observed withdrawal marker")
        };
        if let Some(source) = source {
            let commit = self
                .state
                .lifecycle
                .iter_mut()
                .find(|step| {
                    step.event.operation.event_id == batch_id
                        && matches!(&step.effect, LifecycleEffect::CommitCropWithdrawals { .. })
                })
                .ok_or_else(|| {
                    RuleError::InvalidDecision("crop withdrawal batch is missing".into())
                })?;
            let LifecycleEffect::CommitCropWithdrawals { withdrawals, .. } = &mut commit.effect
            else {
                unreachable!()
            };
            withdrawals.push(CropWithdrawalSelection { source, amount });
        }
        marker.event.result = Some(LifecycleResult::CropWithdrawalChoice {
            cause: choice.cause,
            player,
            source,
            amount,
        });
        self.state.lifecycle_trace.push(marker.event);
        self.refresh_lifecycle_state();
        Ok(())
    }

    pub(crate) fn commit_crop_withdrawals(
        &mut self,
        cause: &CropWithdrawalCause,
        player: usize,
        withdrawals: Vec<CropWithdrawalSelection>,
        transfer: &OperationRef,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        self.validate_crop_withdrawal_cause(cause, player)?;
        if withdrawals.is_empty() {
            return Ok(());
        }
        let mut goods = Inventory::new();
        for selection in &withdrawals {
            let good = self.crop_good(player, selection.source)?;
            let total = goods.entry(good).or_insert(0u32);
            *total = total
                .checked_add(selection.amount)
                .ok_or_else(|| RuleError::InvalidDecision("crop receipt overflow".into()))?;
        }
        for (&good, &amount) in &goods {
            self.state.players[player]
                .inventory
                .get(&good)
                .copied()
                .unwrap_or(0)
                .checked_add(amount)
                .ok_or_else(|| RuleError::InvalidDecision("crop receipt overflow".into()))?;
        }
        let receipt = self.operation("goods-receive", Some(transfer.event_id))?;
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            transfer,
            Some(player),
            LifecycleEffect::WithdrawCrop {
                cause: cause.clone(),
                player,
                withdrawals: withdrawals.clone(),
                goods: goods.clone(),
            },
        );
        let start = queue.len();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &receipt,
            Some(player),
            LifecycleEffect::ReceiveWithdrawnCrop {
                cause: cause.clone(),
                player,
                withdrawals: withdrawals.clone(),
                goods: goods.clone(),
            },
        );
        for step in queue.iter_mut().skip(start) {
            step.event.result = Some(LifecycleResult::CropWithdrawalReceipt {
                cause: cause.clone(),
                player,
                withdrawals: withdrawals.clone(),
                goods: goods.clone(),
            });
        }
        for step in &mut queue {
            step.event.action_cause = action_cause;
            step.event.subject = Some(LifecycleSubject::CropWithdrawal {
                cause: cause.clone(),
                player,
                withdrawals: withdrawals.clone(),
                goods: goods.clone(),
            });
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        Ok(())
    }
    pub(crate) fn withdraw_planted_crops(
        &mut self,
        cause: &CropWithdrawalCause,
        player: usize,
        withdrawals: &[CropWithdrawalSelection],
        expected_goods: &Inventory,
    ) -> Result<LifecycleResult, RuleError> {
        self.validate_crop_withdrawal_cause(cause, player)?;
        let before = self.state.players[player].farm.clone();
        let before_card_crops = self.state.players[player].card_crops.clone();
        let mut farm = before.clone();
        let mut card_crops = before_card_crops.clone();
        let mut goods = Inventory::new();
        for selection in withdrawals {
            self.validate_crop_source(player, selection.source)?;
            if matches!(cause, CropWithdrawalCause::Ability { .. })
                && (selection.amount != 1
                    || !matches!(
                        self.crop_good(player, selection.source),
                        Ok(Good::Grain | Good::Vegetable)
                    ))
            {
                return Err(RuleError::InvalidDecision(
                    "Fish Farm withdraws one grain or vegetable from each site".into(),
                ));
            }
            let withdrawn = match selection.source {
                CropStackRef::Farm { stack, .. } => farm
                    .withdraw_crop_stack(stack, selection.amount)
                    .map_err(|error| RuleError::InvalidDecision(error.to_string()))?,
                CropStackRef::Card { .. } => card_crops
                    .withdraw(selection.source, selection.amount)
                    .map_err(RuleError::InvalidDecision)?,
            };
            for (good, amount) in withdrawn {
                let total = goods.entry(good).or_insert(0u32);
                *total = total
                    .checked_add(amount)
                    .ok_or_else(|| RuleError::InvalidDecision("crop receipt overflow".into()))?;
            }
        }
        if &goods != expected_goods {
            return Err(RuleError::InvalidDecision(
                "crop withdrawal changed before transfer".into(),
            ));
        }
        self.state.players[player].farm = farm;
        self.state.players[player].card_crops = card_crops;
        Ok(LifecycleResult::CropWithdrawal {
            cause: cause.clone(),
            player,
            withdrawals: withdrawals.to_vec(),
            goods,
            before: Box::new(before),
            after: Box::new(self.state.players[player].farm.clone()),
            before_card_crops: Box::new(before_card_crops),
            after_card_crops: Box::new(self.state.players[player].card_crops.clone()),
        })
    }
    pub(crate) fn receive_withdrawn_crops(
        &mut self,
        cause: &CropWithdrawalCause,
        player: usize,
        withdrawals: &[CropWithdrawalSelection],
        goods: &Inventory,
        operation: &OperationRef,
    ) -> Result<(), RuleError> {
        self.validate_crop_withdrawal_cause(cause, player)?;
        if !self.state.lifecycle_trace.iter().any(|event| event.boundary.is_none()
            && event.operation.target == "crop-transfer"
            && Some(event.operation.event_id) == operation.parent_event_id
            && matches!(&event.result, Some(LifecycleResult::CropWithdrawal { cause: actual, player: actor, withdrawals: actual_withdrawals, goods: actual_goods, .. })
                if actual == cause && *actor == player && actual_withdrawals == withdrawals && actual_goods == goods)) {
            return Err(RuleError::InvalidDecision("crop receipt has no matching actual withdrawal".into()));
        }
        for (&good, &amount) in goods {
            self.state.players[player]
                .inventory
                .get(&good)
                .copied()
                .unwrap_or(0)
                .checked_add(amount)
                .ok_or_else(|| RuleError::InvalidDecision("crop receipt overflow".into()))?;
        }
        add_goods(&mut self.state.players[player].inventory, goods);
        if let Some(withdrawal) = withdrawals.iter().find(|withdrawal| {
            matches!(
                withdrawal.source,
                CropStackRef::Card {
                    card: CardId::BakingField,
                    ..
                }
            )
        }) {
            self.queue_forced_baking_receipt(
                player,
                withdrawal.source,
                &crate::goods(&[(Good::Grain, withdrawal.amount)]),
                operation.clone(),
                self.active_action_conversion_cause(player),
            )?;
        }
        self.record_action_receipt(self.active_action_conversion_cause(player), player, goods);
        Ok(())
    }
}
