//! Normal seven-minor/seven-occupation hands. Their random streams are separate
//! from the round-card stream, so choosing decks cannot alter round order.
use super::*;
use crate::cards::{CardKind, Deck};

pub(crate) fn normalize_decks(mut decks: Vec<Deck>) -> Result<Vec<Deck>, RuleError> {
    if decks.is_empty() {
        return Err(RuleError::InvalidSetup(
            "select at least one active deck".into(),
        ));
    }
    decks.sort();
    if decks.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(RuleError::InvalidSetup(
            "selected decks must be unique".into(),
        ));
    }
    Ok(decks)
}
fn shuffle(cards: &mut [CardId], mut stream: u64) {
    for i in (1..cards.len()).rev() {
        let bound = (i + 1) as u64;
        let threshold = bound.wrapping_neg() % bound;
        let chosen = loop {
            stream = stream.wrapping_add(0x9e3779b97f4a7c15);
            let mut value = stream;
            value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
            value ^= value >> 31;
            if value >= threshold {
                break (value % bound) as usize;
            }
        };
        cards.swap(i, chosen);
    }
}
pub(crate) struct DealtCards {
    pub hands: [Vec<CardId>; PLAYER_COUNT],
    pub remaining_occupations: Vec<CardId>,
}

pub(crate) fn deal_cards_from_pool(
    seed: u64,
    decks: &[Deck],
    pool: Option<&[CardId]>,
) -> Result<DealtCards, RuleError> {
    let mut hands: [Vec<CardId>; PLAYER_COUNT] = std::array::from_fn(|_| Vec::with_capacity(14));
    let mut remaining_occupations = Vec::new();
    for (kind, stream) in [
        (CardKind::MinorImprovement, 0xa2c4_79d1_e057_3b68),
        (CardKind::Occupation, 0x6f81_bd23_95a0_c74e),
    ] {
        let mut pool: Vec<_> = cards::all_metadata()
            .iter()
            .filter(|metadata| {
                metadata.kind == kind
                    && metadata.deck.is_some_and(|deck| decks.contains(&deck))
                    && metadata
                        .min_players
                        .is_none_or(|minimum| usize::from(minimum) <= PLAYER_COUNT)
                    && pool.is_none_or(|pool| pool.contains(&metadata.id))
            })
            .map(|metadata| metadata.id)
            .collect();
        if pool.len() < PLAYER_COUNT * 7 {
            return Err(RuleError::InvalidSetup(format!(
                "selected decks contain fewer than {} eligible {kind:?} cards",
                PLAYER_COUNT * 7
            )));
        }
        shuffle(&mut pool, seed ^ stream);
        for (player, hand) in hands.iter_mut().enumerate() {
            hand.extend_from_slice(&pool[player * 7..(player + 1) * 7]);
        }
        if kind == CardKind::Occupation {
            remaining_occupations = pool[PLAYER_COUNT * 7..].to_vec();
        }
    }
    Ok(DealtCards {
        hands,
        remaining_occupations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_nonempty_deck_selection_deals_five_unique_seven_plus_seven_hands() {
        for mask in 1..8 {
            let decks: Vec<_> = Deck::BASE
                .into_iter()
                .enumerate()
                .filter_map(|(index, deck)| ((mask & (1 << index)) != 0).then_some(deck))
                .collect();
            for seed in [0, 17, 9137] {
                let game = Game::with_decks(seed, 0, decks.clone()).unwrap();
                let mut all = BTreeSet::new();
                for player in 0..PLAYER_COUNT {
                    let hand = game.state.card_table.hand(player).unwrap();
                    assert_eq!(hand.len(), 14);
                    for kind in [CardKind::MinorImprovement, CardKind::Occupation] {
                        assert_eq!(
                            hand.iter()
                                .filter(|&&id| cards::metadata(id).kind == kind)
                                .count(),
                            7
                        );
                    }
                    for &id in hand {
                        let metadata = cards::metadata(id);
                        assert!(all.insert(id), "each physical card is dealt once");
                        assert!(metadata.deck.is_some_and(|deck| decks.contains(&deck)));
                        assert!(metadata.min_players.is_none_or(|minimum| minimum <= 5));
                    }
                }
                assert_eq!(all.len(), 70);
                assert_eq!(game.round_order, shuffled_round_order(seed));
                game.validate().unwrap();
            }
        }
    }
    #[test]
    fn unsupported_cards_remain_eligible_in_a_complete_deal_pool() {
        // Exactly 35 eligible cards of each kind must all be dealt. Include an
        // unsupported card in each pool so execution support cannot filter it out.
        let mut pool = Vec::new();
        for kind in [CardKind::MinorImprovement, CardKind::Occupation] {
            let eligible: Vec<_> = cards::all_metadata()
                .iter()
                .filter(|m| {
                    m.kind == kind
                        && m.deck.is_some_and(|deck| Deck::ALL_ACTIVE.contains(&deck))
                        && m.min_players.is_none_or(|minimum| minimum <= 5)
                })
                .map(|m| m.id)
                .collect();
            let unsupported = eligible
                .iter()
                .copied()
                .find(|&id| cards::card(id).is_err())
                .expect("active decks still contain unsupported cards of this kind");
            pool.push(unsupported);
            pool.extend(
                eligible
                    .into_iter()
                    .filter(|&id| id != unsupported)
                    .take(34),
            );
        }
        assert_eq!(pool.len(), 70);
        let dealt = deal_cards_from_pool(9137, &Deck::ALL_ACTIVE, Some(&pool))
            .unwrap()
            .hands;
        let all: BTreeSet<_> = dealt.into_iter().flatten().collect();
        assert_eq!(all, pool.into_iter().collect());
    }

    #[test]
    fn trusted_initial_setup_snapshot_is_complete_and_closes_after_the_first_decision() {
        let mut game = Game::new(9137, 2).unwrap();
        let snapshot = game.initial_setup_snapshot().unwrap();
        assert_eq!(snapshot.decks, Deck::BASE);
        assert_eq!(snapshot.starting_player, 2);
        assert_eq!(snapshot.round_order, game.round_order);
        assert_eq!(snapshot.hands.len(), PLAYER_COUNT);
        for (player, hand) in snapshot.hands.iter().enumerate() {
            assert_eq!(hand.len(), 14);
            assert_eq!(
                hand.iter().copied().collect::<BTreeSet<_>>(),
                game.state.card_table.hand(player).unwrap().clone()
            );
        }

        game.apply(
            "first-decision",
            Command::Place {
                player: 2,
                worker: 0,
                space: "forest".into(),
            },
        )
        .unwrap();
        assert!(game.initial_setup_snapshot().is_err());
    }
    #[test]
    fn deck_order_is_canonical_and_dealing_does_not_change_round_random_stream() {
        let canonical = Game::with_decks(9137, 2, vec![Deck::E, Deck::K]).unwrap();
        let reversed = Game::with_decks(9137, 2, vec![Deck::K, Deck::E]).unwrap();
        assert_eq!(canonical, reversed);
        assert_eq!(canonical.record().decks, vec![Deck::E, Deck::K]);
        let all = Game::new(9137, 2).unwrap();
        assert_eq!(all, Game::with_decks(9137, 2, Deck::BASE.to_vec()).unwrap());
        assert_eq!(canonical.round_order, all.round_order);
        assert_ne!(
            canonical.state.card_table.hand(0).unwrap(),
            all.state.card_table.hand(0).unwrap()
        );
        assert!(matches!(
            Game::with_decks(1, 0, vec![]),
            Err(RuleError::InvalidSetup(_))
        ));
        assert!(matches!(
            Game::with_decks(1, 0, vec![Deck::I, Deck::I]),
            Err(RuleError::InvalidSetup(_))
        ));
    }
    #[test]
    fn an_expansion_deck_can_be_combined_with_a_base_deck_without_changing_defaults() {
        let game = Game::with_decks(2718, 0, vec![Deck::G, Deck::E]).unwrap();
        assert_eq!(game.record().decks, vec![Deck::E, Deck::G]);
        assert!((0..PLAYER_COUNT).any(|player| {
            game.state
                .card_table
                .hand(player)
                .unwrap()
                .iter()
                .any(|&card| cards::metadata(card).deck == Some(Deck::G))
        }));
        assert_eq!(Game::new(2718, 0).unwrap().record().decks, Deck::BASE);
    }
    #[test]
    fn observations_expose_only_viewer_hand_identities_and_public_counts() {
        let game = Game::new(714, 0).unwrap();
        for viewer in 0..PLAYER_COUNT {
            let observation = game.observe(viewer).unwrap();
            assert_eq!(observation.cards.hand_counts, [14; PLAYER_COUNT]);
            assert!(observation.cards.hand_play_enabled);
            let wire = serde_json::to_string(&observation).unwrap();
            for owner in 0..PLAYER_COUNT {
                for id in game.state.card_table.hand(owner).unwrap() {
                    assert_eq!(wire.contains(&format!("\"{id}\"")), owner == viewer);
                }
            }
            let bot = game.observe_bot(viewer).unwrap();
            assert_eq!(bot.cards, observation.cards);
            let structured = serde_json::to_value(&observation).unwrap();
            assert!(structured.get("round_order").is_none());
            assert!(structured.get("seed").is_none());
            assert!(observation.future_round_order.is_none());
        }
    }
    #[test]
    fn unsupported_hand_cards_remain_unplayable_without_redraw() {
        let mut game = Game::new(9137, 0).unwrap();
        let all_hands: Vec<_> = (0..PLAYER_COUNT)
            .flat_map(|player| {
                game.state
                    .card_table
                    .hand(player)
                    .unwrap()
                    .iter()
                    .map(move |&id| (player, id))
            })
            .collect();
        assert!(all_hands.iter().any(|(_, id)| cards::card(*id).is_ok()));
        for (player, card) in all_hands
            .into_iter()
            .filter(|(_, card)| cards::card(*card).is_err())
        {
            let before = game.clone();
            assert!(matches!(
                game.apply(
                    "unsupported-hand",
                    Command::ChooseCard {
                        player,
                        card,
                        cost: CostChoice::Resources
                    }
                ),
                Err(RuleError::UnsupportedAction(_))
            ));
            assert_eq!(game, before);
        }
        assert_eq!(game.state.card_table.major_supply().len(), 10);
        assert!(game.observe(0).unwrap().cards.unsupported_majors.is_empty());
    }
    #[test]
    fn selected_decks_and_private_hands_survive_pending_restart_undo_and_replay() {
        let mut game = Game::with_decks(2037, 0, vec![Deck::I]).unwrap();
        let initial = game.clone();
        game.apply(
            "place",
            Command::Place {
                player: 0,
                worker: 0,
                space: "forest".into(),
            },
        )
        .unwrap();
        for step in 0..4 {
            game.apply(&format!("step-{step}"), Command::Advance)
                .unwrap();
        }
        let wire = serde_json::to_string(&game).unwrap();
        let resumed: Game = serde_json::from_str(&wire).unwrap();
        resumed.validate().unwrap();
        assert_eq!(resumed, game);
        let replayed = game.record().replay().unwrap();
        let mut expected = game.clone();
        for step in 0..100 {
            if expected.legal_actions() != vec![Command::Advance] {
                break;
            }
            expected
                .apply_bot(&format!("normalize-{step}"), Command::Advance)
                .unwrap();
        }
        assert_eq!(replayed.game().state, expected.state);
        game.apply("undo", Command::Undo { player: 0 }).unwrap();
        assert_eq!(game.state, initial.state);
        assert_eq!(game.record().decks, vec![Deck::I]);
        assert!(game.record().commands.is_empty());
        game.validate().unwrap();
        let mut wrong_record = game.record();
        wrong_record.decks = vec![Deck::I, Deck::I];
        assert!(wrong_record.replay().is_err());
        let mut tampered: serde_json::Value = serde_json::from_str(&wire).unwrap();
        tampered["decks"] = serde_json::json!(["e"]);
        let changed: Game = serde_json::from_value(tampered).unwrap();
        assert!(changed.validate().is_err());
    }
}
