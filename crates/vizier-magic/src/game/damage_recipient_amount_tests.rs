//! Damage that reaches the observer after prevention and replacement.
use crate::game::MagicEngine;
use crate::game::test_support::{node_fixture_pack, setup_battlefield_with_pack};
use crate::state::{
    DamageEvent, DamageExceptions, DamageRecipient, DamageSourceAssignment, GameInt,
    ObjectReference,
};
use vizier_core::{EventSeq, MatchId, ObjectId, PlayerId};

const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn hit(object: ObjectId, amount: i64) -> DamageRecipient {
    DamageRecipient::Object {
        object,
        amount: GameInt::new(amount),
    }
}

fn dealt(
    source: ObjectId,
    combat: bool,
    recipients: Vec<DamageRecipient>,
) -> DamageSourceAssignment {
    DamageSourceAssignment {
        source: ObjectReference::Live(source),
        combat,
        deathtouch: false,
        infect: None,
        recipients,
        exceptions: DamageExceptions::default(),
    }
}

fn observed(engine: &MagicEngine, assignments: Vec<DamageSourceAssignment>) -> usize {
    let mut output = Vec::new();
    let event = DamageEvent {
        assignments,
        prevention: Vec::new(),
        results: Vec::new(),
    };
    super::collect(
        engine.rules_query(),
        &event,
        &std::collections::BTreeMap::new(),
        EventSeq(1),
        &mut output,
    )
    .unwrap();
    output.len()
}

#[test]
fn each_source_compares_complete_recipient_totals_once() {
    let pack = node_fixture_pack(include_str!(
        "../../tests/printed_recipient_roots/matoc.jsonl"
    ));
    let (engine, _, _, own, opposing) = setup_battlefield_with_pack(
        MatchId([184; 16]),
        pack,
        &["bbe79ca2-8f05-4f1b-b5d3-84724d3eff3a", BEAR],
        &[BEAR],
    );
    let player = |amount| DamageRecipient::Player {
        game: engine.rules_query().address().game,
        player: PlayerId(2),
        amount: GameInt::new(amount),
    };
    let victim = opposing[0];
    // Two ones split, a two later raised to three, and an opposing source.
    assert_eq!(
        observed(
            &engine,
            vec![
                dealt(own[0], true, vec![hit(victim, 1), player(1)]),
                dealt(own[1], true, vec![player(2)]),
                dealt(victim, true, vec![hit(own[0], 2)]),
                dealt(own[1], true, vec![player(1)]),
            ]
        ),
        0
    );
    // One source has two matching recipients, the second has one. Neither
    // source's aggregate is two. The interleaved assignments belong together.
    assert_eq!(
        observed(
            &engine,
            vec![
                dealt(own[0], true, vec![hit(victim, 1), player(2)]),
                dealt(own[1], true, vec![player(1), player(1), hit(victim, 3)]),
                dealt(own[0], true, vec![hit(victim, 1)]),
            ]
        ),
        2
    );
}

#[test]
fn pair_damage_uses_current_toughness_and_excludes_combat() {
    let pack = node_fixture_pack(include_str!(
        "../../tests/printed_recipient_roots/taii_wakeen.jsonl"
    ));
    let (engine, _, _, own, opposing) = setup_battlefield_with_pack(
        MatchId([185; 16]),
        pack,
        &["17327d50-be12-423d-9d37-d6bae519f50c", BEAR],
        &[BEAR, BEAR],
    );
    assert_eq!(
        observed(
            &engine,
            vec![
                dealt(
                    own[0],
                    false,
                    vec![hit(opposing[0], 1), hit(opposing[1], 2)]
                ),
                dealt(own[1], false, vec![hit(opposing[0], 1)]),
                dealt(own[0], false, vec![hit(opposing[0], 1)]),
                dealt(own[1], true, vec![hit(opposing[1], 2)]),
                dealt(opposing[1], false, vec![hit(own[1], 2)]),
            ]
        ),
        2
    );
    assert_eq!(
        observed(
            &engine,
            vec![
                dealt(own[0], false, vec![hit(opposing[0], 1)]),
                dealt(own[1], false, vec![hit(opposing[0], 1)]),
                dealt(
                    own[0],
                    false,
                    vec![hit(opposing[1], 2), hit(opposing[1], 1)]
                ),
            ]
        ),
        0
    );
}
