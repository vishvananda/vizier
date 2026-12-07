#[path = "awaken_recipient_tests.rs"]
mod recipient;

use crate::game::{
    MagicCommand, MagicOutcome, Target, TargetSelection,
    test_support::{self, Driver, move_to_zone, object_in},
};
use crate::state::{CastMethod, Duration, ModeId, ObjectRole, ZoneKind};
use crate::{CardPack, MagicEngine};
use vizier_core::{MatchId, PlayerId};

const ORACLE: &str = "00000000-0000-4000-8000-000000007113";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007113","name":"Generic Awaken Runtime Subject","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"You gain 2 life.\nAwaken 3—{0}","keywords":["Awaken"]}"#;
const DESTROY: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007114","name":"Generic Awaken Removal","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Destroy target creature."}"#;

fn setup() -> (MagicEngine, Driver, vizier_core::ObjectId) {
    let pack = CardPack::from_json_lines(&format!("{}\n{SOURCE}\n{DESTROY}", test_support::CARDS))
        .unwrap();
    let forest = pack.id_for_oracle(test_support::FOREST).unwrap();
    let subject = pack.id_for_oracle(ORACLE).unwrap();
    let destroy = pack
        .id_for_oracle("00000000-0000-4000-8000-000000007114")
        .unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([0x71; 16]),
        [43; 32],
        pack,
        [
            (PlayerId(1), vec![forest, subject, destroy, subject]),
            (PlayerId(2), vec![forest; 4]),
        ],
        4,
    )
    .unwrap();
    let land = object_in(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Hand,
        test_support::FOREST,
    );
    let permanent =
        crate::game::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
    move_to_zone(&mut engine, land, ZoneKind::Battlefield, None, permanent, 1);
    let land = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let mut driver = Driver::new();
    driver.next_command = 10;
    driver.enter_main(&mut engine);
    (engine, driver, land)
}

fn form(engine: &mut MagicEngine, driver: &mut Driver, mode: u32) -> MagicOutcome {
    let object = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, ORACLE);
    let outcome = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let MagicOutcome::SuspendedModes(decision) = outcome else {
        panic!("casting form: {outcome:?}");
    };
    recipient::assert_roots(engine);
    driver.checkpoint(engine);
    let outcome = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::ChooseModes {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            modes: vec![ModeId(mode)],
        },
        String::new(),
    );
    if matches!(outcome, MagicOutcome::Committed(_)) {
        driver.next_command += 1;
    }
    outcome
}

pub(crate) fn awaken_locks_targets_payment_provenance_and_permanent_layers_across_checkpoint() {
    let (mut engine, mut driver, land) = setup();
    recipient::assert_roots(&engine);
    let outcome = form(&mut engine, &mut driver, 2);
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("land target: {outcome:?}");
    };
    assert_eq!(decision.groups.len(), 1);
    recipient::assert_roots(&engine);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChooseTargets {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            groups: vec![TargetSelection {
                group_id: decision.groups[0].id,
                targets: vec![Target::Object(land)],
                divisions: Vec::new(),
            }],
        },
    );
    let object = object_in(&engine, None, ZoneKind::Stack, ORACLE);
    let ObjectRole::Spell(spell) = &engine.state.objects().get(object).unwrap().role else {
        panic!("spell");
    };
    assert_eq!(
        spell.cast_via,
        CastMethod::Alternative(super::super::casting_form::AWAKEN_CAST)
    );
    assert_eq!(spell.choices.modes, [ModeId(2)]);
    recipient::assert_roots(&engine);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    let current = engine.current_characteristics(land).unwrap();
    assert_eq!(current.power.unwrap().get(), 3);
    assert_eq!(current.toughness.unwrap().get(), 3);
    let registries = &engine.pack.catalog().registries;
    assert!(
        current
            .keywords
            .contains(&registries.keywords.id_for("Haste").unwrap())
    );
    assert!(
        current
            .type_line
            .subtypes
            .contains(&registries.subtypes.id_for("Elemental").unwrap())
    );
    assert!(
        current
            .type_line
            .subtypes
            .contains(&registries.subtypes.id_for("Forest").unwrap())
    );
    assert!(
        engine
            .state
            .effects()
            .iter()
            .all(|(_, effect)| effect.duration == Duration::Permanent)
    );
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 22);
    recipient::assert_roots(&engine);
    driver.checkpoint(&engine);
    // Awaken has no Earthbend return trigger, and the spell's departure did not end its layers.
    let destroy = object_in(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Hand,
        "00000000-0000-4000-8000-000000007114",
    );
    driver.cast_target(&mut engine, PlayerId(1), destroy, Target::Object(land));
    driver.resolve(&mut engine);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .is_empty()
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .is_empty()
    );
    assert!(engine.pending_trigger_order_decision().is_none());
    recipient::assert_roots(&engine);
    driver.checkpoint(&engine);
}

pub(crate) fn awaken_normal_form_never_animates_or_adds_a_target() {
    let (mut engine, mut driver, land) = setup();
    recipient::assert_roots(&engine);
    let outcome = form(&mut engine, &mut driver, 1);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.resolve(&mut engine);
    let current = engine.current_characteristics(land).unwrap();
    assert!(current.power.is_none());
    assert!(
        !current
            .type_line
            .card_types
            .contains(&engine.pack.creature_type().unwrap())
    );
    assert!(engine.state.effects().iter().next().is_none());
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 22);
    recipient::assert_roots(&engine);
    driver.checkpoint(&engine);
}

#[test]
fn repeated_awaken_survives_source_departure_but_not_land_reentry() {
    let (mut engine, mut driver, land) = setup();
    for expected in [3, 6] {
        let MagicOutcome::Suspended(decision) = form(&mut engine, &mut driver, 2) else {
            panic!("awaken land target");
        };
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChooseTargets {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                groups: vec![TargetSelection {
                    group_id: decision.groups[0].id,
                    targets: vec![Target::Object(land)],
                    divisions: Vec::new(),
                }],
            },
        );
        driver.resolve(&mut engine);
        assert_eq!(
            engine
                .current_characteristics(land)
                .unwrap()
                .power
                .unwrap()
                .get(),
            expected
        );
        recipient::assert_roots(&engine);
        driver.checkpoint(&engine);
    }
    move_to_zone(
        &mut engine,
        land,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        100,
    );
    let returned = object_in(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Hand,
        test_support::FOREST,
    );
    assert_ne!(returned, land);
    let permanent =
        crate::game::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
    move_to_zone(
        &mut engine,
        returned,
        ZoneKind::Battlefield,
        None,
        permanent,
        101,
    );
    let fresh = object_in(&engine, None, ZoneKind::Battlefield, test_support::FOREST);
    let values = engine.current_characteristics(fresh).unwrap();
    assert!(values.power.is_none());
    assert!(
        !values
            .type_line
            .card_types
            .contains(&engine.pack.creature_type().unwrap())
    );
    assert!(
        engine
            .state
            .objects()
            .get(fresh)
            .unwrap()
            .counters
            .is_empty()
    );
    recipient::assert_roots(&engine);
    driver.checkpoint(&engine);
}
