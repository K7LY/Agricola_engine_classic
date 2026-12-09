use crate::z_animal_fences::FarmCardMovement;
use crate::{Command, EffectOption, Game, PLAYER_COUNT, RuleError, cards};
use cards::{CardId, Modifier};

pub const LEGACY_RULES_REVISION: &str = "card-batch-272-v1";
const STANDING_MAYPOLE_REVISION: &str = "card-batch-272-v2";
const FALLEN_MAYPOLE_REVISION: &str = "card-batch-272-v3";
pub const CURRENT_RULES_REVISION: &str = "card-batch-272-v4";

/// Identifies the compatibility checks needed before replaying a history.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RulesRevision {
    V1,
    V2,
    V3,
    V4,
}

impl RulesRevision {
    pub const CURRENT: Self = Self::V4;

    pub fn parse(revision: Option<&str>) -> Result<Self, RuleError> {
        match revision {
            None | Some(LEGACY_RULES_REVISION) => Ok(Self::V1),
            Some(STANDING_MAYPOLE_REVISION) => Ok(Self::V2),
            Some(FALLEN_MAYPOLE_REVISION) => Ok(Self::V3),
            Some(CURRENT_RULES_REVISION) => Ok(Self::CURRENT),
            Some(unknown) => Err(RuleError::UnsupportedRulesRevision(unknown.into())),
        }
    }

    /// Reject a historical decision whose original behavior cannot be replayed.
    pub fn check_recovery_command(self, command: &Command) -> Result<(), RuleError> {
        match command {
            Command::ChooseEffectOption { option, .. } => self.check_effect_option(option),
            Command::ChooseFarm { room_costs, .. } => self.check_room_costs(room_costs),
            _ => Ok(()),
        }
    }

    pub(crate) fn check_room_costs(self, rooms: &[cards::RoomCostChoice]) -> Result<(), RuleError> {
        if matches!(self, Self::V1 | Self::V2 | Self::V3)
            && rooms.iter().any(|choice| {
                matches!(
                    choice,
                    cards::RoomCostChoice::Modified { substitutions, .. }
                    | cards::RoomCostChoice::Franki { substitutions, .. }
                        if substitutions.frame == Some(cards::FrameMaterial::ClayAndStone)
                )
            })
        {
            return Err(RuleError::IncompatibleLegacyCardRuling(
                CardId::FrameBuilder,
            ));
        }
        Ok(())
    }

