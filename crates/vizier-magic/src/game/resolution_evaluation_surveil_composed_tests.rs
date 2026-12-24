use vizier_core::{MatchId, PlayerId};

use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::game::{MagicCommand, MagicOutcome, Target};
use crate::state::ZoneKind;

const SPELL: &str = "00000000-0000-4000-8000-000000008711";
const TARGET: &str = "00000000-0000-4000-8000-000000008712";
const FILLER: &str = "00000000-0000-4000-8000-000000008713";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000008711","name":"Generic Counter and Survey","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Counter target spell.\nSurveil 3."}
{"oracle_id":"00000000-0000-4000-8000-000000008712","name":"Generic Survey Counter Target","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"You gain 5 life."}
{"oracle_id":"00000000-0000-4000-8000-000000008713","name":"Generic Survey Library Filler","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature","oracle_text":"","power":"1","toughness":"1"}"#;

pub(super) fn counter_and_token_prefixes_stage_before_trailing_surveil_choice() {
    for counter in [true, false] {
        let source = if counter {
            CARDS.to_owned()
        } else {
            CARDS.replace(
                "Counter target spell.",
                "Create a 3/3 blue and red Elemental creature token with flying.",
            )
        };
        for moved_count in [0, 1, 3] {
            exercise_prefix(&source, counter, moved_count);
        }
    }
}

fn exercise_prefix(source: &str, counter: bool, moved_count: usize) {
    let a = PlayerId(1);
    let b = PlayerId(2);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"prefix-survey001"),
        source,
        &[FILLER, FILLER, FILLER, SPELL],
        &[FILLER, FILLER, FILLER, TARGET],
        1,
    );
    let mut driver = Driver::new();
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
    if counter {
        let target = object_in(&engine, Some(b), ZoneKind::Hand, TARGET);
        driver.pass_holder(&mut engine);
        driver.commit(&mut engine, b, MagicCommand::CastSpell { object: target });
        driver.pass_holder(&mut engine);
        let target = object_in(&engine, None, ZoneKind::Stack, TARGET);
        driver.cast_target(&mut engine, a, spell, Target::Object(target));
    } else {
        driver.commit(&mut engine, a, MagicCommand::CastSpell { object: spell });
    }
    let library = engine.location(ZoneKind::Library, Some(a));
    let top = engine
        .objects_in(library)
        .iter()
        .rev()
        .copied()
        .collect::<Vec<_>>();
    driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectGroup(choice) = driver.pass_holder(&mut engine) else {
        panic!("surveil must ask for its subset");
    };
    assert_eq!(choice.player, a);
    assert_eq!(choice.candidates, top);
    assert_eq!((choice.minimum, choice.maximum), (0, 3));
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let opponent_graveyard = engine.location(ZoneKind::Graveyard, Some(b));
    assert_eq!(engine.objects_in(battlefield).len(), usize::from(!counter));
    assert_eq!(
        engine.objects_in(opponent_graveyard).len(),
        usize::from(counter)
    );
    // The prefix is applied at the first suspension. Restore there, then
    // mirror every resume to catch repetition or missing continuation state.
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        a,
        choice.choose(top[..moved_count].to_vec()).unwrap(),
        "surveil subset".to_owned(),
    );
    let remaining = top[moved_count..].iter().rev().copied().collect::<Vec<_>>();
    if let MagicOutcome::SuspendedObjectGroup(order) = outcome {
        driver.checkpoint(&engine);
        driver.commit(&mut engine, a, order.choose(remaining.clone()).unwrap());
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert_eq!(
        engine.objects_in(library),
        remaining.iter().rev().copied().collect::<Vec<_>>()
    );
    assert_eq!(engine.objects_in(battlefield).len(), usize::from(!counter));
    assert_eq!(
        engine.objects_in(opponent_graveyard).len(),
        usize::from(counter)
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(a)))
            .len(),
        moved_count + 1
    );
    assert!(engine.stack_objects().is_empty());
}

