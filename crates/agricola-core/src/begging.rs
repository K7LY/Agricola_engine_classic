//! Begging cards have a public total and, when a rule distinguishes them, an origin.
use super::*;

pub(crate) const BORROWER_INITIAL_BEGGING: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeggingOrigin {
    Feeding,
    Borrower,
    Other,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BeggingOrigins {
    feeding: u32,
    borrower: u32,
    other: u32,
}

impl BeggingOrigins {
    fn receive(&mut self, origin: BeggingOrigin, amount: u32) -> Result<(), RuleError> {
        let count = match origin {
            BeggingOrigin::Feeding => &mut self.feeding,
            BeggingOrigin::Borrower => &mut self.borrower,
            BeggingOrigin::Other => &mut self.other,
        };
        *count = count
            .checked_add(amount)
            .ok_or_else(|| RuleError::InvalidDecision("begging count overflow".into()))?;
        Ok(())
    }

    fn total(self) -> u64 {
        u64::from(self.feeding) + u64::from(self.borrower) + u64::from(self.other)
    }

    fn repayable(self) -> u32 {
        self.feeding
            .checked_add(self.borrower)
            .expect("origin balances are bounded by the player's begging count")
    }

    fn retire_any(&mut self, mut amount: u32) {
        // Unrestricted effects keep source-qualified cards when an
        // indistinguishable, unqualified card can satisfy the same instruction.
        for origin in [&mut self.other, &mut self.borrower, &mut self.feeding] {
            let retired = amount.min(*origin);
            *origin -= retired;
            amount -= retired;
        }
        debug_assert_eq!(amount, 0);
    }

    fn repay(&mut self) -> Option<BeggingOrigin> {
        if self.borrower > 0 {
            self.borrower -= 1;
            return Some(BeggingOrigin::Borrower);
        }
        if self.feeding > 0 {
            self.feeding -= 1;
            return Some(BeggingOrigin::Feeding);
        }
        None
    }
}

impl Game {
    fn recover_begging_origins(&self) -> Result<[BeggingOrigins; PLAYER_COUNT], RuleError> {
        let mut origins = [BeggingOrigins::default(); PLAYER_COUNT];
        // Old saves had only a total. The surviving command branch supplies the
        // order in which its cards were earned or retired, including undo cuts.
        for entry in self.surviving_history() {
            if let Command::ChooseImmediateCardEffect {
                player,
                option: ImmediateCardOption::DiscardBegging { amount },
                ..
            } = entry.command
            {
                origins[player].retire_any(amount);
            }
            for trace in &entry.transition.events {
                if trace.stage == Stage::CardPaymentBody
                    && let Some(card) = &trace.card
                {
                    origins[trace.actor].receive(BeggingOrigin::Other, card.begging)?;
                }
            }
            for event in &entry.transition.lifecycle_events {
                if event.boundary.is_some() {
                    continue;
                }
                match &event.result {
                    Some(LifecycleResult::Feeding { begging, .. }) => origins
                        [event.actor.expect("feeding has an actor")]
                    .receive(BeggingOrigin::Feeding, *begging)?,
                    Some(LifecycleResult::CollectorBeggingReceipt { source }) => {
                        origins[source.user()].receive(BeggingOrigin::Other, 1)?;
                    }
                    Some(LifecycleResult::GrowthFoodTransfer { payer, begging, .. }) => {
                        origins[*payer].receive(BeggingOrigin::Other, *begging)?;
                    }
                    Some(LifecycleResult::ChapelExchange { player, stones, .. }) => {
                        origins[*player].retire_any(u32::from(*stones));
                    }
                    Some(LifecycleResult::BeggingDiscard { before, after, .. }) => origins
                        [event.actor.expect("begging discard has an actor")]
                    .retire_any(before - after),
                    _ => {}
                }
            }
        }
        for (origin, player) in origins.iter_mut().zip(&self.state.players) {
            // Unclassified existing cards are never made eligible for repayment.
            let unclassified = u64::from(player.begging)
                .checked_sub(origin.total())
                .ok_or_else(|| {
                    RuleError::InvalidDecision("begging totals differ from accepted history".into())
                })?;
            origin.receive(BeggingOrigin::Other, unclassified as u32)?;
        }
        Ok(origins)
    }

    pub(crate) fn track_begging_origins(&mut self) -> Result<(), RuleError> {
        if self.state.begging_origins.is_none() {
            self.state.begging_origins = Some(self.recover_begging_origins()?);
        }
        Ok(())
    }

    pub(crate) fn feeding_begging(&self, player: usize) -> u32 {
        self.state
            .begging_origins
            .map_or(0, |origins| origins[player].feeding)
    }

    pub(crate) fn retire_feeding_begging(&mut self, player: usize) -> Result<(), RuleError> {
        let Some(origins) = &mut self.state.begging_origins else {
            return Err(RuleError::InvalidDecision(
                "feeding begging is not tracked".into(),
            ));
        };
        let remaining = origins[player].feeding.checked_sub(1).ok_or_else(|| {
            RuleError::InvalidDecision("no feeding begging card to retire".into())
        })?;
        let total = self.state.players[player]
            .begging
            .checked_sub(1)
            .ok_or_else(|| {
                RuleError::InvalidDecision("begging cards no longer available".into())
            })?;
        origins[player].feeding = remaining;
        self.state.players[player].begging = total;
        Ok(())
    }

    pub(crate) fn receive_begging(
        &mut self,
        player: usize,
        origin: BeggingOrigin,
        amount: u32,
    ) -> Result<(), RuleError> {
        let total = self.state.players[player]
            .begging
            .checked_add(amount)
            .ok_or_else(|| RuleError::InvalidDecision("begging count overflow".into()))?;
        if origin == BeggingOrigin::Borrower {
            self.track_begging_origins()?;
        }
        if let Some(origins) = &mut self.state.begging_origins {
            origins[player].receive(origin, amount)?;
        }
        self.state.players[player].begging = total;
        Ok(())
    }

    pub(crate) fn retire_begging(&mut self, player: usize, amount: u32) -> Result<(), RuleError> {
        let total = self.state.players[player]
            .begging
            .checked_sub(amount)
            .ok_or_else(|| {
                RuleError::InvalidDecision("begging cards no longer available".into())
            })?;
        if let Some(origins) = &mut self.state.begging_origins {
            origins[player].retire_any(amount);
        }
        self.state.players[player].begging = total;
        Ok(())
    }

    pub(crate) fn repayable_begging(&self, player: usize) -> u32 {
        self.state
            .begging_origins
            .map_or(0, |origins| origins[player].repayable())
    }

    pub(crate) fn repay_begging(
        &mut self,
        player: usize,
        food_cost: u32,
    ) -> Result<BeggingOrigin, RuleError> {
        let invalid = || RuleError::InvalidDecision("no eligible begging card to repay".into());
        let total = self.state.players[player]
            .begging
            .checked_sub(1)
            .ok_or_else(invalid)?;
        let mut origins = self.state.begging_origins.ok_or_else(invalid)?;
        let origin = origins[player].repay().ok_or_else(invalid)?;
        let payment = goods(&[(Good::Food, food_cost)]);
        if !self.action_food_ability_payment_available(player, &payment) {
            return Err(RuleError::InsufficientGoods);
        }
        farm_actions::pay_inventory(&mut self.state.players[player].inventory, &payment)?;
        self.state.begging_origins = Some(origins);
        self.state.players[player].begging = total;
        Ok(origin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rounds::LifecycleEffect;

    fn apply(game: &mut Game, command: Command) {
        game.apply(&format!("borrower-{}", game.ledger.len()), command)
            .unwrap();
    }

    fn advance_until(game: &mut Game, done: impl Fn(&Game) -> bool) {
        for _ in 0..80 {
            if done(game) {
                return;
            }
            apply(game, Command::Advance);
        }
        panic!("expected borrower action to settle");
    }

    #[test]
    fn borrower_card_play_and_repayment_recover_and_replay() {
        let card = CardId::Borrower;
        let mut game = (0..40)
            .find_map(|seed| {
                let game = Game::with_decks(seed, 0, vec![Deck::E, Deck::Alpha]).unwrap();
                game.state
                    .card_table
                    .hand(0)
                    .unwrap()
                    .contains(&card)
                    .then_some(game)
            })
            .expect("seed deals the Alpha occupation");
        let legacy_snapshot = serde_json::to_value(&game).unwrap();
        assert!(legacy_snapshot["state"].get("begging_origins").is_none());
        game = serde_json::from_value(legacy_snapshot).unwrap();
        game.validate().unwrap();

        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "occupation".into(),
            },
        );
        let play = |game: &Game| {
            game.legal_actions().into_iter().find(|command| {
                matches!(command, Command::ChooseCard { player: 0, card: id, .. } if *id == card)
            })
        };
        advance_until(&mut game, |game| play(game).is_some());
        let choice = play(&game).unwrap();
        let food_before = game.state.players[0].inventory[&Good::Food];
        apply(&mut game, choice);
        advance_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        let play_fee = game
            .state
            .trace
            .iter()
            .find(|entry| entry.stage == Stage::CardPaymentBody)
            .and_then(|entry| entry.card.as_ref())
            .and_then(|fact| fact.payment.get(&Good::Food).copied())
            .unwrap_or(0);
        let received_food = food_before - play_fee + 7;
        assert_eq!(game.state.players[0].inventory[&Good::Food], received_food);
        assert_eq!(game.state.players[0].begging, 2);
        assert_eq!(game.repayable_begging(0), 2);

        let claim = game.during_ability_choices().into_iter().next().unwrap();
        let before = game.state.clone();
        let transition = game.apply("borrower-repay-once", claim.clone()).unwrap();
        let active = game.clone();
        assert_eq!(
            game.apply("borrower-repay-once", claim).unwrap(),
            transition
        );
        assert_eq!(game, active);
        let mut game: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        game.validate().unwrap();
        advance_until(&mut game, |game| game.state.lifecycle.is_empty());
        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            received_food - 3
        );
        assert_eq!(game.state.players[0].begging, 1);
        assert_eq!(game.repayable_begging(0), 1);
        assert_eq!(game.record().replay().unwrap().game().state, game.state);

        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
    }

    #[test]
    fn almshouse_recovers_feeding_origins_without_borrower_and_retires_one() {
        let mut game = Game::new(0, 0).unwrap();
        game.state.round = 4;
        game.state.phase = Phase::Feeding;
        game.state.players[0].inventory.clear();
        let feeding = game.operation("harvest-feeding", None).unwrap();
        game.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Feeding,
            4,
            &feeding,
            None,
            Some(0),
            LifecycleEffect::AwaitFeed { player: 0 },
        ));
        let feed = game
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command, Command::Feed { player: 0, .. }))
            .unwrap();
        apply(&mut game, feed);
        advance_until(&mut game, |game| game.state.lifecycle.is_empty());
        let feeding_count = game.state.players[0].begging;
        assert!(feeding_count > 1);
        game.receive_begging(0, BeggingOrigin::Other, 1).unwrap();
        assert!(game.state.begging_origins.is_none());

        game.state.phase = Phase::Work;
        game.state.current_player = Some(0);
        game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Reed, 1)]);
        game.state.card_table =
            CardTable::new([vec![CardId::Almshouse], vec![], vec![], vec![], vec![]]).unwrap();
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = |game: &Game| {
            game.legal_actions().into_iter().find(|command| {
                matches!(
                    command,
                    Command::ChooseCard {
                        player: 0,
                        card: CardId::Almshouse,
                        ..
                    }
                )
            })
        };
        advance_until(&mut game, |game| play(game).is_some());
        let choice = play(&game).unwrap();
        apply(&mut game, choice);
        advance_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.feeding_begging(0), feeding_count);

        game.state.phase = Phase::Feeding;
        let next_feeding = game.operation("harvest-feeding", None).unwrap();
        let marker = LifecycleStep::new(
            Phase::Feeding,
            4,
            &next_feeding,
            Some(Boundary::End),
            None,
            LifecycleEffect::None,
        );
        game.state.lifecycle.push_back(marker.clone());
        apply(&mut game, Command::Advance);
        let choices = game.timing_observation().unwrap().choices;
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].source_card, CardId::Almshouse);
        let mut declined = game.clone();
        apply(&mut declined, Command::FinishTiming { player: 0 });
        assert_eq!(declined.feeding_begging(0), feeding_count);

        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key: choices[0].key,
                option: EffectOption::DiscardBegging { amount: 1 },
            },
        );
        advance_until(&mut game, |game| game.state.lifecycle.is_empty());
        assert_eq!(game.state.players[0].begging, feeding_count);
        assert_eq!(game.feeding_begging(0), feeding_count - 1);

        for _ in 1..feeding_count {
            game.retire_feeding_begging(0).unwrap();
        }
        assert_eq!(game.state.players[0].begging, 1);
        game.state.lifecycle.push_back(marker);
        apply(&mut game, Command::Advance);
        assert!(game.timing_observation().is_none());
    }

    #[test]
    fn borrower_reconstructs_feeding_and_retires_only_eligible_origins() {
        let mut game = Game::new(0, 0).unwrap();
        game.state.round = 4;
        game.state.phase = Phase::Feeding;
        game.state.players[0].inventory.clear();
        let feeding = game.operation("harvest-feeding", None).unwrap();
        game.state.lifecycle.push_back(LifecycleStep::new(
            Phase::Feeding,
            4,
            &feeding,
            None,
            Some(0),
            LifecycleEffect::AwaitFeed { player: 0 },
        ));
        let feed = game
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command, Command::Feed { player: 0, .. }))
            .expect("zero food still offers a feeding choice");
        apply(&mut game, feed);
        advance_until(&mut game, |game| game.state.lifecycle.is_empty());
        let feeding_begging = game.state.players[0].begging;
        assert!(feeding_begging > 0);

        game.receive_begging(0, BeggingOrigin::Other, 2).unwrap();
        let legacy_snapshot = serde_json::to_value(&game).unwrap();
        assert!(legacy_snapshot["state"].get("begging_origins").is_none());
        let mut game: Game = serde_json::from_value(legacy_snapshot).unwrap();
        game.receive_begging(0, BeggingOrigin::Borrower, 2).unwrap();
        assert_eq!(game.repayable_begging(0), feeding_begging + 2);
        game.retire_begging(0, 1).unwrap();
        assert_eq!(game.repayable_begging(0), feeding_begging + 2);

        game.state.players[0]
            .inventory
            .insert(Good::Food, (feeding_begging + 3) * 3);
        for origin in [BeggingOrigin::Borrower; 2]
            .into_iter()
            .chain(std::iter::repeat_n(
                BeggingOrigin::Feeding,
                feeding_begging as usize,
            ))
        {
            assert_eq!(game.repay_begging(0, 3).unwrap(), origin);
        }
        assert_eq!(game.state.players[0].begging, 1);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 3);
        assert!(game.repay_begging(0, 3).is_err());
        assert_eq!(game.state.players[0].inventory[&Good::Food], 3);
    }
}
