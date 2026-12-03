//! Therapist amends one occupation play; before rewards retain their original window.
use super::*;
use crate::rounds::{LifecycleEffect, LifecycleResult, LifecycleStep};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OccupationReplacement {
    source: AbilityReceiptSource,
    original: CardId,
    selected: Option<CardId>,
}

fn invalid() -> RuleError {
    RuleError::InvalidDecision("occupation replacement source or selection changed".into())
}

impl Game {
    fn therapist_source_owned(&self, owner: usize, source: &AbilityReceiptSource) -> bool {
        source.card() == CardId::Therapist
            && source.source.user() == owner
            && self.state.card_table.rule_source_live(source.source)
    }
    pub(crate) fn can_replace_occupation(&self, owner: usize, event: u64) -> bool {
        self.state.pending.as_ref().is_some_and(|pending| {
            pending.player != owner
                && pending.card_event_id == Some(event)
                && pending.occupation_replacement.is_none()
                && !matches!(
                    pending
                        .granted_action
                        .as_ref()
                        .map(cards::GrantedAction::base_action),
                    Some(cards::GrantedAction::PlayHandCard { .. })
                )
                && matches!(pending.stage, Stage::CardPaymentBefore | Stage::CardBody)
                && pending.card_play.as_ref().is_some_and(|play| {
                    cards::metadata(play.card()).kind == cards::CardKind::Occupation
                })
        })
    }

