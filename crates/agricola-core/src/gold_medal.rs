use crate::{
    CardId, Game, ImmediateCardOption, Inventory, LifecycleResult, PlayerScore, farm::Animal,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MedalCategory {
    Grain,
    Vegetables,
    Sheep,
    Boar,
    Cattle,
    Fields,
    Pastures,
    FencedStables,
}

impl MedalCategory {
    pub(crate) const ALL: [Self; 8] = [
        Self::Grain,
        Self::Vegetables,
        Self::Sheep,
        Self::Boar,
        Self::Cattle,
        Self::Fields,
        Self::Pastures,
        Self::FencedStables,
    ];
    fn points(self, score: &PlayerScore, animals: &Inventory, owned: &[CardId]) -> i32 {
        let animal = match self {
            Self::Grain => return score.farm.grain,
            Self::Vegetables => return score.farm.vegetables,
            Self::Fields => return score.farm.fields,
            Self::Pastures => return score.farm.pastures,
            Self::FencedStables => return score.farm.fenced_stables,
            Self::Sheep => Animal::Sheep,
            Self::Boar => Animal::Boar,
            Self::Cattle => Animal::Cattle,
        };
        let count = animals.get(&animal.good()).copied().unwrap_or(0);
        let points = crate::animal_actions::score_animal(animal, count);
        if owned.contains(&CardId::YeomanFarmer) {
            points.max(0)
        } else {
            points
        }
    }
}

impl Game {
    pub(crate) fn award_gold_medal(
        &self,
        scores: &mut [PlayerScore],
        animals: &[Inventory],
        owned: &[Vec<CardId>],
    ) {
        let Some(active) = self.state.card_table.activation(CardId::GoldMedal) else {
            return;
        };
        if !self.state.card_table.effect_is_active(CardId::GoldMedal) {
            return;
        }
        let Some(category) = self
            .state
            .lifecycle_trace
            .iter()
            .rev()
            .find_map(|e| match e.result {
                Some(LifecycleResult::ImmediateCardChoice {
                    source_card: CardId::GoldMedal,
                    option: ImmediateCardOption::MedalCategory { category },
                }) if e.operation.event_id == active.event_id => Some(category),
                _ => None,
            })
        else {
            return;
        };
        let points = |s: &PlayerScore| category.points(s, &animals[s.player], &owned[s.player]);
        if let Some(best) = scores.iter().map(points).max() {
            for score in scores.iter_mut().filter(|s| points(s) == best) {
                score.cards += 2;
                score.total += 2;
            }
        }
    }
}
