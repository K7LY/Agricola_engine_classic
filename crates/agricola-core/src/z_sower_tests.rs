use super::*;
#[test]
fn z_sower_definition_uses_english_actual_vegetable_receipt() {
    let id = CardId::try_from(103331).unwrap();
    let definition = cards::card(id).unwrap();
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(definition.abilities.len(), 1);
    assert_eq!(
        definition.abilities[0].trigger.target,
        cards::Target::GoodsReceive
    );
    assert_eq!(definition.abilities[0].trigger.boundary, Boundary::After);
}

#[test]
fn z_sower_frozen_receipt_bounds_received_vegetables_and_excludes_whole_harvest() {
    let empty = Inventory::new();
    let ctx = cards::TriggerContext {
        target: cards::Target::GoodsReceive,
        boundary: Boundary::After,
        actor_is_owner: true,
        owner_inventory: &empty,
        owner_farm: cards::FarmFacts::default(),
        action_space: None,
        current_round_action_space: None,
        card_facts: cards::TriggerFacts::default(),
        played_card: None,
        conversion_source_card: None,
        cause_is_action: false,
        taken: &empty,
        taken_from_action_space: &empty,
        retained_from_action_space: None,
        actual_conversion_input: &empty,
        actual_conversion_output: &empty,
        farm_change: cards::FarmChangeFacts::default(),
        family_counts: cards::FamilyCountFacts::default(),
        completed_action_branches: &[],
        take_requested_goods: &[],
        round: 3,
    };
    for (good, amount, cause, owner, harvest, expected) in [
        (
            Good::Vegetable,
            1,
            cards::GoodsReceiptCause::Action,
            true,
            None,
            true,
        ),
        (
            Good::Vegetable,
            2,
            cards::GoodsReceiptCause::Action,
            true,
            None,
            true,
        ),
        (
            Good::Vegetable,
            1,
            cards::GoodsReceiptCause::Card {
                card: CardId::HobbyFarmer,
            },
            true,
            None,
            true,
        ),
        (
            Good::Vegetable,
            1,
            cards::GoodsReceiptCause::Card {
                card: CardId::WeeklyMarket,
            },
            true,
            None,
            true,
        ),
        (
            Good::Grain,
            1,
            cards::GoodsReceiptCause::Action,
            true,
            None,
            false,
        ),
        (
            Good::Vegetable,
            0,
            cards::GoodsReceiptCause::Action,
            true,
            None,
            false,
        ),
        (
            Good::Vegetable,
            1,
            cards::GoodsReceiptCause::Action,
            false,
            None,
            false,
        ),
        (
            Good::Vegetable,
            1,
            cards::GoodsReceiptCause::Action,
            true,
            Some(9),
            false,
        ),
    ] {
        let fact = cards::GoodsReceiveFact {
            goods: goods(&[(good, amount)]),
            from: GoodsSource::GeneralStock,
            cause,
        };
        let mut ctx = ctx.clone();
        ctx.actor_is_owner = owner;
        ctx.card_facts.goods_receipt = Some(&fact);
        ctx.card_facts.full_harvest_event_id = harvest;
        assert_eq!(
            cards::trigger_effect(CardId::Sower, 0, &ctx).unwrap(),
            expected.then_some(cards::Effect::GrantAction {
                source: CardId::Sower,
                action: cards::GrantedAction::Sow {
                    maximum_plantings: Some(amount),
                    crop: Some(crate::farm::Crop::Vegetable)
                },
            })
        );
    }
}

#[test]
fn z_sower_whole_harvest_scope_follows_parent_refs_not_current_phase() {
    let mut game = Game::new(1, 0).unwrap();
    let operation = |event_id, parent_event_id, target: &str| OperationRef {
        event_id,
        parent_event_id,
        target: target.into(),
    };
    let harvest = operation(10, None, "harvest");
    let field = operation(11, Some(10), "harvest-field");
    let card = operation(12, Some(11), "card-ability");
    let receipt = operation(13, Some(12), "goods-receive");
    for operation in [harvest, field, card] {
        game.state.lifecycle_trace.push(LifecycleEvent {
            action_cause: None,
            operation,
            boundary: None,
            round: 1,
            actor: Some(0),
            subject: None,
            result: None,
        });
    }
    assert_eq!(game.full_harvest_ancestor(&receipt), Some(10));
    game.state.phase = Phase::Harvest;
    game.state
        .lifecycle
        .push_back(crate::rounds::LifecycleStep::new(
            Phase::Harvest,
            1,
            &operation(30, None, "harvest"),
            Some(Boundary::Start),
            None,
            crate::rounds::LifecycleEffect::None,
        ));
    let field_only = operation(20, None, "harvest-field");
    game.state.lifecycle_trace.push(LifecycleEvent {
        action_cause: None,
        operation: field_only,
        boundary: None,
        round: 1,
        actor: Some(0),
        subject: None,
        result: None,
    });
    assert_eq!(
        game.full_harvest_ancestor(&operation(21, Some(20), "goods-receive")),
        None
    );
}
