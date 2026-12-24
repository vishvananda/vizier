//! The contributions of a granted static ability (rule 613.1f). One walk of
//! the permanents finds the granted abilities, so the work of a full
//! characteristic pass stays linear in the permanents.
use super::test_support::{engine_with_card_source_and_opening, move_batch_to_zone, object_in};
use crate::state::{
    DamageState, ObjectRole, PermanentState, Timestamp, ZoneKind, derive_characteristics,
};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

const DRILL: &str = "00000000-0000-4000-8000-00000000d201";
const SOLDIER: &str = "00000000-0000-4000-8000-00000000d202";
const GOBLIN: &str = "00000000-0000-4000-8000-00000000d203";
const FOREST: &str = "00000000-0000-4000-8000-00000000d204";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d201","name":"Generic Drill","layout":"normal","mana_cost":"{2}","type_line":"Enchantment","oracle_text":"Soldiers you control have \"Other creatures you control get +1/+1.\"","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-00000000d202","name":"Generic Soldier","layout":"normal","mana_cost":"{W}","type_line":"Creature — Soldier","oracle_text":"","keywords":[],"power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-00000000d203","name":"Generic Goblin","layout":"normal","mana_cost":"{R}","type_line":"Creature — Goblin","oracle_text":"","keywords":[],"power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-00000000d204","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#;

/// The characteristic lookups of one derivation of every permanent beside
/// `lands` Forests.
fn pass_lookups(lands: usize) -> usize {
    let mut deck = vec![FOREST; lands];
    deck.extend([DRILL, SOLDIER, GOBLIN]);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"granted-scale-01"),
        CARDS,
        &deck,
        &[FOREST; 8],
        0,
    );
    let player = PlayerId(1);
    let library = engine.location(ZoneKind::Library, Some(player));
    let cards: Vec<ObjectId> = engine.objects_in(library).to_vec();
    assert_eq!(cards.len(), lands + 3);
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
    let soldier = object_in(&engine, None, ZoneKind::Battlefield, SOLDIER);
    let goblin = object_in(&engine, None, ZoneKind::Battlefield, GOBLIN);
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let permanents: Vec<ObjectId> = engine.objects_in(battlefield).to_vec();
    crate::state::profile::begin_transition_counts();
    for permanent in permanents {
        let current = derive_characteristics(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            permanent,
        )
        .expect("characteristics");
        // The Soldier's granted ability describes each other creature.
        if permanent == goblin {
            assert_eq!(current.power, Some(CheckedI64::new(2)));
        }
        if permanent == soldier {
            assert_eq!(current.power, Some(CheckedI64::new(1)));
        }
    }
    crate::state::profile::finish_transition_counts().memo_lookup_calls
}

#[test]
fn a_thousand_permanents_keep_a_granted_static_pass_linear() {
    let small = pass_lookups(100);
    let large = pass_lookups(1_000);
    // Ten times the permanents. Quadratic work would be a hundred times.
    assert!(large <= 25 * small.max(1), "{small} -> {large}");
}
