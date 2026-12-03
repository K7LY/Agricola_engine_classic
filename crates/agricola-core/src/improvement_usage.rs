//! Grey Matter reads completed uses of a retained physical improvement.
use crate::baking::BakingSource;
use crate::cards::{self, CardId, CardKind, Deck, RoomCostChoice};
use crate::crop_fields::CropStackRef;
use crate::farm::AnimalPen;
use crate::mooch::ConversionSource;
use crate::occupation_sources::{PhysicalRuleSource, RuleSource};
use crate::rounds::{LifecycleEvent, LifecycleResult, LifecycleSubject};
use crate::{Game, ImmediateCardOption, PLAYER_COUNT, Stage, TraceEntry};

impl Game {
    pub(crate) fn records_improvement_payment_sources(&self) -> bool {
        self.decks.contains(&Deck::Wa)
            || (0..PLAYER_COUNT).any(|player| {
                self.state
                    .card_table
                    .hand(player)
                    .is_ok_and(|hand| hand.contains(&CardId::GreyMatter))
            })
    }

    pub(crate) fn unused_improvement_functions(&self, player: usize, playing: CardId) -> u32 {
        self.state
            .card_table
            .owned(player)
            .expect("known player")
            .iter()
            .copied()
            .filter(|&card| card != playing && cards::metadata(card).kind != CardKind::Occupation)
            .filter_map(|card| {
                self.state
                    .card_table
                    .activation(card)
                    .map(|activation| PhysicalRuleSource {
                        card,
                        owner: player,
                        activation_event_id: activation.event_id,
                    })
            })
            .filter(|&source| !self.improvement_function_was_used(source))
            .count() as u32
    }

    fn improvement_function_was_used(&self, source: PhysicalRuleSource) -> bool {
        self.source_uses(RuleSource::Physical { source }.use_key()) > 0
            || self.state.card_table.reservations().any(|reservation| {
                reservation.source_activation_event_id == source.activation_event_id
                    && reservation.owner == source.owner
                    && reservation.source == source.card
            })
            || self
                .state
                .trace
                .iter()
                .any(|event| work_used_improvement(event, source))
            || self
                .state
                .lifecycle_trace
                .iter()
                .any(|event| lifecycle_used_improvement(event, source))
    }
}

fn work_used_improvement(event: &TraceEntry, source: PhysicalRuleSource) -> bool {
    if event.actor != source.owner {
        return false;
    }
    let after_activation = event
        .operation
        .as_ref()
        .is_some_and(|operation| operation.event_id >= source.activation_event_id);
    if event.stage == Stage::CardBody
        && let Some(result) = event.card.as_ref().and_then(|card| card.result.as_ref())
    {
        return result.improvement_payment_sources.contains(&source)
            || result.card == source.card && after_activation && result.bonus_points > 0;
    }
    if event.stage == Stage::ActionUseEnd
        && event
            .action_use
            .as_ref()
            .and_then(|fact| fact.card_space_visit)
            .is_some_and(|visit| visit.source.physical_rule_source().physical() == source)
    {
        return true;
    }
    event.stage == Stage::FarmBody
        && event.farm.as_ref().is_some_and(|fact| {
            let Some(result) = &fact.result else {
                return false;
            };
            fact.plow_source.is_some_and(|plow| {
                plow.activation_event_id == source.activation_event_id
                    && plow.card == source.card
                    && plow.owner == source.owner
                    && plow.acting_player == source.owner
            }) || fact
                .sow_sources
                .iter()
                .any(|sow| sow.source.physical() == source)
                || fact
                    .stable_discount
                    .is_some_and(|discount| discount.source.physical() == source)
                || fact
                    .construction_payment
                    .is_some_and(|payment| payment.source.physical() == source)
                || fact
                    .stored_reed
                    .is_some_and(|payment| payment.source == source)
                || result.sow.as_ref().is_some_and(|sow| {
                    sow.stacks.iter().any(|stack| {
                        matches!(stack, CropStackRef::Card {card, activation_event_id, ..}
                    if *card == source.card && *activation_event_id == source.activation_event_id)
                    })
                })
                || after_activation
                    && fact.room_costs.iter().any(|cost| match cost {
                        RoomCostChoice::Card { card } => *card == source.card,
                        RoomCostChoice::Franki { base_card, .. } => {
                            *base_card == Some(source.card) || source.card == CardId::FrankiPile
                        }
                        RoomCostChoice::Modified { base_card, .. } => {
                            *base_card == Some(source.card)
                        }
                        RoomCostChoice::Ordinary => false,
                    })
        })
}

