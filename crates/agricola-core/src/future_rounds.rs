//! The ordered round deck owns scheduling; exposed spaces stay on the real board.
use super::*;
use crate::action_spaces::CardActionSpaceRef;
use crate::occupation_sources::RuleSource;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageFiveOrder {
    PlowThenGrowth,
    GrowthThenPlow,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoundCardSchedule {
    pub round: u8,
    pub space: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FutureRoundOrderObservation {
    pub player: usize,
    pub source_card: CardId,
    pub orders: Vec<StageFiveOrder>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EarlyRoundAccess {
    pub opening_round: u8,
    pub source: CardActionSpaceRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FutureRoundReveal {
    pub source: CardActionSpaceRef,
    pub order: Option<StageFiveOrder>,
    pub schedule: Vec<RoundCardSchedule>,
}

pub(crate) const NORMAL_GROWTH_SPACE: &str = "family_growth_then_minor";

impl Game {
    pub(crate) fn schedule_towhead_growth(&mut self) {
        let original = self
            .scheduled_space_round(NORMAL_GROWTH_SPACE)
            .expect("round deck has a growth card");
        if original > self.state.round && original != 6 {
            if let Some(checkpoint) = &mut self.undo {
                checkpoint
                    .round_order_before
                    .get_or_insert_with(|| self.round_order.clone());
            }
            self.round_order.swap(usize::from(original - 1), 5);
        }
    }

    fn towhead_reserved(&self) -> bool {
        self.state.round < 6
            && self.state.card_table.has_been_played(CardId::Towhead)
            && self
                .round_order
                .get(5)
                .is_some_and(|space| space == NORMAL_GROWTH_SPACE)
    }

    fn towhead_access(&self, space: &str) -> Option<CardActionSpaceRef> {
        if self.state.round != 5
            || space != NORMAL_GROWTH_SPACE
            || !self.state.card_table.effect_is_active(CardId::Towhead)
            || self.scheduled_space_round(space) != Some(6)
        {
            return None;
        }
        let activation = self.state.card_table.activation(CardId::Towhead)?;
        self.state
            .card_table
            .successful_plays()
            .find(|play| play.event_id == activation.event_id)
            .map(|play| CardActionSpaceRef {
                card: play.card,
                owner: play.owner,
                activation_event_id: play.event_id,
            })
    }

    pub(crate) fn offer_towhead_growth(&mut self) {
        if self.towhead_access(NORMAL_GROWTH_SPACE).is_some()
            && !self
                .state
                .spaces
                .iter()
                .any(|space| space.id == NORMAL_GROWTH_SPACE)
        {
            self.state.spaces.push(round_space(NORMAL_GROWTH_SPACE));
        }
    }

    pub(crate) fn round_card_is_revealed(&self, space: &str) -> bool {
        self.state.spaces.iter().any(|action| action.id == space)
            && (space != NORMAL_GROWTH_SPACE
                || !self.towhead_reserved()
                || self.wooden_shoes_access(space).is_some())
    }

    pub(crate) fn scheduled_space_round(&self, space: &str) -> Option<u8> {
        self.round_order
            .iter()
            .position(|id| id == space)
            .map(|i| i as u8 + 1)
    }

    pub(crate) fn next_unexposed_round_space(&self) -> Option<&str> {
        let id = self.round_order.get(usize::from(self.state.round))?;
        (!self.round_card_is_revealed(id)).then_some(id.as_str())
    }

    pub(crate) fn reveal_next_round_for_owner(
        &mut self,
        source: &AbilityReceiptSource,
    ) -> Result<RoundCardSchedule, RuleError> {
        if source.card() != CardId::WoodenShoes
            || !self.ability_payment_active(source.source.user(), source)
        {
            return Err(RuleError::InvalidDecision(
                "next round reveal lost its source".into(),
            ));
        }
        let space = self
            .next_unexposed_round_space()
            .ok_or_else(|| RuleError::InvalidDecision("next round card is already exposed".into()))?
            .to_owned();
        self.undo = None;
        // Towhead may already have placed the face-down growth space on the board.
        if !self.state.spaces.iter().any(|action| action.id == space) {
            let mut action = round_space(&space);
            action.accumulation.clear();
            self.state.spaces.push(action);
        }
        Ok(RoundCardSchedule {
            round: self.state.round + 1,
            space,
        })
    }

    fn wooden_shoes_access(&self, space: &str) -> Option<CardActionSpaceRef> {
        self.state
            .lifecycle_trace
            .iter()
            .rev()
            .take_while(|event| event.round == self.state.round)
            .find_map(|event| match (&event.subject, &event.result) {
                (
                    Some(LifecycleSubject::FutureRoundCards { source }),
                    Some(LifecycleResult::FutureRoundCards { schedule }),
                ) if event.boundary.is_none()
                    && source.card == CardId::WoodenShoes
                    && schedule.iter().any(|entry| {
                        entry.space == space && entry.round == self.state.round + 1
                    }) =>
                {
                    Some(*source)
                }
                _ => None,
            })
    }

    pub(crate) fn early_round_source(&self) -> Option<CardActionSpaceRef> {
        (0..PLAYER_COUNT).find_map(|owner| {
            self.state.card_table.active_owned(owner).ok()?.iter().find_map(|&card| {
                let definition = cards::card(card).ok()?;
                if !definition.modifiers.iter().any(|modifier| matches!(modifier,
                    cards::Modifier::EarlyRoundActions { first_round } if self.state.round >= *first_round)) {
                    return None;
                }
                let activation = self.state.card_table.activation(card)?;
                Some(CardActionSpaceRef { card, owner, activation_event_id: activation.event_id })
            })
        })
    }

    pub(crate) fn validate_early_round_permission(
        &self,
        pending: &Pending,
    ) -> Result<(), RuleError> {
        // Early opening and occupied-space access can come from different cards.
        let current = self.early_round_rule_source(pending.player, &pending.space);
        if pending.early_round_permission != current
            || pending
                .early_round_permission
                .is_some_and(|source| !self.state.card_table.rule_source_live(source))
        {
            return Err(RuleError::InvalidDecision(
                "stale early-round permission".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn early_round_rule_source(
        &self,
        player: usize,
        space: &str,
    ) -> Option<crate::occupation_sources::RuleSource> {
        if self.scheduled_space_round(space)? <= self.state.round {
            return None;
        }
        if let Some(exclusive) = self
            .towhead_access(space)
            .filter(|source| source.owner == player)
        {
            return Some(exclusive.physical_rule_source());
        }
        if let Some(exclusive) = self.wooden_shoes_access(space) {
            let source = exclusive.physical_rule_source();
            return (player == exclusive.owner && self.state.card_table.rule_source_live(source))
                .then_some(source);
        }
        self.state.card_table.rule_cards(player).ok()?.into_iter().find_map(|card| {
            let definition=cards::card(card).ok()?;
            definition.modifiers.iter().any(|modifier|matches!(modifier,cards::Modifier::EarlyRoundActions {first_round} if self.state.round>=*first_round))
                .then(||self.state.card_table.rule_source(player,card)).flatten()
        })
    }

    pub(crate) fn early_round_access(&self, space: &str) -> Option<EarlyRoundAccess> {
        let opening_round = self.scheduled_space_round(space)?;
        if opening_round <= self.state.round {
            return None;
        }
        Some(EarlyRoundAccess {
            opening_round,
            source: self
                .wooden_shoes_access(space)
                .or_else(|| self.towhead_access(space))
                .or_else(|| self.early_round_source())
                .or_else(|| {
                    self.state
                        .round_context
                        .detective_reveal
                        .as_ref()
                        .filter(|reveal| reveal.space == space)
                        .map(|reveal| reveal.source)
                })?,
        })
    }

    pub(crate) fn future_round_order_observation(&self) -> Option<FutureRoundOrderObservation> {
        let rounds::LifecycleEffect::AwaitFutureRoundOrder { source } =
            self.state.lifecycle.front()?.effect
        else {
            return None;
        };
        self.quote_future_rounds(source, Some(StageFiveOrder::PlowThenGrowth))?;
        Some(FutureRoundOrderObservation {
            player: source.owner,
            source_card: source.card,
            orders: vec![
                StageFiveOrder::PlowThenGrowth,
                StageFiveOrder::GrowthThenPlow,
            ],
        })
    }

    fn future_stage_five_positions(&self) -> Option<[usize; 2]> {
        if self.state.round != 11 {
            return None;
        }
        let position = |id: &str| {
            if self.state.spaces.iter().any(|space| space.id == id) {
                return None;
            }
            self.round_order
                .iter()
                .enumerate()
                .skip(usize::from(self.state.round))
                .find_map(|(index, card)| (card == id).then_some(index))
        };
        let plow = position("plow_and_sow")?;
        let growth = position("family_growth_without_room")?;
        Some([plow.min(growth), plow.max(growth)])
    }

    pub(crate) fn default_future_round_order(&self) -> Option<StageFiveOrder> {
        self.future_stage_five_positions()
            .map(|_| StageFiveOrder::PlowThenGrowth)
    }

    pub(crate) fn quote_future_rounds(
        &self,
        source: CardActionSpaceRef,
        order: Option<StageFiveOrder>,
    ) -> Option<FutureRoundReveal> {
        if self.early_round_source() != Some(source) || !(11..14).contains(&self.state.round) {
            return None;
        }
        let positions = self.future_stage_five_positions();
        if order.is_some() != positions.is_some() {
            return None;
        }
        let mut ids = self.round_order.clone();
        if let (Some(order), Some([earlier, later])) = (order, positions) {
            let (first, second) = match order {
                StageFiveOrder::PlowThenGrowth => ("plow_and_sow", "family_growth_without_room"),
                StageFiveOrder::GrowthThenPlow => ("family_growth_without_room", "plow_and_sow"),
            };
            ids[earlier] = first.into();
            ids[later] = second.into();
        }
        let schedule: Vec<_> = ids
            .iter()
            .enumerate()
            .skip(usize::from(self.state.round))
            .filter(|(_, id)| {
                !self.state.spaces.iter().any(|space| space.id == **id)
                    || self
                        .state
                        .round_context
                        .detective_reveal
                        .as_ref()
                        .is_some_and(|reveal| reveal.hide_when_done && reveal.space == **id)
            })
            .map(|(index, id)| RoundCardSchedule {
                round: index as u8 + 1,
                space: id.clone(),
            })
            .collect();
        if schedule.is_empty() {
            return None;
        }
        Some(FutureRoundReveal {
            source,
            order,
            schedule,
        })
    }

    pub(crate) fn request_future_rounds(
        &mut self,
        source: CardActionSpaceRef,
        parent: u64,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let order = self.default_future_round_order();
        let reveal = self
            .quote_future_rounds(source, order)
            .ok_or_else(|| RuleError::InvalidDecision("future round request changed".into()))?;
        let operation = self.operation("round-cards-reveal", Some(parent))?;
        let mut steps = std::collections::VecDeque::new();
        if order.is_some() {
            steps.push_back(rounds::LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &operation,
                None,
                Some(source.owner),
                rounds::LifecycleEffect::AwaitFutureRoundOrder { source },
            ));
        } else {
            Self::queue_future_reveal(
                &mut steps,
                self.state.phase,
                self.state.round,
                &operation,
                reveal,
            );
        }
        for step in &mut steps {
            step.event.action_cause = action_cause;
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        self.refresh_lifecycle_state();
        Ok(())
    }

    fn queue_future_reveal(
        steps: &mut std::collections::VecDeque<rounds::LifecycleStep>,
        phase: Phase,
        round: u8,
        operation: &OperationRef,
        reveal: FutureRoundReveal,
    ) {
        let first = steps.len();
        Self::queue_operation(
            steps,
            phase,
            round,
            operation,
            Some(reveal.source.owner),
            rounds::LifecycleEffect::RevealFutureRounds {
                reveal: reveal.clone(),
            },
        );
        for step in steps.iter_mut().skip(first) {
            step.event.subject = Some(LifecycleSubject::FutureRoundCards {
                source: reveal.source,
            });
        }
    }

    pub(crate) fn choose_future_round_order(
        &mut self,
        player: usize,
        order: StageFiveOrder,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        let observed = self
            .future_round_order_observation()
            .ok_or(RuleError::DecisionRequired)?;
        if player != observed.player {
            return Err(RuleError::WrongPlayer {
                expected: observed.player,
                actual: player,
            });
        }
        let marker = self
            .state
            .lifecycle
            .front()
            .expect("observed order request")
            .clone();
        let rounds::LifecycleEffect::AwaitFutureRoundOrder { source } = marker.effect else {
            unreachable!()
        };
        let reveal = self
            .quote_future_rounds(source, Some(order))
            .ok_or_else(|| RuleError::InvalidDecision("future round source changed".into()))?;
        self.begin_attempt(player);
        self.state.lifecycle.pop_front();
        let mut steps = std::collections::VecDeque::new();
        Self::queue_future_reveal(
            &mut steps,
            self.state.phase,
            self.state.round,
            &marker.event.operation,
            reveal,
        );
        for step in &mut steps {
            step.event.action_cause = marker.event.action_cause;
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        self.refresh_lifecycle_state();
        Ok(())
    }

    pub(crate) fn reveal_future_rounds(
        &mut self,
        reveal: &FutureRoundReveal,
    ) -> Result<(), RuleError> {
        if self
            .quote_future_rounds(reveal.source, reveal.order)
            .as_ref()
            != Some(reveal)
        {
            return Err(RuleError::InvalidDecision(
                "future round reveal contract changed".into(),
            ));
        }
        self.undo = None;
        for card in &reveal.schedule {
            self.round_order[usize::from(card.round - 1)] = card.space.clone();
            if let Some(reveal) = self
                .state
                .round_context
                .detective_reveal
                .as_mut()
                .filter(|reveal| reveal.space == card.space && reveal.hide_when_done)
            {
                reveal.hide_when_done = false;
                continue;
            }
            let mut space = round_space(&card.space);
            space.accumulation.clear();
            self.state.spaces.push(space);
        }
        Ok(())
    }
}

/// Private inspection has no copy of the deck order; schedules are live quotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrivateRoundAccess {
    StageOrder,
    FirstThreeOrder,
    TopCard,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrivateRoundView {
    pub source: crate::occupation_sources::RuleSource,
    pub access: PrivateRoundAccess,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrivateRoundObservation {
    pub source: crate::occupation_sources::RuleSource,
    pub round: u8,
    pub schedule: Vec<RoundCardSchedule>,
    pub access: PrivateRoundAccess,
    pub proposed_positions: Option<Vec<u8>>,
}

/// Positions refer to the expected schedule, never to a new RNG shuffle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrivateRoundOrder {
    pub expected: PrivateRoundObservation,
    pub positions: Vec<u8>,
}

fn round_stage(round: u8) -> Option<u8> {
    match round {
        1..=4 => Some(1),
        5..=7 => Some(2),
        8..=9 => Some(3),
        10..=11 => Some(4),
        12..=13 => Some(5),
        14 => Some(6),
        _ => None,
    }
}

fn permuted_schedule(
    schedule: &[RoundCardSchedule],
    positions: &[u8],
    access: PrivateRoundAccess,
) -> Option<Vec<RoundCardSchedule>> {
    if access == PrivateRoundAccess::TopCard {
        return None;
    }
    let expected: BTreeSet<_> = schedule.iter().map(|card| card.round).collect();
    let actual: BTreeSet<_> = positions.iter().copied().collect();
    if positions.len() != schedule.len() || actual != expected {
        return None;
    }
    schedule
        .iter()
        .zip(positions)
        .map(|(destination, &position)| {
            let source = schedule.iter().find(|card| card.round == position)?;
            if access == PrivateRoundAccess::StageOrder
                && round_stage(destination.round) != round_stage(source.round)
            {
                return None;
            }
            Some(RoundCardSchedule {
                round: destination.round,
                space: source.space.clone(),
            })
        })
        .collect()
}

impl Game {
    pub(crate) fn queue_private_round_inspection(
        &mut self,
        source: crate::occupation_sources::RuleSource,
        parent: u64,
        action_cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        if parent != source.activation_event_id()
            || !self.private_round_inspection_source_is_live(source)
            || self.state.lifecycle.iter().any(|step| {
                matches!(step.effect,
                    rounds::LifecycleEffect::InspectPrivateRounds { source: queued }
                        | rounds::LifecycleEffect::AwaitPrivateRoundOrder { source: queued }
                        if queued == source)
            })
            || self.state.lifecycle_trace.iter().any(|event| {
                matches!(event.result,
                    Some(rounds::LifecycleResult::PrivateRoundInspection { source: prior, .. })
                        if prior == source)
            })
        {
            return Err(RuleError::InvalidDecision(
                "private round inspection source changed".into(),
            ));
        }
        let operation = self.operation("private-round-inspect", Some(parent))?;
        let mut steps = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(source.user()),
            rounds::LifecycleEffect::InspectPrivateRounds { source },
        );
        for step in &mut steps {
            step.event.action_cause = action_cause;
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }
    pub(crate) fn reveal_private_round_order(
        &mut self,
        source: crate::occupation_sources::RuleSource,
        operation: &OperationRef,
        action_cause: Option<ActionUseCause>,
    ) -> Result<u8, RuleError> {
        if !self.private_round_inspection_source_is_live(source)
            || operation.target != "private-round-inspect"
            || operation.parent_event_id != Some(source.activation_event_id())
            || !self.state.lifecycle_trace.iter().any(|event| {
                event.operation == *operation
                    && event.actor == Some(source.user())
                    && event.boundary == Some(Boundary::Before)
            })
            || self
                .state
                .lifecycle_trace
                .iter()
                .any(|event| event.operation == *operation && event.boundary.is_none())
        {
            return Err(RuleError::InvalidDecision(
                "private round inspection source changed".into(),
            ));
        }
        let view = PrivateRoundView {
            source,
            access: PrivateRoundAccess::FirstThreeOrder,
        };
        let Some(observation) = self.quote_private_rounds(view) else {
            return Ok(0);
        };
        self.state.private_round_view = Some(view);
        self.undo = None;
        let mut wait = rounds::LifecycleStep::new(
            self.state.phase,
            self.state.round,
            operation,
            None,
            Some(source.user()),
            rounds::LifecycleEffect::AwaitPrivateRoundOrder { source },
        );
        wait.event.action_cause = action_cause;
        self.state.lifecycle.push_front(wait);
        Ok(observation.schedule.len() as u8)
    }
    fn private_round_inspection_source_is_live(&self, source: RuleSource) -> bool {
        matches!(source, RuleSource::Physical { .. })
            && self.private_round_source(source.user(), source.card()) == Some(source)
            && cards::card(source.card()).ok().is_some_and(|definition| {
                definition
                    .modifiers
                    .contains(&cards::Modifier::PrivateNextRound)
            })
    }
    fn private_round_inspection_in_flight(&self) -> bool {
        self.state.lifecycle.iter().any(|step| {
            step.event.boundary.is_none()
                && matches!(
                    step.effect,
                    rounds::LifecycleEffect::InspectPrivateRounds { .. }
                        | rounds::LifecycleEffect::AwaitPrivateRoundOrder { .. }
                        | rounds::LifecycleEffect::AwaitBorrowedPrivateRoundOrder { .. }
                )
        })
    }
    fn public_round_reveal_in_flight(&self) -> bool {
        self.state.lifecycle.iter().any(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::RevealFutureRounds { .. }
                    | rounds::LifecycleEffect::RevealNextRoundForOwner { .. }
            )
        })
    }
    pub(crate) fn private_round_inspection_will_reveal(&self) -> bool {
        self.state.lifecycle.front().is_some_and(|step| {
            let rounds::LifecycleEffect::InspectPrivateRounds { source } = step.effect else {
                return false;
            };
            step.event.boundary.is_none()
                && self.private_round_inspection_source_is_live(source)
                && self
                    .quote_private_rounds(PrivateRoundView {
                        source,
                        access: PrivateRoundAccess::FirstThreeOrder,
                    })
                    .is_some()
        })
    }
    pub(crate) fn private_round_order_waiting(&self) -> Option<RuleSource> {
        let step = self.state.lifecycle.front()?;
        match &step.effect {
            rounds::LifecycleEffect::AwaitBorrowedPrivateRoundOrder { order, .. } => {
                (step.event.boundary.is_none()
                    && step.event.actor == Some(order.expected.source.physical().owner)
                    && step.event.operation.target == "private-round-order-request"
                    && matches!(order.expected.source, RuleSource::Borrowed { .. })
                    && self
                        .state
                        .card_table
                        .rule_source_live(order.expected.source))
                .then_some(order.expected.source)
            }
            rounds::LifecycleEffect::AwaitPrivateRoundOrder { source } => {
                (step.event.boundary.is_none()
                    && step.event.actor == Some(source.user())
                    && step.event.operation.target == "private-round-inspect"
                    && step.event.operation.parent_event_id == Some(source.activation_event_id())
                    && self.private_round_inspection_source_is_live(*source)
                    && self.state.lifecycle_trace.iter().any(|event| {
                        event.operation == step.event.operation
                            && event.boundary.is_none()
                            && matches!(event.result,
                                Some(rounds::LifecycleResult::PrivateRoundInspection {
                                    source: revealed, count: 1..=3,
                                }) if revealed == *source)
                    }))
                .then_some(*source)
            }
            _ => None,
        }
    }
    pub(crate) fn private_round_order_player(&self) -> Option<usize> {
        let source = self.private_round_order_waiting()?;
        match &self.state.lifecycle.front()?.effect {
            rounds::LifecycleEffect::AwaitBorrowedPrivateRoundOrder { .. } => {
                Some(source.physical().owner)
            }
            _ => Some(source.user()),
        }
    }
    fn private_round_source(
        &self,
        player: usize,
        card: CardId,
    ) -> Option<crate::occupation_sources::RuleSource> {
        if self.state.phase == Phase::GameComplete {
            return None;
        }
        let definition = cards::card(card).ok()?;
        if !definition.modifiers.iter().any(|m| {
            matches!(
                m,
                cards::Modifier::PrivateRoundOrder | cards::Modifier::PrivateNextRound
            )
        }) {
            return None;
        }
        self.state.card_table.rule_source(player, card)
    }
    fn quote_private_rounds(&self, view: PrivateRoundView) -> Option<PrivateRoundObservation> {
        let source = view.source;
        if self.private_round_source(source.user(), source.card()) != Some(source) {
            return None;
        }
        let definition = cards::card(source.card()).ok()?;
        let permitted = match view.access {
            PrivateRoundAccess::StageOrder => definition
                .modifiers
                .contains(&cards::Modifier::PrivateRoundOrder),
            PrivateRoundAccess::FirstThreeOrder | PrivateRoundAccess::TopCard => definition
                .modifiers
                .contains(&cards::Modifier::PrivateNextRound),
        };
        if !permitted {
            return None;
        }
        let limit = match view.access {
            PrivateRoundAccess::StageOrder => usize::MAX,
            PrivateRoundAccess::FirstThreeOrder => 3,
            PrivateRoundAccess::TopCard => 1,
        };
        let towhead_reserved = self.towhead_reserved();
        let schedule: Vec<_> = self
            .round_order
            .iter()
            .enumerate()
            .filter(|(index, id)| {
                !(towhead_reserved && *index == 5 || self.state.spaces.iter().any(|s| s.id == **id))
            })
            .take(limit)
            .map(|(index, id)| RoundCardSchedule {
                round: index as u8 + 1,
                space: id.clone(),
            })
            .collect();
        (!schedule.is_empty()).then_some(PrivateRoundObservation {
            source,
            round: self.state.round,
            schedule,
            access: view.access,
            proposed_positions: None,
        })
    }
    pub(crate) fn private_round_observation(
        &self,
        viewer: usize,
    ) -> Option<PrivateRoundObservation> {
        if let Some(rounds::LifecycleEffect::AwaitBorrowedPrivateRoundOrder { order, .. }) =
            self.state.lifecycle.front().map(|s| &s.effect)
        {
            if self.private_round_order_waiting() != Some(order.expected.source)
                || viewer != order.expected.source.physical().owner
            {
                return None;
            }
            let mut observed = self.quote_private_rounds(PrivateRoundView {
                source: order.expected.source,
                access: order.expected.access,
            })?;
            observed.proposed_positions = Some(order.positions.clone());
            return Some(observed);
        }
        let view = self
            .state
            .private_round_view
            .filter(|view| view.source.user() == viewer)?;
        if view.access == PrivateRoundAccess::FirstThreeOrder
            && self.private_round_order_waiting() != Some(view.source)
        {
            return None;
        }
        self.quote_private_rounds(view)
    }
    pub(crate) fn private_round_choices(&self, player: usize) -> Vec<Command> {
        let can_reorder = !self.public_round_reveal_in_flight();
        if self.private_round_order_waiting().is_some() {
            if self.private_round_order_player() != Some(player) || !can_reorder {
                return vec![];
            }
            let Some(observed) = self.private_round_observation(player) else {
                return vec![];
            };
            let positions: Vec<_> = observed.schedule.iter().map(|c| c.round).collect();
            let mut orders = observed
                .proposed_positions
                .iter()
                .cloned()
                .collect::<Vec<_>>();
            orders.push(positions.clone());
            for i in 0..positions.len().saturating_sub(1) {
                let mut order = positions.clone();
                order.swap(i, i + 1);
                if permuted_schedule(&observed.schedule, &order, observed.access).is_some() {
                    orders.push(order);
                }
            }
            return orders
                .into_iter()
                .map(|positions| Command::ReorderFutureRounds {
                    player,
                    order: PrivateRoundOrder {
                        expected: observed.clone(),
                        positions,
                    },
                })
                .collect();
        }
        if self.private_round_inspection_in_flight() {
            return vec![];
        }
        let mut choices = Vec::new();
        for card in self
            .state
            .card_table
            .rule_cards(player)
            .expect("known player")
        {
            let Some(source) = self.private_round_source(player, card) else {
                continue;
            };
            let access = if cards::card(card)
                .ok()
                .is_some_and(|d| d.modifiers.contains(&cards::Modifier::PrivateRoundOrder))
            {
                PrivateRoundAccess::StageOrder
            } else {
                PrivateRoundAccess::TopCard
            };
            let view = PrivateRoundView { source, access };
            let Some(observed) = self.quote_private_rounds(view) else {
                continue;
            };
            if self.state.private_round_view != Some(view) {
                choices.push(Command::InspectFutureRounds {
                    player,
                    source_card: card,
                });
                continue;
            }
            if access == PrivateRoundAccess::TopCard || !can_reorder {
                continue;
            }
            let positions: Vec<_> = observed.schedule.iter().map(|c| c.round).collect();
            choices.extend(
                (0..positions.len().saturating_sub(1))
                    .filter(|&i| round_stage(positions[i]) == round_stage(positions[i + 1]))
                    .map(|i| {
                        let mut positions = positions.clone();
                        positions.swap(i, i + 1);
                        Command::ReorderFutureRounds {
                            player,
                            order: PrivateRoundOrder {
                                expected: observed.clone(),
                                positions,
                            },
                        }
                    }),
            );
        }
        choices
    }
    pub(crate) fn inspect_future_rounds(
        &mut self,
        player: usize,
        card: CardId,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if self.private_round_inspection_in_flight() {
            return Err(RuleError::DecisionRequired);
        }
        let source = self
            .private_round_source(player, card)
            .ok_or_else(|| RuleError::InvalidDecision("no private future round access".into()))?;
        let access = if cards::card(card)
            .map_err(crate::card_actions::card_error)?
            .modifiers
            .contains(&cards::Modifier::PrivateRoundOrder)
        {
            PrivateRoundAccess::StageOrder
        } else {
            PrivateRoundAccess::TopCard
        };
        let view = PrivateRoundView { source, access };
        if self.quote_private_rounds(view).is_none() {
            return Err(RuleError::InvalidDecision("no undealt round card".into()));
        }
        self.state.private_round_view = Some(view);
        self.undo = None;
        Ok(())
    }
    pub(crate) fn reorder_future_rounds(
        &mut self,
        player: usize,
        order: &PrivateRoundOrder,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if self.public_round_reveal_in_flight() {
            return Err(RuleError::DecisionRequired);
        }
        let original_owner_decision = matches!(
            self.state.lifecycle.front().map(|s| &s.effect),
            Some(rounds::LifecycleEffect::AwaitBorrowedPrivateRoundOrder { .. })
        );
        if self.private_round_inspection_in_flight()
            && (self.private_round_order_waiting() != Some(order.expected.source)
                || !original_owner_decision
                    && order.expected.access != PrivateRoundAccess::FirstThreeOrder)
        {
            return Err(RuleError::DecisionRequired);
        }
        let decision_player = if original_owner_decision {
            order.expected.source.physical().owner
        } else {
            order.expected.source.user()
        };
        if player != decision_player
            || self.private_round_observation(player).as_ref() != Some(&order.expected)
        {
            return Err(RuleError::InvalidDecision(
                "private future round source or schedule changed".into(),
            ));
        }
        if order.expected.access == PrivateRoundAccess::FirstThreeOrder
            && self.private_round_order_waiting() != Some(order.expected.source)
        {
            return Err(RuleError::InvalidDecision(
                "on-play round ordering is no longer available".into(),
            ));
        }
        let schedule = permuted_schedule(
            &order.expected.schedule,
            &order.positions,
            order.expected.access,
        )
        .ok_or_else(|| {
            RuleError::InvalidDecision(
                "future rounds require a complete permitted permutation".into(),
            )
        })?;
        if matches!(
            order.expected.source,
            crate::occupation_sources::RuleSource::Borrowed { .. }
        ) && !original_owner_decision
        {
            let operation = self.operation("private-round-order-request", None)?;
            self.state.lifecycle.push_front(rounds::LifecycleStep::new(
                self.state.phase,
                self.state.round,
                &operation,
                None,
                Some(order.expected.source.physical().owner),
                rounds::LifecycleEffect::AwaitBorrowedPrivateRoundOrder {
                    order: order.clone(),
                    resume_player: self.state.current_player,
                },
            ));
            self.undo = None;
            self.refresh_lifecycle_state();
            return Ok(());
        }
        for card in schedule {
            self.round_order[usize::from(card.round - 1)] = card.space;
        }
        if original_owner_decision {
            let marker = self
                .state
                .lifecycle
                .pop_front()
                .expect("live owner decision");
            let rounds::LifecycleEffect::AwaitBorrowedPrivateRoundOrder { resume_player, .. } =
                marker.effect
            else {
                unreachable!()
            };
            self.state.current_player = resume_player;
            self.refresh_lifecycle_state();
        }
        if order.expected.access == PrivateRoundAccess::FirstThreeOrder {
            self.state.lifecycle.pop_front();
            self.state.private_round_view = Some(PrivateRoundView {
                source: order.expected.source,
                access: PrivateRoundAccess::TopCard,
            });
            self.refresh_lifecycle_state();
        }
        self.undo = None;
        Ok(())
    }
}
