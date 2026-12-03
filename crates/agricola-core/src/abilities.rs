//! Resumable eligibility windows for discrete rule-event boundaries.
//!
//! Eligibility is captured on entry, with explicit admission for Scholar plays
//! during round start. Applicability and continued existence are read from the
//! caller's current state whenever a choice or pass is attempted. This
//! module does not run effects, impose priorities, or prohibit nested events.
use crate::{Boundary, PLAYER_COUNT};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbilityKey {
    pub instance_id: u64,
    pub ability_index: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BoundaryKey {
    /// A public shared card keeps its real owner; each user has one claim.
    SharedConversion {
        instance_id: u64,
        player: usize,
    },
    Ability {
        instance_id: u64,
        ability_index: u16,
    },
    BorrowedAbility {
        lease_event_id: u64,
        ability_index: u16,
    },
    /// No activation exists while a card is still private in its owner's hand.
    HandAbility {
        card: crate::cards::CardId,
        ability_index: u16,
    },
    Reservation {
        id: u64,
    },
}
impl BoundaryKey {
    pub fn ability_index(self) -> Option<u16> {
        match self {
            Self::Ability { ability_index, .. } | Self::BorrowedAbility { ability_index, .. } => {
                Some(ability_index)
            }
            _ => None,
        }
    }
}
impl From<AbilityKey> for BoundaryKey {
    fn from(key: AbilityKey) -> Self {
        Self::Ability {
            instance_id: key.instance_id,
            ability_index: key.ability_index,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Execution {
    Mandatory,
    Optional,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    pub key: BoundaryKey,
    pub owner: usize,
    pub execution: Execution,
}

/// The predicate answers current condition AND limit applicability. The supplied
/// live keys separately state which ability instances still exist and are active.
/// A boundary already closed for an owner cannot be reopened by a changed answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "WindowWire", into = "WindowWire")]
pub struct BoundaryWindow {
    event_id: u64,
    target: String,
    boundary: Boundary,
    owner_order: [usize; PLAYER_COUNT],
    eligible: Vec<Candidate>,
    resolved: BTreeSet<BoundaryKey>,
    cursor: usize,
    in_flight: Option<BoundaryKey>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WindowWire {
    event_id: u64,
    target: String,
    boundary: Boundary,
    owner_order: [usize; PLAYER_COUNT],
    eligible: Vec<Candidate>,
    // A Vec makes duplicate serialized entries observable during validation.
    resolved: Vec<BoundaryKey>,
    cursor: usize,
    in_flight: Option<BoundaryKey>,
}
impl From<BoundaryWindow> for WindowWire {
    fn from(window: BoundaryWindow) -> Self {
        Self {
            event_id: window.event_id,
            target: window.target,
            boundary: window.boundary,
            owner_order: window.owner_order,
            eligible: window.eligible,
            resolved: window.resolved.into_iter().collect(),
            cursor: window.cursor,
            in_flight: window.in_flight,
        }
    }
}
impl TryFrom<WindowWire> for BoundaryWindow {
    type Error = WindowError;
    fn try_from(wire: WindowWire) -> Result<Self, Self::Error> {
        let resolved: BTreeSet<_> = wire.resolved.iter().copied().collect();
        if resolved.len() != wire.resolved.len() {
            return Err(WindowError::InvalidState("duplicate resolved ability"));
        }
        let window = Self {
            event_id: wire.event_id,
            target: wire.target,
            boundary: wire.boundary,
            owner_order: wire.owner_order,
            eligible: wire.eligible,
            resolved,
            cursor: wire.cursor,
            in_flight: wire.in_flight,
        };
        window.validate()?;
        Ok(window)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowError {
    InvalidState(&'static str),
    InvalidOwner(usize),
    Closed,
    ResolutionInProgress(BoundaryKey),
    NotEligible(BoundaryKey),
    WrongOwner {
        expected: usize,
        actual: usize,
    },
    AlreadyResolved(BoundaryKey),
    NotApplicable(BoundaryKey),
    NoResolutionInProgress,
    WrongCompletion {
        expected: BoundaryKey,
        actual: BoundaryKey,
    },
    MandatoryRemaining(BoundaryKey),
}
impl fmt::Display for WindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for WindowError {}

fn validate_candidates(candidates: &[Candidate]) -> Result<(), WindowError> {
    let mut keys = BTreeSet::new();
    let mut owners = BTreeMap::new();
    for candidate in candidates {
        if candidate.owner >= PLAYER_COUNT {
            return Err(WindowError::InvalidOwner(candidate.owner));
        }
        match candidate.key {
            BoundaryKey::SharedConversion {
                instance_id,
                player,
            } => {
                if instance_id == 0 || player != candidate.owner {
                    return Err(WindowError::InvalidState(
                        "shared conversion has invalid source or user",
                    ));
                }
            }
            BoundaryKey::Ability { instance_id, .. }
            | BoundaryKey::BorrowedAbility {
                lease_event_id: instance_id,
                ..
            } => {
                if instance_id == 0 {
                    return Err(WindowError::InvalidState(
                        "ability instance ID must be nonzero",
                    ));
                }
                if let Some(owner) = owners.insert(instance_id, candidate.owner)
                    && owner != candidate.owner
                {
                    return Err(WindowError::InvalidState(
                        "one instance has multiple owners",
                    ));
                }
            }
            BoundaryKey::Reservation { id: 0 } => {
                return Err(WindowError::InvalidState("reservation ID must be nonzero"));
            }
            BoundaryKey::HandAbility { .. } | BoundaryKey::Reservation { .. } => {}
        }
        if !keys.insert(candidate.key) {
            return Err(WindowError::InvalidState(
                "duplicate eligible boundary item",
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    Resolved,
    /// A resource-backed ability still has a strictly smaller remaining pool.
    Remaining,
}

impl BoundaryWindow {
    pub fn new(
        event_id: u64,
        target: impl Into<String>,
        boundary: Boundary,
        owner_order: [usize; PLAYER_COUNT],
        eligible: Vec<Candidate>,
    ) -> Result<Self, WindowError> {
        let window = Self {
            event_id,
            target: target.into(),
            boundary,
            owner_order,
            eligible,
            resolved: BTreeSet::new(),
            cursor: 0,
            in_flight: None,
        };
        window.validate()?;
        Ok(window)
    }
    pub fn event_id(&self) -> u64 {
        self.event_id
    }
    pub fn target(&self) -> &str {
        &self.target
    }
    pub fn boundary(&self) -> Boundary {
        self.boundary
    }
    pub fn current_owner(&self) -> Option<usize> {
        self.owner_order.get(self.cursor).copied()
    }
    pub fn is_closed(&self) -> bool {
        self.cursor == PLAYER_COUNT
    }
    pub fn in_flight(&self) -> Option<BoundaryKey> {
        self.in_flight
    }
    pub fn resolved(&self) -> &BTreeSet<BoundaryKey> {
        &self.resolved
    }

    /// Scholar may admit the newly played card while its owner's round-start
    /// effect is suspended. Other boundaries retain their captured eligibility.
    pub(crate) fn admit_round_start(&mut self, candidate: Candidate) -> Result<(), WindowError> {
        if self.target != "round" || self.boundary != Boundary::Start || self.in_flight.is_none() {
            return Err(WindowError::InvalidState(
                "round-start admission requires a resolving effect",
            ));
        }
        let owner = self.current_owner().ok_or(WindowError::Closed)?;
        if candidate.owner != owner {
            return Err(WindowError::WrongOwner {
                expected: owner,
                actual: candidate.owner,
            });
        }
        validate_candidates(std::slice::from_ref(&candidate))?;
        if let Some(existing) = self
            .eligible
            .iter()
            .find(|existing| existing.key == candidate.key)
        {
            return if *existing == candidate {
                Ok(())
            } else {
                Err(WindowError::InvalidState("conflicting admitted candidate"))
            };
        }
        self.eligible.push(candidate);
        Ok(())
    }

    pub fn validate(&self) -> Result<(), WindowError> {
        if self.event_id == 0 || self.target.trim().is_empty() || self.target.trim() != self.target
        {
            return Err(WindowError::InvalidState("invalid event address"));
        }
        if self.owner_order[0] >= PLAYER_COUNT
            || self
                .owner_order
                .iter()
                .enumerate()
                .any(|(index, &owner)| owner != (self.owner_order[0] + index) % PLAYER_COUNT)
        {
            return Err(WindowError::InvalidState(
                "owner order must rotate five-player turn order",
            ));
        }
        if self.cursor > PLAYER_COUNT {
            return Err(WindowError::InvalidState("owner cursor out of range"));
        }
        validate_candidates(&self.eligible)?;
        if self
            .eligible
            .iter()
            .any(|c| matches!(c.key, BoundaryKey::Reservation { .. }))
            && !matches!(
                (self.target.as_str(), self.boundary),
                ("round", Boundary::Start | Boundary::End) | ("work-phase", Boundary::Start)
            )
        {
            return Err(WindowError::InvalidState(
                "reservations require a round boundary or work start",
            ));
        }
        for key in &self.resolved {
            let candidate = self.candidate(*key)?;
            let owner_index = self
                .owner_order
                .iter()
                .position(|&owner| owner == candidate.owner)
                .expect("validated owner order");
            if owner_index > self.cursor {
                return Err(WindowError::InvalidState(
                    "future owner's ability already resolved",
                ));
            }
        }
        if let Some(key) = self.in_flight {
            let candidate = self.candidate(key)?;
            if self.current_owner() != Some(candidate.owner) || self.resolved.contains(&key) {
                return Err(WindowError::InvalidState("invalid in-flight ability"));
            }
        }
        Ok(())
    }
    fn candidate(&self, key: BoundaryKey) -> Result<&Candidate, WindowError> {
        self.eligible
            .iter()
            .find(|candidate| candidate.key == key)
            .ok_or(WindowError::NotEligible(key))
    }
    fn accepting_choices(&self) -> Result<usize, WindowError> {
        let owner = self.current_owner().ok_or(WindowError::Closed)?;
        if let Some(key) = self.in_flight {
            return Err(WindowError::ResolutionInProgress(key));
        }
        Ok(owner)
    }
    /// All currently applicable candidates have equal ordering status, including
    /// mandatory candidates. The caller chooses one rather than sorting by force.
    pub fn available(
        &self,
        live: &BTreeSet<BoundaryKey>,
        applicable: impl Fn(&Candidate) -> bool,
    ) -> Result<Vec<Candidate>, WindowError> {
        let owner = self.accepting_choices()?;
        Ok(self
            .eligible
            .iter()
            .filter(|candidate| {
                candidate.owner == owner
                    && !self.resolved.contains(&candidate.key)
                    && live.contains(&candidate.key)
                    && applicable(candidate)
            })
            .cloned()
            .collect())
    }
    /// Begin one effect. Its child operations can run while this window is
    /// serialized with in_flight set; complete only when they finish.
    pub fn choose(
        &mut self,
        key: BoundaryKey,
        live: &BTreeSet<BoundaryKey>,
        applicable: impl Fn(&Candidate) -> bool,
    ) -> Result<Candidate, WindowError> {
        let owner = self.accepting_choices()?;
        let candidate = self.candidate(key)?;
        if candidate.owner != owner {
            return Err(WindowError::WrongOwner {
                expected: owner,
                actual: candidate.owner,
            });
        }
        if self.resolved.contains(&key) {
            return Err(WindowError::AlreadyResolved(key));
        }
        if !live.contains(&key) || !applicable(candidate) {
            return Err(WindowError::NotApplicable(key));
        }
        let chosen = candidate.clone();
        self.in_flight = Some(key);
        Ok(chosen)
    }
    /// The resolver supplies whether an actual remaining resource pool permits
    /// another selection. Ordinary abilities resolve once, even if removed.
    pub fn complete(
        &mut self,
        key: BoundaryKey,
        completion: Completion,
    ) -> Result<(), WindowError> {
        let expected = self.in_flight.ok_or(WindowError::NoResolutionInProgress)?;
        if key != expected {
            return Err(WindowError::WrongCompletion {
                expected,
                actual: key,
            });
        }
        if completion == Completion::Resolved {
            self.resolved.insert(key);
        }
        self.in_flight = None;
        Ok(())
    }
    pub fn finish_owner(
        &mut self,
        live: &BTreeSet<BoundaryKey>,
        applicable: impl Fn(&Candidate) -> bool,
    ) -> Result<(), WindowError> {
        self.accepting_choices()?;
        for candidate in self.available(live, applicable)? {
            if candidate.execution == Execution::Mandatory {
                return Err(WindowError::MandatoryRemaining(candidate.key));
            }
        }
        self.cursor += 1;
        Ok(())
    }
}

/// Query an open during period from CURRENT live abilities at an exploration
/// point. A decision window created from this result freezes that point's
/// candidates while they are ordered and resolved; the next exploration point
/// queries live abilities again. The caller supplies acting rights, current
/// conditions and limits. This query has no blanket once-per-period rule or
/// recursion prohibition.
pub fn available_during(
    current_live: &[Candidate],
    owner: usize,
    applicable: impl Fn(&Candidate) -> bool,
) -> Result<Vec<Candidate>, WindowError> {
    if owner >= PLAYER_COUNT {
        return Err(WindowError::InvalidOwner(owner));
    }
    validate_candidates(current_live)?;
    if current_live
        .iter()
        .any(|c| matches!(c.key, BoundaryKey::Reservation { .. }))
    {
        return Err(WindowError::InvalidState(
            "during accepts live abilities, not reservations",
        ));
    }
    Ok(current_live
        .iter()
        .filter(|candidate| candidate.owner == owner && applicable(candidate))
        .cloned()
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn reservations_share_round_start_order_without_becoming_abilities() {
        let a = candidate(5, 2, Execution::Mandatory);
        let r = Candidate {
            key: BoundaryKey::Reservation { id: 5 },
            owner: 2,
            execution: Execution::Mandatory,
        };
        let candidates = vec![a.clone(), r.clone()];
        let active = live(&candidates);
        let mut w = BoundaryWindow::new(
            12,
            "round",
            Boundary::Start,
            [2, 3, 4, 0, 1],
            candidates.clone(),
        )
        .unwrap();
        assert_eq!(w.available(&active, |_| true).unwrap().len(), 2);
        w.choose(r.key, &active, |_| true).unwrap();
        let mut w: BoundaryWindow =
            serde_json::from_value(serde_json::to_value(&w).unwrap()).unwrap();
        assert_eq!(w.in_flight(), Some(r.key));
        w.complete(r.key, Completion::Resolved).unwrap();
        assert_eq!(
            w.finish_owner(&active, |_| true),
            Err(WindowError::MandatoryRemaining(a.key))
        );
        w.choose(a.key, &active, |_| true).unwrap();
        w.complete(a.key, Completion::Resolved).unwrap();
        w.finish_owner(&active, |_| true).unwrap();
        assert_eq!(w.current_owner(), Some(3));
        assert!(
            BoundaryWindow::new(
                12,
                "round",
                Boundary::After,
                [2, 3, 4, 0, 1],
                candidates.clone()
            )
            .is_err()
        );
        assert!(
            BoundaryWindow::new(
                12,
                "work-phase",
                Boundary::Start,
                [2, 3, 4, 0, 1],
                candidates.clone()
            )
            .is_err()
        );
        assert!(available_during(&candidates, 2, |_| true).is_err());
        for value in [
            json!({"id":5}),
            json!({"kind":"reservation","id":5,"ability_index":0}),
            json!({"kind":"ability","instance_id":5,"ability_index":0,"id":5}),
        ] {
            assert!(serde_json::from_value::<BoundaryKey>(value).is_err());
        }
    }
    fn candidate(instance_id: u64, owner: usize, execution: Execution) -> Candidate {
        Candidate {
            key: BoundaryKey::Ability {
                instance_id,
                ability_index: 0,
            },
            owner,
            execution,
        }
    }
    fn window(candidates: Vec<Candidate>) -> BoundaryWindow {
        BoundaryWindow::new(77, "work-phase", Boundary::End, [2, 3, 4, 0, 1], candidates).unwrap()
    }
    fn live(candidates: &[Candidate]) -> BTreeSet<BoundaryKey> {
        candidates.iter().map(|candidate| candidate.key).collect()
    }

    #[test]
    fn an_optional_receipt_can_enable_an_existing_mandatory_candidate() {
        let a = candidate(1, 2, Execution::Optional);
        let b = candidate(2, 2, Execution::Mandatory);
        let candidates = vec![a.clone(), b.clone()];
        let active = live(&candidates);
        let mut w = window(candidates);
        let mut food = 0;
        assert_eq!(
            w.available(&active, |c| c.key == a.key || food > 0)
                .unwrap(),
            vec![a.clone()]
        );
        w.choose(a.key, &active, |c| c.key == a.key || food > 0)
            .unwrap();
        food += 1;
        // Conditions are recomputed only after the selected receipt's child
        // operation has completed; this same window retains B's eligibility.
        assert!(matches!(
            w.available(&active, |_| true),
            Err(WindowError::ResolutionInProgress(_))
        ));
        w.complete(a.key, Completion::Resolved).unwrap();
        assert_eq!(w.available(&active, |_| food > 0).unwrap(), vec![b.clone()]);
        assert_eq!(
            w.finish_owner(&active, |_| food > 0),
            Err(WindowError::MandatoryRemaining(b.key))
        );
        w.choose(b.key, &active, |_| food > 0).unwrap();
        w.complete(b.key, Completion::Resolved).unwrap();
        w.finish_owner(&active, |_| true).unwrap();
        assert_eq!(w.current_owner(), Some(3));
    }
    #[test]
    fn during_query_refreshes_before_each_exploration_window() {
        let a = candidate(1, 2, Execution::Optional);
        let new = candidate(2, 2, Execution::Mandatory);
        let mut w = window(vec![a.clone()]);
        let current = vec![a.clone(), new.clone()];
        let active = live(&current);
        assert_eq!(w.available(&active, |_| true).unwrap(), vec![a.clone()]);
        let before = w.clone();
        assert_eq!(
            w.choose(new.key, &active, |_| true),
            Err(WindowError::NotEligible(new.key))
        );
        assert_eq!(w, before);
        assert_eq!(
            available_during(std::slice::from_ref(&a), 2, |_| true).unwrap(),
            vec![a.clone()]
        );
        assert_eq!(available_during(&current, 2, |_| true).unwrap(), current);
        let point =
            BoundaryWindow::new(77, "game", Boundary::During, [0, 1, 2, 3, 4], vec![a]).unwrap();
        assert_eq!(point.boundary(), Boundary::During);
    }
    #[test]
    fn mandatory_and_optional_candidates_can_be_chosen_in_either_order() {
        let optional = candidate(1, 2, Execution::Optional);
        let mandatory = candidate(2, 2, Execution::Mandatory);
        let candidates = vec![mandatory.clone(), optional.clone()];
        let active = live(&candidates);
        for order in [[optional.key, mandatory.key], [mandatory.key, optional.key]] {
            let mut w = window(candidates.clone());
            for key in order {
                w.choose(key, &active, |_| true).unwrap();
                w.complete(key, Completion::Resolved).unwrap();
            }
            assert_eq!(w.resolved().len(), 2);
            assert_eq!(
                w.choose(order[0], &active, |_| true),
                Err(WindowError::AlreadyResolved(order[0]))
            );
            w.finish_owner(&active, |_| true).unwrap();
        }
    }
    #[test]
    fn owner_order_rotates_from_round_starting_player_and_cannot_revisit_a_pass() {
        let first = candidate(1, 2, Execution::Optional);
        let last = candidate(2, 1, Execution::Mandatory);
        let candidates = vec![first.clone(), last.clone()];
        let active = live(&candidates);
        let mut w = window(candidates);
        assert_eq!(
            w.choose(last.key, &active, |_| true),
            Err(WindowError::WrongOwner {
                expected: 2,
                actual: 1
            })
        );
        for owner in [2, 3, 4, 0] {
            assert_eq!(w.current_owner(), Some(owner));
            w.finish_owner(&active, |_| true).unwrap();
        }
        assert_eq!(w.current_owner(), Some(1));
        assert_eq!(
            w.choose(first.key, &active, |_| true),
            Err(WindowError::WrongOwner {
                expected: 1,
                actual: 2
            })
        );
        w.choose(last.key, &active, |_| true).unwrap();
        w.complete(last.key, Completion::Resolved).unwrap();
        w.finish_owner(&active, |_| true).unwrap();
        assert!(w.is_closed());
        assert_eq!(w.finish_owner(&active, |_| true), Err(WindowError::Closed));
    }
    #[test]
    fn currently_inapplicable_or_removed_mandatory_effects_do_not_block_pass() {
        let c = candidate(1, 2, Execution::Mandatory);
        let active = live(std::slice::from_ref(&c));
        let mut w = window(vec![c.clone()]);
        assert_eq!(
            w.choose(c.key, &active, |_| false),
            Err(WindowError::NotApplicable(c.key))
        );
        w.finish_owner(&active, |_| false).unwrap();
        let mut w = window(vec![c.clone()]);
        assert_eq!(
            w.choose(c.key, &BTreeSet::new(), |_| true),
            Err(WindowError::NotApplicable(c.key))
        );
        w.finish_owner(&BTreeSet::new(), |_| true).unwrap();
    }
    #[test]
    fn in_flight_selection_round_trips_and_cannot_be_completed_twice() {
        let c = candidate(1, 2, Execution::Mandatory);
        let active = live(std::slice::from_ref(&c));
        let mut w = window(vec![c.clone()]);
        w.choose(c.key, &active, |_| true).unwrap();
        let mut resumed: BoundaryWindow =
            serde_json::from_str(&serde_json::to_string(&w).unwrap()).unwrap();
        assert_eq!(resumed, w);
        assert_eq!(
            resumed.finish_owner(&active, |_| true),
            Err(WindowError::ResolutionInProgress(c.key))
        );
        let wrong = BoundaryKey::Ability {
            instance_id: 99,
            ability_index: 0,
        };
        let before = resumed.clone();
        assert_eq!(
            resumed.complete(wrong, Completion::Resolved),
            Err(WindowError::WrongCompletion {
                expected: c.key,
                actual: wrong
            })
        );
        assert_eq!(resumed, before);
        resumed.complete(c.key, Completion::Resolved).unwrap();
        assert_eq!(
            resumed.complete(c.key, Completion::Resolved),
            Err(WindowError::NoResolutionInProgress)
        );
        resumed.finish_owner(&active, |_| true).unwrap();
        assert_eq!(resumed.current_owner(), Some(3));
    }
    #[test]
    fn serialized_windows_reject_invalid_ids_owners_cursors_and_progress() {
        let c = candidate(1, 2, Execution::Mandatory);
        let valid = serde_json::to_value(window(vec![c.clone()])).unwrap();
        for (field, value) in [
            ("event_id", json!(0)),
            ("target", json!("")),
            ("owner_order", json!([2, 2, 4, 0, 1])),
            ("owner_order", json!([2, 4, 3, 0, 1])),
            ("cursor", json!(6)),
            (
                "in_flight",
                json!({"kind":"ability","instance_id":9,"ability_index":0}),
            ),
            ("resolved", json!([c.key, c.key])),
            ("eligible", json!([c.clone(), c.clone()])),
        ] {
            let mut bad = valid.clone();
            bad[field] = value;
            assert!(
                serde_json::from_value::<BoundaryWindow>(bad).is_err(),
                "accepted invalid {field}"
            );
        }
        let mut bad = valid.clone();
        bad["eligible"][0]["owner"] = json!(5);
        assert!(serde_json::from_value::<BoundaryWindow>(bad).is_err());
        let mut bad = valid.clone();
        bad["eligible"][0]["key"]["instance_id"] = json!(0);
        assert!(serde_json::from_value::<BoundaryWindow>(bad).is_err());
        let mut bad = valid;
        bad["eligible"][0]["owner"] = json!(3);
        bad["resolved"] = json!([c.key]);
        assert!(serde_json::from_value::<BoundaryWindow>(bad).is_err());
    }
    #[test]
    fn different_events_can_resolve_the_same_ability_without_a_global_recursion_ban() {
        let c = candidate(1, 2, Execution::Mandatory);
        let active = live(std::slice::from_ref(&c));
        let mut parent = window(vec![c.clone()]);
        parent.choose(c.key, &active, |_| true).unwrap();
        let mut child = BoundaryWindow::new(
            78,
            "fence-build",
            Boundary::After,
            [2, 3, 4, 0, 1],
            vec![c.clone()],
        )
        .unwrap();
        child.choose(c.key, &active, |_| true).unwrap();
        child.complete(c.key, Completion::Resolved).unwrap();
        parent.complete(c.key, Completion::Resolved).unwrap();
        assert!(parent.resolved().contains(&c.key));
        assert!(child.resolved().contains(&c.key));
    }
}
