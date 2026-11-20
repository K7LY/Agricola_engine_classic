//! Governor keeps the physical top of the setup occupation deck private.
use super::*;
use crate::rounds::{LifecycleEffect, LifecycleResult, LifecycleStep};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OccupationDraw {
    pub owner: usize,
    pub activation_event_id: u64,
    pub draw_event_id: u64,
    pub cards: Vec<CardId>,
}
impl OccupationDraw {
    pub(crate) fn valid(&self) -> bool {
        self.owner < PLAYER_COUNT
            && self.activation_event_id > 0
            && self.draw_event_id > 0
            && self.cards.len() <= 4
            && self
                .cards
                .iter()
                .all(|&card| cards::metadata(card).kind == cards::CardKind::Occupation)
            && self.cards.iter().copied().collect::<BTreeSet<_>>().len() == self.cards.len()
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GovernorChoiceWithCost<C> {
    Keep { positions: Vec<u8> },
    Play { position: u8, cost: C },
}
pub type GovernorChoice = GovernorChoiceWithCost<CostChoice>;

impl<C> GovernorChoiceWithCost<C> {
    pub(crate) fn try_map_cost<D, E>(
        self,
        map: impl FnOnce(C) -> Result<D, E>,
    ) -> Result<GovernorChoiceWithCost<D>, E> {
        Ok(match self {
            Self::Keep { positions } => GovernorChoiceWithCost::Keep { positions },
            Self::Play { position, cost } => GovernorChoiceWithCost::Play {
                position,
                cost: map(cost)?,
            },
        })
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GovernorObservation {
    pub player: usize,
    pub source_card: CardId,
    pub count: usize,
    pub cards: Option<Vec<CardId>>,
}
fn invalid() -> RuleError {
    RuleError::InvalidDecision("Governor source or private selection changed".into())
}
impl Game {
    fn governor_source(
        &self,
        player: usize,
        activation: u64,
    ) -> Option<card_table::CardPlayHistory> {
        if !self
            .state
            .card_table
            .active_owned(player)
            .is_ok_and(|cards| cards.contains(&CardId::Governor))
        {
            return None;
        }
        let live = self.state.card_table.activation(CardId::Governor)?;
        self.state.card_table.successful_plays().find(|source| {
            source.card == CardId::Governor
                && source.owner == player
                && source.event_id == activation
                && live.event_id == activation
                && source.round == live.round
        })
    }

    fn governor_live(&self, player: usize, activation: u64) -> bool {
        self.governor_source(player, activation).is_some()
    }

    fn governor_parent_live(&self, pending: &Pending, player: usize, activation: u64) -> bool {
        pending.player == player
            && pending.card_event_id == Some(activation)
            && pending.stage == Stage::CardAfter
            && pending
                .card_play
                .as_ref()
                .is_some_and(|play| play.card() == CardId::Governor)
            && pending
                .card_result
                .as_ref()
                .is_some_and(|result| result.card == CardId::Governor)
            && self
                .governor_source(player, activation)
                .is_some_and(|source| source.round == self.state.round)
    }

    fn governor_draw_completed(&self, player: usize, activation: u64, draw: u64) -> Option<usize> {
        self.state.lifecycle_trace.iter().find_map(|event| {
            if event.operation.target != "occupation-private-draw"
                || event.operation.event_id != draw
                || event.operation.parent_event_id != Some(activation)
                || event.actor != Some(player)
                || event.round != self.state.round
                || event.boundary.is_some()
            {
                return None;
            }
            match event.result {
                Some(LifecycleResult::GovernorDraw { count }) => Some(count),
                _ => None,
            }
        })
    }

    fn governor_draw_live(&self, draw: &OccupationDraw) -> bool {
        draw.valid()
            && self.state.pending.as_ref().is_some_and(|pending| {
                self.governor_parent_live(pending, draw.owner, draw.activation_event_id)
            })
            && self.governor_draw_completed(
                draw.owner,
                draw.activation_event_id,
                draw.draw_event_id,
            ) == Some(draw.cards.len())
    }

    pub(crate) fn governor_pending_live(&self, pending: &Pending) -> bool {
        let mut current = Some(pending);
        while let Some(pending) = current {
            // The child's successful effects may deactivate Governor before cleanup.
            if pending.card_result.is_none()
                && let Some(cards::GrantedAction::GovernorOccupations {
                    activation_event_id,
                    draw_event_id,
                    cards,
                }) = pending
                    .granted_action
                    .as_ref()
                    .map(cards::GrantedAction::base_action)
                && (pending.suspended_pending.as_deref().is_none_or(|parent| {
                    !self.governor_parent_live(parent, pending.player, *activation_event_id)
                }) || self
                    .governor_draw_completed(pending.player, *activation_event_id, *draw_event_id)
                    .is_none_or(|count| cards.len() != count.min(2))
                    || cards.iter().copied().collect::<BTreeSet<_>>().len() != cards.len()
                    || cards
                        .iter()
                        .any(|&card| cards::metadata(card).kind != cards::CardKind::Occupation))
            {
                return false;
            }
            current = pending.suspended_pending.as_deref();
        }
        true
    }
    pub(crate) fn queue_governor_draw(
        &mut self,
        player: usize,
        activation: u64,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let source = self
            .governor_source(player, activation)
            .ok_or_else(invalid)?;
        let operation = self.operation("occupation-private-draw", Some(activation))?;
        let cards = self
            .state
            .card_table
            .occupation_pile()
            .iter()
            .take(4)
            .copied()
            .collect();
        let mut steps = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &operation,
            Some(player),
            LifecycleEffect::DrawGovernorOccupations {
                player,
                activation,
                cards,
            },
        );
        for step in &mut steps {
            step.event.action_cause = cause;
            step.event.subject = Some(LifecycleSubject::Governor { source });
        }
        steps.append(&mut self.state.lifecycle);
        self.state.lifecycle = steps;
        Ok(())
    }
    pub(crate) fn commit_governor_draw(
        &mut self,
        player: usize,
        activation: u64,
        cards: Vec<CardId>,
        operation: &OperationRef,
        cause: Option<ActionUseCause>,
    ) -> Result<LifecycleResult, RuleError> {
        if operation.target != "occupation-private-draw"
            || operation.parent_event_id != Some(activation)
            || operation.event_id == 0
            || self.state.lifecycle_trace.iter().any(|event| {
                event.operation.target == "occupation-private-draw"
                    && event.operation.parent_event_id == Some(activation)
                    && matches!(event.result, Some(LifecycleResult::GovernorDraw { .. }))
            })
            || self
                .state
                .pending
                .as_ref()
                .is_none_or(|pending| !self.governor_parent_live(pending, player, activation))
        {
            return Err(invalid());
        }
        let count = cards.len();
        self.state
            .card_table
            .draw_occupations(OccupationDraw {
                owner: player,
                activation_event_id: activation,
                draw_event_id: operation.event_id,
                cards,
            })
            .map_err(card_actions::card_error)?;
        self.undo = None;
        let mut wait = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            operation,
            None,
            Some(player),
            LifecycleEffect::AwaitGovernorSelection {
                player,
                draw_event_id: operation.event_id,
            },
        );
        wait.event.action_cause = cause;
        wait.event.subject = Some(LifecycleSubject::Governor {
            source: self
                .governor_source(player, activation)
                .ok_or_else(invalid)?,
        });
        self.state.lifecycle.push_front(wait);
        Ok(LifecycleResult::GovernorDraw { count })
    }
    pub(crate) fn governor_observation(&self, viewer: usize) -> Option<GovernorObservation> {
        let (player, cards) = if let Some(draw) = self.state.card_table.occupation_draw() {
            (draw.owner, draw.cards.as_slice())
        } else {
            let (owner, _, pair) = self.governor_grant()?;
            (owner, pair)
        };
        Some(GovernorObservation {
            player,
            source_card: CardId::Governor,
            count: cards.len(),
            cards: (viewer == player).then(|| cards.to_vec()),
        })
    }
    pub(crate) fn governor_keep_choices(&self) -> Option<Vec<Command>> {
        let step = self.state.lifecycle.front()?;
        let LifecycleEffect::AwaitGovernorSelection {
            player,
            draw_event_id,
        } = step.effect
        else {
            return None;
        };
        let draw = self.state.card_table.occupation_draw()?;
        if draw.owner != player
            || draw.draw_event_id != draw_event_id
            || step.event.operation.event_id != draw_event_id
            || step.event.operation.parent_event_id != Some(draw.activation_event_id)
            || !self.governor_draw_live(draw)
        {
            return Some(vec![]);
        }
        let length = draw.cards.len();
        let positions: Vec<Vec<u8>> = match length {
            0 => vec![vec![]],
            1 => vec![vec![0]],
            _ => (0..length)
                .flat_map(|first| {
                    (first + 1..length).map(move |second| vec![first as u8, second as u8])
                })
                .collect(),
        };
        Some(
            positions
                .into_iter()
                .map(|positions| Command::ChooseGovernor {
                    player,
                    choice: GovernorChoice::Keep { positions },
                })
                .collect(),
        )
    }
    pub(crate) fn governor_grant(&self) -> Option<(usize, u64, &[CardId])> {
        let pending = self.state.pending.as_ref()?;
        let cards::GrantedAction::GovernorOccupations {
            activation_event_id,
            cards,
            ..
        } = pending.granted_action.as_ref()?.base_action()
        else {
            return None;
        };
        Some((pending.player, *activation_event_id, cards))
    }
    pub(crate) fn governor_child_live(&self, player: usize, activation: u64) -> bool {
        self.governor_live(player, activation)
    }
    pub(crate) fn governor_position_commands(&self, commands: Vec<Command>) -> Vec<Command> {
        let Some((_, _, pair)) = self.governor_grant() else {
            return commands;
        };
        commands
            .into_iter()
            .filter_map(|command| match command {
                Command::ChooseCard { player, card, cost } => pair
                    .iter()
                    .position(|&kept| kept == card)
                    .map(|position| Command::ChooseGovernor {
                        player,
                        choice: GovernorChoice::Play {
                            position: position as u8,
                            cost,
                        },
                    }),
                other => Some(other),
            })
            .collect()
    }
    pub(crate) fn choose_governor(
        &mut self,
        player: usize,
        choice: GovernorChoice,
    ) -> Result<(), RuleError> {
        match choice {
            GovernorChoice::Keep { positions } => {
                let command = Command::ChooseGovernor {
                    player,
                    choice: GovernorChoice::Keep {
                        positions: positions.clone(),
                    },
                };
                if self
                    .governor_keep_choices()
                    .is_none_or(|choices| !choices.contains(&command))
                {
                    return Err(invalid());
                }
                let draw = self
                    .state
                    .card_table
                    .occupation_draw()
                    .ok_or_else(invalid)?
                    .clone();
                self.begin_attempt(player);
                let step = self
                    .state
                    .lifecycle
                    .pop_front()
                    .expect("validated private choice");
                let operation =
                    self.operation("occupation-private-selection", Some(draw.draw_event_id))?;
                let mut steps = std::collections::VecDeque::new();
                Self::queue_operation(
                    &mut steps,
                    self.state.phase,
                    self.state.round,
                    &operation,
                    Some(player),
                    LifecycleEffect::KeepGovernorOccupations {
                        player,
                        activation: draw.activation_event_id,
                        draw_event_id: draw.draw_event_id,
                        positions,
                    },
                );
                for next in &mut steps {
                    next.event.action_cause = step.event.action_cause;
                    next.event.subject = step.event.subject.clone();
                }
                steps.append(&mut self.state.lifecycle);
                self.state.lifecycle = steps;
                self.refresh_lifecycle_state();
            }
            GovernorChoice::Play { position, cost } => {
                let (owner, activation, pair) = self.governor_grant().ok_or_else(invalid)?;
                let card = *pair.get(usize::from(position)).ok_or_else(invalid)?;
                if player != owner
                    || !self.governor_live(player, activation)
                    || !self
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| self.governor_pending_live(pending))
                {
                    return Err(invalid());
                }
                let choices = if self.occupation_replacement_waiting().is_some() {
                    self.occupation_replacement_choices()
                } else {
                    self.card_choices(player)
                };
                if !choices.contains(&Command::ChooseCard {
                    player,
                    card,
                    cost: cost.clone(),
                }) {
                    return Err(invalid());
                }
                self.choose_card(player, card, cost)?;
            }
        }
        Ok(())
    }
    pub(crate) fn commit_governor_keep(
        &mut self,
        player: usize,
        activation: u64,
        draw_event_id: u64,
        positions: Vec<u8>,
    ) -> Result<LifecycleResult, RuleError> {
        if self.state.card_table.occupation_draw().is_none_or(|draw| {
            draw.owner != player
                || draw.activation_event_id != activation
                || draw.draw_event_id != draw_event_id
                || !self.governor_draw_live(draw)
        }) {
            return Err(invalid());
        }
        let kept = self
            .state
            .card_table
            .keep_drawn_occupations(player, &positions)
            .map_err(card_actions::card_error)?;
        self.begin_immediate_granted_action(
            player,
            activation,
            cards::GrantedAction::GovernorOccupations {
                activation_event_id: activation,
                draw_event_id,
                cards: kept,
            },
            true,
        )?;
        Ok(LifecycleResult::GovernorSelection { positions })
    }
}
