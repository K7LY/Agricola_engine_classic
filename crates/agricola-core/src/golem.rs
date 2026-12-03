//! A paid round entitlement repeats a real action, never a worker placement.
//! Feasibility projects the ordinary resolver on a private clone so house,
//! card-payment and occupation rules keep one implementation.
use crate::{
    card_table::CardPlayHistory, rounds::LifecycleEffect, stored_goods::StoredGoodChange, *,
};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatStage {
    First,
    Second,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GolemRepeat {
    pub source: CardPlayHistory,
    pub fuel_event_id: u64,
    pub player: usize,
    pub person: WorkerIdentity,
    pub work_turn_event_id: u64,
    pub worker_event_id: u64,
    pub first_action_event_id: u64,
    pub stage: RepeatStage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RepeatProjection {
    known_cards: [BTreeSet<CardId>; PLAYER_COUNT],
    forced_occupation: Option<CardId>,
}
pub(crate) fn paid_golem_clay(fact: &CardPlayFact) -> u32 {
    if fact.card == CardId::Golem && fact.result.is_some() {
        fact.payment.get(&Good::Clay).copied().unwrap_or(0).min(2)
    } else {
        0
    }
}
impl Game {
    pub(crate) fn golem_paid_clay(&self, source: CardPlayHistory) -> u32 {
        self.state
            .trace
            .iter()
            .find(|event| {
                event.actor == source.owner
                    && event.stage == Stage::CardBody
                    && event
                        .operation
                        .as_ref()
                        .is_some_and(|op| op.event_id == source.event_id)
            })
            .and_then(|event| event.card.as_ref())
            .map_or(0, paid_golem_clay)
    }
    pub(crate) fn golem_fuel_due(&self, source: CardPlayHistory) -> bool {
        source.card == CardId::Golem
            && self.state.card_table.effect_is_active(source.card)
            && self.state.round > source.round
            && u32::from(self.state.round - source.round) <= self.golem_paid_clay(source)
            && self.stored_good_remaining(source, Good::Clay) > 0
            && !self.state.lifecycle_trace.iter().any(|event| {
                event.round == self.state.round
                    && event.boundary.is_none()
                    && matches!(event.result,
                        Some(LifecycleResult::StoredGoodChange {
                            source: actual,
                            change: StoredGoodChange::RoundFuel { .. },
                            ..
                        }) if actual == source)
            })
    }
    pub(crate) fn queue_golem_round_fuel(
        &mut self,
        queue: &mut VecDeque<LifecycleStep>,
        round: &OperationRef,
    ) -> Result<(), RuleError> {
        for player in 0..PLAYER_COUNT {
            let Some(source) = self
                .stored_good_source(player, CardId::Golem)
                .filter(|source| self.golem_fuel_due(*source))
            else {
                continue;
            };
            let operation = self.operation("goods-pay", Some(round.event_id))?;
            let first = queue.len();
            Self::queue_operation(
                queue,
                Phase::RoundStart,
                self.state.round,
                &operation,
                Some(player),
                LifecycleEffect::ChangeStoredGood {
                    source,
                    good: Good::Clay,
                    amount: 1,
                    change: StoredGoodChange::RoundFuel {
                        round_event_id: round.event_id,
                    },
                },
            );
            for step in queue.iter_mut().skip(first) {
                step.event.subject = Some(LifecycleSubject::StoredGoodPayment {
                    source,
                    good: Good::Clay,
                    amount: 1,
                    from: GoodsSource::CardStock {
                        card: source.card,
                        activation_event_id: source.event_id,
                    },
                    to: GoodsSource::GeneralStock,
                });
            }
        }
        Ok(())
    }
    fn golem_entitlement(&self, player: usize) -> Option<(CardPlayHistory, u64)> {
        self.state.lifecycle_trace.iter().find_map(|event| {
            if event.round != self.state.round || event.boundary.is_some() {
                return None;
            }
            let Some(LifecycleResult::StoredGoodChange {
                source,
                good: Good::Clay,
                amount: 1,
                change: StoredGoodChange::RoundFuel { round_event_id },
            }) = event.result
            else {
                return None;
            };
            (source.owner == player
                && source.card == CardId::Golem
                && round_event_id == self.state.round_context.round_id)
                .then_some((source, event.operation.event_id))
        })
    }
    pub(crate) fn golem_first_repeat(
        &self,
        player: usize,
        worker: WorkerRef,
    ) -> Option<GolemRepeat> {
        let placed = self
            .state
            .trace
            .iter()
            .skip(self.state.round_context.work_trace_start)
            .any(|event| event.actor == player && event.stage == Stage::WorkerPlaceBody)
            || self.state.lifecycle_trace.iter().any(|event| {
                event.round == self.state.round
                    && event.actor == Some(player)
                    && event.boundary.is_none()
                    && matches!(
                        event.result,
                        Some(LifecycleResult::CardWorkerPlacement { .. })
                    )
            });
        if placed {
            return None;
        }
        let (source, fuel_event_id) = self.golem_entitlement(player)?;
        Some(GolemRepeat {
            source,
            fuel_event_id,
            player,
            person: self.worker_identity(player, worker)?,
            work_turn_event_id: 0,
            worker_event_id: 0,
            first_action_event_id: 0,
            stage: RepeatStage::First,
        })
    }
    fn validate_golem_entitlement(&self, repeat: &GolemRepeat) -> Result<(), RuleError> {
        // The successful payment earns this round even if the card is legally
        // returned later; current ownership is checked at the fuel Body only.
        let valid = repeat.player == repeat.source.owner
            && self.golem_entitlement(repeat.player) == Some((repeat.source, repeat.fuel_event_id));
        if !valid {
            return Err(RuleError::InvalidDecision(
                "Golem repeat lost its successful round payment".into(),
            ));
        }
        Ok(())
    }
    fn validate_golem_person(&self, repeat: &GolemRepeat, space: &str) -> Result<(), RuleError> {
        self.validate_golem_entitlement(repeat)?;
        let worker = self
            .resolve_worker_identity(repeat.player, repeat.person)
            .ok_or_else(|| RuleError::InvalidDecision("Golem person changed".into()))?;
        let placed = self
            .state
            .trace
            .iter()
            .skip(self.state.round_context.work_trace_start)
            .any(|event| {
                event.actor == repeat.player
                    && event.space == space
                    && event.stage == Stage::WorkerPlaceBody
                    && event.work_turn.event_id == repeat.work_turn_event_id
                    && event.operation.as_ref().is_some_and(|operation| {
                        operation.event_id == repeat.worker_event_id
                            && operation.parent_event_id == Some(repeat.work_turn_event_id)
                    })
                    && event
                        .action_use
                        .as_ref()
                        .and_then(|fact| fact.placement)
                        .is_some_and(|placement| placement.worker == worker)
            });
        if !placed
            || self.state.players[repeat.player]
                .person_location(worker)
                .and_then(|location| location.as_deref())
                != Some(space)
        {
            return Err(RuleError::InvalidDecision(
                "Golem repeat lost its physical placement".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn validate_golem_pending(&self, pending: &Pending) -> Result<(), RuleError> {
        let Some(repeat) = pending.golem_repeat else {
            return Ok(());
        };
        self.validate_golem_entitlement(&repeat)?;
        if pending.player != repeat.player
            || self.worker_identity(pending.player, pending.worker) != Some(repeat.person)
            || pending.work_turn_event_id != repeat.work_turn_event_id
            || pending.worker_event_id != repeat.worker_event_id
            || (repeat.stage == RepeatStage::First
                && pending.action_event_id != repeat.first_action_event_id)
            || (repeat.stage == RepeatStage::Second
                && pending.action_event_id == repeat.first_action_event_id)
        {
            return Err(RuleError::InvalidDecision(
                "Golem action identity changed".into(),
            ));
        }
        if (repeat.stage == RepeatStage::First
            && !matches!(
                pending.stage,
                Stage::WorkerPlaceBefore | Stage::WorkerPlaceBody
            ))
            || (repeat.stage == RepeatStage::Second && pending.stage == Stage::ActionUseBefore)
        {
            self.validate_golem_person(&repeat, &pending.space)?;
        }
        Ok(())
    }
    pub(crate) fn begin_golem_second_action(&mut self, pending: Pending) -> Result<(), RuleError> {
        let mut repeat = pending.golem_repeat.expect("first repeat continuation");
        self.validate_golem_person(&repeat, &pending.space)?;
        if repeat.stage != RepeatStage::First
            || pending.player != repeat.player
            || self.worker_identity(pending.player, pending.worker) != Some(repeat.person)
            || pending.work_turn_event_id != repeat.work_turn_event_id
            || pending.worker_event_id != repeat.worker_event_id
            || pending.action_event_id != repeat.first_action_event_id
        {
            return Err(RuleError::InvalidDecision(
                "Golem first action changed".into(),
            ));
        }
        repeat.stage = RepeatStage::Second;
        let operation = self.operation("action-space-refill", Some(pending.action_event_id))?;
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(pending.player),
            LifecycleEffect::RefillGolemAction {
                repeat,
                space: pending.space.clone(),
            },
        );
        for step in &mut queue {
            step.event.action_cause = pending.action_cause();
            step.event.subject = Some(LifecycleSubject::GolemRefill {
                repeat,
                space: pending.space.clone(),
            });
        }
        // The second bundle snapshot is built after the refill Body, not here.
        queue.push_back(LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &operation,
            None,
            Some(pending.player),
            LifecycleEffect::BeginGolemSecondAction {
                repeat,
                first: Box::new(pending),
            },
        ));
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn begin_refilled_golem_action(
        &mut self,
        repeat: GolemRepeat,
        first: Pending,
    ) -> Result<(), RuleError> {
        self.validate_golem_person(&repeat, &first.space)?;
        let actual_refill = self.state.lifecycle_trace.iter().any(|event| {
            event.round == self.state.round
                && event.actor == Some(repeat.player)
                && event.boundary.is_none()
                && event.operation.parent_event_id == Some(repeat.first_action_event_id)
                && matches!(&event.result,
                    Some(LifecycleResult::GolemRefill { repeat: actual, space, .. })
                        if *actual == repeat && *space == first.space)
        });
        if !actual_refill
            || repeat.stage != RepeatStage::Second
            || first.player != repeat.player
            || self.worker_identity(first.player, first.worker) != Some(repeat.person)
            || first.work_turn_event_id != repeat.work_turn_event_id
            || first.worker_event_id != repeat.worker_event_id
            || first.action_event_id != repeat.first_action_event_id
        {
            return Err(RuleError::InvalidDecision(
                "Golem action requires its successful refill".into(),
            ));
        }
        let space = self
            .state
            .spaces
            .iter()
            .find(|space| space.id == first.space)
            .cloned()
            .ok_or_else(|| RuleError::UnknownSpace(first.space.clone()))?;
        let fee = self.action_space_fee(first.player, &first.space)?;
        let placement = first.action_use.placement;
        self.begin_action_resolution(
            WorkerPlacement {
                player: first.player,
                worker: first.worker,
            },
            space,
            None,
            fee,
            first.completion,
            Some(repeat),
            None,
        )?;
        // Both uses belong to the successful original placement. Only the
        // first use emits the placement operation and pays for access.
        let second = self.state.pending.as_mut().expect("second Golem action");
        second.action_use.placement = placement;
        second.suspended_pending = first.suspended_pending;
        second.suspended_lifecycle = first.suspended_lifecycle;
        Ok(())
    }
    pub(crate) fn refill_golem_action(
        &mut self,
        repeat: &GolemRepeat,
        space: &str,
    ) -> Result<Inventory, RuleError> {
        self.validate_golem_person(repeat, space)?;
        if repeat.stage != RepeatStage::Second
            || self.state.lifecycle_trace.iter().any(|event| {
                event.boundary.is_none()
                    && matches!(&event.result,
                        Some(LifecycleResult::GolemRefill { repeat: actual, .. })
                            if actual.first_action_event_id == repeat.first_action_event_id)
            })
            || !self.state.trace.iter().any(|event| {
                event.actor == repeat.player
                    && event.space == space
                    && event.stage == Stage::ActionUseEnd
                    && event.operation.as_ref().is_some_and(|op| {
                        op.event_id == repeat.first_action_event_id
                            && op.parent_event_id == Some(repeat.work_turn_event_id)
                    })
            })
        {
            return Err(RuleError::InvalidDecision(
                "Golem refill lost its completed original action".into(),
            ));
        }
        let target = self
            .state
            .spaces
            .iter_mut()
            .find(|action| action.id == space)
            .ok_or_else(|| RuleError::UnknownSpace(space.into()))?;
        let refill = target.refill.clone();
        for (&good, &amount) in &refill {
            target
                .accumulation
                .get(&good)
                .copied()
                .unwrap_or(0)
                .checked_add(amount)
                .ok_or_else(|| RuleError::InvalidDecision("Golem refill overflow".into()))?;
        }
        add_goods(&mut target.accumulation, &refill);
        Ok(refill)
    }
    fn first_repeat_pending(&self) -> bool {
        let mut pending = self.state.pending.as_ref();
        while let Some(action) = pending {
            if let Some(repeat) = action.golem_repeat {
                return repeat.stage == RepeatStage::First;
            }
            pending = action.suspended_pending.as_deref();
        }
        self.golem_repeat_continuation_waiting()
    }
    pub(crate) fn golem_first_choice_needs_check(&self, command: &Command) -> bool {
        self.first_repeat_pending()
            && !matches!(
                command,
                Command::Advance
                    | Command::Undo { .. }
                    | Command::InspectFutureRounds { .. }
                    | Command::ReorderFutureRounds { .. }
            )
    }
    fn repeat_projection(&self) -> Self {
        let mut projected = self.clone();
        projected.repeat_projection = Some(RepeatProjection {
            known_cards: std::array::from_fn(|player| {
                let mut known: BTreeSet<_> = self
                    .state
                    .card_table
                    .hand(player)
                    .expect("known player")
                    .iter()
                    .copied()
                    .collect();
                if let Some(cards) = self
                    .governor_observation(player)
                    .and_then(|observation| observation.cards)
                {
                    known.extend(cards);
                }
                known
            }),
            forced_occupation: None,
        });
        projected.ledger.clear();
        projected.undo = None;
        projected
    }

    fn golem_projection_card_known(&self, player: usize, card: CardId) -> bool {
        self.repeat_projection.as_ref().is_none_or(|projection| {
            cards::metadata(card).kind == cards::CardKind::MajorImprovement
                || projection.known_cards[player].contains(&card)
        })
    }

    fn golem_projection_command_known(&self, command: &Command) -> bool {
        match command {
            Command::ChooseCard { player, card, .. } => {
                self.golem_projection_card_known(*player, *card)
            }
            Command::ChooseGovernor {
                player,
                choice: crate::governor::GovernorChoice::Play { position, .. },
            } => self
                .governor_grant()
                .filter(|(owner, _, _)| owner == player)
                .and_then(|(_, _, cards)| cards.get(usize::from(*position)))
                .is_some_and(|&card| self.golem_projection_card_known(*player, card)),
            Command::ChooseEffect {
                player,
                key: BoundaryKey::HandAbility { card, .. },
            }
            | Command::ChooseEffectOption {
                player,
                key: BoundaryKey::HandAbility { card, .. },
                ..
            } => self.golem_projection_card_known(*player, *card),
            _ => true,
        }
    }

    pub(crate) fn golem_projection_occupation_outcome(
        &self,
        candidates: &[CardId],
        drawn: CardId,
    ) -> Result<CardId, RuleError> {
        let forced = self
            .repeat_projection
            .as_ref()
            .and_then(|projection| projection.forced_occupation);
        match forced {
            Some(card) if candidates.contains(&card) => Ok(card),
            Some(_) => Err(RuleError::InvalidDecision(
                "projection occupation changed".into(),
            )),
            None => Ok(drawn),
        }
    }

    fn golem_projection_random_outcomes(&self) -> Option<(usize, Vec<CardId>)> {
        let projection = self.repeat_projection.as_ref()?;
        if projection.forced_occupation.is_some() {
            return None;
        }
        let step = self.state.lifecycle.front()?;
        if step.event.boundary.is_some() {
            return None;
        }
        match &step.effect {
            LifecycleEffect::DrawRandomOccupation {
                player, candidates, ..
            } => Some((*player, candidates.clone())),
            LifecycleEffect::SelectOccupationReplacement {
                player,
                original,
                card: None,
                ..
            } => Some((
                *player,
                self.random_replacement_candidates(*player, *original),
            )),
            _ => None,
        }
    }

    fn golem_projection_all_random_outcomes_finish(
        &self,
        player: usize,
        candidates: Vec<CardId>,
    ) -> bool {
        // A seeded future draw cannot prove a compulsory action. Every known
        // physical outcome must admit a continuation; future hidden cards
        // remain unusable until a real draw has disclosed them.
        !candidates.is_empty()
            && candidates
                .iter()
                .all(|&card| self.golem_projection_card_known(player, card))
            && candidates.into_iter().all(|card| {
                let mut branch = self.clone();
                branch
                    .repeat_projection
                    .as_mut()
                    .expect("projection context")
                    .forced_occupation = Some(card);
                if branch
                    .execute(
                        "golem-projection-draw",
                        &Command::Advance,
                        CommandSource::Bot,
                    )
                    .is_err()
                {
                    return false;
                }
                branch
                    .repeat_projection
                    .as_mut()
                    .expect("projection context")
                    .forced_occupation = None;
                branch.golem_projection_can_finish()
            })
    }
    pub(crate) fn golem_placement_is_legal(
        &self,
        player: usize,
        worker: WorkerRef,
        space: &str,
    ) -> bool {
        if self.golem_first_repeat(player, worker).is_none() {
            return true;
        }
        let mut projected = self.repeat_projection();
        projected.place(player, worker, space).is_ok() && projected.golem_projection_can_finish()
    }
    pub(crate) fn golem_choice_preserves_repeat(&self, command: &Command) -> bool {
        let mut projected = self.repeat_projection();
        projected
            .execute("golem-projection-choice", command, CommandSource::Bot)
            .is_ok()
            && projected.golem_projection_can_finish()
    }
    fn golem_projection_candidates(&self) -> Vec<Command> {
        if self.state.pending.is_none() && self.state.lifecycle.is_empty() {
            return Vec::new();
        }
        let mut actions = self.legal_actions();
        if let Some(timing) = self.timing_observation() {
            actions.retain(|command| match command {
                Command::ChooseEffect { key, .. } | Command::ChooseEffectOption { key, .. } => {
                    timing.choices.iter().any(|choice| {
                        choice.key == *key
                            && (choice.execution == abilities::Execution::Mandatory
                                || self.timing_effect_in_flight(*key)
                                || matches!(choice.effect, TimingEffect::BorrowOccupation { .. })
                                || matches!(key, BoundaryKey::BorrowedAbility { .. }))
                    })
                }
                Command::FinishTiming { .. } | Command::Advance => true,
                Command::ConvertRaw { .. }
                | Command::ConvertCard { .. }
                | Command::ConvertCardBatch { .. } => true,
                _ => false,
            });
        }
        actions.retain(|command| {
            self.golem_projection_command_known(command)
                && !matches!(
                    command,
                    Command::Place { .. }
                        | Command::PlaceGuest { .. }
                        | Command::PlaceReedHut { .. }
                        | Command::PlacePersonOnCard { .. }
                        | Command::MoveFamily { .. }
                        | Command::MovePerson { .. }
                        | Command::Undo { .. }
                        | Command::InspectFutureRounds { .. }
                )
        });
        actions
    }

    fn golem_projection_can_finish(mut self) -> bool {
        struct Alternatives {
            game: Game,
            controls: Vec<Command>,
            next_control: usize,
            remaining: Option<std::vec::IntoIter<Command>>,
        }
        let mut alternatives: Vec<Alternatives> = Vec::new();
        loop {
            if self.state.lifecycle.is_empty()
                && self.state.pending.as_ref().is_some_and(|pending| {
                    pending.stage == Stage::Handoff
                        && pending
                            .golem_repeat
                            .is_some_and(|repeat| repeat.stage == RepeatStage::Second)
                })
            {
                return true;
            }
            let mut controls = vec![Command::Advance];
            if let Some(player) = self.state.current_player {
                controls.push(Command::FinishTiming { player });
            }
            if let Some(pending) = &self.state.pending {
                controls.push(Command::FinishAction {
                    player: pending.player,
                });
                if pending.stage == Stage::ActionChoice
                    && pending.space == "build_rooms_or_stables"
                    && pending.granted_action.is_none()
                {
                    for plan in self.state.players[pending.player].farm.legal_single_plans() {
                        if let crate::farm::FarmPlan::Build { rooms, .. } = &plan {
                            controls.push(Command::ChooseFarm {
                                wood_substitution: None,
                                player: pending.player,
                                room_costs: vec![cards::RoomCostChoice::Ordinary; rooms.len()],
                                plan,
                                renovation_cost: None,
                                wood_carver: None,
                                decline_hedge_keeper: false,
                                construction_payment: None,
                            });
                        }
                    }
                }
                if pending.stage == Stage::ActionChoice
                    && pending.space == "fences"
                    && pending.granted_action.is_none()
                {
                    let farm = &self.state.players[pending.player].farm;
                    // A concrete small enclosure can witness compulsory
                    // fencing without enumerating every farm partition.
                    // The ordinary command still validates its plan, costs,
                    // reactions, and the complete second use.
                    for cell in farm.unused_cells() {
                        let mut edges: Vec<_> = cell
                            .edges()
                            .into_iter()
                            .filter(|edge| !farm.fences().contains(edge))
                            .collect();
                        edges.sort();
                        if !edges.is_empty() {
                            controls.push(Command::ChooseFarm {
                                wood_substitution: None,
                                player: pending.player,
                                plan: crate::farm::FarmPlan::Fence { edges },
                                room_costs: vec![],
                                renovation_cost: None,
                                wood_carver: None,
                                decline_hedge_keeper: false,
                                construction_payment: None,
                            });
                        }
                    }
                }
            }
            alternatives.push(Alternatives {
                game: self,
                controls,
                next_control: 0,
                remaining: None,
            });
            loop {
                let Some(alternative) = alternatives.last_mut() else {
                    return false;
                };
                // A valid control continuation often proves both uses without
                // enumerating optional farm purchases or conversion plans.
                // Keep its original state so an unfunded later use can still
                // backtrack to every ordinary alternative at this boundary.
                let command =
                    if let Some(command) = alternative.controls.get(alternative.next_control) {
                        alternative.next_control += 1;
                        Some(command.clone())
                    } else {
                        if alternative.remaining.is_none() {
                            let mut actions = alternative.game.golem_projection_candidates();
                            actions.retain(|command| !alternative.controls.contains(command));
                            alternative.remaining = Some(actions.into_iter());
                        }
                        alternative
                            .remaining
                            .as_mut()
                            .expect("ordinary alternatives")
                            .next()
                    };
                if let Some(command) = command {
                    if command == Command::Advance
                        && let Some((player, candidates)) =
                            alternative.game.golem_projection_random_outcomes()
                    {
                        if alternative
                            .game
                            .golem_projection_all_random_outcomes_finish(player, candidates)
                        {
                            return true;
                        }
                        continue;
                    }
                    let mut branch = alternative.game.clone();
                    if branch
                        .execute("golem-projection", &command, CommandSource::Bot)
                        .is_ok()
                    {
                        self = branch;
                        break;
                    }
                } else {
                    alternatives.pop();
                }
            }
        }
    }
}
