use super::*;
use cards::{CardError, CostChoice, FarmFacts, PlayPlanContext};

fn substitute(source: CardId, from: Good, base: CostChoice) -> CostChoice {
    serde_json::from_value(serde_json::json!({
        "kind": "resource_substitution", "source": source, "from": from, "to": Good::Wood, "base": base
    }))
    .expect("source-qualified building-resource substitution")
}

fn quote(id: CardId, owned: &[CardId], choice: CostChoice) -> Result<cards::PlayQuote, CardError> {
    cards::plan_play(
        id,
        &PlayPlanContext {
            owned_cards: owned,
            occupations: owned.len() as u32,
            other_player_occupations: &[],
            farm: FarmFacts {
                house_material: farm::HouseMaterial::Clay,
                ..FarmFacts::default()
            },
            occupation_food_cost: Some(1),
            round: 1,
        },
        choice,
    )
}

#[test]
fn o_environmentalist_optional_one_resource_replacement() {
    let owner = [CardId::try_from(105008).unwrap()];
    let choices = cards::play_cost_choices(CardId::Fireplace2, &owner, FarmFacts::default())
        .expect("Environmentalist executes");
    let replacement = substitute(owner[0], Good::Clay, CostChoice::Resources);
    assert!(choices.contains(&CostChoice::Resources));
    assert!(choices.contains(&replacement));
    assert_eq!(
        quote(CardId::Fireplace2, &owner, CostChoice::Resources)
            .unwrap()
            .pay,
        goods(&[(Good::Clay, 2)])
    );
    assert_eq!(
        quote(CardId::Fireplace2, &owner, replacement).unwrap().pay,
        goods(&[(Good::Clay, 1), (Good::Wood, 1)])
    );
}

#[test]
fn o_environmentalist_combines_selected_and_round_discounts_without_duplicates() {
    let env = CardId::try_from(105008).unwrap();
    let owner = [env, CardId::Manufacturer, CardId::WoodCarver];
    let choice = CostChoice::WoodCarver {
        base: Box::new(substitute(
            env,
            Good::Stone,
            CostChoice::ResourceReduction {
                base: Box::new(CostChoice::Resources),
                goods: goods(&[(Good::Wood, 2)]),
            },
        )),
    };
    assert_eq!(
        quote(CardId::Joinery, &owner, choice).unwrap().pay,
        goods(&[(Good::Stone, 1)])
    );
    let duplicate = substitute(
        env,
        Good::Clay,
        substitute(env, Good::Clay, CostChoice::Resources),
    );
    assert_eq!(
        quote(CardId::Fireplace2, &[env], duplicate),
        Err(CardError::InvalidCostChoice)
    );
    assert_eq!(
        quote(
            CardId::Fireplace2,
            &[],
            substitute(env, Good::Clay, CostChoice::Resources)
        ),
        Err(CardError::InvalidCostChoice)
    );
    assert_eq!(
        quote(
            CardId::WoodCarver,
            &[env],
            substitute(env, Good::Food, CostChoice::Resources)
        ),
        Err(CardError::InvalidCostChoice)
    );
    let free_owner = [env, CardId::Ceramics];
    assert!(
        quote(CardId::Pottery, &free_owner, CostChoice::Resources)
            .unwrap()
            .pay
            .is_empty()
    );
    assert_eq!(
        quote(
            CardId::Pottery,
            &free_owner,
            substitute(env, Good::Clay, CostChoice::Resources)
        ),
        Err(CardError::InvalidCostChoice)
    );
    assert!(
        !cards::play_cost_choices(CardId::Pottery, &free_owner, FarmFacts::default())
            .unwrap()
            .iter()
            .any(|choice| matches!(choice, CostChoice::ResourceSubstitution { .. }))
    );
    let return_owner = [env, CardId::Fireplace2];
    let returned = CostChoice::ReturnImprovement {
        card: CardId::Fireplace2,
    };
    let return_quote = quote(CardId::CookingHearth4, &return_owner, returned.clone()).unwrap();
    assert!(return_quote.pay.is_empty());
    assert_eq!(return_quote.return_cards, vec![CardId::Fireplace2]);
    assert_eq!(
        quote(
            CardId::CookingHearth4,
            &return_owner,
            substitute(env, Good::Clay, returned.clone())
        ),
        Err(CardError::InvalidCostChoice)
    );
    let return_choices =
        cards::play_cost_choices(CardId::CookingHearth4, &return_owner, FarmFacts::default())
            .unwrap();
    assert!(return_choices.contains(&returned));
    assert!(!return_choices.contains(&substitute(env, Good::Clay, returned)));
}