fn lifecycle_used_improvement(event: &LifecycleEvent, source: PhysicalRuleSource) -> bool {
    let used_by_owner =
        event.actor == Some(source.owner) && event.operation.event_id >= source.activation_event_id;
    if let Some(LifecycleResult::Baking {
        source: baking,
        grain,
        ..
    }) = &event.result
    {
        return *grain > 0
            && match baking {
                BakingSource::Card { card } => used_by_owner && *card == source.card,
                BakingSource::MarkedActionSpace { source: actual, .. } => *actual == source,
                _ => false,
            };
    }
    if event.boundary.is_some() {
        return false;
    }
    let uses_equipment = |equipment| matches!(equipment, ConversionSource::Owned {source: actual} if actual.physical() == source);
    match &event.result {
        Some(LifecycleResult::CardConversion {
            source: equipment, ..
        }) => uses_equipment(*equipment),
        Some(LifecycleResult::CardConversionBatch { contributions, .. }) => contributions
            .iter()
            .any(|entry| uses_equipment(entry.source)),
        Some(
            LifecycleResult::CardFarmMovement { source: actual, .. }
            | LifecycleResult::AbilityReceipt { source: actual, .. }
            | LifecycleResult::AbilityConversion { source: actual, .. }
            | LifecycleResult::AbilityPoints { source: actual, .. }
            | LifecycleResult::StoredCropConversion { source: actual, .. }
            | LifecycleResult::CardAnimals { source: actual, .. },
        ) => actual.source.physical() == source,
        Some(
            LifecycleResult::TemporaryGuestCommitted { source: actual, .. }
            | LifecycleResult::TemporaryGuestCreated { source: actual, .. }
            | LifecycleResult::CardWorkerPlacement { source: actual, .. }
            | LifecycleResult::LateSleepDecision {
                source: actual,
                sleep: true,
            }
            | LifecycleResult::MinorDiscard { source: actual, .. },
        ) => actual.physical() == source,
        Some(
            LifecycleResult::StoredGoodChange {
                source: actual,
                amount,
                ..
            }
            | LifecycleResult::BeggingReceipt {
                source: actual,
                amount,
            },
        ) => {
            actual.owner == source.owner
                && actual.event_id == source.activation_event_id
                && actual.card == source.card
                && *amount > 0
        }
        Some(LifecycleResult::ImmediateCardReceipt {
            card,
            activation_event_id,
            goods,
            ..
        }) => {
            *card == source.card
                && *activation_event_id == source.activation_event_id
                && !goods.is_empty()
        }
        Some(LifecycleResult::ImmediateCardChoice {
            source_card,
            option,
        }) => {
            used_by_owner
                && *source_card == source.card
                && match option {
                    ImmediateCardOption::FinishFrankiStones
                    | ImmediateCardOption::LeaveWildAnimals => false,
                    ImmediateCardOption::RaspberrySites { cells } => !cells.is_empty(),
                    ImmediateCardOption::ReserveStableDeliveries { rounds } => !rounds.is_empty(),
                    _ => true,
                }
        }
        Some(LifecycleResult::Housing { after, .. }) => {
            used_by_owner
                && after.iter().any(|placement| {
                    placement.count > 0
                        && matches!(placement.pen, AnimalPen::Card {card} if card == source.card)
                })
        }
        Some(LifecycleResult::Payment { .. } | LifecycleResult::PlayerTransfer { .. }) => matches!(
            &event.subject, Some(LifecycleSubject::ActionSpaceFee {fee}) if fee.source.physical_rule_source().physical() == source
        ),
        _ => false,
    }
}
