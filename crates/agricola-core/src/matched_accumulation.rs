use crate::{ActionSpace, Good};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccumulationChoice {
    pub space: String,
    pub good: Good,
}

pub(crate) fn choices(spaces: &[ActionSpace], player_count: usize) -> Vec<AccumulationChoice> {
    let goods = if player_count == 5 {
        &[Good::Wood, Good::Clay, Good::Stone][..]
    } else {
        &[Good::Wood, Good::Clay][..]
    };
    let printed: Vec<_> = crate::fixed_spaces()
        .into_iter()
        .chain([crate::round_space("stone_1"), crate::round_space("stone_2")])
        .collect();
    let mut result = Vec::new();
    for &good in goods {
        let eligible: Vec<_> = spaces
            .iter()
            .filter(|space| {
                match space.source {
                    crate::action_spaces::ActionSpaceSource::Board => printed.iter().any(|definition| {
                        definition.id == space.id && definition.refill.contains_key(&good)
                    }),
                    crate::action_spaces::ActionSpaceSource::Card { source } => {
                        crate::cards::card(source.card).is_ok_and(|definition| {
                            definition.modifiers.iter().any(|modifier| matches!(modifier,
                                crate::cards::Modifier::AdditionalActionSpace { rule }
                                if rule.id == space.id && matches!(rule.reward,
                                    crate::action_spaces::AdditionalActionSpaceReward::Accumulate { good: printed_good, .. }
                                    if printed_good == good)))
                        })
                    }
                }
            })
            .filter_map(|space| {
                let amount = space.accumulation.get(&good).copied().unwrap_or(0);
                (amount > 0).then_some((space, amount))
            })
            .collect();
        for (space, amount) in &eligible {
            if eligible
                .iter()
                .any(|(other, quantity)| other.id != space.id && quantity == amount)
            {
                result.push(AccumulationChoice {
                    space: space.id.clone(),
                    good,
                });
            }
        }
    }
    result
}