#[test]
fn repeated_pump_surveil_keeps_effects_on_exact_incarnation() {
    use crate::game::test_support::move_to_zone;
    use crate::state::ObjectRole;
    let source = CARDS
        .replace(
            "Counter target spell.",
            "Target creature gets -3/-0 until end of turn.",
        )
        .replace(
            "\"type_line\":\"Instant\",\"oracle_text\":\"You gain 5 life.\"",
            "\"type_line\":\"Creature\",\"oracle_text\":\"\",\"power\":\"8\",\"toughness\":\"4\"",
        );
    let a = PlayerId(1);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"pump-survey-0001"),
        &source,
        &[FILLER, FILLER, SPELL, SPELL, TARGET],
        &[FILLER; 5],
        3,
    );
    let mut driver = Driver::new();
    let creature = object_in(&engine, Some(a), ZoneKind::Hand, TARGET);
    driver.commit(&mut engine, a, MagicCommand::CastSpell { object: creature });
    driver.resolve(&mut engine);
    let creature = object_in(&engine, None, ZoneKind::Battlefield, TARGET);
    for expected in [5, 2] {
        let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
        driver.cast_target(&mut engine, a, spell, Target::Object(creature));
        driver.pass_holder(&mut engine);
        let MagicOutcome::SuspendedObjectGroup(choice) = driver.pass_holder(&mut engine) else {
            panic!("surveil subset");
        };
        assert_eq!(
            engine
                .current_characteristics(creature)
                .unwrap()
                .power
                .unwrap()
                .get(),
            expected
        );
        let retained = engine
            .in_flight
            .as_ref()
            .unwrap()
            .evaluation
            .as_ref()
            .unwrap();
        let (rebuilt, _) = super::rebuild_object_group_prefix(
            &engine,
            choice.source.unwrap(),
            a,
            crate::ObjectGroupChoiceKind::LibrarySelection,
            &[],
        )
        .unwrap();
        assert!(super::equivalent_region_card_pending(
            &engine, &rebuilt, retained
        ));
        // A rebuild repeats fewer instructions, so the unspent work can differ.
        let mut forged = retained.clone();
        forged.continuation.state.remaining_work = 0;
        assert!(super::equivalent_region_card_pending(
            &engine, &rebuilt, &forged
        ));
        let (program, _) = engine.pack.verified_program(retained.program).unwrap();
        let vizier_rules::Operation::ResolveRegion {
            owner: Some(controller),
            ..
        } = program.operations[program.operations.len() - 6]
        else {
            panic!("surveil controller");
        };
        forged = retained.clone();
        forged.continuation.registers.values[usize::from(controller.index)] =
            Some(crate::state::EvaluationValue::Player(PlayerId(2)));
        assert!(!super::equivalent_region_card_pending(
            &engine, &rebuilt, &forged
        ));
        driver.checkpoint(&engine);
        let outcome = driver.submit(
            &mut engine,
            a,
            choice.choose(Vec::new()).unwrap(),
            "keep all".to_owned(),
        );
        let MagicOutcome::SuspendedObjectGroup(order) = outcome else {
            panic!("surveil order: {outcome:?}");
        };
        driver.commit(
            &mut engine,
            a,
            order.choose(order.candidates.clone()).unwrap(),
        );
    }
    let permanent = engine.state.objects().get(creature).unwrap().role.clone();
    driver.restored.clear();
    move_to_zone(
        &mut engine,
        creature,
        ZoneKind::Hand,
        Some(a),
        ObjectRole::ZoneCard,
        900,
    );
    let hand = object_in(&engine, Some(a), ZoneKind::Hand, TARGET);
    move_to_zone(
        &mut engine,
        hand,
        ZoneKind::Battlefield,
        None,
        permanent,
        901,
    );
    let returned = object_in(&engine, None, ZoneKind::Battlefield, TARGET);
    assert_ne!(creature, returned);
    assert_eq!(
        engine
            .current_characteristics(returned)
            .unwrap()
            .power
            .unwrap()
            .get(),
        8
    );
}
