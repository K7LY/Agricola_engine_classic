//! Food markers attach to the majors available at the actual Chronicle play.
use super::*;
use crate::{
    card_table::CardPlayHistory,
    occupation_sources::{PhysicalRuleSource, RuleSource},
    rounds::LifecycleEffect,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MajorFoodMarkerObservation {
    pub source: PhysicalRuleSource,
    pub improvements: Vec<CardId>,
}
impl Game {
    pub(crate) fn validate_major_food_marker_source(
        &self,
        source: CardPlayHistory,
    ) -> Result<(), RuleError> {
        if source.card != CardId::Chronicle
            || self.stored_good_source(source.owner, source.card) != Some(source)
        {
            return Err(RuleError::InvalidDecision(
                "Chronicle marker lost its actual play source".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn queue_major_food_markers(
        &mut self,
        source: CardPlayHistory,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        self.validate_major_food_marker_source(source)?;
        let improvements: Vec<_> = self
            .state
            .card_table
            .major_supply()
            .iter()
            .copied()
            .collect();
        let operation = self.operation("card-stock", Some(source.event_id))?;
        let mut queue = VecDeque::new();
        Self::queue_operation(
            &mut queue,
            self.state.phase,
            self.state.round,
            &operation,
            Some(source.owner),
            LifecycleEffect::MarkMajorFood {
                source,
                improvements: improvements.clone(),
            },
        );
        for step in &mut queue {
            step.event.action_cause = cause;
            step.event.subject = Some(LifecycleSubject::MajorFoodMarkers {
                source,
                improvements: improvements.clone(),
            });
        }
        queue.append(&mut self.state.lifecycle);
        self.state.lifecycle = queue;
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn chronicle_marker_available(
        &self,
        source: PhysicalRuleSource,
        major: CardId,
    ) -> bool {
        if source.card != CardId::Chronicle
            || !self
                .state
                .card_table
                .rule_source_live(RuleSource::Physical { source })
        {
            return false;
        }
        let mut marked = false;
        for event in &self.state.lifecycle_trace {
            if event.boundary.is_some() {
                continue;
            }
            match &event.result {
                Some(LifecycleResult::MajorFoodMarkers {
                    source: actual,
                    improvements,
                }) if actual.owner == source.owner
                    && actual.card == source.card
                    && actual.event_id == source.activation_event_id
                    && improvements.contains(&major) =>
                {
                    marked = true;
                }
                Some(LifecycleResult::AbilityReceipt {
                    from:
                        GoodsSource::MajorImprovementMarker {
                            card,
                            source: actual,
                        },
                    ..
                }) if *card == major && *actual == source => return false,
                _ => {}
            }
        }
        marked
    }
    pub(crate) fn major_food_marker_observations(&self) -> Vec<MajorFoodMarkerObservation> {
        let mut observations: Vec<_> = (0..PLAYER_COUNT)
            .filter_map(|owner| {
                let source = self
                    .state
                    .card_table
                    .rule_source(owner, CardId::Chronicle)?
                    .physical();
                Some(MajorFoodMarkerObservation {
                    source,
                    improvements: Vec::new(),
                })
            })
            .collect();
        if observations.is_empty() {
            return observations;
        }
        let mut markers: BTreeMap<PhysicalRuleSource, (BTreeSet<CardId>, BTreeSet<CardId>)> =
            observations
                .iter()
                .filter_map(|observation| {
                    let source = observation.source;
                    self.state
                        .card_table
                        .rule_source_live(RuleSource::Physical { source })
                        .then_some((source, (BTreeSet::new(), BTreeSet::new())))
                })
                .collect();
        if markers.is_empty() {
            return observations;
        }
        for event in &self.state.lifecycle_trace {
            if event.boundary.is_some() {
                continue;
            }
            match &event.result {
                Some(LifecycleResult::MajorFoodMarkers {
                    source,
                    improvements,
                }) => {
                    let source = PhysicalRuleSource {
                        card: source.card,
                        owner: source.owner,
                        activation_event_id: source.event_id,
                    };
                    if let Some((marked, _)) = markers.get_mut(&source) {
                        marked.extend(improvements.iter().copied());
                    }
                }
                Some(LifecycleResult::AbilityReceipt {
                    from: GoodsSource::MajorImprovementMarker { card, source },
                    ..
                }) => {
                    if let Some((_, claimed)) = markers.get_mut(source) {
                        claimed.insert(*card);
                    }
                }
                _ => {}
            }
        }
        for observation in &mut observations {
            if let Some((marked, claimed)) = markers.get(&observation.source) {
                observation.improvements = CardId::MAJORS
                    .into_iter()
                    .filter(|major| marked.contains(major) && !claimed.contains(major))
                    .collect();
            }
        }
        observations
    }
    pub(crate) fn validate_chronicle_marker_receipt(
        &self,
        player: usize,
        source: &AbilityReceiptSource,
        major: CardId,
        marker: PhysicalRuleSource,
        received: &Inventory,
    ) -> Result<(), RuleError> {
        if player != marker.owner
            || source.source != (RuleSource::Physical { source: marker })
            || source.key != source.source.boundary_key(0)
            || received != &goods(&[(Good::Food, 1)])
            || !self.chronicle_marker_available(marker, major)
            || !self
                .state
                .card_table
                .successful_plays()
                .any(|play| play.card == major && play.event_id == source.trigger_event_id)
        {
            return Err(RuleError::InvalidDecision(
                "Chronicle receipt lost its available marker or actual acquisition".into(),
            ));
        }
        Ok(())
    }
}
