//! Food-conversion access retains both the equipment and the granting activation.
use super::*;
use crate::occupation_sources::{AbilityUseKey, PhysicalRuleSource, RuleSource};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConversionSource {
    Owned {
        source: RuleSource,
    },
    Mooch {
        equipment: PhysicalRuleSource,
        access: RuleSource,
    },
    Shared {
        equipment: PhysicalRuleSource,
        user: usize,
    },
}
impl<'de> Deserialize<'de> for ConversionSource {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum Wire {
            Owned {
                source: RuleSource,
            },
            Mooch {
                equipment: PhysicalRuleSource,
                access: RuleSource,
            },
            Shared {
                equipment: PhysicalRuleSource,
                user: usize,
            },
        }
        match Wire::deserialize(deserializer)? {
            Wire::Owned { source } => Ok(Self::Owned { source }),
            Wire::Mooch { equipment, access }
                if access.card() == CardId::Mooch
                    && cards::metadata(equipment.card).kind != cards::CardKind::Occupation
                    && equipment.owner != access.physical().owner =>
            {
                Ok(Self::Mooch { equipment, access })
            }
            Wire::Shared { equipment, user }
                if equipment.card == CardId::Gauger
                    && user < PLAYER_COUNT
                    && user != equipment.owner =>
            {
                Ok(Self::Shared { equipment, user })
            }
            _ => Err(serde::de::Error::custom("invalid conversion access source")),
        }
    }
}
impl ConversionSource {
    pub fn card(self) -> CardId {
        match self {
            Self::Owned { source } => source.card(),
            Self::Mooch { equipment, .. } | Self::Shared { equipment, .. } => equipment.card,
        }
    }
    pub fn user(self) -> usize {
        match self {
            Self::Owned { source } => source.user(),
            Self::Mooch { access, .. } => access.user(),
            Self::Shared { user, .. } => user,
        }
    }
    pub(crate) fn use_key(self) -> (AbilityUseKey, Option<AbilityUseKey>) {
        match self {
            Self::Owned { source } => (source.use_key(), None),
            Self::Shared { equipment, .. } => {
                (RuleSource::Physical { source: equipment }.use_key(), None)
            }
            Self::Mooch { equipment, access } => (
                RuleSource::Physical { source: equipment }.use_key(),
                Some(access.use_key()),
            ),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MoochAccess {
    pub source: PhysicalRuleSource,
    pub other_player: usize,
    pub operation: OperationRef,
}
impl<'de> Deserialize<'de> for MoochAccess {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            source: PhysicalRuleSource,
            other_player: usize,
            operation: OperationRef,
        }
        let wire = Wire::deserialize(deserializer)?;
        if wire.source.card != CardId::Mooch
            || wire.other_player >= PLAYER_COUNT
            || wire.other_player == wire.source.owner
            || wire.operation.event_id == 0
            || wire.operation.target != "mooch-selection"
            || wire.operation.parent_event_id != Some(wire.source.activation_event_id)
        {
            return Err(serde::de::Error::custom("invalid Mooch player selection"));
        }
        Ok(Self {
            source: wire.source,
            other_player: wire.other_player,
            operation: wire.operation,
        })
    }
}
impl Game {
    fn live_mooch_access(&self, player: usize) -> Option<(RuleSource, &MoochAccess)> {
        let source = self.state.card_table.rule_source(player, CardId::Mooch)?;
        if !self.state.card_table.rule_source_live(source) {
            return None;
        }
        let access = self
            .state
            .mooch_access
            .as_ref()
            .filter(|access| access.source == source.physical())?;
        let selected = self.state.lifecycle_trace.iter().position(|event| event.boundary.is_none() && matches!(&event.result, Some(LifecycleResult::MoochSelection { access: result }) if result == access))?;
        if self
            .state
            .lifecycle_trace
            .iter()
            .skip(selected + 1)
            .any(|event| {
                event.operation.target == "harvest" && event.boundary == Some(Boundary::End)
            })
        {
            return None;
        }
        Some((source, access))
    }
    pub(crate) fn mooch_cards(&self, player: usize) -> Vec<CardId> {
        let Some((_, access)) = self.live_mooch_access(player) else {
            return vec![];
        };
        self.state
            .card_table
            .active_owned(access.other_player)
            .unwrap_or_default()
            .into_iter()
            .filter(|card| cards::metadata(*card).kind != cards::CardKind::Occupation)
            .collect()
    }
    fn foreign_gauger(&self, user: usize) -> Option<PhysicalRuleSource> {
        self.state
            .players
            .iter()
            .filter(|player| player.id != user)
            .find_map(|player| {
                self.state
                    .card_table
                    .physical_rule_source(player.id, CardId::Gauger)
            })
    }
    pub(crate) fn conversion_cards(&self, player: usize) -> Result<Vec<CardId>, RuleError> {
        let mut cards = self
            .state
            .card_table
            .rule_cards(player)
            .map_err(crate::card_actions::card_error)?;
        cards.extend(self.mooch_cards(player));
        if self.foreign_gauger(player).is_some() {
            cards.insert(CardId::Gauger);
        }
        Ok(cards.into_iter().collect())
    }
    pub(crate) fn conversion_source(
        &self,
        player: usize,
        card: CardId,
        recipe_index: usize,
    ) -> Result<ConversionSource, RuleError> {
        if card == CardId::Bonfire
            && self
                .state
                .card_table
                .activation(card)
                .is_none_or(|activation| {
                    !self.source_used_in_round(AbilityUseKey::Physical {
                        activation_event_id: activation.event_id,
                    })
                })
        {
            return Err(RuleError::InvalidDecision(
                "the bonfire is only lit in its burn round".into(),
            ));
        }
        if let Some(source) = self.state.card_table.rule_source(player, card) {
            return Ok(ConversionSource::Owned { source });
        }
        if card == CardId::Gauger
            && let Some(equipment) = self.foreign_gauger(player)
        {
            return Ok(ConversionSource::Shared {
                equipment,
                user: player,
            });
        }
        let (access, selected) = self
            .live_mooch_access(player)
            .ok_or_else(|| RuleError::InvalidDecision("conversion access is inactive".into()))?;
        if cards::metadata(card).kind == cards::CardKind::Occupation {
            return Err(RuleError::InvalidDecision(
                "Mooch cannot use occupations".into(),
            ));
        }
        let definition = cards::card(card).map_err(crate::card_actions::card_error)?;
        let recipe = definition
            .conversions
            .get(recipe_index)
            .ok_or_else(|| RuleError::InvalidDecision("unknown conversion recipe".into()))?;
        if !matches!(
            recipe.trigger.target,
            cards::Target::Game
                | cards::Target::BreadBake
                | cards::Target::Harvest
                | cards::Target::HarvestFeeding
        ) || recipe.input_per_unit.is_empty()
            || recipe.input_per_unit.keys().any(|good| {
                !matches!(
                    good,
                    Good::Sheep
                        | Good::Boar
                        | Good::Cattle
                        | Good::Vegetable
                        | Good::Grain
                        | Good::Wood
                        | Good::Clay
                        | Good::Reed
                        | Good::Stone
                )
            })
            || recipe
                .output_per_unit
                .keys()
                .chain(recipe.deferred_output_per_unit.keys())
                .any(|good| *good != Good::Food)
            || recipe
                .output_per_unit
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                .saturating_add(
                    recipe
                        .deferred_output_per_unit
                        .get(&Good::Food)
                        .copied()
                        .unwrap_or(0),
                )
                == 0
        {
            return Err(RuleError::InvalidDecision(
                "Mooch only permits ordinary food conversion".into(),
            ));
        }
        let equipment = self
            .state
            .card_table
            .rule_source(selected.other_player, card)
            .filter(|source| matches!(source, RuleSource::Physical { .. }))
            .ok_or_else(|| {
                RuleError::InvalidDecision("selected equipment is no longer owned".into())
            })?
            .physical();
        Ok(ConversionSource::Mooch { equipment, access })
    }
    pub(crate) fn validate_conversion_source(
        &self,
        player: usize,
        card: CardId,
        recipe_index: usize,
        source: ConversionSource,
    ) -> Result<(), RuleError> {
        if self.conversion_source(player, card, recipe_index)? != source {
            return Err(RuleError::InvalidDecision(
                "conversion equipment or access source changed".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn select_mooch_player(
        &mut self,
        source: AbilityReceiptSource,
        other_player: usize,
        operation: &OperationRef,
    ) -> Result<MoochAccess, RuleError> {
        if source.source.card() != CardId::Mooch
            || !matches!(source.source, RuleSource::Physical { .. })
            || other_player >= PLAYER_COUNT
            || other_player == source.source.user()
            || !self.state.card_table.rule_source_live(source.source)
            || source.trigger_event_id != source.source.activation_event_id()
        {
            return Err(RuleError::InvalidDecision(
                "invalid Mooch play selection".into(),
            ));
        }
        let access = MoochAccess {
            source: source.source.physical(),
            other_player,
            operation: operation.clone(),
        };
        self.state.mooch_access = Some(access.clone());
        Ok(access)
    }
}
