//! Placement qualification uses persistent person slots and current card restrictions.
use crate::{Game, Player, RuleError, cards::CardId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkerRef {
    Family { index: usize },
    Guest { index: usize },
    ReedHut,
}

/// A delayed permission binds the person, rather than a reusable guest slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkerIdentity {
    Family { index: usize },
    Guest { index: usize, round: u8 },
    RoomResident { activation_event_id: u64 },
    ReedHut { activation_event_id: u64 },
}
impl<'de> Deserialize<'de> for WorkerRef {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // An internally tagged unit variant would silently accept a family index.
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum Input {
            Family { index: usize },
            Guest { index: usize },
            ReedHut {},
        }
        Ok(match Input::deserialize(deserializer)? {
            Input::Family { index } => Self::Family { index },
            Input::Guest { index } => Self::Guest { index },
            Input::ReedHut {} => Self::ReedHut,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum GuestPlacementTiming {
    Ordinary,
    RoundGranted {
        source: crate::occupation_sources::RuleSource,
    },
    CardGranted {
        source: crate::occupation_sources::RuleSource,
    },
    PhaseAction {
        source: crate::occupation_sources::RuleSource,
    },
    Chef {
        source: crate::occupation_sources::RuleSource,
        family_index: usize,
        first_person: bool,
    },
    AfterOrdinaryPeople,
    RoomResident {
        activation_event_id: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuestUseDecision {
    Undecided,
    Accepted,
    Declined,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GuestWorker {
    pub timing: GuestPlacementTiming,
    pub use_decision: GuestUseDecision,
    pub round: u8,
    pub space: Option<String>,
}

impl GuestWorker {
    pub(crate) fn is_room_resident(&self) -> bool {
        matches!(self.timing, GuestPlacementTiming::RoomResident { .. })
    }

    pub(crate) fn is_active_in_round(&self, round: u8) -> bool {
        if self.is_room_resident() {
            round >= self.round
        } else {
            round == self.round
        }
    }

    fn validate(&self) -> Result<(), &'static str> {
        if let GuestPlacementTiming::RoundGranted { source } = self.timing
            && (source.card() != CardId::LateSleeper
                || self.use_decision != GuestUseDecision::Accepted)
        {
            return Err("round-granted guests require an accepted late-sleeper source");
        }
        if let GuestPlacementTiming::Chef { source, .. } = self.timing
            && (source.card() != CardId::Chef || self.use_decision != GuestUseDecision::Accepted)
        {
            return Err("Chef guests require an accepted Chef placement");
        }
        if (self.timing == GuestPlacementTiming::Ordinary || self.is_room_resident())
            && self.use_decision != GuestUseDecision::Accepted
        {
            return Err("ordinary and resident guests require an accepted use decision");
        }
        if self.use_decision != GuestUseDecision::Accepted && self.space.is_some() {
            return Err("only accepted guests may occupy an action space");
        }
        Ok(())
    }
}

impl<'de> Deserialize<'de> for GuestWorker {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Input {
            timing: GuestPlacementTiming,
            use_decision: GuestUseDecision,
            round: u8,
            space: Option<String>,
        }
        let input = Input::deserialize(deserializer)?;
        let guest = Self {
            timing: input.timing,
            use_decision: input.use_decision,
            round: input.round,
            space: input.space,
        };
        guest.validate().map_err(serde::de::Error::custom)?;
        Ok(guest)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReedHutResident {
    pub activation_event_id: u64,
    pub space: Option<String>,
}

impl Player {
    pub(crate) fn family_present(&self, index: usize) -> bool {
        index < self.workers.len() && !self.family_absences.contains_key(&index)
    }
    pub fn family_count(&self) -> usize {
        self.workers
            .len()
            .saturating_sub(self.family_absences.len())
    }
    pub(crate) fn family_worker_indexes(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.workers.len()).filter(|&index| self.family_present(index))
    }
    pub(crate) fn used_family_pieces(&self) -> usize {
        // A piece returned to supply can represent a different person later.
        self.workers.len()
            - self
                .family_absences
                .values()
                .filter(|absence| matches!(absence, crate::FamilyAbsence::BackyardSupply { .. }))
                .count()
    }
    pub(crate) fn room_occupant_count(&self) -> usize {
        self.family_count().saturating_sub(usize::from(
            self.field_shelter_resident
                .is_some_and(|index| self.family_present(index)),
        )) + self
            .guest_workers
            .iter()
            .filter(|guest| guest.is_room_resident())
            .count()
    }
    pub(crate) fn people(&self) -> Vec<WorkerRef> {
        self.family_worker_indexes()
            .map(|index| WorkerRef::Family { index })
            .chain((0..self.guest_workers.len()).map(|index| WorkerRef::Guest { index }))
            .chain(self.reed_hut_resident.iter().map(|_| WorkerRef::ReedHut))
            .collect()
    }
    pub(crate) fn person_location(&self, worker: WorkerRef) -> Option<&Option<String>> {
        match worker {
            WorkerRef::Family { index } => self
                .workers
                .get(index)
                .filter(|_| self.family_present(index)),
            WorkerRef::ReedHut => self
                .reed_hut_resident
                .as_ref()
                .map(|resident| &resident.space),
            WorkerRef::Guest { index } => self.guest_workers.get(index).map(|guest| &guest.space),
        }
    }
    pub(crate) fn person_location_mut(&mut self, worker: WorkerRef) -> Option<&mut Option<String>> {
        match worker {
            WorkerRef::Family { index } if !self.family_present(index) => None,
            WorkerRef::Family { index } => self.workers.get_mut(index),
            WorkerRef::ReedHut => self
                .reed_hut_resident
                .as_mut()
                .map(|resident| &mut resident.space),
            WorkerRef::Guest { index } => self
                .guest_workers
                .get_mut(index)
                .map(|guest| &mut guest.space),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct WorkerRestrictionRule {
    pub rounds: &'static [u8],
    pub worker: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerRestrictionSource {
    pub card: CardId,
    pub owner: usize,
    pub activation_event_id: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkerAvailability {
    ReturnedThisTurn {
        source: crate::card_table::CardPlayHistory,
    },
    PlacedOnCard {
        source: crate::card_table::CardPlayHistory,
    },
    Available,
    Traveling {
        return_round: u8,
    },
    Removed,
    OutsideRound {
        round: u8,
    },
    Placed {
        space: String,
    },
    Newborn,
    DeclinedGuestTurn,
    WaitingForEarlierPeople,
    AwaitingGuestDecision,
    DeclinedGuest,
    CardRestricted {
        source: WorkerRestrictionSource,
    },
}
impl WorkerAvailability {
    pub fn is_available(&self) -> bool {
        matches!(self, Self::Available)
    }
}
impl Game {
    pub(crate) fn worker_identity(
        &self,
        player: usize,
        worker: WorkerRef,
    ) -> Option<WorkerIdentity> {
        let actor = self.state.players.get(player)?;
        match worker {
            WorkerRef::Family { index } => actor
                .person_location(worker)
                .map(|_| WorkerIdentity::Family { index }),
            WorkerRef::Guest { index } => {
                actor
                    .guest_workers
                    .get(index)
                    .map(|guest| match guest.timing {
                        GuestPlacementTiming::RoomResident {
                            activation_event_id,
                        } => WorkerIdentity::RoomResident {
                            activation_event_id,
                        },
                        _ => WorkerIdentity::Guest {
                            index,
                            round: guest.round,
                        },
                    })
            }
            WorkerRef::ReedHut => {
                actor
                    .reed_hut_resident
                    .as_ref()
                    .map(|resident| WorkerIdentity::ReedHut {
                        activation_event_id: resident.activation_event_id,
                    })
            }
        }
    }
    pub(crate) fn resolve_worker_identity(
        &self,
        player: usize,
        identity: WorkerIdentity,
    ) -> Option<WorkerRef> {
        self.state
            .players
            .get(player)?
            .people()
            .into_iter()
            .find(|&worker| self.worker_identity(player, worker) == Some(identity))
    }

    pub(crate) fn reed_hut_resident_active(&self, player: usize) -> bool {
        self.state.players[player]
            .reed_hut_resident
            .as_ref()
            .is_some_and(|resident| {
                self.state
                    .card_table
                    .active_owned(player)
                    .is_ok_and(|owned| {
                        owned.contains(&CardId::ReedHut)
                            && self
                                .state
                                .card_table
                                .activation(CardId::ReedHut)
                                .is_some_and(|activation| {
                                    activation.event_id == resident.activation_event_id
                                })
                    })
            })
    }
    pub(crate) fn finished_round_placements(
        &self,
        player: usize,
    ) -> Option<crate::occupation_sources::RuleSource> {
        self.crown_prince_work_finished(player).or(self
            .state
            .round_context
            .cockaigne_work_skip
            .filter(|source| source.user() == player))
    }

    pub fn worker_availability(
        &self,
        player: usize,
        worker: usize,
    ) -> Result<WorkerAvailability, RuleError> {
        self.person_availability(player, WorkerRef::Family { index: worker })
    }
    pub fn guest_availability(
        &self,
        player: usize,
        guest: usize,
    ) -> Result<WorkerAvailability, RuleError> {
        self.person_availability(player, WorkerRef::Guest { index: guest })
    }
    pub(crate) fn unrestricted_person_availability(
        &self,
        player: usize,
        worker: WorkerRef,
    ) -> Result<WorkerAvailability, RuleError> {
        crate::check_player(player)?;
        let actor = &self.state.players[player];
        if let WorkerRef::Family { index } = worker
            && let Some(absence) = actor.family_absences.get(&index)
        {
            return Ok(match absence {
                crate::FamilyAbsence::Traveling { return_round, .. } => {
                    WorkerAvailability::Traveling {
                        return_round: *return_round,
                    }
                }
                crate::FamilyAbsence::Retired { .. }
                | crate::FamilyAbsence::BackyardSupply { .. } => WorkerAvailability::Removed,
            });
        }
        if let WorkerRef::Guest { index } = worker {
            actor
                .guest_workers
                .get(index)
                .ok_or_else(|| RuleError::InvalidDecision("unknown guest reference".into()))?
                .validate()
                .map_err(|error| RuleError::InvalidDecision(error.into()))?;
        }
        let location = actor.person_location(worker).ok_or_else(|| match worker {
            WorkerRef::Family { index } => RuleError::InvalidWorker(index),
            WorkerRef::Guest { .. } => RuleError::InvalidDecision("unknown guest reference".into()),
            WorkerRef::ReedHut => RuleError::InvalidDecision("unknown Reed Hut resident".into()),
        })?;
        if let Some(space) = location {
            return Ok(WorkerAvailability::Placed {
                space: space.clone(),
            });
        }
        if let Some(source) = self.finished_round_placements(player) {
            return Ok(WorkerAvailability::CardRestricted {
                source: WorkerRestrictionSource {
                    card: source.card(),
                    owner: source.physical().owner,
                    activation_event_id: source.activation_event_id(),
                },
            });
        }
        if let Some(source) = self.person_on_card(player, worker) {
            return Ok(WorkerAvailability::PlacedOnCard { source });
        }
        if let Some(source) = self.returned_during_current_turn(player, worker) {
            return Ok(WorkerAvailability::ReturnedThisTurn { source });
        }
        for &card in &self
            .state
            .card_table
            .rule_cards(player)
            .expect("known player")
        {
            let definition = crate::cards::card(card)
                .map_err(|error| RuleError::InvalidDecision(format!("card: {error}")))?;
            let restricted = definition.modifiers.iter().any(|modifier| match modifier {
                crate::cards::Modifier::OwnerPeopleRestriction { rounds } => {
                    rounds.contains(&self.state.round)
                }
                _ => false,
            });
            if restricted {
                let activation = self
                    .state
                    .card_table
                    .activation(card)
                    .expect("owned card activation");
                return Ok(WorkerAvailability::CardRestricted {
                    source: WorkerRestrictionSource {
                        card,
                        owner: player,
                        activation_event_id: activation.event_id,
                    },
                });
            }
        }
        let family_worker = match worker {
            WorkerRef::ReedHut => {
                return Ok(if self.reed_hut_resident_active(player) {
                    WorkerAvailability::Available
                } else {
                    WorkerAvailability::WaitingForEarlierPeople
                });
            }
            WorkerRef::Family { index } => index,
            WorkerRef::Guest { index } => {
                let guest = &actor.guest_workers[index];
                if guest.timing == GuestPlacementTiming::AfterOrdinaryPeople
                    && guest.use_decision == GuestUseDecision::Undecided
                    && self.opportunist_final_action_taken(player)
                {
                    return Ok(WorkerAvailability::DeclinedGuestTurn);
                }
                if let GuestPlacementTiming::RoundGranted { source } = guest.timing
                    && !self.round_guest_available(player, source)
                {
                    return Ok(WorkerAvailability::DeclinedGuestTurn);
                }

                if let GuestPlacementTiming::CardGranted { source }
                | GuestPlacementTiming::PhaseAction { source } = guest.timing
                    && !self.state.card_table.rule_source_live(source)
                {
                    return Ok(WorkerAvailability::CardRestricted {
                        source: WorkerRestrictionSource {
                            card: source.card(),
                            owner: source.physical().owner,
                            activation_event_id: source.physical().activation_event_id,
                        },
                    });
                }
                return Ok(if !guest.is_active_in_round(self.state.round) {
                    WorkerAvailability::OutsideRound { round: guest.round }
                } else if guest.use_decision == GuestUseDecision::Undecided {
                    WorkerAvailability::AwaitingGuestDecision
                } else if guest.use_decision == GuestUseDecision::Declined {
                    WorkerAvailability::DeclinedGuest
                } else if let GuestPlacementTiming::Chef { family_index, .. } = guest.timing {
                    return self.family_placement_restriction(player, family_index);
                } else {
                    WorkerAvailability::Available
                });
            }
        };
        if actor.newborns.contains(&family_worker) {
            return Ok(WorkerAvailability::Newborn);
        }
        self.family_placement_restriction(player, family_worker)
    }

    fn family_placement_restriction(
        &self,
        player: usize,
        family_worker: usize,
    ) -> Result<WorkerAvailability, RuleError> {
        let actor = &self.state.players[player];
        let ordinal = family_worker - actor.family_absences.range(..family_worker).count();
        for owner in 0..self.state.players.len() {
            if player == owner {
                continue;
            }
            for &card in &self
                .state
                .card_table
                .active_owned(owner)
                .expect("known player")
            {
                if card == CardId::Ratcatcher
                    && actor.family_count() == 3
                    && self.hired_guest_debt(player).is_some()
                {
                    continue;
                }
                let definition = crate::cards::card(card)
                    .map_err(|error| RuleError::InvalidDecision(format!("card: {error}")))?;
                if definition.modifiers.iter().any(|modifier| {
                    matches!(modifier,
                    crate::cards::Modifier::OtherPlayerWorkerRestriction { rule }
                        if rule.worker == ordinal && rule.rounds.contains(&self.state.round))
                }) {
                    let activation = self.state.card_table.activation(card).ok_or_else(|| {
                        RuleError::InvalidDecision("worker restriction has no activation".into())
                    })?;
                    return Ok(WorkerAvailability::CardRestricted {
                        source: WorkerRestrictionSource {
                            card,
                            owner,
                            activation_event_id: activation.event_id,
                        },
                    });
                }
            }
        }
        Ok(WorkerAvailability::Available)
    }
    fn families_held_home(&self, player: usize) -> (usize, Option<WorkerRestrictionSource>) {
        let table = &self.state.card_table;
        let mut required = 0;
        let mut reason = None;
        for reservation in table.reservations().filter(|reservation| {
            reservation.source == CardId::SundaySchool
                && reservation.owner == player
                && reservation.round == self.state.round
                && reservation.status == crate::card_table::ReservationStatus::Pending
        }) {
            required += 1;
            reason.get_or_insert(WorkerRestrictionSource {
                card: reservation.source,
                owner: player,
                activation_event_id: reservation.source_activation_event_id,
            });
        }
        for card in [CardId::Honeymoon, CardId::ConvictNumber24601] {
            let (Some(source), Some(activation)) =
                (table.rule_source(player, card), table.activation(card))
            else {
                continue;
            };
            for modifier in crate::cards::card(card)
                .expect("restriction card definition")
                .modifiers
            {
                let minimum = match modifier {
                    crate::cards::Modifier::KeepFamilyHome { round, minimum }
                        if self.state.round == round =>
                    {
                        minimum
                    }
                    crate::cards::Modifier::KeepFamilyHomeAfterPlay { minimum }
                        if self.state.round > activation.round =>
                    {
                        minimum
                    }
                    _ => continue,
                };
                required += usize::from(minimum);
                reason.get_or_insert(WorkerRestrictionSource {
                    card,
                    owner: player,
                    activation_event_id: source.activation_event_id(),
                });
            }
        }
        (required, reason)
    }

    pub(crate) fn base_person_availability(
        &self,
        player: usize,
        worker: WorkerRef,
    ) -> Result<WorkerAvailability, RuleError> {
        let basic = self.unrestricted_person_availability(player, worker)?;
        if !basic.is_available() {
            return Ok(basic);
        }
        if self.is_shelter_worker(player, worker)
            && !self.shelter_work_available(player, worker)
            && let Some(source) = self
                .state
                .card_table
                .physical_rule_source(player, CardId::ShelterInTheField)
        {
            return Ok(WorkerAvailability::CardRestricted {
                source: WorkerRestrictionSource {
                    card: source.card,
                    owner: player,
                    activation_event_id: source.activation_event_id,
                },
            });
        }
        let (family_held, reason) = self.families_held_home(player);
        let debt = self.hired_guest_debt(player);
        if family_held == 0 && debt.is_none() {
            return Ok(basic);
        }
        let actor = &self.state.players[player];
        let available = |person| {
            self.unrestricted_person_availability(player, person)
                .is_ok_and(|availability| availability.is_available())
        };
        let family_available = actor
            .family_worker_indexes()
            .filter(|&index| available(WorkerRef::Family { index }))
            .count();
        if let Some(source) = reason
            && matches!(worker, WorkerRef::Family { .. })
            && family_available <= family_held
        {
            return Ok(WorkerAvailability::CardRestricted { source });
        }
        if let Some(source) = debt
            && actor
                .people()
                .into_iter()
                .filter(|&person| available(person))
                .count()
                .saturating_sub(family_available.min(family_held))
                <= 1
        {
            return Ok(WorkerAvailability::CardRestricted {
                source: WorkerRestrictionSource {
                    card: source.card(),
                    owner: source.physical().owner,
                    activation_event_id: source.activation_event_id(),
                },
            });
        }
        Ok(basic)
    }
    pub(crate) fn anatomist_guest_source(
        &self,
        player: usize,
        worker: WorkerRef,
    ) -> Option<crate::occupation_sources::RuleSource> {
        let WorkerRef::Guest { index } = worker else {
            return None;
        };
        let guest = self.state.players.get(player)?.guest_workers.get(index)?;
        match guest.timing {
            GuestPlacementTiming::CardGranted { source } if source.card() == CardId::Anatomist => {
                Some(source)
            }
            _ => None,
        }
    }

    pub fn person_availability(
        &self,
        player: usize,
        worker: WorkerRef,
    ) -> Result<WorkerAvailability, RuleError> {
        if let WorkerRef::Guest { index } = worker
            && self
                .state
                .players
                .get(player)
                .and_then(|actor| actor.guest_workers.get(index))
                .is_some_and(|guest| {
                    matches!(guest.timing, GuestPlacementTiming::PhaseAction { .. })
                })
        {
            return self.unrestricted_person_availability(player, worker);
        }
        let basic = self.base_person_availability(player, worker)?;
        if !matches!(
            basic,
            WorkerAvailability::Available | WorkerAvailability::AwaitingGuestDecision
        ) {
            return Ok(basic);
        }
        if self
            .hired_guest_priority(player)
            .is_some_and(|index| worker != WorkerRef::Guest { index })
        {
            return Ok(WorkerAvailability::WaitingForEarlierPeople);
        }
        if self.neutrality_waits(player) {
            return Ok(WorkerAvailability::WaitingForEarlierPeople);
        }
        if !basic.is_available() {
            return Ok(basic);
        }
        if let Some(source) = self.anatomist_guest_source(player, worker) {
            let another_person = self.state.players[player]
                .people()
                .into_iter()
                .any(|other| {
                    other != worker
                        && self
                            .base_person_availability(player, other)
                            .is_ok_and(|availability| {
                                availability.is_available()
                                    || availability == WorkerAvailability::AwaitingGuestDecision
                            })
                });
            if another_person || self.has_committed_temporary_guest(player) {
                return Ok(WorkerAvailability::WaitingForEarlierPeople);
            }
            if !self.state.spaces.iter().any(|space| {
                !space.refill.is_empty()
                    && space.implementation.usable()
                    && self.action_space_fee(player, &space.id).is_ok()
                    && self.placement_permission(player, worker, &space.id).is_ok()
            }) {
                return Ok(WorkerAvailability::CardRestricted {
                    source: WorkerRestrictionSource {
                        card: source.card(),
                        owner: source.physical().owner,
                        activation_event_id: source.activation_event_id(),
                    },
                });
            }
        }
        let waiting = match worker {
            WorkerRef::ReedHut => self.state.players[player]
                .people()
                .into_iter()
                .filter(|&person| {
                    person != WorkerRef::ReedHut && !self.is_delayed_guest(player, person)
                })
                .any(|person| {
                    self.base_person_availability(player, person)
                        .is_ok_and(|availability| availability.is_available())
                }),
            WorkerRef::Guest { index } => {
                self.state.players[player].guest_workers[index].timing
                    == GuestPlacementTiming::AfterOrdinaryPeople
                    && self.has_ordinary_people()
            }
            WorkerRef::Family { .. } => false,
        };
        Ok(if waiting {
            WorkerAvailability::WaitingForEarlierPeople
        } else {
            WorkerAvailability::Available
        })
    }
    pub(crate) fn has_qualified_person(&self, player: usize) -> bool {
        self.has_committed_temporary_guest(player)
            || self.state.players[player]
                .people()
                .into_iter()
                .any(|person| {
                    self.base_person_availability(player, person)
                        .is_ok_and(|availability| {
                            matches!(
                                availability,
                                WorkerAvailability::Available
                                    | WorkerAvailability::AwaitingGuestDecision
                            )
                        })
                })
    }
    pub(crate) fn is_delayed_guest(&self, player: usize, worker: WorkerRef) -> bool {
        matches!(worker, WorkerRef::Guest { index }
            if self.state.players[player].guest_workers[index].timing == GuestPlacementTiming::AfterOrdinaryPeople)
            || self.anatomist_guest_source(player, worker).is_some()
    }
    pub(crate) fn caregiver_restricts_space(
        &self,
        player: usize,
        worker: WorkerRef,
        space: &str,
    ) -> bool {
        if self.state.round < 12
            || !self
                .scheduled_space_round(space)
                .is_some_and(|round| round >= 12)
            || self
                .state
                .card_table
                .rule_source(player, CardId::Caregiver)
                .is_none()
        {
            return false;
        }
        let placements = self.work_person_placements(player);
        placements.len() < 2
            || placements
                .iter()
                .take(2)
                .any(|(_, placed)| *placed == worker)
    }

    pub(crate) fn work_person_placements(&self, player: usize) -> Vec<(u64, WorkerRef)> {
        let board = self.state.trace[self.state.round_context.work_trace_start..]
            .iter()
            .filter_map(|event| {
                if event.actor != player || event.stage != crate::Stage::WorkerPlaceBody {
                    return None;
                }
                Some((
                    event.operation.as_ref()?.event_id,
                    event.action_use.as_ref()?.placement?.worker,
                ))
            });
        let cards = self
            .state
            .lifecycle_trace
            .iter()
            .rev()
            .take_while(|event| event.round == self.state.round)
            .filter_map(|event| {
                if event.actor != Some(player) || event.boundary.is_some() {
                    return None;
                }
                let crate::LifecycleResult::CardWorkerPlacement { person, .. } =
                    event.result.as_ref()?
                else {
                    return None;
                };
                Some((
                    event.operation.event_id,
                    self.resolve_worker_identity(player, *person)?,
                ))
            });
        let mut placements: Vec<_> = board.chain(cards).collect();
        placements.sort_unstable_by_key(|(event, _)| *event);
        placements
    }

    pub(crate) fn unused_people_at_home(&self, player: usize) -> usize {
        let actor = &self.state.players[player];
        actor
            .people()
            .into_iter()
            .filter(|&worker| {
                let present = match worker {
                    WorkerRef::Family { index } => !actor.newborns.contains(&index),
                    WorkerRef::Guest { index } => {
                        let guest = &actor.guest_workers[index];
                        guest.is_active_in_round(self.state.round)
                            && guest.use_decision != GuestUseDecision::Declined
                    }
                    WorkerRef::ReedHut => false,
                };
                present
                    && actor.person_location(worker).is_some_and(Option::is_none)
                    && self.person_on_card(player, worker).is_none()
                    && !self.state.trace[self.state.round_context.work_trace_start..]
                        .iter()
                        .any(|event| {
                            event.actor == player
                                && event.stage == crate::Stage::WorkerPlaceBody
                                && event
                                    .action_use
                                    .as_ref()
                                    .and_then(|action| action.placement)
                                    .is_some_and(|placement| placement.worker == worker)
                        })
            })
            .count()
    }

    pub(crate) fn has_remaining_placement_person(&self, player: usize) -> bool {
        self.has_committed_temporary_guest(player)
            || self.state.players[player]
                .people()
                .into_iter()
                .any(|person| {
                    self.person_availability(player, person)
                        .is_ok_and(|availability| {
                            availability.is_available()
                                || availability == WorkerAvailability::AwaitingGuestDecision
                                || (self.is_delayed_guest(player, person)
                                    && availability == WorkerAvailability::WaitingForEarlierPeople)
                        })
                })
    }
    pub(crate) fn has_ordinary_people(&self) -> bool {
        self.state
            .players
            .iter()
            .enumerate()
            .any(|(player, actor)| {
                (!self.late_placement_waits(player) && self.has_committed_temporary_guest(player))
                    || actor
                        .people()
                        .into_iter()
                        .filter(|&person| !self.is_delayed_guest(player, person))
                        .any(|person| {
                            !self.late_placement_waits(player)
                                && self
                                    .base_person_availability(player, person)
                                    .is_ok_and(|a| a.is_available())
                        })
            })
    }
    pub(crate) fn require_available_person(
        &self,
        player: usize,
        worker: WorkerRef,
    ) -> Result<(), RuleError> {
        match self.person_availability(player, worker)? {
            WorkerAvailability::Available => Ok(()),
            WorkerAvailability::CardRestricted { source } => {
                if let WorkerRef::Family { index } = worker {
                    Err(RuleError::WorkerRestricted {
                        worker: index,
                        source,
                    })
                } else {
                    Err(RuleError::InvalidDecision(format!(
                        "guest placement is restricted by card {}",
                        source.card
                    )))
                }
            }
            other => match worker {
                WorkerRef::Family { index }
                    if matches!(
                        other,
                        WorkerAvailability::Placed { .. }
                            | WorkerAvailability::PlacedOnCard { .. }
                            | WorkerAvailability::Newborn
                    ) =>
                {
                    Err(RuleError::WorkerAlreadyPlaced(index))
                }
                _ => Err(RuleError::InvalidDecision(format!(
                    "person cannot act: {other:?}"
                ))),
            },
        }
    }
    pub(crate) fn worker_availability_observations(&self) -> Vec<Vec<WorkerAvailability>> {
        self.state
            .players
            .iter()
            .enumerate()
            .map(|(player, actor)| {
                (0..actor.workers.len())
                    .map(|worker| {
                        self.worker_availability(player, worker)
                            .expect("validated family and owned cards")
                    })
                    .collect()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{GuestPlacementTiming, GuestUseDecision, GuestWorker, WorkerIdentity, WorkerRef};
    use crate::cards::CardId;

    #[test]
    fn guest_use_decisions_preserve_only_valid_placement_states() {
        for (timing, use_decision, space) in [
            (
                GuestPlacementTiming::Ordinary,
                GuestUseDecision::Accepted,
                None,
            ),
            (
                GuestPlacementTiming::Ordinary,
                GuestUseDecision::Accepted,
                Some("forest".into()),
            ),
            (
                GuestPlacementTiming::RoomResident {
                    activation_event_id: 23,
                },
                GuestUseDecision::Accepted,
                None,
            ),
            (
                GuestPlacementTiming::RoomResident {
                    activation_event_id: 23,
                },
                GuestUseDecision::Accepted,
                Some("forest".into()),
            ),
            (
                GuestPlacementTiming::AfterOrdinaryPeople,
                GuestUseDecision::Undecided,
                None,
            ),
            (
                GuestPlacementTiming::AfterOrdinaryPeople,
                GuestUseDecision::Accepted,
                Some("forest".into()),
            ),
            (
                GuestPlacementTiming::AfterOrdinaryPeople,
                GuestUseDecision::Declined,
                None,
            ),
        ] {
            let guest = GuestWorker {
                timing,
                use_decision,
                round: 1,
                space,
            };
            assert_eq!(
                serde_json::from_value::<GuestWorker>(serde_json::to_value(&guest).unwrap())
                    .unwrap(),
                guest,
            );
        }
        for wire in [
            serde_json::json!({"timing":"ordinary","round":1,"space":null}),
            serde_json::json!({"timing":{"room_resident":{"activation_event_id":23}},"use_decision":"undecided","round":2,"space":null}),
            serde_json::json!({"timing":{"room_resident":{"activation_event_id":23}},"use_decision":"declined","round":2,"space":null}),
            serde_json::json!({"timing":{"room_resident":{"activation_event_id":23,"index":0}},"use_decision":"accepted","round":2,"space":null}),
            serde_json::json!({"timing":"ordinary","use_decision":"undecided","round":1,"space":null}),
            serde_json::json!({"timing":"ordinary","use_decision":"declined","round":1,"space":null}),
            serde_json::json!({"timing":"after_ordinary_people","use_decision":"undecided","round":1,"space":"forest"}),
            serde_json::json!({"timing":"after_ordinary_people","use_decision":"declined","round":1,"space":"forest"}),
            serde_json::json!({"timing":"after_ordinary_people","use_decision":"accepted","round":1,"space":null,"extra":true}),
        ] {
            assert!(serde_json::from_value::<GuestWorker>(wire).is_err());
        }
        let guest = GuestWorker {
            timing: GuestPlacementTiming::RoundGranted {
                source: crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        card: CardId::LateSleeper,
                        owner: 0,
                        activation_event_id: 1,
                    },
                },
            },
            use_decision: GuestUseDecision::Accepted,
            round: 1,
            space: None,
        };
        let mut wire = serde_json::to_value(&guest).unwrap();
        assert_eq!(
            serde_json::from_value::<GuestWorker>(wire.clone()).unwrap(),
            guest
        );
        wire["use_decision"] = serde_json::json!("undecided");
        assert!(serde_json::from_value::<GuestWorker>(wire).is_err());
    }

    #[test]
    fn room_resident_identity_uses_its_creation_event_without_a_temporary_slot() {
        let person = WorkerIdentity::RoomResident {
            activation_event_id: 23,
        };
        assert_eq!(
            serde_json::from_value::<WorkerIdentity>(serde_json::to_value(person).unwrap())
                .unwrap(),
            person
        );
        for wire in [
            serde_json::json!({"kind":"room_resident","activation_event_id":23,"index":0}),
            serde_json::json!({"kind":"room_resident","activation_event_id":23,"round":2}),
            serde_json::json!({"kind":"room_resident","index":0,"round":2}),
        ] {
            assert!(serde_json::from_value::<WorkerIdentity>(wire).is_err());
        }
    }

    #[test]
    fn k_reed_hut_worker_reference_rejects_fields_from_other_people() {
        for person in [
            WorkerRef::Family { index: 0 },
            WorkerRef::Guest { index: 1 },
            WorkerRef::ReedHut,
        ] {
            let wire = serde_json::to_value(person).unwrap();
            assert_eq!(serde_json::from_value::<WorkerRef>(wire).unwrap(), person);
        }
        for wire in [
            serde_json::json!({"kind":"reed_hut","index":0}),
            serde_json::json!({"kind":"reed_hut","extra":true}),
            serde_json::json!({"kind":"family","index":0,"extra":true}),
            serde_json::json!({"kind":"guest","index":0,"extra":true}),
        ] {
            assert!(serde_json::from_value::<WorkerRef>(wire).is_err());
        }
    }
}
