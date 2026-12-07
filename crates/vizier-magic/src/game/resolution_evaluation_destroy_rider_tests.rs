use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

use crate::game::test_support::{
    Driver, engine_with_card_source_and_opening, move_to_zone, object_in,
};
use crate::game::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, Target,
};
use crate::state::{DamageState, ObjectRole, PermanentState, ZoneKind};

const SPELL: &str = "00000000-0000-4000-8000-000000008811";
const SUBJECT: &str = "00000000-0000-4000-8000-000000008812";
const FILLER: &str = "00000000-0000-4000-8000-000000008813";
const SHRINK: &str = "00000000-0000-4000-8000-000000008814";

fn setup(rider: &str, indestructible: bool) -> (MagicEngine, Driver, ObjectId, ObjectId) {
    let source = [
        serde_json::json!({"oracle_id": SPELL, "name": "Generic Removal Rider", "layout": "normal", "mana_cost": "{0}", "type_line": "Instant", "oracle_text": format!("Destroy target creature with power 4 or greater.\n{rider}")}),
        serde_json::json!({"oracle_id": SUBJECT, "name": "Generic Large Creature", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature", "power": "4", "toughness": "7", "oracle_text": if indestructible { "Indestructible" } else { "" }, "keywords": if indestructible { vec!["Indestructible"] } else { vec![] }}),
        serde_json::json!({"oracle_id": FILLER, "name": "Generic Library Mana Device", "layout": "normal", "mana_cost": "{0}", "type_line": "Artifact", "oracle_text": "{T}: Add {C}{C}."}),
        serde_json::json!({"oracle_id": SHRINK, "name": "Generic Power Reduction", "layout": "normal", "mana_cost": "{0}", "type_line": "Instant", "oracle_text": "Target creature gets -1/+0 until end of turn."}),
    ].into_iter().map(|card| card.to_string()).collect::<Vec<_>>().join("\n");
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"destroy-rider001"),
        &source,
        &[FILLER, FILLER, FILLER, SHRINK, SPELL],
        &[FILLER, SUBJECT],
        2,
    );
    let subject = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, SUBJECT);
    put_on_battlefield(&mut engine, subject, PlayerId(2));
    let subject = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
    (engine, driver, spell, subject)
}

fn put_on_battlefield(engine: &mut MagicEngine, object: ObjectId, controller: PlayerId) {
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        engine,
        object,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: controller,
            controlled_since: timestamp,
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: CheckedI64::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
        900,
    );
}

pub(super) fn destruction_precedes_scry_and_choices_resume_once() {
    for indestructible in [false, true] {
        for bottom_count in [0, 1, 2] {
            let (mut engine, mut driver, spell, subject) = setup("Scry 2.", indestructible);
            let a = PlayerId(1);
            let library = engine.location(ZoneKind::Library, Some(a));
            let before = engine.objects_in(library).to_vec();
            driver.cast_target(&mut engine, a, spell, Target::Object(subject));
            driver.pass_holder(&mut engine);
            let MagicOutcome::SuspendedObjectGroup(choice) = driver.pass_holder(&mut engine) else {
                panic!("scry subset required");
            };
            assert_eq!((choice.minimum, choice.maximum), (0, 2));
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Battlefield, None))
                    .contains(&subject),
                indestructible
            );
            if !indestructible {
                assert_eq!(
                    engine
                        .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2))))
                        .len(),
                    1
                );
            }
            let bottom = choice.candidates[..bottom_count].to_vec();
            driver.checkpoint(&engine);
            let outcome = driver.submit(
                &mut engine,
                a,
                choice.choose(bottom.clone()).unwrap(),
                String::new(),
            );
            if let MagicOutcome::SuspendedObjectGroup(order) = outcome {
                driver.checkpoint(&engine);
                driver.commit(
                    &mut engine,
                    a,
                    order.choose(order.candidates.clone()).unwrap(),
                );
            } else {
                assert!(matches!(outcome, MagicOutcome::Committed(_)));
            }
            let kept = before
                .iter()
                .copied()
                .filter(|card| !bottom.contains(card))
                .collect::<Vec<_>>();
            let expected = bottom.iter().copied().chain(kept).collect::<Vec<_>>();
            assert_eq!(engine.objects_in(library), expected);
            assert!(engine.stack_objects().is_empty());
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Graveyard, Some(a)))
                    .len(),
                1
            );
        }
    }
}

pub(super) fn illegal_power_target_skips_both_riders() {
    for rider in ["Scry 2.", "Investigate."] {
        let (mut engine, mut driver, spell, subject) = setup(rider, false);
        let a = PlayerId(1);
        let library = engine.location(ZoneKind::Library, Some(a));
        let before = engine.objects_in(library).to_vec();
        let shrink = object_in(&engine, Some(a), ZoneKind::Hand, SHRINK);
        driver.cast_target(&mut engine, a, spell, Target::Object(subject));
        driver.cast_target(&mut engine, a, shrink, Target::Object(subject));
        driver.resolve(&mut engine);
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        assert_eq!(engine.objects_in(library), before);
        assert_eq!(
            engine.objects_in(engine.location(ZoneKind::Battlefield, None)),
            &[subject]
        );
        assert!(engine.stack_objects().is_empty());
    }
}

pub(super) fn investigate_clue_has_paid_sacrifice_draw() {
    let (mut engine, mut driver, spell, subject) = setup("Investigate.", false);
    let a = PlayerId(1);
    driver.cast_target(&mut engine, a, spell, Target::Object(subject));
    driver.resolve(&mut engine);
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let clue = engine.objects_in(battlefield)[0];
    assert_eq!(engine.objects_in(battlefield).len(), 1);
    let definition = engine
        .pack
        .catalog()
        .tokens
        .iter()
        .find(|token| {
            engine
                .pack
                .catalog()
                .registries
                .card_names
                .get(token.name)
                .is_some_and(|name| name.external_id == "Clue Token")
        })
        .expect("Clue definition");
    let registries = &engine.pack.catalog().registries;
    assert_eq!(definition.type_line.card_types.len(), 1);
    assert_eq!(
        registries
            .card_types
            .get(definition.type_line.card_types[0])
            .unwrap()
            .external_id,
        "Artifact"
    );
    assert_eq!(definition.type_line.subtypes.len(), 1);
    assert_eq!(
        registries
            .subtypes
            .get(definition.type_line.subtypes[0])
            .unwrap()
            .external_id,
        "Clue"
    );
    assert_eq!(definition.colors.bits(), 0);
    let library = engine.location(ZoneKind::Library, Some(a));
    let device = engine.objects_in(library)[0];
    put_on_battlefield(&mut engine, device, a);
    let device = object_in(&engine, None, ZoneKind::Battlefield, FILLER);
    driver.commit(
        &mut engine,
        a,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: device,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    let drawn = engine.objects_in(library).last().copied().unwrap();
    let drawn_lineage = engine
        .rules_query()
        .object(drawn)
        .unwrap()
        .provenance
        .lineage;
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        a,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: clue,
                ability_ordinal: 0,
            },
        },
    );
    assert!(!engine.objects_in(battlefield).contains(&clue));
    driver.resolve(&mut engine);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(a)))
            .iter()
            .any(|card| {
                engine
                    .rules_query()
                    .object(*card)
                    .unwrap()
                    .provenance
                    .lineage
                    == drawn_lineage
            })
    );
    assert!(engine.stack_objects().is_empty());
}
