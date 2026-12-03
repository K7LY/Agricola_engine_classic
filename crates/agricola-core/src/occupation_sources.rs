//! Physical activations identify cards; a borrowing proof identifies an independent user.
use crate::{
    PLAYER_COUNT,
    cards::{self, CardId},
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct PhysicalRuleSource {
    pub card: CardId,
    pub owner: usize,
    pub activation_event_id: u64,
}
impl PhysicalRuleSource {
    pub fn validate(self) -> Result<(), &'static str> {
        if self.owner >= PLAYER_COUNT || self.activation_event_id == 0 {
            Err("invalid physical rule source")
        } else {
            Ok(())
        }
    }
}
impl<'de> Deserialize<'de> for PhysicalRuleSource {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            card: CardId,
            owner: usize,
            activation_event_id: u64,
        }
        let wire = Wire::deserialize(deserializer)?;
        let source = Self {
            card: wire.card,
            owner: wire.owner,
            activation_event_id: wire.activation_event_id,
        };
        source.validate().map_err(serde::de::Error::custom)?;
        Ok(source)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AbilityUseKey {
    Physical {
        activation_event_id: u64,
    },
    Borrowed {
        jack_activation_event_id: u64,
        card: CardId,
    },
}
impl<'de> Deserialize<'de> for AbilityUseKey {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum Wire {
            Physical {
                activation_event_id: u64,
            },
            Borrowed {
                jack_activation_event_id: u64,
                card: CardId,
            },
        }
        match Wire::deserialize(deserializer)? {
            Wire::Physical {
                activation_event_id,
            } if activation_event_id > 0 => Ok(Self::Physical {
                activation_event_id,
            }),
            Wire::Borrowed {
                jack_activation_event_id,
                card,
            } if jack_activation_event_id > 0 && borrowable(card) => Ok(Self::Borrowed {
                jack_activation_event_id,
                card,
            }),
            _ => Err(serde::de::Error::custom("invalid occupation use history")),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LeaseExpiry {
    NextWorkTurn {
        work_phase_event_id: u64,
        actor: usize,
    },
    WorkTurnEnd {
        event_id: u64,
    },
    HarvestPhaseEnd {
        event_id: u64,
    },
    RoundStartEnd {
        event_id: u64,
    },
    WorkPhaseEnd {
        event_id: u64,
    },
}
impl LeaseExpiry {
    pub fn event_id(self) -> u64 {
        match self {
            Self::NextWorkTurn {
                work_phase_event_id,
                ..
            } => work_phase_event_id,
            Self::WorkTurnEnd { event_id }
            | Self::HarvestPhaseEnd { event_id }
            | Self::RoundStartEnd { event_id }
            | Self::WorkPhaseEnd { event_id } => event_id,
        }
    }
    pub fn validate(self) -> Result<(), &'static str> {
        if self.event_id() == 0
            || matches!(self,Self::NextWorkTurn {actor,..} if actor>=PLAYER_COUNT)
        {
            Err("invalid occupation lease expiry")
        } else {
            Ok(())
        }
    }
}
/// Expiry belongs to CardTable's one current lease, never to a copied receipt or stored-goods identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct BorrowedRuleSource {
    pub jack: PhysicalRuleSource,
    pub copied: PhysicalRuleSource,
    pub event_id: u64,
}
impl BorrowedRuleSource {
    pub fn validate(self) -> Result<(), &'static str> {
        self.jack.validate()?;
        self.copied.validate()?;
        if self.jack.card != CardId::JackOfAllTrades
            || self.copied.card == self.jack.card
            || !borrowable(self.copied.card)
            || self.jack.owner == self.copied.owner
            || self.event_id == 0
        {
            Err("invalid borrowed occupation source")
        } else {
            Ok(())
        }
    }
}
impl<'de> Deserialize<'de> for BorrowedRuleSource {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            jack: PhysicalRuleSource,
            copied: PhysicalRuleSource,
            event_id: u64,
        }
        let wire = Wire::deserialize(deserializer)?;
        let source = Self {
            jack: wire.jack,
            copied: wire.copied,
            event_id: wire.event_id,
        };
        source.validate().map_err(serde::de::Error::custom)?;
        Ok(source)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct OccupationLease {
    pub source: BorrowedRuleSource,
    pub expiry: LeaseExpiry,
}
impl OccupationLease {
    pub fn validate(self) -> Result<(), &'static str> {
        self.source.validate()?;
        self.expiry.validate()
    }
    pub fn rule_source(self) -> RuleSource {
        RuleSource::Borrowed {
            source: self.source,
        }
    }
}
impl<'de> Deserialize<'de> for OccupationLease {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            source: BorrowedRuleSource,
            expiry: LeaseExpiry,
        }
        let wire = Wire::deserialize(deserializer)?;
        let lease = Self {
            source: wire.source,
            expiry: wire.expiry,
        };
        lease.validate().map_err(serde::de::Error::custom)?;
        Ok(lease)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RuleSource {
    Physical { source: PhysicalRuleSource },
    Borrowed { source: BorrowedRuleSource },
}
impl RuleSource {
    pub fn physical(self) -> PhysicalRuleSource {
        match self {
            Self::Physical { source } => source,
            Self::Borrowed { source } => source.copied,
        }
    }
    pub fn stock(self) -> PhysicalRuleSource {
        match self {
            Self::Physical { source } => source,
            Self::Borrowed { source } => source.jack,
        }
    }
    pub fn user(self) -> usize {
        match self {
            Self::Physical { source } => source.owner,
            Self::Borrowed { source } => source.jack.owner,
        }
    }
    pub fn card(self) -> CardId {
        self.physical().card
    }
    pub fn activation_event_id(self) -> u64 {
        self.physical().activation_event_id
    }
    pub fn boundary_key(self, ability_index: u16) -> crate::abilities::BoundaryKey {
        match self {
            Self::Physical { source } => crate::abilities::BoundaryKey::Ability {
                instance_id: source.activation_event_id,
                ability_index,
            },
            Self::Borrowed { source } => crate::abilities::BoundaryKey::BorrowedAbility {
                lease_event_id: source.event_id,
                ability_index,
            },
        }
    }
    pub fn use_key(self) -> AbilityUseKey {
        match self {
            Self::Physical { source } => AbilityUseKey::Physical {
                activation_event_id: source.activation_event_id,
            },
            Self::Borrowed { source } => AbilityUseKey::Borrowed {
                jack_activation_event_id: source.jack.activation_event_id,
                card: source.copied.card,
            },
        }
    }
}
/// The borrowing rule excludes occupations with incompatible permissions.
pub fn borrowable(card: CardId) -> bool {
    cards::counts_as_occupation(card)
        && !matches!(
            card.source_id(),
            "107003"
                | "101198"
                | "101244"
                | "101248"
                | "101184"
                | "103332"
                | "105006"
                | "107007"
                | "110043"
        )
}
