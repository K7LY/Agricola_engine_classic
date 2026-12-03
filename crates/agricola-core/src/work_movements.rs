//! End-work movement freezes eligible people and evaluates destinations live.
use crate::{
    ActionBranch, ActionSpace, Boundary, Command, Game, Good, ImplementationStatus,
    LifecycleResult, Pending, PendingCompletion, RuleError, Stage, WorkerIdentity, WorkerPlacement,
    WorkerRef, cards::CardId,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TravelingPlayersMovement {
    pub from: String,
    pub replacement: Option<WorkerRef>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MovementOrigin {
    TravelingPlayers,
    CropSeeds,
    Fishing,
    ConnectedRoad,
    CardSpace,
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
    ConnectedRoad,
    AnyUnusedSpace,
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
        CardId::UnicycleDriver => Some(EndWorkMovementRule {
            origin: MovementOrigin::ConnectedRoad,
            destinations: MovementDestinations::ConnectedRoad,
            limit: MovementLimit::OnePerson,
            post_activation_placement: false,
            allow_foreign_occupied: false,
            food_cost: 0,
            wood_cost: None,
            maximum_total_uses: None,
        }),
        CardId::Archway => Some(EndWorkMovementRule {
            maximum_total_uses: None,
            wood_cost: None,
            origin: MovementOrigin::CardSpace,
            destinations: MovementDestinations::AnyUnusedSpace,
            limit: MovementLimit::EachPerson,
            post_activation_placement: false,
            allow_foreign_occupied: false,
            food_cost: 0,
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
        MovementOrigin::ConnectedRoad | MovementOrigin::CardSpace => false,
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegularPlacementSnapshot {
    pub player: usize,
    pub occupants: BTreeMap<String, Vec<WorkerPlacement>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MovementPerson {
    Family(usize),
    Other(WorkerIdentity),
}

impl MovementPerson {
    pub(crate) fn new(identity: WorkerIdentity) -> Self {
        match identity {
            WorkerIdentity::Family { index } => Self::Family(index),
            other => Self::Other(other),
        }
    }

    pub(crate) fn identity(self) -> WorkerIdentity {
        match self {
            Self::Family(index) => WorkerIdentity::Family { index },
            Self::Other(person) => person,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkMovementClaim {
    pub player: usize,
    pub worker: MovementPerson,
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
    pub worker: MovementPerson,
    pub from: String,
    pub to: String,
}

impl Game {
    pub(crate) fn row_boat_people(&self, owner: usize) -> Vec<WorkerRef> {
        if self.validate_board_action_access(owner, "fishing").is_err() {
            return Vec::new();
        }
        let player = &self.state.players[owner];
        player.people().into_iter().filter(|&worker| {
            let Some(space) = player.person_location(worker).and_then(|place| place.as_deref()) else {
                return false;
            };
            if space == "fishing" { return false; }
            self.state.trace.iter().skip(self.state.round_context.work_trace_start).any(|e| {
                e.actor == owner && e.stage == Stage::WorkerPlaceBody &&
                    e.action_use.as_ref().and_then(|a| a.placement).is_some_and(|placement| placement.worker == worker)
            }) || self.worker_identity(owner, worker).is_some_and(|identity| self.state.lifecycle_trace.iter().rev()
                .take_while(|event| event.round == self.state.round).any(|event| event.actor == Some(owner) &&
                event.boundary.is_none() && matches!(event.result,Some(crate::LifecycleResult::CardWorkerPlacement { person, .. }) if person == identity)))
        }).collect()
    }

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
            if self.finished_round_placements(player).is_some() {
                continue;
            }
            for &source in &self
                .state
                .card_table
                .rule_cards(player)
                .expect("known player")
            {
                let Some(rule) = movement_rule(source) else {
                    continue;
                };
                if rule.origin == MovementOrigin::CardSpace {
                    continue;
                }
                let qualified = self
                    .state
                    .card_table
                    .rule_source(player, source)
                    .expect("live movement source");
                if rule.origin == MovementOrigin::ConnectedRoad {
                    let actor = &self.state.players[player];
                    if !actor.unicycle_roads.is_empty() {
                        claims.extend(actor.people().into_iter().filter_map(|person| {
                            if matches!(person, WorkerRef::Family { index } if actor.newborns.contains(&index)) {
                                return None;
                            }
                            let from = actor.person_location(person)?.as_ref()?.clone();
                            let worker = MovementPerson::new(self.worker_identity(player, person)?);
                            Some(WorkMovementClaim { player, worker, source: qualified, from })
                        }));
                    }
                    continue;
                }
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
                    let person = use_fact
                        .placement
                        .map(|placement| placement.worker)
                        .or_else(|| {
                            let movement = use_fact.movement.as_ref()?;
                            if movement_rule(movement.source.card()).is_some() {
                                return None;
                            }
                            self.resolve_worker_identity(player, movement.worker.identity())
                        });
                    let Some(WorkerRef::Family { index }) = person else {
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
                        worker: MovementPerson::Family(index),
                        source: qualified,
                        from: entry.space.clone(),
                    };
                    if !claims.contains(&claim) {
                        claims.push(claim);
                    }
                }
            }
        }
        for event in current_work
            .iter()
            .filter(|event| event.stage == Stage::ActionUseAfter)
        {
            let Some(visit) = event
                .action_use
                .as_ref()
                .and_then(|action| action.card_space_visit)
            else {
                continue;
            };
            if !movement_rule(visit.source.card)
                .is_some_and(|rule| rule.origin == MovementOrigin::CardSpace)
            {
                continue;
            }
            let claim = WorkMovementClaim {
                player: event.actor,
                worker: MovementPerson::new(visit.visitor),
                source: visit.source.physical_rule_source(),
                from: event.space.clone(),
            };
            if !claims.contains(&claim) {
                claims.push(claim);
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
        let mut owner_order: Vec<_> = (0..self.state.players.len())
            .map(|offset| (first + offset) % self.state.players.len())
            .collect();
        if claims
            .iter()
            .any(|claim| claim.source.card() == CardId::Archway)
        {
            owner_order.extend_from_within(..);
        }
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
                movement_rule(movement.source.card()).map(|_| (entry.actor, movement))
            })
    }
    fn current_work_movements(&self) -> impl Iterator<Item = (usize, &WorkerMovementFact)> {
        Self::movement_results(&self.state.trace[self.state.round_context.work_trace_start..])
            .filter(|(_, fact)| fact.work_phase_event_id == self.state.round_context.work_id)
    }

    fn claim_available(&self, claim: &WorkMovementClaim) -> bool {
        let Some(rule) = movement_rule(claim.source.card()) else {
            return false;
        };
        (rule.origin == MovementOrigin::CardSpace || claim.source.user() == claim.player)
            && !self.opportunist_final_action_taken(claim.player)
            && self.state.card_table.rule_source_live(claim.source)
            && rule.maximum_total_uses.is_none_or(|limit| {
                Self::movement_results(&self.state.trace)
                    .filter(|(_, fact)| fact.source.use_key() == claim.source.use_key())
                    .count()
                    < usize::from(limit)
            })
            && self.movement_claim_has_origin(claim)
            && !self.current_work_movements().any(|(player, fact)| {
                let same_kind = (claim.source.card() == CardId::UnicycleDriver)
                    == (fact.source.card() == CardId::UnicycleDriver);
                player == claim.player
                    && ((fact.worker == claim.worker && same_kind)
                        || (rule.limit == MovementLimit::OnePerson
                            && fact.source.use_key() == claim.source.use_key()))
            })
    }
    fn movement_claim_has_origin(&self, claim: &WorkMovementClaim) -> bool {
        let Some(location) = self.movement_location(claim) else {
            return false;
        };
        claim.source.card() == CardId::UnicycleDriver
            || location == claim.from
            || self.current_work_movements().any(|(player, fact)| {
                // A road trip can precede a regular movement whose original space qualified.
                player == claim.player
                    && fact.worker == claim.worker
                    && fact.source.card() == CardId::UnicycleDriver
                    && fact.from == claim.from
                    && fact.to == location
            })
    }

    fn movement_location(&self, claim: &WorkMovementClaim) -> Option<&str> {
        let person = self.claim_person(claim)?;
        self.state.players[claim.player]
            .person_location(person)?
            .as_deref()
    }

    fn claim_person(&self, claim: &WorkMovementClaim) -> Option<WorkerRef> {
        self.resolve_worker_identity(claim.player, claim.worker.identity())
    }

    fn movement_destination(
        &self,
        claim: &WorkMovementClaim,
        rule: EndWorkMovementRule,
        destination: &str,
    ) -> bool {
        match rule.destinations {
            MovementDestinations::Spaces { spaces } => spaces.contains(&destination),
            MovementDestinations::AnyUnusedSpace => true,
            MovementDestinations::OriginallyFreeAction => {
                self.active_work_movement_window().is_some_and(|window| {
                    window
                        .last_placement
                        .occupants
                        .get(destination)
                        .is_some_and(Vec::is_empty)
                })
            }
            MovementDestinations::ConnectedRoad => self
                .movement_location(claim)
                .is_some_and(|from| self.has_unicycle_road(claim.player, from, destination)),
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
        self.validate_board_action_access(claim.player, destination)?;
        let rule = movement_rule(claim.source.card()).expect("registered movement rule");
        if !self.movement_destination(claim, rule, destination)
            || self.claimed_space_used(claim.player, destination)
            || self.claim_person(claim).is_some_and(|person| {
                self.caregiver_restricts_space(claim.player, person, destination)
                    || (destination == crate::action_spaces::TINKERER_SPACE
                        && !self
                            .work_person_placements(claim.player)
                            .first()
                            .is_some_and(|(_, first)| *first == person))
            })
        {
            return Err(RuleError::OccupiedSpace(destination.into()));
        }
        let occupants = self.space_occupants(destination);
        if !occupants.is_empty() {
            if claim.source.card() == CardId::Acrobat
                && let Some(permission) = self.hay_rake_access(claim.player, destination)
                && self
                    .work_person_placements(claim.player)
                    .get(2)
                    .is_some_and(|(_, third)| Some(*third) == self.claim_person(claim))
            {
                return Ok(Some(permission));
            }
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
                self.claim_person(claim)
                    .ok_or(RuleError::NoResolutionPending)?,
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
        let Some(person) = self.claim_person(claim) else {
            return false;
        };
        self.claim_available(claim)
            && self.movement_permission(claim, destination).is_ok()
            && self.state.spaces.iter().any(|space| {
                space.id == destination
                    && !matches!(
                        space.implementation,
                        ImplementationStatus::Unsupported { .. }
                    )
            })
            && (self.printed_space_action_available(claim.player, person, destination)
                || self.marked_space_bake_available(claim.player, destination))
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
        let mut actions = Vec::new();
        for claim in self.current_movement_claims(window) {
            let Some(worker) = self.claim_person(claim) else {
                continue;
            };
            for space in &self.state.spaces {
                if self.movement_is_legal(claim, &space.id) {
                    let player = claim.player;
                    let source = claim.source.card();
                    let space = space.id.clone();
                    actions.push(match worker {
                        WorkerRef::Family { index } => Command::MoveFamily {
                            player,
                            worker: index,
                            source,
                            space,
                        },
                        _ => Command::MovePerson {
                            player,
                            worker,
                            source,
                            space,
                        },
                    });
                }
            }
        }
        actions
    }
    fn current_movement_claims<'a>(
        &self,
        window: &'a WorkMovementWindow,
    ) -> impl Iterator<Item = &'a WorkMovementClaim> {
        let player = window.owner_order.get(window.owner_index).copied();
        let terminal_pass = window.owner_index >= self.state.players.len();
        window.claims.iter().filter(move |claim| {
            Some(claim.player) == player
                && (claim.source.card() == CardId::Archway) == terminal_pass
        })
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
                        && self.claim_person(claim) == Some(pending.worker)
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
    fn complete_work_movements(&mut self) {
        self.state.round_context.work_movements = WorkMovementPhase::Complete {};
        self.state.current_player = None;
        self.state.phase = crate::Phase::WorkPhaseComplete;
    }

    pub(crate) fn finish_work_movement_action(
        &mut self,
        source: crate::occupation_sources::RuleSource,
    ) {
        if source.card() == CardId::Archway {
            self.complete_work_movements();
        } else {
            self.resume_work_movements();
        }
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
                self.complete_work_movements();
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
    pub(crate) fn move_person(
        &mut self,
        player: usize,
        worker: WorkerRef,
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
                self.current_movement_claims(window).find(|claim| {
                    self.claim_person(claim) == Some(worker) && claim.source.card() == source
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
            worker,
            action_space,
            permission,
            fee,
            PendingCompletion::WorkMovement {
                source: claim.source,
            },
        )?;
        self.queue_work_movement_payment(claim.source)
    }
    pub(crate) fn traveling_players_movement_origins(
        &self,
        source: crate::occupation_sources::RuleSource,
        action: u64,
    ) -> impl Iterator<Item = (&ActionSpace, WorkerPlacement)> {
        let original = self.state.pending.as_ref().filter(|pending| {
            self.state.phase == crate::Phase::Work
                && pending.player == source.user()
                && pending.action_event_id == action
                && self.state.card_table.rule_source_live(source)
                && (pending.space == "traveling_players"
                    || pending.space == "p5_build_room_or_traveling_players"
                        && pending
                            .action_use
                            .completed_branches
                            .contains(&ActionBranch::TravelingPlayers))
        });
        self.state.spaces.iter().filter_map(move |space| {
            if original?.space == space.id {
                return None;
            }
            let [person] = &self.space_occupants(&space.id)[..] else {
                return None;
            };
            Some((space, person.clone()))
        })
    }

    pub(crate) fn traveling_players_movement_choices(
        &self,
        source: crate::occupation_sources::RuleSource,
        action: u64,
    ) -> Vec<TravelingPlayersMovement> {
        let player = source.user();
        let Some(original) = &self.state.pending else {
            return vec![];
        };
        let replacements = self.state.players[player]
            .people()
            .into_iter()
            .filter(|&worker| self.require_available_person(player, worker).is_ok())
            .collect::<Vec<_>>();
        self.traveling_players_movement_origins(source, action)
            .flat_map(|(space, moved)| {
                let mut choices = vec![TravelingPlayersMovement {
                    from: space.id.clone(),
                    replacement: None,
                }];
                if !replacements.is_empty() {
                    let mut projected = self.clone();
                    *projected.state.players[moved.player]
                        .person_location_mut(moved.worker)
                        .expect("occupied origin") = Some(original.space.clone());
                    choices.extend(
                        replacements
                            .iter()
                            .copied()
                            .filter(|&worker| {
                                projected
                                    .traveling_players_replacement_permitted(player, worker, space)
                            })
                            .map(|worker| TravelingPlayersMovement {
                                from: space.id.clone(),
                                replacement: Some(worker),
                            }),
                    );
                }
                choices
            })
            .collect()
    }

    pub(crate) fn traveling_players_replacement_permitted(
        &self,
        player: usize,
        worker: WorkerRef,
        space: &ActionSpace,
    ) -> bool {
        if !space.implementation.usable()
            || self.require_available_person(player, worker).is_err()
            || self
                .placement_permission(player, worker, &space.id)
                .is_err()
            || self.action_space_fee(player, &space.id).is_err()
            || !(self.printed_space_action_available(player, worker, &space.id)
                || self.marked_space_bake_available(player, &space.id))
        {
            return false;
        }
        if self.golem_first_repeat(player, worker).is_none() {
            return true;
        }
        let mut projected = self.clone();
        projected.state.pending = None;
        projected.state.lifecycle.clear();
        projected.state.current_player = Some(player);
        projected.golem_placement_is_legal(player, worker, &space.id)
    }

    pub(crate) fn flying_housewife_destinations(
        &self,
        source: crate::occupation_sources::RuleSource,
        operation: u64,
    ) -> Vec<String> {
        let Some(original) = self.state.pending.as_ref() else {
            return vec![];
        };
        if original.action_event_id != operation
            || self.flying_housewife_worker(source, original).is_none()
        {
            return vec![];
        }
        self.state
            .spaces
            .iter()
            .filter(|space| {
                self.flying_housewife_destination_ok(original, space)
                    && self
                        .placement_permission(original.player, original.worker, &space.id)
                        .is_ok()
            })
            .map(|space| space.id.clone())
            .collect()
    }

    fn flying_housewife_worker(
        &self,
        source: crate::occupation_sources::RuleSource,
        original: &Pending,
    ) -> Option<usize> {
        let WorkerRef::Family { index } = original.worker else {
            return None;
        };
        let player = original.player;
        if source.card() != CardId::FlyingHousewife
            || source.user() != player
            || !self.state.card_table.rule_source_live(source)
            || original.space != "family_growth_then_minor"
            || original.action_use.placement.is_none()
            || !matches!(
                original.completion,
                PendingCompletion::WorkHandoff
                    | PendingCompletion::PersonPairSecond { .. }
                    | PendingCompletion::AdditionalTimingPlacement { .. }
            )
            || self.state.players[player]
                .workers
                .get(index)
                .and_then(Option::as_deref)
                != Some(original.space.as_str())
            || !original.family_result.as_ref().is_some_and(|family| {
                family.origin == crate::FamilyGrowthOrigin::ActionSpace
                    && family.newborn_workers.iter().any(|&newborn| {
                        self.state.players[player]
                            .workers
                            .get(newborn)
                            .and_then(Option::as_deref)
                            == Some(original.space.as_str())
                    })
            })
        {
            return None;
        }
        let board_placements = self.state.trace[self.state.round_context.work_trace_start..]
            .iter()
            .filter(|entry| {
                entry.actor == player
                    && entry.stage == Stage::WorkerPlaceBody
                    && entry
                        .action_use
                        .as_ref()
                        .and_then(|action| action.placement)
                        .is_some_and(|placement| {
                            matches!(placement.worker, WorkerRef::Family { .. })
                        })
            })
            .count();
        let card_placements = self.state.lifecycle_trace.iter().rev().take_while(|event| event.round == self.state.round)
            .filter(|event| event.boundary.is_none()
                && matches!(event.result, Some(LifecycleResult::CardWorkerPlacement { source: placed, person: WorkerIdentity::Family { .. }, .. }) if placed.user() == player))
            .count();
        (board_placements + card_placements == 2).then_some(index)
    }

    fn flying_housewife_destination_ok(&self, original: &Pending, space: &ActionSpace) -> bool {
        space.id != original.space
            && space.implementation.usable()
            && self.action_space_fee(original.player, &space.id).is_ok()
            && (self.printed_space_action_available(original.player, original.worker, &space.id)
                || self.marked_space_bake_available(original.player, &space.id))
    }

    fn fly_family_body(
        &mut self,
        pending: &mut Pending,
        source: crate::occupation_sources::RuleSource,
    ) -> Result<(), RuleError> {
        let original = pending
            .suspended_pending
            .as_ref()
            .ok_or(RuleError::NoResolutionPending)?;
        let worker = self
            .flying_housewife_worker(source, original)
            .ok_or_else(|| {
                RuleError::InvalidDecision("the family movement source changed".into())
            })?;
        if !self.state.spaces.iter().any(|space| {
            space.id == pending.space && self.flying_housewife_destination_ok(original, space)
        }) {
            return Err(RuleError::NoLegalAction(pending.space.clone()));
        }
        self.validate_placement_permission(pending)?;
        self.state.players[pending.player].workers[worker] = Some(pending.space.clone());
        pending.action_use.movement = Some(WorkerMovementFact {
            source,
            work_phase_event_id: self.state.round_context.work_id,
            worker: MovementPerson::Family(worker),
            from: original.space.clone(),
            to: pending.space.clone(),
        });
        Ok(())
    }

    pub(crate) fn move_person_body(&mut self, pending: &mut Pending) -> Result<(), RuleError> {
        self.validate_early_round_permission(pending)?;
        if let PendingCompletion::CrownPrinceAction { source, .. } = pending.completion {
            return self.move_crown_prince_body(pending, source);
        }
        if let PendingCompletion::MovedAction { source, .. } = pending.completion {
            return self.fly_family_body(pending, source);
        }
        let PendingCompletion::WorkMovement { source } = pending.completion else {
            return Err(RuleError::InvalidDecision("movement has no source".into()));
        };
        let claim = self
            .active_work_movement_window()
            .and_then(|window| {
                window.claims.iter().find(|claim| {
                    claim.player == pending.player
                        && self.claim_person(claim) == Some(pending.worker)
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
        let from = self
            .movement_location(&claim)
            .ok_or(RuleError::NoResolutionPending)?
            .to_owned();
        *self.state.players[pending.player]
            .person_location_mut(pending.worker)
            .ok_or(RuleError::NoResolutionPending)? = Some(pending.space.clone());
        pending.action_use.movement = Some(WorkerMovementFact {
            source,
            work_phase_event_id: self.state.round_context.work_id,
            worker: claim.worker,
            from,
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
