use crate::{Game, PLAYER_COUNT, RuleError, cards};
use cards::{CardId, Modifier};

pub const LEGACY_RULES_REVISION: &str = "card-batch-272-v1";
pub const CURRENT_RULES_REVISION: &str = "card-batch-272-v2";

pub(crate) fn is_legacy_revision(revision: Option<&str>) -> Result<bool, RuleError> {
    match revision {
        None | Some(LEGACY_RULES_REVISION) => Ok(true),
        Some(CURRENT_RULES_REVISION) => Ok(false),
        Some(unknown) => Err(RuleError::UnsupportedRulesRevision(unknown.into())),
    }
}

impl Game {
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
                    &goods(&[(Good::Wood, 100), (Good::Food, 100), (Good::Sheep, 1)]),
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
    fn classic_card_animal_legacy_scope_checks_same_owner_actual_containers_only() {
        let mut containers: Vec<_> = CardId::IMPLEMENTED
            .into_iter()
            .filter(|&id| {
                cards::card(id)
                    .unwrap()
                    .modifiers
                    .iter()
                    .any(|m| matches!(m, Modifier::CardAnimalPen { .. }))
            })
            .collect();
        containers.sort_unstable();
        assert_eq!(
            containers,
            vec![
                CardId::AnimalYard,
                CardId::WildlifeReserve,
                CardId::ForestPasture
            ]
        );
        for container in containers {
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
