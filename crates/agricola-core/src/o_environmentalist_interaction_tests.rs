use super::*;
use crate::cards::{CardKind, CostChoice};
use crate::farm::{FarmPlan, RenovationRoute};

fn substitution(from: Good, base: CostChoice) -> CostChoice {
    CostChoice::ResourceSubstitution {
        source: CardId::Environmentalist,
        from,
        to: Good::Wood,
        base: Box::new(base),
    }
}

fn activate(game: &mut Game, player: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            player,
            card,
            &Inventory::new(),
            CostChoice::Resources,
            Some(0),
            game.state.round,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
}

fn fixture(owner: usize, occupations: &[CardId], mut hands: [Vec<CardId>; PLAYER_COUNT]) -> Game {
    let mut game = Game::new(105_008, 0).unwrap();
    hands[owner].extend(occupations.iter().copied());
    game.state.card_table = CardTable::new(hands).unwrap();
    for &card in occupations {
        activate(&mut game, owner, card);
    }
    for player in &mut game.state.players {
        player.inventory.clear();
    }
    game
}

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("environmentalist-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn next_command(game: &Game) -> Command {
    if let Some(timing) = game.timing_observation() {
        return timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
            .map(|choice| Command::ChooseEffect {
                player: timing.player,
                key: choice.key,
            })
            .unwrap_or(Command::FinishTiming {
                player: timing.player,
            });
    }
    let actions = game.legal_actions();
    for space in [
        "day_laborer",
        "fishing",
        "grain_seeds",
        "reed_bank",
        "p5_wood_4",
        "forest",
        "p5_clay_3",
        "clay_pit",
        "p5_reed_stone_wood",
        "plow_field",
    ] {
        if let Some(command) = actions.iter().find(
            |command| matches!(command, Command::Place { space: actual, .. } if actual == space),
        ) {
            return command.clone();
        }
    }
    game.recommend().expect("fixture has a legal continuation")
}

fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1_000 {
        if stop(game) {
            return;
        }
        let command = next_command(game);
        apply(game, command);
    }
    panic!("Environmentalist interaction did not reach its expected boundary");
}

fn finish_action(game: &mut Game) {
    drive(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}

fn turn(game: &mut Game, round: u8, player: usize) {
    drive(game, |game| {
        game.state.round == round
            && game.state.current_player == Some(player)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
}

fn buy(game: &mut Game, player: usize, space: &str, card: CardId, cost: CostChoice) {
    let place = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::Place { player: actor, space: target, .. }
                if *actor == player && target == space)
        })
        .expect("player has the improvement opportunity");
    apply(game, place);
    let choose = Command::ChooseCard { player, card, cost };
    drive(game, |game| game.legal_actions().contains(&choose));
    apply(game, choose);
    finish_action(game);
}

fn clay_house(game: &mut Game, player: usize) {
    game.state.players[player].farm = game.state.players[player]
        .farm
        .plan(FarmPlan::Renovate {
            route: RenovationRoute::NextMaterial,
        })
        .unwrap()
        .0;
}

#[test]
fn o_environmentalist_interaction_manufacturer_and_stonecutter_pay_the_remaining_wood() {
    let mut game = fixture(
        0,
        &[
            CardId::Environmentalist,
            CardId::Manufacturer,
            CardId::Stonecutter,
        ],
        std::array::from_fn(|_| vec![]),
    );
    clay_house(&mut game, 0);
    game.state.players[0].inventory = goods(&[(Good::Wood, 1)]);
    let cost = substitution(
        Good::Stone,
        CostChoice::ResourceReduction {
            base: Box::new(CostChoice::Resources),
            goods: goods(&[(Good::Wood, 2)]),
        },
    );
    assert!(
        game.card_choices_for_card_at(0, "starting_player", CardId::Joinery)
            .contains(&Command::ChooseCard {
                player: 0,
                card: CardId::Joinery,
                cost: cost.clone(),
            })
    );
    buy(&mut game, 0, "starting_player", CardId::Joinery, cost);
    assert!(game.state.players[0].inventory.is_empty());
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Joinery)
    );
    assert!(
        !game
            .state
            .card_table
            .major_supply()
            .contains(&CardId::Joinery)
    );
    assert_eq!(
        cards::metadata(CardId::Joinery).kind,
        CardKind::MajorImprovement
    );
    let paid = game
        .state
        .trace
        .iter()
        .find_map(|event| {
            event
                .card
                .as_ref()
                .filter(|fact| fact.card == CardId::Joinery && fact.result.is_some())
        })
        .unwrap();
    assert_eq!(paid.payment, goods(&[(Good::Wood, 1)]));
}

#[test]
fn o_environmentalist_interaction_clay_hut_extension_substitutes_its_card_cost_before_free_room() {
    let mut game = fixture(
        0,
        &[CardId::Environmentalist],
        [
            vec![CardId::ClayHutExtension],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
    );
    clay_house(&mut game, 0);
    game.state.players[0].inventory = goods(&[(Good::Clay, 4), (Good::Wood, 1)]);
    assert!(!game.has_farm_action(0, "build_rooms_or_stables"));
    buy(
        &mut game,
        0,
        "starting_player",
        CardId::ClayHutExtension,
        substitution(Good::Reed, CostChoice::Resources),
    );
    assert!(game.state.players[0].inventory.is_empty());
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::ClayHutExtension)
    );
    let paid = game
        .state
        .trace
        .iter()
        .find_map(|event| {
            event
                .card
                .as_ref()
                .filter(|fact| fact.card == CardId::ClayHutExtension && fact.result.is_some())
        })
        .unwrap();
    assert_eq!(paid.payment, goods(&[(Good::Clay, 4), (Good::Wood, 1)]));
    let room = game
        .state
        .trace
        .iter()
        .find(|event| {
            event.stage == Stage::FarmBody
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|operation| operation.target == "room-build")
        })
        .unwrap()
        .farm
        .as_ref()
        .unwrap();
    assert!(room.cost.is_empty());
    assert_eq!(room.room_costs, vec![cards::RoomCostChoice::Ordinary]);
}