    pub(crate) fn begin_occupation_replacement(
        &mut self,
        owner: usize,
        source: AbilityReceiptSource,
        operation: &OperationRef,
    ) -> Result<LifecycleResult, RuleError> {
        if source.card() != CardId::Therapist
            || !self.therapist_source_owned(owner, &source)
            || !self.ability_payment_active(owner, &source)
            || !self.can_replace_occupation(owner, source.trigger_event_id)
        {
            return Err(invalid());
        }
        let pending = self.state.pending.as_ref().ok_or_else(invalid)?;
        let player = pending.player;
        let original = pending.card_play.as_ref().ok_or_else(invalid)?.card();
        let cause = pending.action_cause();
        let mut payer = self.state.players[owner].inventory.clone();
        farm_actions::pay_inventory(&mut payer, &goods(&[(Good::Food, 1)]))?;
        let food = self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        let food = food.checked_add(1).ok_or_else(invalid)?;
        self.state.players[owner].inventory = payer;
        self.state.players[player]
            .inventory
            .insert(Good::Food, food);
        self.state
            .pending
            .as_mut()
            .expect("validated play")
            .occupation_replacement = Some(OccupationReplacement {
            source: source.clone(),
            original,
            selected: None,
        });
        let mut wait = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            operation,
            None,
            Some(player),
            LifecycleEffect::AwaitOccupationReplacement {
                player,
                source,
                original,
            },
        );
        wait.event.action_cause = cause;
        self.state.lifecycle.push_front(wait);
        Ok(LifecycleResult::PlayerTransfer {
            recipient: player,
            goods: goods(&[(Good::Food, 1)]),
        })
    }

    pub(crate) fn occupation_replacement_waiting(
        &self,
    ) -> Option<(usize, &AbilityReceiptSource, CardId)> {
        match &self.state.lifecycle.front()?.effect {
            LifecycleEffect::AwaitOccupationReplacement {
                player,
                source,
                original,
            } => Some((*player, source, *original)),
            _ => None,
        }
    }

    fn replacement_cards(&self, player: usize, original: CardId, random: bool) -> Vec<CardId> {
        let Some(pending) = self.state.pending.as_ref() else {
            return vec![];
        };
        let Some(prior) = pending.card_play.as_ref() else {
            return vec![];
        };
        let student = self
            .state
            .card_table
            .rule_cards(player)
            .is_ok_and(|owned| owned.contains(&CardId::PerpetualStudent));
        if random && (!student || self.governor_grant().is_some()) {
            return vec![];
        }
        let stock = self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        let stock = if pending.random_occupation.is_some() && !random {
            let Some(stock) = stock.checked_sub(3) else {
                return vec![];
            };
            stock
        } else if pending.random_occupation.is_none() && random {
            let Some(stock) = stock.checked_add(3) else {
                return vec![];
            };
            stock
        } else {
            stock
        };
        let stock = stock
            .saturating_add(self.remaining_occupation_before_food(player, source_event(pending)));
        let public = if random || self.governor_grant().is_some() {
            &[][..]
        } else {
            self.state.card_table.meeting_occupations()
        };
        self.state
            .card_table
            .hand(player)
            .expect("known player")
            .iter()
            .chain(public)
            .copied()
            .filter(|&card| {
                card != original
                    && self
                        .governor_grant()
                        .is_none_or(|(_, _, pair)| pair.contains(&card))
                    && Self::supported_card(card)
                    && cards::metadata(card).kind == cards::CardKind::Occupation
            })
            .filter(|&card| {
                let Ok(plan) = self.state.card_table.plan_play_with_conditions_and_cost(
                    player,
                    card,
                    prior.cost_choice().clone(),
                    self.card_play_conditions(player, prior.occupation_food_cost()),
                    prior.contextual_play_cost().clone(),
                    self.state.round,
                ) else {
                    return false;
                };
                let extra = cards::card(card)
                    .expect("supported card")
                    .additional_play_cost
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0);
                let normal = plan
                    .quote()
                    .pay
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0)
                    .saturating_sub(extra);
                let receipt = cards::card(card)
                    .expect("supported card")
                    .self_before_payment_receipt
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0);
                stock.saturating_add(receipt) >= normal
            })
            .collect()
    }

    pub(crate) fn random_replacement_candidates(
        &self,
        player: usize,
        original: CardId,
    ) -> Vec<CardId> {
        let candidates = self.replacement_cards(player, original, true);
        let physical: Vec<_> = self
            .state
            .card_table
            .hand(player)
            .expect("known player")
            .iter()
            .copied()
            .filter(|&card| {
                card != original && cards::metadata(card).kind == cards::CardKind::Occupation
            })
            .collect();
        // Every physical alternative must participate; filtering unplayable cards
        // would bias the Student's draw and disagree with its offered choice.
        if candidates == physical {
            candidates
        } else {
            vec![]
        }
    }

    pub(crate) fn occupation_replacement_choices(&self) -> Vec<Command> {
        let Some((player, _, original)) = self.occupation_replacement_waiting() else {
            return vec![];
        };
        let manual = self.replacement_cards(player, original, false);
        let random = self.random_replacement_candidates(player, original);
        let cost = self
            .state
            .pending
            .as_ref()
            .expect("replacement")
            .card_play
            .as_ref()
            .expect("selected play")
            .cost_choice()
            .clone();
        let mut choices: Vec<_> = manual
            .into_iter()
            .map(|card| Command::ChooseCard {
                player,
                card,
                cost: cost.clone(),
            })
            .collect();
        if !random.is_empty() {
            choices.push(Command::ChooseRandomOccupation {
                player,
                cost: cost.clone(),
            });
        }
        if choices.is_empty() {
            choices.push(Command::ChooseCard {
                player,
                card: original,
                cost: cost.clone(),
            });
        }
        choices
    }

    pub(crate) fn choose_occupation_replacement(
        &mut self,
        player: usize,
        card: Option<CardId>,
        cost: CostChoice,
    ) -> Result<(), RuleError> {
        let command = card.map_or(
            Command::ChooseRandomOccupation {
                player,
                cost: cost.clone(),
            },
            |card| Command::ChooseCard { player, card, cost },
        );
        if !self.occupation_replacement_choices().contains(&command) {
            return Err(invalid());
        }
        let (_, source, original) = self.occupation_replacement_waiting().ok_or_else(invalid)?;
        let source = source.clone();
        let step = self.state.lifecycle.pop_front().expect("validated choice");
        self.close_foreign_timing_checkpoint(player);
        let operation = self.operation(
            "occupation-replacement-choice",
            Some(source.trigger_event_id),
        )?;
        let mut steps = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::SelectOccupationReplacement {
                player,
                source,
                original,
                card,
            },
        );
        for candidate in &mut steps {
            candidate.event.action_cause = step.event.action_cause;
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        self.refresh_lifecycle_state();
        Ok(())
    }

    pub(crate) fn commit_occupation_replacement(
        &mut self,
        player: usize,
        source: AbilityReceiptSource,
        original: CardId,
        card: Option<CardId>,
    ) -> Result<LifecycleResult, RuleError> {
        let pending = self.state.pending.as_ref().ok_or_else(invalid)?;
        let replacement = pending
            .occupation_replacement
            .as_ref()
            .ok_or_else(invalid)?;
        let owner = source.source.user();
        if pending.player != player
            || pending.card_event_id != Some(source.trigger_event_id)
            || replacement.source != source
            || replacement.original != original
            || replacement.selected.is_some()
            || pending
                .card_play
                .as_ref()
                .is_none_or(|play| play.card() != original)
            || !self.therapist_source_owned(owner, &source)
            || !self.ability_payment_active(owner, &source)
        {
            return Err(invalid());
        }
        let mut stream = self.state.card_random;
        let candidates = if card.is_none() {
            self.random_replacement_candidates(player, original)
        } else {
            self.replacement_cards(player, original, false)
        };
        let selected = match card {
            Some(card) if candidates.contains(&card) => card,
            Some(card)
                if card == original
                    && candidates.is_empty()
                    && self
                        .random_replacement_candidates(player, original)
                        .is_empty() =>
            {
                card
            }
            None if !candidates.is_empty() => {
                let drawn =
                    candidates[stream.draw_indices(candidates.len() as u32, 1)?[0] as usize];
                self.golem_projection_occupation_outcome(&candidates, drawn)?
            }
            _ => return Err(invalid()),
        };
        let prior = pending.card_play.as_ref().expect("validated play");
        let prepared = self
            .state
            .card_table
            .plan_play_with_conditions_and_cost(
                player,
                selected,
                prior.cost_choice().clone(),
                self.card_play_conditions(player, prior.occupation_food_cost()),
                prior.contextual_play_cost().clone(),
                self.state.round,
            )
            .map_err(card_actions::card_error)?;
        let prior_payment_event = pending.card_payment_event_id;
        let old_student = pending.random_occupation.clone();
        let payment_event =
            if prepared.quote().pay.is_empty() && prepared.quote().card_food.is_none() {
                None
            } else {
                Some(match prior_payment_event {
                    Some(id) => id,
                    None => self.allocate_id()?,
                })
            };
        let cancelled_student_food =
            if card.is_some() && selected != original && old_student.is_some() {
                3
            } else {
                0
            };
        if cancelled_student_food > 0 {
            let current = self.state.players[player]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0);
            let food = current
                .checked_sub(cancelled_student_food)
                .ok_or_else(invalid)?;
            if food == 0 {
                self.state.players[player].inventory.remove(&Good::Food);
            } else {
                self.state.players[player]
                    .inventory
                    .insert(Good::Food, food);
            }
        }
        let pending = self.state.pending.as_mut().expect("validated play");
        pending.card_payment_event_id = payment_event;
        pending.card_play = Some(prepared);
        pending.stage = if payment_event.is_some() {
            Stage::CardPaymentBefore
        } else {
            Stage::CardBody
        };
        pending
            .occupation_replacement
            .as_mut()
            .expect("replacement")
            .selected = Some(selected);
        if card.is_none() {
            let source = self
                .state
                .card_table
                .rule_source(player, CardId::PerpetualStudent)
                .ok_or_else(invalid)?;
            pending.random_occupation = Some(RandomOccupationSelection {
                student_source: source,
                drawn: selected,
            });
        } else if selected != original {
            pending.random_occupation = None;
        }
        let cause = pending.action_cause();
        let snapshot = pending.clone();
        // The selected card's own receipt was queued before the before window;
        // replace that deferred source instead of paying to undo a receipt.
        self.discard_deferred_self_receipt(source.trigger_event_id);
        let mut continuation = std::mem::take(&mut self.state.lifecycle);
        self.queue_self_before_payment_receipt(&snapshot)?;
        continuation.append(&mut self.state.lifecycle);
        self.state.lifecycle = continuation;
        if card.is_none() {
            if old_student.is_none() {
                let activation = self
                    .state
                    .card_table
                    .activation(CardId::PerpetualStudent)
                    .expect("validated Student")
                    .event_id;
                self.queue_card_receipts(
                    CardId::PerpetualStudent,
                    activation,
                    source.trigger_event_id,
                    vec![(player, goods(&[(Good::Food, 3)]))],
                    cause,
                )?;
            }
            self.state.card_random = stream;
            self.undo = None;
        }
        Ok(LifecycleResult::OccupationReplacement {
            source,
            original,
            selected,
            random: card.is_none(),
            cancelled_student_food,
        })
    }
}

fn source_event(pending: &Pending) -> u64 {
    pending.card_event_id.expect("selected occupation")
}
