use super::*;

impl Game {
    pub(crate) fn meeting_post_hand(&self, player: usize) -> Vec<CardId> {
        self.state
            .card_table
            .hand(player)
            .expect("known contributor")
            .iter()
            .copied()
            .filter(|&card| cards::metadata(card).kind == cards::CardKind::Occupation)
            .collect()
    }

    pub(crate) fn queue_meeting_contribution(
        &mut self,
        previous: Option<usize>,
        activation_event_id: u64,
        parent_event_id: u64,
        cause: Option<ActionUseCause>,
    ) -> Result<(), RuleError> {
        let source = self
            .state
            .card_table
            .meeting_post_source()
            .filter(|source| source.activation_event_id == activation_event_id)
            .ok_or_else(|| RuleError::InvalidDecision("Meeting Post is no longer active".into()))?;
        let first = previous.map_or(0, |seat| {
            (seat + PLAYER_COUNT - source.owner) % PLAYER_COUNT + 1
        });
        for offset in first..PLAYER_COUNT {
            let seat = (source.owner + offset) % PLAYER_COUNT;
            let cards = self.meeting_post_hand(seat);
            if !cards.is_empty() {
                self.queue_immediate_card_choice(
                    seat,
                    source.card,
                    activation_event_id,
                    (0..cards.len())
                        .map(|position| ImmediateCardOption::ContributeOccupation { position })
                        .collect(),
                    parent_event_id,
                    cause,
                );
                return Ok(());
            }
        }
        if self.state.card_table.fill_meeting_occupations() {
            self.undo = None;
        }
        Ok(())
    }

    pub(crate) fn pay_meeting_post(
        &mut self,
        pending: &Pending,
        prepared: &PreparedPlay,
        personal_food: u32,
    ) -> Result<(), RuleError> {
        if !self
            .state
            .card_table
            .meeting_occupations()
            .contains(&prepared.card())
        {
            return Ok(());
        }
        let source = self.state.card_table.meeting_post_source().ok_or_else(|| {
            RuleError::InvalidDecision("public occupation has lost its source".into())
        })?;
        let mut receipts = Vec::new();
        if personal_food > 0 {
            receipts.push((
                source.owner,
                goods(&[(Good::Food, personal_food)]),
                GoodsSource::PlayerStock {
                    player: pending.player,
                },
            ));
        }
        for payment in prepared.quote().card_food_payments() {
            let stock = payment.source.stock();
            receipts.push((
                source.owner,
                goods(&[(Good::Food, payment.amount.get())]),
                GoodsSource::CardStock {
                    card: stock.card,
                    activation_event_id: stock.activation_event_id,
                },
            ));
        }
        self.queue_card_receipts_from(
            source.card,
            source.activation_event_id,
            pending.card_payment_event_id.expect("paid occupation"),
            receipts,
            pending.action_cause(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::e_crop_tests::drive;

    #[test]
    fn pi_meeting_post_reveals_contributions_then_pays_the_owner_for_a_public_occupation() {
        let mut game = Game::new(27, 0).unwrap();
        let post = CardId::MeetingPost;
        let offered = CardId::Woodcutter;
        let unchosen = CardId::Cook;
        let other = CardId::ReedCollector;
        let pile = [
            CardId::ClayMixer,
            CardId::Academic,
            CardId::AnimalTamer,
            CardId::ClayWorker,
        ];
        game.state.card_table = CardTable::from_deal(crate::setup::DealtCards {
            hands: [
                vec![post, offered, unchosen],
                vec![other],
                vec![],
                vec![],
                vec![],
            ],
            remaining_occupations: pile.to_vec(),
        })
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Clay, 1)]);
        game.state.players[1].inventory = goods(&[(Good::Food, 1)]);
        let place = |player, space: &str| Command::Place {
            player,
            worker: 0,
            space: space.into(),
        };
        game.apply("place-post", place(0, "starting_player"))
            .unwrap();
        drive(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        game.apply(
            "build-post",
            Command::ChooseCard {
                player: 0,
                card: post,
                cost: CostChoice::ResourceAlternative {
                    goods: goods(&[(Good::Clay, 1)]),
                },
            },
        )
        .unwrap();
        drive(&mut game, |game| {
            game.immediate_card_choice_observation().is_some()
        });
        let offer = |player, position| Command::ChooseImmediateCardEffect {
            player,
            source_card: post,
            option: ImmediateCardOption::ContributeOccupation { position },
        };
        let choice = game.observe(0).unwrap().immediate_card_choice.unwrap();
        let hidden = game.observe(1).unwrap().immediate_card_choice.unwrap();
        assert!(hidden.options.is_empty() && hidden.private_cards.is_empty());
        let position = choice
            .private_cards
            .iter()
            .position(|&card| card == offered)
            .unwrap();
        game.apply("offer-woodcutter", offer(0, position)).unwrap();
        assert!(game.undo.is_none());
        assert_eq!(
            game.observe(3).unwrap().cards.meeting_occupations,
            [offered]
        );
        assert_eq!(
            game.observe(1)
                .unwrap()
                .immediate_card_choice
                .unwrap()
                .private_cards,
            [other]
        );
        let mut game: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        game.apply("offer-reed-collector", offer(1, 0)).unwrap();
        drive(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        let expected = [offered, other, pile[0], pile[1], pile[2]];
        assert_eq!(game.observe(4).unwrap().cards.meeting_occupations, expected);
        assert_eq!(game.state.card_table.occupation_pile(), &pile[3..]);
        assert_eq!(game.state.card_table.hand(0).unwrap(), &[unchosen].into());
        let public_play = |player| Command::ChooseCard {
            player,
            card: offered,
            cost: CostChoice::Resources,
        };
        assert!(
            !game
                .card_choices_at(0, "p5_occupation_or_family_growth")
                .contains(&public_play(0))
        );
        let grant = cards::GrantedAction::PlayHandCard {
            card: offered,
            occupation_food_cost: 0,
        };
        assert!(game.granted_card_choices(1, &grant).is_empty());
        assert!(
            game.legal_actions()
                .contains(&place(1, "p5_occupation_or_family_growth"))
        );
        game.apply("visit-lessons", place(1, "p5_occupation_or_family_growth"))
            .unwrap();
        drive(&mut game, |game| {
            game.legal_actions().contains(&public_play(1))
        });
        game.apply("learn-offered-occupation", public_play(1))
            .unwrap();
        drive(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert!(game.state.card_table.has_played_occupation(1, offered));
        assert_eq!(
            game.observe(4).unwrap().cards.meeting_occupations,
            expected[1..]
        );
        assert_eq!(game.state.card_table.occupation_pile(), &pile[3..]);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
        assert_eq!(
            game.state.players[1]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            0
        );
        game.state.card_table.validate().unwrap();
    }
}
