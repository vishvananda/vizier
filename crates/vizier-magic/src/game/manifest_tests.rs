use super::*;
use crate::game::mana::ManaSpendKind;
use crate::game::test_support::{Driver, engine_with_card_source_and_opening, move_to_zone};
use crate::state::{ManaExpiry, ManaKind, ManaRestrictionId, ManaUnit, ObjectRole};
use vizier_core::{EventSeq, MatchId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000b001";

fn manifested(cost: &str, oracle: &str) -> (MagicEngine, ObjectId, Driver) {
    let source = format!(
        r#"{{"oracle_id":"{SUBJECT}","name":"Generic Manifested Subject","layout":"normal","mana_cost":"{cost}","type_line":"Creature — Beast","oracle_text":"{oracle}","power":"3","toughness":"3"}}"#
    );
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"manifest-proof01"),
        &source,
        &[SUBJECT; 12],
        &[SUBJECT; 12],
        2,
    );
    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let before = engine
        .state
        .objects()
        .get(object)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .face
        .clone();
    let mut after = before.clone();
    after.face_down = Some(MANIFEST_FACE_DOWN);
    let driver = Driver::new();
    let outcome = engine.commit(
        driver.meta(&engine, PlayerId(1)),
        RulesSource::Rule(MANIFEST_FACE_DOWN),
        vec![MagicEventKind::FaceStateChanged {
            object,
            before,
            after,
        }],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let role = crate::game::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
    move_to_zone(&mut engine, object, ZoneKind::Battlefield, None, role, 2);
    let object = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    assert_eq!(
        engine.current_characteristics(object).unwrap().power,
        Some(2_i64.into())
    );
    (
        engine,
        object,
        Driver {
            next_command: 10,
            restored: Vec::new(),
        },
    )
}

fn fund(engine: &mut MagicEngine, object: ObjectId, restriction: Option<ManaRestrictionId>) {
    let before = engine.player(PlayerId(1)).unwrap().mana.clone();
    let after = vec![ManaUnit {
        kind: ManaKind::Blue,
        amount: 2_i64.into(),
        source: ObjectReference::Live(object),
        produced_by: EventSeq(0),
        restrictions: restriction.into_iter().collect(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Never,
    }];
    let driver = Driver {
        next_command: 3,
        restored: Vec::new(),
    };
    let outcome = engine.commit(
        driver.meta(engine, PlayerId(1)),
        RulesSource::Rule(MANIFEST_FACE_DOWN),
        vec![MagicEventKind::ManaChanged {
            game: engine.state.root_game,
            player: PlayerId(1),
            before,
            after,
        }],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn face_up(object: ObjectId, ordinal: u32) -> crate::game::MagicCommand {
    crate::game::MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: object,
            ability_ordinal: ordinal,
        },
    }
}

#[test]
fn manifest_turn_up_accepts_payable_hybrid_and_zero_x_without_repeating() {
    crate::game::cloak::tests::assert_cloak_runtime_contract();
    for cost in ["{W/U}", "{X}{U}", "{0}"] {
        let (mut engine, object, mut driver) = manifested(cost, "");
        fund(&mut engine, object, None);
        driver.checkpoint(&engine);
        driver.commit(&mut engine, PlayerId(1), face_up(object, 0));
        assert_eq!(
            engine.current_characteristics(object).unwrap().power,
            Some(3_i64.into())
        );
        assert_eq!(
            engine.player(PlayerId(1)).unwrap().mana[0].amount,
            if cost == "{0}" {
                2_i64.into()
            } else {
                1_i64.into()
            }
        );
        driver.rejected(
            &mut engine,
            PlayerId(1),
            face_up(object, 0),
            CommandRejection::UnknownAbility,
        );
    }
}

#[test]
fn manifest_special_action_keeps_activation_mana_restricted_after_source_moves() {
    let (mut engine, object, mut driver) = manifested("{U}", "");
    let creature = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .unwrap();
    let restriction = ManaRestrictionId::from_definition(
        vizier_content_magic::ManaSpendRestrictionDefinition::activate_permanent_card_type(
            creature,
        ),
    )
    .unwrap();
    fund(&mut engine, object, Some(restriction));
    driver.rejected(
        &mut engine,
        PlayerId(1),
        face_up(object, 0),
        CommandRejection::CannotPay,
    );
    assert_eq!(
        engine.player(PlayerId(1)).unwrap().mana[0].amount,
        2_i64.into()
    );
    move_to_zone(
        &mut engine,
        object,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        20,
    );
    let mana = &engine.player(PlayerId(1)).unwrap().mana;
    assert_eq!(mana[0].restrictions, vec![restriction]);
    assert!(
        spend_mana(
            mana,
            &[crate::state::ManaRequirement::Colored(
                crate::state::Color::Blue,
                1_i64.into()
            )],
            &ManaSpendKind::Other,
            &crate::game::mana::ManaSpendPermissions::default(),
            crate::game::mana::UnlimitedMana::default()
        )
        .is_none()
    );
}

#[test]
fn manifest_no_mana_cost_is_unpayable_and_morph_has_both_turn_up_routes() {
    let (mut engine, object, mut driver) = manifested("", "");
    driver.rejected(
        &mut engine,
        PlayerId(1),
        face_up(object, 0),
        CommandRejection::CannotPay,
    );
    for ordinal in [0, u32::MAX] {
        let (mut engine, object, mut driver) = manifested("{U}", "Morph {2}");
        fund(&mut engine, object, None);
        driver.commit(&mut engine, PlayerId(1), face_up(object, ordinal));
        let expected = i64::from(ordinal != 0);
        assert_eq!(
            engine
                .player(PlayerId(1))
                .unwrap()
                .mana
                .iter()
                .map(|unit| unit.amount.get())
                .sum::<i64>(),
            expected
        );
        assert_eq!(
            engine.current_characteristics(object).unwrap().power,
            Some(3_i64.into())
        );
    }
}

#[test]
fn manifest_from_an_empty_hand_resolves_without_a_choice() {
    const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000b001","name":"Generic Manifest Source","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Manifest a card from your hand.","keywords":["Manifest"]}"#;
    crate::game::library_top_reorder::hideaway::assert_hideaway_runtime_contract();
    crate::game::library_top_reorder::assert_manifest_dread_regressions();
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"manifest-proof02"),
        SOURCE,
        &[SUBJECT; 12],
        &[SUBJECT; 12],
        1,
    );
    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let role = crate::game::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
    move_to_zone(&mut engine, object, ZoneKind::Battlefield, None, role, 1);
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let mut driver = Driver {
        next_command: 10,
        restored: Vec::new(),
    };
    driver.enter_main(&mut engine);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .is_empty()
    );
    driver.commit(&mut engine, PlayerId(1), face_up(source, 0));
    driver.resolve(&mut engine);
    assert_eq!(
        engine.objects_in(engine.location(ZoneKind::Battlefield, None)),
        vec![source]
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .is_empty()
    );
}