#[test]
fn o_environmentalist_interaction_wood_carver_resets_after_real_round_end() {
    let mut game = fixture(
        0,
        &[CardId::Environmentalist, CardId::WoodCarver],
        [vec![CardId::StoneExchange], vec![], vec![], vec![], vec![]],
    );
    game.state.players[0].inventory = goods(&[(Good::Clay, 2)]);
    crate::set_current_round_space_for_test(&mut game, "major_or_minor");
    let cost = CostChoice::WoodCarver {
        base: Box::new(substitution(Good::Clay, CostChoice::Resources)),
    };
    buy(
        &mut game,
        0,
        "major_or_minor",
        CardId::Fireplace2,
        cost.clone(),
    );
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Clay, 1)]));
    assert!(game.wood_carver_available(0).is_none());
    assert!(
        game.card_choices_for_card_at(0, "starting_player", CardId::StoneExchange)
            .is_empty()
    );
    turn(&mut game, 2, 0);
    assert!(game.wood_carver_available(0).is_some());
    let mut expected_inventory = game.state.players[0].inventory.clone();
    *expected_inventory.get_mut(&Good::Clay).unwrap() -= 1;
    expected_inventory.retain(|_, amount| *amount > 0);
    *expected_inventory.entry(Good::Stone).or_default() += 2;
    let exchange_cost = CostChoice::WoodCarver {
        base: Box::new(substitution(
            Good::Clay,
            CostChoice::ResourceAlternative {
                goods: goods(&[(Good::Clay, 1), (Good::Wood, 1)]),
            },
        )),
    };
    buy(
        &mut game,
        0,
        "starting_player",
        CardId::StoneExchange,
        exchange_cost,
    );
    assert_eq!(game.state.players[0].inventory, expected_inventory);
    assert!(game.wood_carver_available(0).is_none());
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::StoneExchange)
    );
    let payments: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::CardAfter)
        .filter_map(|event| event.card.as_ref())
        .filter(|fact| [CardId::Fireplace2, CardId::StoneExchange].contains(&fact.card))
        .map(|fact| fact.payment.clone())
        .collect();
    assert_eq!(payments, vec![goods(&[(Good::Clay, 1)]); 2]);
}

#[test]
fn o_environmentalist_interaction_passed_exchange_uses_recipient_costs_and_new_activation() {
    let mut game = fixture(
        1,
        &[CardId::Environmentalist],
        [vec![CardId::StoneExchange], vec![], vec![], vec![], vec![]],
    );
    game.state.players[0].inventory = goods(&[(Good::Clay, 2)]);
    game.state.players[1].inventory = goods(&[(Good::Clay, 1), (Good::Wood, 1)]);
    crate::set_current_round_space_for_test(&mut game, "major_or_minor");
    let substitute = substitution(
        Good::Clay,
        CostChoice::ResourceAlternative {
            goods: goods(&[(Good::Clay, 1), (Good::Wood, 1)]),
        },
    );
    assert!(
        !game
            .card_cost_choices(0, CardId::StoneExchange, &[])
            .contains(&substitute)
    );
    buy(
        &mut game,
        0,
        "major_or_minor",
        CardId::StoneExchange,
        CostChoice::ResourceAlternative {
            goods: goods(&[(Good::Clay, 2)]),
        },
    );
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Stone, 2)]));
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::StoneExchange)
    );
    assert!(
        game.state
            .card_table
            .activation(CardId::StoneExchange)
            .is_none()
    );
    turn(&mut game, 1, 1);
    buy(
        &mut game,
        1,
        "starting_player",
        CardId::StoneExchange,
        substitute,
    );
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Stone, 2)]));
    assert!(
        game.state
            .card_table
            .hand(2)
            .unwrap()
            .contains(&CardId::StoneExchange)
    );
    let plays: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::CardAfter)
        .filter(|event| {
            event
                .card
                .as_ref()
                .is_some_and(|fact| fact.card == CardId::StoneExchange)
        })
        .map(|event| (event.actor, event.operation.as_ref().unwrap().event_id))
        .collect();
    assert_eq!(plays.len(), 2);
    assert_eq!(plays[0].0, 0);
    assert_eq!(plays[1].0, 1);
    assert_ne!(plays[0].1, plays[1].1);
    let payments: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::CardAfter)
        .filter_map(|event| event.card.as_ref())
        .filter(|fact| fact.card == CardId::StoneExchange)
        .map(|fact| fact.payment.clone())
        .collect();
    assert_eq!(
        payments,
        vec![
            goods(&[(Good::Clay, 2)]),
            goods(&[(Good::Clay, 1), (Good::Wood, 1)])
        ]
    );
}
