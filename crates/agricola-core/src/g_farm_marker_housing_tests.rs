use super::*;
use crate::farm::{Animal, AnimalPen, AnimalPlacement, CellId, FarmPlan};
use crate::rule_actions::EffectOption;
use crate::z_animal_fences::FarmCardMovement;

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("marker-housing-{}", game.ledger.len()), command)
        .unwrap();
}

fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..180 {
        if stop(game) {
            return;
        }
        let command = game.recommend().expect("marker continuation");
        apply(game, command);
    }
    panic!("marker operation did not reach boundary");
}

#[test]
fn marker_placement_rehouses_animals_when_their_farm_cell_becomes_unavailable() {
    let cell = CellId::try_from(2_u8).unwrap();
    for (card, habitat) in [
        (CardId::FiveYearPlan, CardId::Corral),
        (CardId::WagonFort, CardId::Sheepdog),
    ] {
        let mut game = Game::new(7, 0).unwrap();
        game.state.card_table = CardTable::new([
            vec![CardId::Cook, CardId::Woodcutter, habitat, card],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for owned in [CardId::Cook, CardId::Woodcutter, habitat] {
            let prepared = game
                .state
                .card_table
                .plan_play(0, owned, CostChoice::Resources, Some(0), 1)
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, event).unwrap();
        }
        if card == CardId::FiveYearPlan {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Plow {
                    source: PlowSource::Ordinary,
                    cells: vec![cell],
                })
                .unwrap()
                .0;
        }
        game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Sheep, 2)]);
        game.state.players[0].housing = vec![AnimalPlacement {
            pen: AnimalPen::FarmCell { cell },
            animal: Animal::Sheep,
            count: 2,
        }];
        assert!(
            livestock::validate_animal_layout(
                &game.effective_animal_capacities(0),
                &game.state.players[0].housing,
            )
            .is_ok()
        );
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        until(&mut game, |game| {
            game.legal_actions().iter().any(|command| {
            matches!(command, Command::ChooseCard { card: candidate, .. } if *candidate == card)
        })
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card,
                cost: CostChoice::Resources,
            },
        );
        until(&mut game, |game| {
            game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == card)
            })
        });
        let timing = game.timing_observation().unwrap();
        let key = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .unwrap()
            .key;
        let movement = if card == CardId::FiveYearPlan {
            FarmCardMovement::ClaimField { cell }
        } else {
            FarmCardMovement::PlaceWagonFort { cells: vec![cell] }
        };
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key,
                option: EffectOption::FarmCardMovement { movement },
            },
        );
        until(&mut game, |game| game.housing_observation().is_some());
        let housing = game.housing_observation().unwrap();
        assert_eq!(housing.owned.get(&Good::Sheep), Some(&2));
        assert_eq!(
            housing.previous,
            vec![AnimalPlacement {
                pen: AnimalPen::FarmCell { cell },
                animal: Animal::Sheep,
                count: 2,
            }]
        );
        assert!(
            housing
                .recommended
                .placements
                .iter()
                .all(|placement| placement.pen != AnimalPen::FarmCell { cell })
        );
        let plan = housing.recommended;
        apply(&mut game, Command::ChooseHousing { player: 0, plan });
        until(&mut game, |game| !game.state.players[0].housing_pending);
        assert!(
            livestock::validate_animal_layout(
                &game.effective_animal_capacities(0),
                &game.state.players[0].housing,
            )
            .is_ok()
        );
    }
}
