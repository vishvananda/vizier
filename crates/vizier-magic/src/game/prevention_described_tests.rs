//! A damage effect with a described source tests the sources of the damage
//! and no permanent on the battlefield (rules 609.7, 615.1).

use std::cell::Cell;

use vizier_core::{MatchId, ObjectId, PlayerId};

use crate::game::prevention::DamageResolution;
use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::state::{
    DamageEvent, DamageRecipient, DamageSourceAssignment, MagicEventKind, ObjectReference, RuleTag,
    RulesSource, ZoneKind,
};
use crate::{CommandOrigin, MagicCommand, MagicEngine, MagicOutcome};

thread_local! {
    static SET_TESTS: Cell<usize> = const { Cell::new(0) };
}

/// Counts one test of an object against a described set.
pub(super) fn record_set_test() {
    SET_TESTS.set(SET_TESTS.get() + 1);
}

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SHIELD: &str = "00000000-0000-4000-8000-000000009901";
const BLACK: &str = "00000000-0000-4000-8000-000000009902";
const GREEN: &str = "00000000-0000-4000-8000-000000009903";
const FILLER: &str = "00000000-0000-4000-8000-000000009904";

const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009901","name":"Generic Color Shield","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Prevent all damage that black sources and red sources would deal this turn."}
{"oracle_id":"00000000-0000-4000-8000-000000009902","name":"Generic Black Bearer","layout":"normal","mana_cost":"{B}","type_line":"Creature","power":"2","toughness":"2","colors":["B"]}
{"oracle_id":"00000000-0000-4000-8000-000000009903","name":"Generic Green Bearer","layout":"normal","mana_cost":"{G}","type_line":"Creature","power":"2","toughness":"2","colors":["G"]}
{"oracle_id":"00000000-0000-4000-8000-000000009904","name":"Generic Filler","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"1","toughness":"1","oracle_text":""}"#;

fn commit(engine: &mut MagicEngine, driver: &mut Driver, events: Vec<MagicEventKind>) {
    let mut meta = driver.meta(engine, A);
    meta.origin = CommandOrigin::System;
    let outcome = engine.commit(meta, RulesSource::Rule(RuleTag(998)), events);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
}

/// Both creatures of B deal combat damage to A after A casts the shield, with
/// `unrelated` further permanents of B on the battlefield. Returns the number
/// of set tests for the damage.
fn damage_past_the_shield(unrelated: usize) -> usize {
    let size = unrelated + 2;
    let mut first = vec![FILLER; size];
    first[0] = SHIELD;
    let mut second = vec![FILLER; size];
    second[0] = BLACK;
    second[1] = GREEN;
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"described-source"),
        CARDS,
        &first,
        &second,
        size,
    );
    let hand = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(B)))
        .to_vec();
    let requests = hand
        .iter()
        .map(|&object| {
            crate::game::zone_move::plan(
                &engine,
                &crate::state::TargetRef::Object(object),
                engine.location(ZoneKind::Battlefield, None),
                B,
            )
            .expect("legal move")
            .expect("present object")
        })
        .collect::<Vec<_>>();
    let batch = engine.zone_batch(&requests).expect("moves");
    let mut driver = Driver::new();
    commit(
        &mut engine,
        &mut driver,
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        size
    );
    driver.enter_main(&mut engine);
    let shield = object_in(&engine, Some(A), ZoneKind::Hand, SHIELD);
    driver.commit(&mut engine, A, MagicCommand::CastSpell { object: shield });
    driver.resolve(&mut engine);

    let black = object_in(&engine, None, ZoneKind::Battlefield, BLACK);
    let green = object_in(&engine, None, ZoneKind::Battlefield, GREEN);
    let assignment = |source: ObjectId| DamageSourceAssignment {
        source: ObjectReference::Live(source),
        combat: true,
        deathtouch: false,
        infect: None,
        recipients: vec![DamageRecipient::Player {
            game: engine.state.root_game,
            player: A,
            amount: 2.into(),
        }],
        exceptions: crate::state::DamageExceptions::default(),
    };
    let proposal = DamageEvent {
        results: Vec::new(),
        assignments: vec![assignment(black), assignment(green)],
        prevention: Vec::new(),
    };
    SET_TESTS.set(0);
    let resolution = engine
        .damage_after_prevention(proposal)
        .expect("damage resolution");
    let tests = SET_TESTS.get();
    let DamageResolution::Complete {
        damage: Some(damage),
        mut mutations,
    } = resolution
    else {
        panic!("one effect per recipient needs no choice");
    };
    assert_eq!(
        damage
            .assignments
            .iter()
            .map(|assignment| assignment.source.clone())
            .collect::<Vec<_>>(),
        [ObjectReference::Live(green)],
        "only the green source still deals damage"
    );
    mutations.push(MagicEventKind::DamageDealt(damage));
    commit(&mut engine, &mut driver, mutations);
    assert_eq!(engine.player(A).expect("player").life, 18.into());
    assert!(engine.stack_objects().is_empty());
    tests
}

#[test]
fn a_described_source_tests_the_damage_sources_and_no_other_permanent() {
    let alone = damage_past_the_shield(0);
    assert!(alone > 0);
    assert_eq!(damage_past_the_shield(1_000), alone);
}
