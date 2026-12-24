//! The dependency search of layer 4 (rule 613.8). With many changes of types
//! over one object, one derivation matches the static sources a bounded
//! number of times, so its work stays linear in the permanents. The search for
//! the answer of a condition of that layer reads each permanent a bounded
//! number of times.
use super::test_support::{engine_with_card_source_and_opening, move_batch_to_zone, object_in};
use crate::state::{
    DamageState, ObjectRole, PermanentState, Timestamp, ZoneKind, derive_characteristics,
};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

const LORD: &str = "00000000-0000-4000-8000-00000000d211";
const SOLDIER: &str = "00000000-0000-4000-8000-00000000d212";
const RELIC: &str = "00000000-0000-4000-8000-00000000d213";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d211","name":"Generic Rite","layout":"normal","mana_cost":"{2}","type_line":"Enchantment","oracle_text":"Creatures you control are Zombies in addition to their other creature types.","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-00000000d212","name":"Generic Soldier","layout":"normal","mana_cost":"{W}","type_line":"Creature — Soldier","oracle_text":"","keywords":[],"power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-00000000d213","name":"Generic Relic","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"This artifact is a 5/5 Golem artifact creature as long as you control three or more creatures.","keywords":[]}"#;

/// The matches of the static sources in one derivation of the one `subject`
/// that enters with `others` copies of `other`, and whether it then has
/// `subtype`.
fn matches_of_one(other: &str, others: usize, subject: &str, subtype: &str) -> usize {
    let mut deck = vec![other; others];
    deck.push(subject);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"types-scale-0001"),
        CARDS,
        &deck,
        &[SOLDIER; 8],
        0,
    );
    let player = PlayerId(1);
    let library = engine.location(ZoneKind::Library, Some(player));
    let cards: Vec<ObjectId> = engine.objects_in(library).to_vec();
    assert_eq!(cards.len(), others + 1);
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
    let subject = object_in(&engine, None, ZoneKind::Battlefield, subject);
    let subtype = engine
        .pack
        .catalog()
        .registries
        .subtypes
        .id_for(subtype)
        .expect("subtype");
    // The move left the answer in the memo. Measure one derivation.
    crate::state::forget_derived(&engine.state);
    crate::state::profile::begin_transition_counts();
    let current = derive_characteristics(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        subject,
    )
    .expect("characteristics");
    let counts = crate::state::profile::finish_transition_counts();
    assert!(current.type_line.subtypes.contains(&subtype));
    counts.static_contribution_matches
}

#[test]
fn a_thousand_type_changes_match_the_sources_a_bounded_number_of_times() {
    let small = matches_of_one(LORD, 10, SOLDIER, "Zombie");
    let large = matches_of_one(LORD, 1_000, SOLDIER, "Zombie");
    // A match for each change would make one derivation quadratic.
    assert!(small >= 1, "the derivation was not measured");
    assert!(large <= small + 2, "{small} -> {large}");
}

#[test]
fn a_condition_over_a_thousand_creatures_reads_each_a_bounded_number_of_times() {
    let small = matches_of_one(SOLDIER, 10, RELIC, "Golem");
    let large = matches_of_one(SOLDIER, 1_000, RELIC, "Golem");
    // Two passes of the search read each permanent, and no permanent asks for
    // the condition again.
    assert!(small >= 1, "the derivation was not measured");
    assert!(large <= 6_000, "{small} -> {large}");
}
