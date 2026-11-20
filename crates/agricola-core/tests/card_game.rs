use agricola_core::cards::{CardId, CostChoice};
use agricola_core::{Boundary, Command, Game, Phase, Stage};

struct Driver {
    game: Game,
    serial: u64,
}
impl Driver {
    fn new() -> Self {
        Self {
            game: Game::new(9137, 0).unwrap(),
            serial: 0,
        }
    }
    fn apply(&mut self, command: Command) -> String {
        let id = format!("card-integration-{}", self.serial);
        self.serial += 1;
        self.game.apply(&id, command).unwrap();
        id
    }
    fn advance_until(&mut self, predicate: impl Fn(&Game) -> bool) {
        for _ in 0..1000 {
            if predicate(&self.game) {
                return;
            }
            self.apply(self.game.recommend().expect("game can make progress"));
        }
        panic!("state was never reached");
    }
    fn finish_pending(&mut self) {
        self.advance_until(|game| game.observe(0).unwrap().pending.is_none());
    }
}
#[test]
fn public_major_purchase_pays_before_activation_and_undo_cleans_the_record() {
    let mut d = Driver::new();
    d.apply(Command::Place {
        player: 0,
        worker: 0,
        space: "p5_clay_3".into(),
    });
    d.finish_pending();
    d.advance_until(|game| {
        let view = game.observe(0).unwrap();
        view.round == 2
            && view.phase == Phase::Work
            && view.lifecycle.is_none()
            && view.pending.is_none()
    });
    let before = d.game.observe(0).unwrap();
    let record_before = d.game.record();
    assert_eq!(before.current_player, Some(0));
    d.apply(Command::Place {
        player: 0,
        worker: 0,
        space: "major_or_minor".into(),
    });
    d.advance_until(|game| {
        game.observe(0)
            .unwrap()
            .pending
            .is_some_and(|pending| pending.next_stage == Stage::ActionChoice)
    });
    assert!(d.game.legal_actions().contains(&Command::ChooseCard {
        player: 0,
        card: CardId::Fireplace2,
        cost: CostChoice::Resources
    }));
    let choice_id = d.apply(Command::ChooseCard {
        player: 0,
        card: CardId::Fireplace2,
        cost: CostChoice::Resources,
    });
    let pending = d.game.observe(0).unwrap().pending.unwrap();
    assert_eq!(pending.card.as_ref().unwrap().card, CardId::Fireplace2);
    assert_eq!(
        pending.card.as_ref().unwrap().payment[&agricola_core::Good::Clay],
        2
    );
    assert!(pending.card.unwrap().result.is_none());
    let mut snapshots = 0;
    while d.game.observe(0).unwrap().pending.is_some() {
        let view = d.game.observe(0).unwrap();
        let stage = view.pending.as_ref().unwrap().next_stage;
        if matches!(
            stage,
            Stage::CardBefore
                | Stage::CardPaymentBefore
                | Stage::CardPaymentBody
                | Stage::CardPaymentAfter
                | Stage::CardBody
        ) {
            assert!(!view.cards.owned[0].contains(&CardId::Fireplace2));
            assert!(view.cards.major_supply.contains(&CardId::Fireplace2));
        }
        if matches!(stage, Stage::CardPaymentAfter | Stage::CardBody) {
            assert_eq!(
                view.players[0].inventory[&agricola_core::Good::Clay],
                before.players[0].inventory[&agricola_core::Good::Clay] - 2
            );
        }
        if stage == Stage::CardAfter {
            assert!(view.cards.owned[0].contains(&CardId::Fireplace2));
        }
        let restored: Game =
            serde_json::from_str(&serde_json::to_string(&d.game).unwrap()).unwrap();
        restored.validate().unwrap();
        assert_eq!(restored, d.game);
        let mut normalized = d.game.clone();
        for step in 0..100 {
            if normalized.legal_actions() != vec![Command::Advance] {
                break;
            }
            normalized
                .apply_bot(
                    &format!("normalize-card-stage-{snapshots}-{step}"),
                    Command::Advance,
                )
                .unwrap();
        }
        assert_eq!(
            d.game.record().replay().unwrap().observe(0).unwrap(),
            normalized.observe_bot(0).unwrap()
        );
        snapshots += 1;
        d.apply(Command::Advance);
    }
    assert!(snapshots >= 6);
    let after = d.game.observe(0).unwrap();
    let card_events: Vec<_> = after
        .trace
        .iter()
        .filter(|event| {
            event
                .operation
                .as_ref()
                .is_some_and(|operation| operation.target == "card-play")
        })
        .collect();
    assert_eq!(card_events.len(), 3);
    assert_eq!(card_events[0].boundary, Some(Boundary::Before));
    assert!(card_events[0].card.as_ref().unwrap().result.is_none());
    assert!(card_events[1].card.as_ref().unwrap().result.is_some());
    assert_eq!(card_events[2].boundary, Some(Boundary::After));
    let payments: Vec<_> = after
        .trace
        .iter()
        .filter(|event| {
            event
                .operation
                .as_ref()
                .is_some_and(|operation| operation.target == "goods-pay")
        })
        .collect();
    assert_eq!(payments.len(), 3);
    assert_eq!(
        payments[0].operation.as_ref().unwrap().parent_event_id,
        Some(card_events[0].operation.as_ref().unwrap().event_id)
    );
    d.apply(Command::Undo { player: 0 });
    let restored = d.game.observe(0).unwrap();
    assert_eq!(restored.cards, before.cards);
    assert_eq!(restored.players, before.players);
    assert_eq!(d.game.record(), record_before);
    // Recovery identity survives cancellation, without replaying acquisition.
    let unchanged = d.game.clone();
    d.game
        .apply(
            &choice_id,
            Command::ChooseCard {
                player: 0,
                card: CardId::Fireplace2,
                cost: CostChoice::Resources,
            },
        )
        .unwrap();
    assert_eq!(d.game, unchanged);
}

#[test]
fn card_commands_reject_unknown_fields_and_out_of_turn_play_before_mutation() {
    let alternative = Command::ChooseCard {
        player: 0,
        card: CardId::Granary,
        cost: CostChoice::ResourceAlternative {
            goods: [(agricola_core::Good::Clay, 3)].into_iter().collect(),
        },
    };
    assert_eq!(
        serde_json::from_str::<Command>(&serde_json::to_string(&alternative).unwrap()).unwrap(),
        alternative
    );
    assert!(serde_json::from_str::<Command>(r#"{"type":"choose_card","player":0,"card":"101116","cost":{"kind":"resource_alternative","goods":{"clay":3},"extra":true}}"#).is_err());
    assert!(serde_json::from_str::<Command>(r#"{"type":"choose_card","player":0,"card":"101001","cost":{"kind":"resources","extra":true}}"#).is_err());
    assert!(serde_json::from_str::<Command>(r#"{"type":"convert_card","player":0,"card":"101007","recipe_index":0,"units":1,"extra":true}"#).is_err());
    let mut game = Game::new(9137, 0).unwrap();
    let before = game.clone();
    assert!(
        game.apply(
            "oven",
            Command::ChooseCard {
                player: 0,
                card: CardId::ClayOven,
                cost: CostChoice::Resources
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    assert!(
        game.apply(
            "unowned",
            Command::ConvertCard {
                player: 0,
                card: CardId::Fireplace2,
                recipe_index: 0,
                units: 1
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    assert!(game.observe(0).unwrap().cards.unsupported_majors.is_empty());
}
