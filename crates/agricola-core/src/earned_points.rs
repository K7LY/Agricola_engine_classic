//! Earned card points follow successful bodies even after cards leave ownership.
use crate::{LifecycleEvent, LifecycleResult, Stage, TraceEntry};
use std::collections::BTreeSet;

pub(crate) fn earned_card_points(
    work: &[TraceEntry],
    lifecycle: &[LifecycleEvent],
    player: usize,
) -> i64 {
    let mut operations = BTreeSet::new();
    let played = work.iter().filter_map(|event| {
        if event.actor != player || event.stage != Stage::CardBody {
            return None;
        }
        let points = event.card.as_ref()?.result.as_ref()?.bonus_points;
        operations
            .insert(event.operation.as_ref()?.event_id)
            .then_some(points)
    });
    let mut total = played.fold(0_i64, |total, points| {
        total
            .checked_add(i64::from(points))
            .expect("accepted card points fit the score domain")
    });
    for event in lifecycle {
        if event.actor != Some(player)
            || event.boundary.is_some()
            || !operations.insert(event.operation.event_id)
        {
            continue;
        }
        let points = match event.result.as_ref() {
            Some(LifecycleResult::DisasterDues {
                outcome: crate::year_of_disaster::DisasterPayment::NegativePoint,
                ..
            }) => -1,
            Some(LifecycleResult::CardWorkerPlacement { bonus_points, .. })
            | Some(LifecycleResult::CardPoints { bonus_points, .. })
            | Some(LifecycleResult::AbilityPoints { bonus_points, .. })
            | Some(LifecycleResult::OysterEaterPoint { bonus_points, .. })
            | Some(LifecycleResult::PlayerFoodForPoints {
                trade: crate::cards::FoodPointTrade { bonus_points, .. },
                ..
            })
            | Some(LifecycleResult::NightWatchExchange { bonus_points, .. })
            | Some(LifecycleResult::AbilityConversion { bonus_points, .. })
            | Some(LifecycleResult::TableConversion { bonus_points, .. })
            | Some(LifecycleResult::CardConversion { bonus_points, .. }) => {
                i64::from(*bonus_points)
            }
            Some(LifecycleResult::CardConversionBatch { contributions, .. }) => {
                contributions.iter().fold(0_i64, |total, contribution| {
                    total
                        .checked_add(i64::from(contribution.bonus_points))
                        .expect("accepted card points fit the score domain")
                })
            }
            _ => 0,
        };
        total = total
            .checked_add(points)
            .expect("accepted card points fit the score domain");
    }
    total
}
