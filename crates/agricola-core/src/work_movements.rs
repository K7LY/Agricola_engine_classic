//! End-work movement freezes eligible people and evaluates destinations live.
use crate::{
    ActionBranch, Boundary, Command, Game, Good, ImplementationStatus, Pending, PendingCompletion,
    RuleError, Stage, WorkerPlacement, WorkerRef, cards::CardId,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MovementOrigin {
    TravelingPlayers,
    CropSeeds,
    Fishing,
    Plowing,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MovementLimit {
    EachPerson,
    OnePerson,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MovementDestinations {
    Spaces { spaces: &'static [&'static str] },
    WoodAccumulation,
    OriginallyFreeAction,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct EndWorkMovementRule {
    pub origin: MovementOrigin,
    pub destinations: MovementDestinations,
    pub limit: MovementLimit,
    pub post_activation_placement: bool,
    pub allow_foreign_occupied: bool,
    pub food_cost: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wood_cost: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maximum_total_uses: Option<u8>,
}
impl EndWorkMovementRule {
    pub(crate) fn payment(self) -> crate::Inventory {
        crate::goods(&[
            (crate::Good::Food, self.food_cost),
            (crate::Good::Wood, self.wood_cost.unwrap_or_default()),
        ])
    }
}
pub fn movement_rule(card: CardId) -> Option<EndWorkMovementRule> {
    match card {
        CardId::Acrobat => Some(EndWorkMovementRule {
            origin: MovementOrigin::TravelingPlayers,
            destinations: MovementDestinations::Spaces {
                spaces: &["grain_seeds", "plow_field", "plow_and_sow"],
            },
            limit: MovementLimit::EachPerson,
            post_activation_placement: true,
            allow_foreign_occupied: false,
            food_cost: 0,
            wood_cost: None,
            maximum_total_uses: None,
        }),
        CardId::Countryman => Some(EndWorkMovementRule {
            origin: MovementOrigin::CropSeeds,
            destinations: MovementDestinations::Spaces {
                spaces: &["sow_and_bake", "plow_and_sow"],
            },
            limit: MovementLimit::OnePerson,
            post_activation_placement: false,
            allow_foreign_occupied: true,
            food_cost: 0,
            wood_cost: None,
            maximum_total_uses: None,
        }),
        CardId::PondWatchman => Some(EndWorkMovementRule {
            origin: MovementOrigin::Fishing,
            destinations: MovementDestinations::WoodAccumulation,
            limit: MovementLimit::OnePerson,
            post_activation_placement: false,
            allow_foreign_occupied: false,
            food_cost: 1,
            wood_cost: None,
            maximum_total_uses: None,
        }),
        CardId::ForestFarmer => Some(EndWorkMovementRule {
            origin: MovementOrigin::Plowing,
            destinations: MovementDestinations::OriginallyFreeAction,
            limit: MovementLimit::OnePerson,
            post_activation_placement: false,
            allow_foreign_occupied: false,
            food_cost: 0,
            wood_cost: Some(1),
            maximum_total_uses: Some(3),
        }),
        _ => None,
    }
}
fn origin_matches(rule: EndWorkMovementRule, space: &str, branches: &[ActionBranch]) -> bool {
    match rule.origin {
        MovementOrigin::TravelingPlayers => {
            space == "traveling_players"
                || (space == "p5_build_room_or_traveling_players"
                    && branches.contains(&ActionBranch::TravelingPlayers))
        }
        MovementOrigin::CropSeeds => matches!(space, "grain_seeds" | "vegetable"),
        MovementOrigin::Fishing => space == "fishing",
        MovementOrigin::Plowing => matches!(space, "plow_field" | "plow_and_sow"),
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegularPlacementSnapshot {
    pub player: usize,
    pub occupants: BTreeMap<String, Vec<WorkerPlacement>>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkMovementClaim {
    pub player: usize,
    pub worker: usize,
    pub source: crate::occupation_sources::RuleSource,
    pub from: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkMovementWindow {
    pub last_placement: RegularPlacementSnapshot,
    pub claims: Vec<WorkMovementClaim>,
    pub owner_order: Vec<usize>,
    pub owner_index: usize,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkMovementPhase {
    Awaiting {
        last_placement: Option<RegularPlacementSnapshot>,
    },
    Active {
        window: WorkMovementWindow,
    },
    Complete {},
}
impl Default for WorkMovementPhase {
    fn default() -> Self {
        Self::Awaiting {
            last_placement: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerMovementFact {
    pub source: crate::occupation_sources::RuleSource,
    pub work_phase_event_id: u64,
    pub worker: usize,
    pub from: String,
    pub to: String,
}

impl Game {
    pub(crate) fn capture_regular_placement(&mut self, player: usize) {
        let occupants = self
            .state
            .spaces
            .iter()
            .map(|space| (space.id.clone(), self.space_occupants(&space.id)))
            .collect();
        self.state.round_context.work_movements = WorkMovementPhase::Awaiting {
            last_placement: Some(RegularPlacementSnapshot { player, occupants }),
        };
    }
    pub(crate) fn open_work_movements(&mut self) {
        if self.active_work_movement_window().is_some() {
            self.resume_work_movements();
            return;
        }
        let WorkMovementPhase::Awaiting {
            last_placement: Some(snapshot),
        } = &self.state.round_context.work_movements
        else {
            return;
        };
        let snapshot = snapshot.clone();
        let trace_start = self.state.round_context.work_trace_start;
        let current_work = &self.state.trace[trace_start..];
        let mut claims = Vec::new();
        for player in 0..self.state.players.len() {
            for &source in &self
                .state
                .card_table
                .rule_cards(player)
                .expect("known player")
            {
                let Some(rule) = movement_rule(source) else {
                    continue;
                };
                let qualified = self
                    .state
                    .card_table
                    .rule_source(player, source)
                    .expect("live movement source");
                let activation = qualified.physical();
                let activation_position = self.state.trace.iter().position(|entry| {
                    entry.stage == Stage::CardBody
                        && entry.operation.as_ref().is_some_and(|operation| {
                            operation.event_id == activation.activation_event_id
                        })
                });
                for entry in current_work
                    .iter()
                    .filter(|entry| entry.stage == Stage::ActionUseAfter && entry.actor == player)
                {
                    let Some(use_fact) = &entry.action_use else {
                        continue;
                    };
                    let Some(crate::WorkerPlacementFact {
                        worker: WorkerRef::Family { index },
                        ..
                    }) = use_fact.placement
                    else {
                        continue;
                    };
                    if !origin_matches(rule, &entry.space, &use_fact.completed_branches)
                        || self.state.players[player]
                            .workers
                            .get(index)
                            .and_then(|location| location.as_deref())
                            != Some(entry.space.as_str())
                        || self.state.players[player].newborns.contains(&index)
                    {
                        continue;
                    }
                    let placement_position = current_work
                        .iter()
                        .position(|placement| {
                            placement.stage == Stage::WorkerPlaceBody
                                && placement.actor == player
                                && placement.work_turn.event_id == entry.work_turn.event_id
                        })
                        .map(|index| index + trace_start);
                    if rule.post_activation_placement
                        && matches!(
                            qualified,
                            crate::occupation_sources::RuleSource::Physical { .. }
                        )
                        && !matches!((activation_position,placement_position),(Some(activation),Some(placement)) if activation<placement)
                    {
                        continue;
                    }
                    let claim = WorkMovementClaim {
                        player,
                        worker: index,
                        source: qualified,
                        from: entry.space.clone(),
                    };
                    if !claims.contains(&claim) {
                        claims.push(claim);
                    }
                }
            }
        }
        let first = if claims
            .iter()
            .any(|claim| claim.source.card() == CardId::ForestFarmer)
        {
            snapshot.player + 1
        } else {
            self.state.round_starting_player
        };
        let owner_order = (0..self.state.players.len())
            .map(|offset| (first + offset) % self.state.players.len())
            .collect();
        self.state.round_context.work_movements = WorkMovementPhase::Active {
            window: WorkMovementWindow {
                last_placement: snapshot,
                claims,
                owner_order,
                owner_index: 0,
            },
        };
        self.resume_work_movements();
    }
    pub(crate) fn active_work_movement_window(&self) -> Option<&WorkMovementWindow> {
        match &self.state.round_context.work_movements {
            WorkMovementPhase::Active { window } => Some(window),
            _ => None,
        }
    }
    fn movement_results(
        trace: &[crate::TraceEntry],
    ) -> impl Iterator<Item = (usize, &WorkerMovementFact)> {
        trace
            .iter()
            .filter(|entry| entry.stage == Stage::WorkerMoveBody)
            .filter_map(|entry| {
                let movement = entry.action_use.as_ref()?.movement.as_ref()?;
                Some((entry.actor, movement))
            })
    }
    fn claim_available(&self, claim: &WorkMovementClaim) -> bool {
        let Some(rule) = movement_rule(claim.source.card()) else {
            return false;
        };
        claim.source.user() == claim.player
            && !self.opportunist_final_action_taken(claim.player)
            && self.state.card_table.rule_source_live(claim.source)
            && self.state.players[claim.player]
                .workers
                .get(claim.worker)
                .and_then(|location| location.as_deref())
                == Some(claim.from.as_str())
            && rule.maximum_total_uses.is_none_or(|limit| {
                Self::movement_results(&self.state.trace)
                    .filter(|(_, fact)| fact.source.use_key() == claim.source.use_key())
                    .count()
                    < usize::from(limit)
            })
            && !Self::movement_results(
                &self.state.trace[self.state.round_context.work_trace_start..],
            )
            .any(|(player, fact)| {
                fact.work_phase_event_id == self.state.round_context.work_id
                    && player == claim.player
                    && (fact.worker == claim.worker
                        || (rule.limit == MovementLimit::OnePerson
                            && fact.source.use_key() == claim.source.use_key()))
            })
    }
    fn movement_destination(&self, rule: EndWorkMovementRule, destination: &str) -> bool {
        match rule.destinations {
            MovementDestinations::Spaces { spaces } => spaces.contains(&destination),
            MovementDestinations::OriginallyFreeAction => {
                self.active_work_movement_window().is_some_and(|window| {
                    window
                        .last_placement
                        .occupants
                        .get(destination)
                        .is_some_and(Vec::is_empty)
                })
            }
            MovementDestinations::WoodAccumulation => self.state.spaces.iter().any(|space| {
                space.id == destination
                    && space.refill.get(&crate::Good::Wood).copied().unwrap_or(0) > 0
                    && space
                        .accumulation
                        .get(&crate::Good::Wood)
                        .copied()
                        .unwrap_or(0)
                        > 0
                    && match space.source {
                        crate::action_spaces::ActionSpaceSource::Board => true,
                        crate::action_spaces::ActionSpaceSource::Card { source } => {
                            source.card == CardId::MasterForester
                        }
                    }
            }),
        }
    }
    fn movement_permission(
        &self,
        claim: &WorkMovementClaim,
        destination: &str,
    ) -> Result<Option<crate::stored_goods::PlacementPermission>, RuleError> {
        self.active_work_movement_window()
            .ok_or(RuleError::NoResolutionPending)?;
        let rule = movement_rule(claim.source.card()).expect("registered movement rule");
        if !self.movement_destination(rule, destination)
            || self.claimed_space_used(claim.player, destination)
        {
            return Err(RuleError::OccupiedSpace(destination.into()));
        }
        let occupants = self.space_occupants(destination);
        if !occupants.is_empty() {
            if !rule.allow_foreign_occupied
                || occupants
                    .iter()
                    .any(|occupant| occupant.player == claim.player)
                || destination != "plow_and_sow"
            {
                return Err(RuleError::OccupiedSpace(destination.into()));
            }
            let permission = self.placement_permission(
                claim.player,
                WorkerRef::Family {
                    index: claim.worker,
                },
                destination,
            )?;
            if !matches!(permission,Some(crate::stored_goods::PlacementPermission::SourceAccess(source)) if source.card()==CardId::FieldWarden)
            {
                return Err(RuleError::OccupiedSpace(destination.into()));
            }
            return Ok(permission);
        }
        Ok(None)
    }
    fn movement_structurally_legal(&self, claim: &WorkMovementClaim, destination: &str) -> bool {
        self.claim_available(claim)
            && self.movement_permission(claim, destination).is_ok()
            && self.state.spaces.iter().any(|space| {
                space.id == destination
                    && !matches!(
                        space.implementation,
                        ImplementationStatus::Unsupported { .. }
                    )
            })
            && (self.printed_space_action_available(
                claim.player,
                WorkerRef::Family {
                    index: claim.worker,
                },
                destination,
            ) || self.marked_space_bake_available(claim.player, destination))
    }
    fn movement_payment_available(&self, claim: &WorkMovementClaim, destination: &str) -> bool {
        let rule = movement_rule(claim.source.card()).expect("registered movement rule");
        let Ok(fee) = self.action_space_fee(claim.player, destination) else {
            return false;
        };
        let mut payment = rule.payment();
        if let Some(pending) = self.state.pending.as_ref().filter(|pending| {
            pending.completion
                == PendingCompletion::WorkMovement {
                    source: claim.source,
                }
                && pending.space == destination
        }) && let Some(resource) =
            self.movement_village_school_discount(claim, pending.action_event_id)
        {
            crate::village_school::reduce(&mut payment, resource);
        }
        if let Some(fee) = fee {
            for (&good, &amount) in &fee.goods {
                let Some(total) = payment.get(&good).copied().unwrap_or(0).checked_add(amount)
                else {
                    return false;
                };
                payment.insert(good, total);
            }
        }
        let mut stock = self.state.players[claim.player].inventory.clone();
        if crate::farm_actions::pay_inventory(&mut stock, &payment).is_ok() {
            return self.action_food_ability_payment_available(claim.player, &payment);
        }
        let eligible = self.state.pending.as_ref().map_or_else(
            || {
                self.state
                    .card_table
                    .rule_source(claim.player, CardId::VillageSchool)
                    .is_some()
                    && self
                        .state
                        .card_table
                        .hand(claim.player)
                        .is_ok_and(|hand| !hand.is_empty())
            },
            |pending| {
                self.village_school_source(claim.player, Some(pending), None)
                    .is_some()
            },
        );
        eligible
            && rule.wood_cost.is_some()
            && crate::village_school::fund_one_shortage(
                &self.state.players[claim.player].inventory,
                &payment,
            )
            .is_some()
    }
    fn movement_is_legal(&self, claim: &WorkMovementClaim, destination: &str) -> bool {
        self.movement_structurally_legal(claim, destination)
            && self.movement_payment_available(claim, destination)
    }
    pub(crate) fn work_movement_actions(&self) -> Vec<Command> {
        if (0..crate::PLAYER_COUNT).any(|player| self.has_unplaced_worker(player)) {
            return vec![];
        }
        let Some(window) = self.active_work_movement_window() else {
            return vec![];
        };
        let Some(&player) = window.owner_order.get(window.owner_index) else {
            return vec![];
        };
        let mut actions = Vec::new();
        for claim in window.claims.iter().filter(|claim| claim.player == player) {
            for space in &self.state.spaces {
                if self.movement_is_legal(claim, &space.id) {
                    actions.push(Command::MoveFamily {
                        player,
                        worker: claim.worker,
                        source: claim.source.card(),
                        space: space.id.clone(),
                    });
                }
            }
        }
        actions
    }
    fn movement_payment_recorded(
        &self,
        source: crate::occupation_sources::RuleSource,
        action_event_id: u64,
    ) -> bool {
        let payment = movement_rule(source.card())
            .expect("registered movement rule")
            .payment();
        payment.is_empty() || self.state.lifecycle_trace.iter().filter(|event| {
            event.boundary.is_none()
                && event.operation.target == "goods-pay"
                && event.operation.parent_event_id == Some(action_event_id)
                && matches!(&event.subject, Some(crate::rounds::LifecycleSubject::WorkMovementPayment { source: actual, action_event_id: actual_event }) if *actual == source && *actual_event == action_event_id)
        }).any(|event| {
            let mut expected = payment.clone();
            if self.apply_village_school_discount(source.user(), Some(event.operation.event_id), &mut expected).is_err() {
                return false;
            }
            matches!(&event.result, Some(crate::rounds::LifecycleResult::Payment { goods }) if goods == &expected)
        })
    }
    fn movement_village_school_discount(
        &self,
        claim: &WorkMovementClaim,
        action_event_id: u64,
    ) -> Option<Good> {
        let payment_event = self.state.lifecycle.iter().find_map(|step| {
            if step.event.boundary.is_none()
                && matches!(step.effect, crate::rounds::LifecycleEffect::PayWorkMovement { source, action_event_id: actual }
                    if source == claim.source && actual == action_event_id)
            {
                Some(step.event.operation.event_id)
            } else {
                None
            }
        }).or_else(|| self.state.lifecycle_trace.iter().rev().find_map(|event| {
            (event.boundary == Some(Boundary::Before)
                && matches!(&event.subject, Some(crate::rounds::LifecycleSubject::WorkMovementPayment { source, action_event_id: actual })
                    if *source == claim.source && *actual == action_event_id))
                .then_some(event.operation.event_id)
        }))?;
        self.village_school_discount(claim.player, Some(payment_event))
    }
    fn queue_work_movement_payment(
        &mut self,
        source: crate::occupation_sources::RuleSource,
    ) -> Result<(), RuleError> {
        let payment = movement_rule(source.card())
            .expect("registered movement rule")
            .payment();
        if payment.is_empty() {
            return Ok(());
        }
        let pending = self
            .state
            .pending
            .as_ref()
            .expect("movement action prepared");
        let action_event_id = pending.action_event_id;
        let player = pending.player;
        let cause = pending.action_cause();
        let operation = self.operation("goods-pay", Some(action_event_id))?;
        let mut queue = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            crate::rounds::LifecycleEffect::PayWorkMovement {
                source,
                action_event_id,
            },
        );
        for step in &mut queue {
            if payment.contains_key(&Good::Wood) {
                step.event.action_cause = cause;
            }
            step.event.subject = Some(crate::rounds::LifecycleSubject::WorkMovementPayment {
                source,
                action_event_id,
            });
        }
        self.state.lifecycle.extend(queue);
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn pay_work_movement_body(
        &mut self,
        source: crate::occupation_sources::RuleSource,
        action_event_id: u64,
        operation: &crate::OperationRef,
    ) -> Result<crate::Inventory, RuleError> {
        let pending = self
            .state
            .pending
            .as_ref()
            .ok_or(RuleError::NoResolutionPending)?;
        let claim = self
            .active_work_movement_window()
            .and_then(|window| {
                window.claims.iter().find(|claim| {
                    claim.source == source
                        && claim.player == pending.player
                        && pending.worker
                            == WorkerRef::Family {
                                index: claim.worker,
                            }
                })
            })
            .ok_or_else(|| RuleError::InvalidDecision("stale movement payment claim".into()))?;
        if pending.action_event_id != action_event_id
            || pending.completion != (PendingCompletion::WorkMovement { source })
            || operation.target != "goods-pay"
            || operation.parent_event_id != Some(action_event_id)
            || !self.movement_is_legal(claim, &pending.space)
            || self.movement_payment_recorded(source, action_event_id)
        {
            return Err(RuleError::InvalidDecision(
                "movement payment changed".into(),
            ));
        }
        let mut payment = movement_rule(source.card())
            .expect("registered movement rule")
            .payment();
        self.apply_village_school_discount(source.user(), Some(operation.event_id), &mut payment)?;
        crate::farm_actions::pay_inventory(
            &mut self.state.players[source.user()].inventory,
            &payment,
        )?;
        Ok(payment)
    }
    pub(crate) fn resume_work_movements(&mut self) {
        if let Some(window) = self.active_work_movement_window()
            && let Some(player) = (1..=self.state.players.len())
                .map(|offset| (window.last_placement.player + offset) % self.state.players.len())
                .find(|&player| self.has_unplaced_worker(player))
        {
            let last_placement = window.last_placement.clone();
            self.state.round_context.work_movements = WorkMovementPhase::Awaiting {
                last_placement: Some(last_placement),
            };
            self.state.current_player = Some(player);
            self.state.phase = crate::Phase::Work;
            return;
        }
        loop {
            let Some(window) = self.active_work_movement_window() else {
                return;
            };
            if window.owner_index >= window.owner_order.len() {
                self.state.round_context.work_movements = WorkMovementPhase::Complete {};
                self.state.current_player = None;
                self.state.phase = crate::Phase::WorkPhaseComplete;
                return;
            }
            if !self.work_movement_actions().is_empty() {
                self.state.current_player = Some(window.owner_order[window.owner_index]);
                self.state.phase = crate::Phase::Work;
                return;
            }
            if let WorkMovementPhase::Active { window } =
                &mut self.state.round_context.work_movements
            {
                window.owner_index += 1;
            }
        }
    }
    pub(crate) fn finish_work_movements(&mut self, player: usize) -> Result<(), RuleError> {
        crate::check_player(player)?;
        if self.state.pending.is_some()
            || !self.state.lifecycle.is_empty()
            || (0..crate::PLAYER_COUNT).any(|other| self.has_unplaced_worker(other))
            || self.state.current_player != Some(player)
            || self.active_work_movement_window().is_none()
        {
            return Err(RuleError::InvalidDecision(
                "no movement opportunity for this player".into(),
            ));
        }
        self.begin_attempt(player);
        if let WorkMovementPhase::Active { window } = &mut self.state.round_context.work_movements {
            window.owner_index += 1;
        }
        self.resume_work_movements();
        Ok(())
    }
    pub(crate) fn move_family(
        &mut self,
        player: usize,
        worker: usize,
        source: CardId,
        space: &str,
    ) -> Result<(), RuleError> {
        crate::check_player(player)?;
        if self.state.pending.is_some() || !self.state.lifecycle.is_empty() {
            return Err(RuleError::ResolutionPending);
        }
        if (0..crate::PLAYER_COUNT).any(|other| self.has_unplaced_worker(other))
            || self.state.current_player != Some(player)
        {
            return Err(RuleError::InvalidDecision(
                "not the current movement owner".into(),
            ));
        }
        let claim = self
            .active_work_movement_window()
            .and_then(|window| {
                window.claims.iter().find(|claim| {
                    claim.player == player
                        && claim.worker == worker
                        && claim.source.card() == source
                })
            })
            .cloned()
            .ok_or_else(|| RuleError::InvalidDecision("unknown movement claim".into()))?;
        if !self.movement_is_legal(&claim, space) {
            return Err(RuleError::NoLegalAction(space.into()));
        }
        let permission = self.movement_permission(&claim, space)?;
        let fee = self.action_space_fee(player, space)?;
        let action_space = self
            .state
            .spaces
            .iter()
            .find(|action| action.id == space)
            .expect("qualified destination")
            .clone();
        self.begin_person_action(
            player,
            WorkerRef::Family { index: worker },
            action_space,
            permission,
            fee,
            PendingCompletion::WorkMovement {
                source: claim.source,
            },
        )?;
        self.queue_work_movement_payment(claim.source)
    }
    pub(crate) fn move_family_body(&mut self, pending: &mut Pending) -> Result<(), RuleError> {
        self.validate_early_round_permission(pending)?;
        let PendingCompletion::WorkMovement { source } = pending.completion else {
            return Err(RuleError::InvalidDecision("movement has no source".into()));
        };
        let WorkerRef::Family { index } = pending.worker else {
            return Err(RuleError::InvalidDecision("only family may move".into()));
        };
        let claim = self
            .active_work_movement_window()
            .and_then(|window| {
                window.claims.iter().find(|claim| {
                    claim.player == pending.player
                        && claim.worker == index
                        && claim.source == source
                })
            })
            .cloned()
            .ok_or_else(|| RuleError::InvalidDecision("stale movement claim".into()))?;
        if !self.movement_structurally_legal(&claim, &pending.space)
            || !self.movement_payment_recorded(source, pending.action_event_id)
            || self
                .action_space_fee(pending.player, &pending.space)
                .is_err()
            || self.movement_permission(&claim, &pending.space)? != pending.placement_permission
        {
            return Err(RuleError::NoLegalAction(pending.space.clone()));
        }
        self.state.players[pending.player].workers[index] = Some(pending.space.clone());
        pending.action_use.movement = Some(WorkerMovementFact {
            source,
            work_phase_event_id: self.state.round_context.work_id,
            worker: index,
            from: claim.from,
            to: pending.space.clone(),
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::WorkMovementPhase;
    use serde_json::json;

    #[test]
    fn completed_movement_phase_rejects_extra_fields() {
        let complete = json!({"kind": "complete"});
        let phase: WorkMovementPhase = serde_json::from_value(complete.clone()).unwrap();
        assert_eq!(serde_json::to_value(phase).unwrap(), complete);
        for invalid in [
            json!({"kind": "complete", "window": {}}),
            json!({"kind": "complete", "extra": true}),
        ] {
            assert!(serde_json::from_value::<WorkMovementPhase>(invalid).is_err());
        }
    }
}
