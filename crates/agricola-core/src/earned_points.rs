//! Earned card points follow successful bodies even after cards leave ownership.
use crate::{
    CardId, Game, LifecycleEvent, LifecycleResult, PLAYER_COUNT, RuleError, Stage, TraceEntry,
    occupation_sources::AbilityUseKey,
    rounds::{LifecycleEffect, LifecycleStep},
};
use std::collections::BTreeSet;

pub(crate) fn earned_card_points(
    work: &[TraceEntry],
    lifecycle: &[LifecycleEvent],
    player: usize,
) -> i64 {
    let mut operations = BTreeSet::new();
    let played = work.iter().filter_map(|event| {
        if event.actor != player {
            return None;
        }
        let points = match event.stage {
            Stage::CardBody => i64::from(event.card.as_ref()?.result.as_ref()?.bonus_points),
            Stage::FarmBody => {
                let fact = event.farm.as_ref()?;
                fact.result.as_ref()?;
                let room_waiver = fact.room_costs.iter().any(|choice| matches!(
                    choice.without_franki_discount(),
                    crate::cards::RoomCostChoice::Modified {substitutions, ..} if substitutions.spars.is_some()
                ));
                if !room_waiver && !fact.renovation_cost.is_some_and(|plan| plan.spars.is_some()) {
                    return None;
                }
                -1
            }
            _ => return None,
        };
        operations
            .insert(event.operation.as_ref()?.event_id)
            .then_some(points)
    });
    let mut total = played.fold(0_i64, |total, points| {
        total
            .checked_add(points)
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
            Some(LifecycleResult::CardFarmMovement {
                movement:
                    crate::z_animal_fences::FarmCardMovement::ChangeFarmLand {
                        change: crate::farm::FarmLandChange::Extend { .. },
                    },
                ..
            }) => 1,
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

impl Game {
    pub(crate) fn ebony_shoe_contenders(&self) -> Option<[bool; PLAYER_COUNT]> {
        let activation = self.state.card_table.activation(CardId::EbonyShoe)?;
        let key = AbilityUseKey::Physical {
            activation_event_id: activation.event_id,
        };
        if !self.state.card_table.effect_is_active(CardId::EbonyShoe) || self.source_uses(key) > 0 {
            return None;
        }
        Some(std::array::from_fn(|player| {
            !self.state.players[player].farm.fully_used()
        }))
    }

    pub(crate) fn award_ebony_shoe(
        &mut self,
        contenders: [bool; PLAYER_COUNT],
        events: &[TraceEntry],
        lifecycle_start: usize,
    ) -> Result<(), RuleError> {
        let Some(winner) = contenders
            .iter()
            .enumerate()
            .find_map(|(i, &was_incomplete)| {
                (was_incomplete && self.state.players[i].farm.fully_used()).then_some(i)
            })
        else {
            return Ok(());
        };
        let Some(source) = self.state.card_table.successful_plays().find(|play| {
            play.card == CardId::EbonyShoe
                && self
                    .state
                    .card_table
                    .activation(play.card)
                    .is_some_and(|a| a.event_id == play.event_id)
        }) else {
            return Ok(());
        };
        let (parent, cause) = events
            .iter()
            .rev()
            .find_map(|event| Some((event.operation.as_ref()?.event_id, event.action_cause)))
            .or_else(|| {
                self.state.lifecycle_trace[lifecycle_start..]
                    .last()
                    .map(|event| (event.operation.event_id, event.action_cause))
            })
            .unwrap_or((source.event_id, None));
        self.record_source_use(
            AbilityUseKey::Physical {
                activation_event_id: source.event_id,
            },
            None,
        )?;
        let points = self.operation("card-points", Some(parent))?;
        let mut step = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &points,
            None,
            Some(winner),
            LifecycleEffect::AwardCardPoints {
                source,
                bonus_points: 3,
            },
        );
        step.event.action_cause = cause;
        self.state.lifecycle.push_front(step);
        self.refresh_lifecycle_state();
        Ok(())
    }
}