#[test]
fn o_environmentalist_real_payment_tracks_carver_retry_and_save() {
    let mut game = Game::new(7, 0).unwrap();
    let ids = vec![CardId::Environmentalist, CardId::WoodCarver];
    game.state.card_table = CardTable::new([ids.clone(), vec![], vec![], vec![], vec![]]).unwrap();
    for id in ids {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                id,
                &goods(&[(Good::Food, 20)]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    game.state.players[0].inventory = goods(&[(Good::Clay, 1)]);
    if !game.state.spaces.iter().any(|s| s.id == "major_or_minor") {
        game.state.spaces.push(round_space("major_or_minor"));
    }
    let improvement_round = game
        .round_order
        .iter()
        .position(|s| s == "major_or_minor")
        .unwrap();
    game.round_order.swap(0, improvement_round);
    let choices = game.card_cost_choices(
        0,
        CardId::Fireplace2,
        &[CardId::Environmentalist, CardId::WoodCarver],
    );
    let cost = CostChoice::WoodCarver {
        base: Box::new(substitute(
            CardId::Environmentalist,
            Good::Clay,
            CostChoice::Resources,
        )),
    };
    assert!(choices.contains(&cost));
    game.state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::Fireplace2,
            &game.state.players[0].inventory,
            cost.clone(),
            game.card_play_conditions(0, None),
            1,
        )
        .expect("actual game facts allow the selected replacement");
    assert!(
        game.card_choices_for_card_at(0, "major_or_minor", CardId::Fireplace2)
            .iter()
            .any(|c| matches!(c, Command::ChooseCard { cost: selected, .. } if selected == &cost)),
        "game enumerates the affordable combined choice"
    );
    assert!(
        game.has_card_opportunity_at(0, "major_or_minor"),
        "shared supply includes the fireplace"
    );
    assert!(game.clone().has_card_opportunity_at(0, "major_or_minor"));
    game.apply(
        "env-place",
        Command::Place {
            player: 0,
            worker: 0,
            space: "major_or_minor".into(),
        },
    )
    .unwrap();
    for _ in 0..80 {
        if game.legal_actions().iter().any(|c| matches!(c,
            Command::ChooseCard { card: CardId::Fireplace2, cost: selected, .. } if selected == &cost)) { break; }
        let command = game
            .legal_actions()
            .into_iter()
            .find(|c| matches!(c, Command::FinishTiming { .. }))
            .unwrap_or(Command::Advance);
        game.apply(&format!("env-advance-{}", game.ledger.len()), command)
            .unwrap();
    }
    let command = game
        .legal_actions()
        .into_iter()
        .find(|c| {
            matches!(c,
        Command::ChooseCard { card: CardId::Fireplace2, cost: selected, .. } if selected == &cost)
        })
        .expect("only the combined cost is affordable");
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let result = game.apply("env-payment", command.clone()).unwrap();
    assert_eq!(game.apply("env-payment", command.clone()).unwrap(), result);
    assert_eq!(saved.apply("env-payment", command).unwrap(), result);
    for _ in 0..80 {
        if game.state.pending.is_none() {
            break;
        }
        let command = game
            .legal_actions()
            .into_iter()
            .find(|c| matches!(c, Command::FinishTiming { .. }))
            .unwrap_or(Command::Advance);
        let key = format!("env-body-{}", game.ledger.len());
        game.apply(&key, command.clone()).unwrap();
        saved.apply(&key, command).unwrap();
    }
    assert!(game == saved, "saved and live payment replays must agree");
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Fireplace2)
    );
    assert_eq!(game.state.players[0].inventory, Inventory::new());
    assert!(game.wood_carver_available(0).is_none());
    let nested = substitute(
        CardId::Environmentalist,
        Good::Clay,
        CostChoice::WoodCarver {
            base: Box::new(CostChoice::Resources),
        },
    );
    assert!(game.validate_wood_carver_choice(0, &nested).is_err());
}
