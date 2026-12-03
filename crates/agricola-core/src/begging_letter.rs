use super::*;
use crate::card_table::CardPlayHistory;
use crate::rounds::LifecycleEffect;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BeggingLetterExchange {
    pub(crate) source: CardPlayHistory,
    pub(crate) donors: Vec<usize>,
    pub(crate) offers: Vec<CardId>,
}

impl BeggingLetterExchange {
    pub(crate) fn actor(&self) -> usize {
        self.donors
            .get(self.offers.len())
            .copied()
            .unwrap_or(self.source.owner)
    }

    fn collecting(&self) -> bool {
        self.offers.len() < self.donors.len()
    }
}

impl Game {
    fn begging_letter_minors(&self, player: usize) -> Vec<CardId> {
        self.state
            .card_table
            .hand(player)
            .expect("known player")
            .iter()
            .copied()
            .filter(|card| cards::metadata(*card).kind == cards::CardKind::MinorImprovement)
            .collect()
    }

    pub(crate) fn queue_begging_letter(&mut self, pending: &Pending) -> Result<(), RuleError> {
        let source = CardPlayHistory {
            owner: pending.player,
            card: CardId::BeggingLetter,
            event_id: pending.card_event_id.expect("activated Begging Letter"),
            round: self.state.round,
        };
        let donors: Vec<_> = (1..PLAYER_COUNT)
            .map(|offset| (source.owner + offset) % PLAYER_COUNT)
            .filter(|&player| !self.begging_letter_minors(player).is_empty())
            .collect();
        let exchange = BeggingLetterExchange {
            source,
            donors,
            offers: Vec::new(),
        };
        if exchange.donors.is_empty() {
            return self.queue_begging_letter_deal(exchange, None, pending.action_cause());
        }
        let operation = self.operation("begging-letter-offers", Some(source.event_id))?;
        let mut step = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &operation,
            None,
            Some(exchange.actor()),
            LifecycleEffect::AwaitBeggingLetter { exchange },
        );
        step.event.action_cause = pending.action_cause();
        self.state.lifecycle.push_front(step);
        Ok(())
    }

    fn queue_begging_letter_deal(
        &mut self,
        exchange: BeggingLetterExchange,
        keep: Option<usize>,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let operation = self.operation("card-random-draw", Some(exchange.source.event_id))?;
        let mut step = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &operation,
            None,
            Some(exchange.source.owner),
            LifecycleEffect::DealBeggingLetter { exchange, keep },
        );
        step.event.action_cause = cause;
        self.state.lifecycle.push_front(step);
        Ok(())
    }

    pub(crate) fn begging_letter_choices(
        &self,
        exchange: &BeggingLetterExchange,
    ) -> (Vec<ImmediateCardOption>, Vec<CardId>) {
        let cards = if exchange.collecting() {
            self.begging_letter_minors(exchange.actor())
        } else {
            exchange.offers.clone()
        };
        let options = (0..cards.len())
            .map(|position| ImmediateCardOption::BeggingLetterCard { position })
            .collect();
        (options, cards)
    }

    pub(crate) fn choose_begging_letter_card(
        &mut self,
        player: usize,
        position: usize,
    ) -> Result<(), RuleError> {
        let mut step = self
            .state
            .lifecycle
            .pop_front()
            .ok_or(RuleError::DecisionRequired)?;
        let LifecycleEffect::AwaitBeggingLetter { exchange } = &mut step.effect else {
            return Err(RuleError::DecisionRequired);
        };
        if player != exchange.actor() {
            return Err(RuleError::WrongPlayer {
                expected: exchange.actor(),
                actual: player,
            });
        }
        let (_, cards) = self.begging_letter_choices(exchange);
        let selected = *cards.get(position).ok_or_else(|| {
            RuleError::InvalidDecision("Begging Letter card is unavailable".into())
        })?;
        if exchange.collecting() {
            exchange.offers.push(selected);
            step.event.actor = Some(exchange.actor());
            self.state.lifecycle.push_front(step);
        } else {
            self.queue_begging_letter_deal(
                exchange.clone(),
                Some(position),
                step.event.action_cause,
            )?;
        }
        self.refresh_lifecycle_state();
        Ok(())
    }

    pub(crate) fn deal_begging_letter(
        &mut self,
        exchange: BeggingLetterExchange,
        keep: Option<usize>,
    ) -> Result<LifecycleResult, RuleError> {
        if exchange.donors.len() != exchange.offers.len()
            || keep.is_some() == exchange.offers.is_empty()
        {
            return Err(RuleError::InvalidDecision(
                "Begging Letter must finish collecting offers first".into(),
            ));
        }
        let source = exchange.source;
        let offers = exchange
            .donors
            .into_iter()
            .zip(exchange.offers)
            .collect::<Vec<_>>();
        let kept = keep
            .map(|position| {
                offers.get(position).map(|(_, card)| *card).ok_or_else(|| {
                    RuleError::InvalidDecision("Begging Letter selected a missing offer".into())
                })
            })
            .transpose()?;
        let mut pool = vec![CardId::BeggingLetter];
        pool.extend(
            offers
                .iter()
                .map(|(_, card)| *card)
                .filter(|card| Some(*card) != kept),
        );
        let recipients = if offers.is_empty() {
            let offsets = self
                .state
                .card_random
                .draw_indices((PLAYER_COUNT - 1) as u32, 1)?;
            vec![(source.owner + offsets[0] as usize + 1) % PLAYER_COUNT]
        } else {
            offers.iter().map(|(player, _)| *player).collect()
        };
        let indices = if pool.len() == 1 {
            vec![0]
        } else {
            self.state
                .card_random
                .draw_indices(pool.len() as u32, pool.len() as u8)?
        };
        let redistribution = recipients
            .into_iter()
            .zip(indices.into_iter().map(|index| pool[index as usize]))
            .collect::<Vec<_>>();
        self.state
            .card_table
            .exchange_begging_letter(source, &offers, kept, &redistribution)
            .map_err(|error| RuleError::InvalidDecision(error.to_string()))?;
        self.undo = None;
        self.begin_immediate_granted_action(
            source.owner,
            source.event_id,
            cards::GrantedAction::PlayCard {
                occupation_food_cost: 0,
                allow_occupation: false,
                allow_minor: true,
            },
            true,
        )?;
        Ok(LifecycleResult::BeggingLetterDeal {
            offer_count: offers.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wa_begging_letter_keeps_offers_private_and_redeals_before_the_extra_improvement() {
        let mut game = Game::new(733, 0).unwrap();
        let letter = CardId::BeggingLetter;
        let kept = CardId::CornSheaf;
        let other = CardId::Field;
        let occupation = CardId::Woodcutter;
        game.state.card_table = card_table::CardTable::new([
            vec![letter],
            vec![kept],
            vec![other, occupation],
            vec![],
            vec![],
        ])
        .unwrap();
        let play = |card| Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        };
        game.apply(
            "begging-letter-place",
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        )
        .unwrap();
        crate::e_crop_tests::drive(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        });
        assert!(
            game.apply("begging-letter-player-has-food", play(letter))
                .is_err()
        );
        game.state.players[0].inventory.clear();
        game.apply("begging-letter-play", play(letter)).unwrap();
        crate::e_crop_tests::drive(&mut game, |game| {
            game.immediate_card_choice_observation().is_some()
        });
        let offer = |player, position| Command::ChooseImmediateCardEffect {
            player,
            source_card: letter,
            option: ImmediateCardOption::BeggingLetterCard { position },
        };
        assert_eq!(
            game.observe(1)
                .unwrap()
                .immediate_card_choice
                .unwrap()
                .private_cards,
            vec![kept]
        );
        assert!(
            game.observe(0)
                .unwrap()
                .immediate_card_choice
                .unwrap()
                .private_cards
                .is_empty()
        );
        assert!(
            game.apply("begging-letter-false-offer", offer(0, 0))
                .is_err()
        );
        game.apply("begging-letter-first-offer", offer(1, 0))
            .unwrap();
        let mut game: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        assert_eq!(
            game.observe(2)
                .unwrap()
                .immediate_card_choice
                .unwrap()
                .private_cards,
            vec![other]
        );
        game.apply("begging-letter-next-offer", offer(2, 0))
            .unwrap();
        assert_eq!(
            game.observe(0)
                .unwrap()
                .immediate_card_choice
                .unwrap()
                .private_cards,
            vec![kept, other]
        );
        assert!(
            game.observe(1)
                .unwrap()
                .immediate_card_choice
                .unwrap()
                .private_cards
                .is_empty()
        );
        game.apply("begging-letter-keep-first", offer(0, 0))
            .unwrap();
        game.apply("begging-letter-shuffle", Command::Advance)
            .unwrap();
        assert!(game.undo.is_none());
        assert_eq!(game.state.card_table.hand(0).unwrap(), &[kept].into());
        assert_eq!(
            game.state
                .card_table
                .hand(1)
                .unwrap()
                .iter()
                .chain(game.state.card_table.hand(2).unwrap())
                .copied()
                .collect::<std::collections::BTreeSet<_>>(),
            [letter, other, occupation].into(),
        );
        assert!(game.state.card_table.hand(2).unwrap().contains(&occupation));
        assert!(game.legal_actions().contains(&play(kept)));
        game.apply("begging-letter-extra-minor", play(kept))
            .unwrap();
        crate::e_crop_tests::drive(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
    }
}
