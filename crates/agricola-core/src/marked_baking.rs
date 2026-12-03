//! A physical arrow adds one independent, optional bread-baking action.
use crate::occupation_sources::{PhysicalRuleSource, RuleSource};
use crate::rounds::{LifecycleEffect, LifecycleStep};
use crate::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BakingActionMarker {
    pub source: PhysicalRuleSource,
    pub space: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MarkedActionChoice {
    Printed,
    PrintedAndBake,
    Bake {
        card: CardId,
        recipe_index: usize,
        units: u32,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BakingMarkerObservation {
    pub player: usize,
    pub source_card: CardId,
    pub spaces: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkedActionObservation {
    pub player: usize,
    pub marker: BakingActionMarker,
    pub choices: Vec<MarkedActionChoice>,
}
impl Game {
    pub fn baking_marker_observation(&self) -> Option<BakingMarkerObservation> {
        let LifecycleEffect::AwaitBakingMarker { source } = self.state.lifecycle.front()?.effect
        else {
            return None;
        };
        self.state
            .card_table
            .rule_source_live(RuleSource::Physical { source })
            .then(|| BakingMarkerObservation {
                player: source.owner,
                source_card: source.card,
                spaces: self
                    .state
                    .spaces
                    .iter()
                    .map(|space| space.id.clone())
                    .collect(),
            })
    }
    pub(crate) fn choose_baking_marker(
        &mut self,
        player: usize,
        source_card: CardId,
        space: String,
    ) -> Result<(), RuleError> {
        let choice = self
            .baking_marker_observation()
            .ok_or(RuleError::DecisionRequired)?;
        if choice.player != player
            || choice.source_card != source_card
            || !choice.spaces.contains(&space)
        {
            return Err(RuleError::InvalidDecision(
                "invalid revealed baking marker space".into(),
            ));
        }
        let source = self
            .state
            .card_table
            .rule_source(player, source_card)
            .ok_or(RuleError::DecisionRequired)?
            .physical();
        let marker = BakingActionMarker { source, space };
        self.state
            .card_table
            .place_baking_marker(marker.clone())
            .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
        let mut step = self.state.lifecycle.pop_front().expect("observed marker");
        step.event.result = Some(LifecycleResult::BakingMarkerPlacement { marker });
        self.state.lifecycle_trace.push(step.event);
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn printed_space_action_available(
        &self,
        player: usize,
        worker: WorkerRef,
        space: &str,
    ) -> bool {
        self.printed_space_action_available_without_mail(player, worker, space)
            || self.mail_unlocks_space(player, worker, space)
    }

    pub(crate) fn printed_space_action_available_without_mail(
        &self,
        player: usize,
        worker: WorkerRef,
        space: &str,
    ) -> bool {
        if self
            .state
            .spaces
            .iter()
            .find(|candidate| candidate.id == space)
            .is_some_and(|candidate| self.marked_empty_accumulation(player, candidate))
        {
            return false;
        }
        if Self::farm_only_space(space) && !self.has_farm_action(player, space) {
            return false;
        }
        if Self::family_space(space)
            && space != "p5_occupation_or_family_growth"
            && !self.can_grow_family_with_person(player, space, worker)
        {
            return false;
        }
        if self.card_only_space(space) && !self.has_card_opportunity_at(player, space) {
            return false;
        }
        if space == "p5_occupation_or_family_growth"
            && !self.can_grow_family_with_person(player, space, worker)
            && !self.has_card_opportunity_at(player, space)
        {
            return false;
        }
        true
    }
    pub(crate) fn marked_space_bake_available(&self, player: usize, space: &str) -> bool {
        self.state
            .card_table
            .baking_marker()
            .is_some_and(|marker| marker.space == space)
            && (!self.begin_bake_candidates(player).is_empty()
                || self.can_store_kitchen_food(player))
    }
    pub(crate) fn queue_marked_action_choice(
        &mut self,
        pending: &Pending,
    ) -> Result<(), RuleError> {
        if !pending.completion.is_work_turn() {
            return Ok(());
        }
        let Some(marker) = self
            .state
            .card_table
            .baking_marker()
            .filter(|marker| marker.space == pending.space)
            .cloned()
        else {
            return Ok(());
        };
        let mut step = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &pending.action_operation(),
            None,
            Some(pending.player),
            LifecycleEffect::AwaitMarkedAction {
                player: pending.player,
                marker,
            },
        );
        step.event.action_cause = pending.action_cause();
        self.state.lifecycle.push_back(step);
        Ok(())
    }
    pub fn marked_action_observation(&self) -> Option<MarkedActionObservation> {
        let LifecycleEffect::AwaitMarkedAction { player, ref marker } =
            self.state.lifecycle.front()?.effect
        else {
            return None;
        };
        if self.state.card_table.baking_marker() != Some(marker) {
            return None;
        }
        let pending = self.state.pending.as_ref()?;
        let printed = self.printed_space_action_available_without_mail(
            player,
            pending.worker,
            &pending.space,
        );
        let bake = !self.begin_bake_candidates(player).is_empty();
        let mut choices = vec![];
        if printed {
            choices.push(MarkedActionChoice::Printed);
        }
        if printed {
            choices.push(MarkedActionChoice::PrintedAndBake);
        }
        if bake {
            choices.extend(
                self.begin_bake_candidates(player).into_iter().filter_map(
                    |command| match command {
                        Command::BeginBake {
                            card,
                            recipe_index,
                            units,
                            ..
                        } => Some(MarkedActionChoice::Bake {
                            card,
                            recipe_index,
                            units,
                        }),
                        _ => None,
                    },
                ),
            );
        }
        Some(MarkedActionObservation {
            player,
            marker: marker.clone(),
            choices,
        })
    }
    pub(crate) fn choose_marked_action(
        &mut self,
        player: usize,
        choice: MarkedActionChoice,
    ) -> Result<(), RuleError> {
        let offer = self
            .marked_action_observation()
            .ok_or(RuleError::DecisionRequired)?;
        if player != offer.player || !offer.choices.contains(&choice) {
            return Err(RuleError::InvalidDecision(
                "unavailable marked action choice".into(),
            ));
        }
        let mut step = self
            .state
            .lifecycle
            .pop_front()
            .expect("observed marked action");
        step.event.result = Some(LifecycleResult::MarkedActionSelection {
            marker: offer.marker.clone(),
            choice,
        });
        self.state.lifecycle_trace.push(step.event);
        match choice {
            MarkedActionChoice::Printed => {}
            MarkedActionChoice::PrintedAndBake => {
                self.state
                    .pending
                    .as_mut()
                    .expect("parent action")
                    .marked_bake = Some(offer.marker)
            }
            MarkedActionChoice::Bake {
                card,
                recipe_index,
                units,
            } => {
                let pending = self.state.pending.as_mut().expect("parent action");
                pending.stage = Stage::ActionUseAfter;
                pending.bundles.clear();
                let cause = pending.action_cause();
                let operation = pending.action_operation();
                self.offer_marked_action_bake(player, offer.marker, operation, cause)?;
                self.begin_bake(player, card, recipe_index, units)?;
            }
        }
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn queue_marked_action_bake(
        &mut self,
        pending: &mut Pending,
    ) -> Result<(), RuleError> {
        let Some(marker) = pending.marked_bake.take() else {
            return Ok(());
        };
        let mut step = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &pending.action_operation(),
            None,
            Some(pending.player),
            LifecycleEffect::OfferMarkedActionBake {
                player: pending.player,
                marker,
            },
        );
        step.event.action_cause = pending.action_cause();
        self.state.lifecycle.push_back(step);
        Ok(())
    }
}