    /// Check the reconstructed boundary before its choices or rewards can be consumed.
    pub fn check_reconstructed_state(self, game: &mut Game) -> Result<(), RuleError> {
        if self == Self::V1 {
            game.ensure_legacy_card_animal_compatibility()?;
        }
        if self != Self::CURRENT {
            if let Some(card) = game.changed_legacy_timing_choice() {
                return Err(RuleError::IncompatibleLegacyCardRuling(card));
            }
            if game.legacy_frame_exchange_changes_decision() {
                return Err(RuleError::IncompatibleLegacyCardRuling(
                    CardId::FrameBuilder,
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn check_effect_option(self, option: &EffectOption) -> Result<(), RuleError> {
        match (self, option) {
            (
                Self::V1 | Self::V2,
                EffectOption::FarmCardMovement {
                    movement:
                        FarmCardMovement::PlaceMaypole { .. } | FarmCardMovement::TipMaypole {},
                },
            ) => Err(RuleError::IncompatibleLegacyMaypole),
            _ => Ok(()),
        }
    }
}

impl Game {
    fn legacy_frame_exchange_changes_decision(&mut self) -> bool {
        let cards = &self.state.card_table;
        if !cards.effect_is_active(CardId::FrameBuilder)
            || !cards.effect_is_active(CardId::AlternativeDesigner)
            || !(0..PLAYER_COUNT).any(|player| {
                cards.rule_source(player, CardId::FrameBuilder).is_some()
                    && cards
                        .rule_source(player, CardId::AlternativeDesigner)
                        .is_some()
            })
        {
            return false;
        }

        // A cheaper room can open another card's timing window before a room payment is chosen.
        let timing = self.timing_observation();
        let changed = if timing.is_some() {
            self.frame_exchange = cards::FrameExchange::Single;
            self.timing_observation() != timing
        } else {
            let automatic = self.automatic_advance_available();
            self.frame_exchange = cards::FrameExchange::Single;
            self.automatic_advance_available() != automatic
        };
        self.frame_exchange = cards::FrameExchange::PerMaterial;
        changed
    }

    /// Admission check for data made before RUL-037. Call after every historical
    /// command, including automatic progress, before exposing replayed results.
    pub fn ensure_legacy_card_animal_compatibility(&self) -> Result<(), RuleError> {
        for player in 0..PLAYER_COUNT {
            let owned = self.state.card_table.owned(player).expect("known player");
            if !owned.contains(&CardId::DrinkingTrough) {
                continue;
            }
            for &container in owned {
                if cards::card(container).is_ok_and(|definition| {
                    definition
                        .modifiers
                        .iter()
                        .any(|modifier| matches!(modifier, Modifier::CardAnimalPen { .. }))
                }) {
                    return Err(RuleError::IncompatibleLegacyCardAnimals { player, container });
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card_table::CardTable;
    use crate::cards::CostChoice;
    use crate::{Good, goods};

    fn owned_fixture(plays: &[(usize, CardId)]) -> Game {
        let plays: Vec<_> = [
            (0, CardId::Woodcutter),
            (0, CardId::Stonecutter),
            (0, CardId::WellBuilder),
            (1, CardId::ClayMixer),
            (1, CardId::ClayWorker),
            (1, CardId::OrganicFarmer),
        ]
        .into_iter()
        .chain(plays.iter().copied())
        .collect();
        let mut hands: [Vec<CardId>; PLAYER_COUNT] = Default::default();
        for &(player, card) in &plays {
            hands[player].push(card);
        }
        let mut game = Game::new(0, 0).unwrap();
        game.state.card_table = CardTable::new(hands).unwrap();
        for (index, &(player, card)) in plays.iter().enumerate() {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    player,
                    card,
                    &goods(&[
                        (Good::Wood, 100),
                        (Good::Clay, 1),
                        (Good::Food, 100),
                        (Good::Sheep, 1),
                    ]),
                    CostChoice::Resources,
                    Some(2),
                    1,
                )
                .unwrap();
            game.state
                .card_table
                .commit_play(prepared, index as u64 + 1)
                .unwrap();
        }
        game
    }

    #[test]
    fn earlier_room_payments_remain_admissible_except_for_the_new_frame_choice() {
        let room = |frame| cards::RoomCostChoice::Modified {
            base_card: None,
            substitutions: cards::HouseCostPlan {
                frame: Some(frame),
                ..cards::HouseCostPlan::ordinary()
            },
        };
        RulesRevision::V3
            .check_room_costs(&[
                room(cards::FrameMaterial::Clay),
                room(cards::FrameMaterial::Stone),
            ])
            .unwrap();
        let both = [room(cards::FrameMaterial::ClayAndStone)];
        assert_eq!(
            RulesRevision::V3.check_room_costs(&both),
            Err(RuleError::IncompatibleLegacyCardRuling(
                CardId::FrameBuilder
            ))
        );
        RulesRevision::V4.check_room_costs(&both).unwrap();
    }

    #[test]
    fn classic_card_animal_legacy_scope_checks_same_owner_actual_containers_only() {
        for container in [
            CardId::AnimalYard,
            CardId::WildlifeReserve,
            CardId::ForestPasture,
            CardId::HomeZoo,
            CardId::Alm,
        ] {
            owned_fixture(&[(0, container)])
                .ensure_legacy_card_animal_compatibility()
                .unwrap();
            owned_fixture(&[(0, container), (1, CardId::DrinkingTrough)])
                .ensure_legacy_card_animal_compatibility()
                .unwrap();
            let overlap = owned_fixture(&[(0, container), (0, CardId::DrinkingTrough)]);
            assert_eq!(
                overlap.ensure_legacy_card_animal_compatibility(),
                Err(RuleError::IncompatibleLegacyCardAnimals {
                    player: 0,
                    container
                })
            );
        }
        owned_fixture(&[(0, CardId::DrinkingTrough), (0, CardId::ShepherdsPipe)])
            .ensure_legacy_card_animal_compatibility()
            .unwrap();
    }
}
