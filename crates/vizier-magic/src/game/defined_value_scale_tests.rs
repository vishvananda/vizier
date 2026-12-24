//! A characteristic-defining count (rules 604.3 and 613.4a) is one number
//! program of its object. Other permanents do not change the value, and the
//! work of one derivation grows with the number of permanents, not with its
//! square.
use super::test_support::{engine_with_card_source_and_opening, move_batch_to_zone, object_in};
use crate::state::{
    DamageState, ObjectRole, PermanentState, Timestamp, ZoneKind, derive_characteristics,
};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

const COUNTER: &str = "00000000-0000-4000-8000-00000000d101";
const GOBLIN: &str = "00000000-0000-4000-8000-00000000d102";
const FOREST: &str = "00000000-0000-4000-8000-00000000d103";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d101","name":"Generic Goblin Watcher","layout":"normal","mana_cost":"{1}{R}","type_line":"Creature — Spirit","oracle_text":"Generic Goblin Watcher's power and toughness are each equal to 1 plus the number of Goblins on the battlefield.","keywords":[],"power":"1+*","toughness":"1+*"}
{"oracle_id":"00000000-0000-4000-8000-00000000d102","name":"Generic Goblin","layout":"normal","mana_cost":"{R}","type_line":"Creature — Goblin","oracle_text":"","keywords":[],"power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-00000000d103","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#;

/// The characteristic lookups of one derivation beside `lands` Forests.
fn derivation_lookups(lands: usize) -> usize {
    let mut deck = vec![FOREST; lands];
    deck.extend([COUNTER, GOBLIN]);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"defined-value-sc"),
        CARDS,
        &deck,
        &[FOREST; 8],
        0,
    );
    let player = PlayerId(1);
    let library = engine.location(ZoneKind::Library, Some(player));
    let cards: Vec<ObjectId> = engine.objects_in(library).to_vec();
    assert_eq!(cards.len(), lands + 2);
    let timestamp = engine.state.next_timestamp;
    move_batch_to_zone(
        &mut engine,
        &cards,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: player,
            controlled_since: Timestamp(0),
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
        1_000_000,
    );
    let source = object_in(&engine, None, ZoneKind::Battlefield, COUNTER);
    crate::state::profile::begin_transition_counts();
    let current = derive_characteristics(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        source,
    )
    .expect("characteristics");
    let counts = crate::state::profile::finish_transition_counts();
    // One Goblin and the printed addition.
    assert_eq!(current.power, Some(CheckedI64::new(2)));
    assert_eq!(current.toughness, Some(CheckedI64::new(2)));
    counts.memo_lookup_calls
}

#[test]
fn a_thousand_unrelated_permanents_neither_change_the_value_nor_square_the_work() {
    let small = derivation_lookups(100);
    let large = derivation_lookups(1_000);
    // Ten times the permanents. Quadratic work would be a hundred times.
    assert!(large <= 20 * small.max(1), "{small} -> {large}");
}
