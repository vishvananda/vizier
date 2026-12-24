//! A mana ability counts the Elves on the battlefield. Permanents that are no
//! Elves do not change the amount, and the work grows with the number of
//! permanents, not with its square (rules 605.3b and 608.2h). This state is
//! too large for a `PlayerView` export, so no compliance case can hold it.
use super::test_support::{
    Driver, engine_with_card_source_and_opening, move_batch_to_zone, object_in,
};
use super::{MagicCommand, MagicOutcome};
use crate::state::{DamageState, ManaKind, ObjectRole, PermanentState, Timestamp, ZoneKind};
use vizier_core::{CheckedI64, MatchId, ObjectId};

const CHANNELER: &str = "00000000-0000-4000-8000-00000000097b";
const WARRIOR: &str = "00000000-0000-4000-8000-00000000097c";
const FOREST: &str = "00000000-0000-4000-8000-00000000097d";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000097b","name":"Generic Channeler","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Elf Druid","oracle_text":"{T}: Add X mana of any one color, where X is the number of Elves on the battlefield.","keywords":[],"power":"2","toughness":"2","produced_mana":["B","G","R","U","W"]}
{"oracle_id":"00000000-0000-4000-8000-00000000097c","name":"Generic Warrior","layout":"normal","mana_cost":"{G}{G}","type_line":"Creature — Elf Warrior","oracle_text":"","keywords":[],"power":"2","toughness":"3"}
{"oracle_id":"00000000-0000-4000-8000-00000000097d","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#;

/// The characteristic lookups of one activation beside `lands` Forests.
fn activation_lookups(lands: usize) -> usize {
    let mut deck = vec![FOREST; lands];
    deck.extend([CHANNELER, WARRIOR]);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"computed-mana-sc"),
        CARDS,
        &deck,
        &[FOREST; 8],
        0,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = engine.priority_holder().expect("priority");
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
            // The Channeler was controlled before this turn.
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
        // No command of the driver takes this number.
        1_000_000,
    );
    let channeler = object_in(&engine, None, ZoneKind::Battlefield, CHANNELER);
    let activation = engine
        .available_priority_mana_abilities(player)
        .into_iter()
        .find(|offer| offer.source == channeler && offer.mana_kind == Some(ManaKind::Green.into()))
        .expect("green mana from the Channeler");
    let meta = driver.meta(&engine, player);
    crate::state::profile::begin_transition_counts();
    let outcome = engine.submit(meta, MagicCommand::ActivateManaAbility { activation });
    let counts = crate::state::profile::finish_transition_counts();
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let pool = &engine.player(player).expect("player").mana;
    assert!(pool.iter().all(|unit| unit.kind == ManaKind::Green));
    assert_eq!(pool.iter().map(|unit| unit.amount.get()).sum::<i64>(), 2);
    assert!(engine.stack_objects().is_empty());
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let tapped: Vec<ObjectId> = engine
        .objects_in(battlefield)
        .iter()
        .copied()
        .filter(|object| {
            matches!(
                engine.state.objects().get(*object).map(|value| &value.role),
                Some(ObjectRole::Permanent(permanent)) if permanent.tapped
            )
        })
        .collect();
    assert_eq!(tapped, [channeler]);
    counts.memo_lookup_calls
}

#[test]
fn a_thousand_other_permanents_neither_change_the_amount_nor_square_the_work() {
    let small = activation_lookups(100);
    let large = activation_lookups(1_000);
    // Ten times the permanents. Quadratic work would be a hundred times.
    assert!(small > 0 && large <= 20 * small, "{small} -> {large}");
}

const SHRINE: &str = "00000000-0000-4000-8000-00000000097e";
const DEVOTION_CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000097e","name":"Generic Shrine","layout":"normal","mana_cost":"","type_line":"Legendary Land","oracle_text":"{T}: Choose a color. Add an amount of mana of that color equal to your devotion to that color.","keywords":[],"produced_mana":["B","G","R","U","W"]}
{"oracle_id":"00000000-0000-4000-8000-00000000097c","name":"Generic Warrior","layout":"normal","mana_cost":"{G}{G}","type_line":"Creature — Elf Warrior","oracle_text":"","keywords":[],"power":"2","toughness":"3"}
{"oracle_id":"00000000-0000-4000-8000-00000000097d","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#;

/// The characteristic lookups of one devotion activation beside `lands`
/// Forests. The program counts each of the five colors once.
fn devotion_lookups(lands: usize) -> usize {
    let mut deck = vec![FOREST; lands];
    deck.extend([SHRINE, WARRIOR]);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"devotion-mana-sc"),
        DEVOTION_CARDS,
        &deck,
        &[FOREST; 8],
        0,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = engine.priority_holder().expect("priority");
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
    let shrine = object_in(&engine, None, ZoneKind::Battlefield, SHRINE);
    let activation = engine
        .available_priority_mana_abilities(player)
        .into_iter()
        .find(|offer| offer.source == shrine && offer.mana_kind == Some(ManaKind::Green.into()))
        .expect("green mana from the shrine");
    let meta = driver.meta(&engine, player);
    crate::state::profile::begin_transition_counts();
    let outcome = engine.submit(meta, MagicCommand::ActivateManaAbility { activation });
    let counts = crate::state::profile::finish_transition_counts();
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let pool = &engine.player(player).expect("player").mana;
    assert!(pool.iter().all(|unit| unit.kind == ManaKind::Green));
    assert_eq!(pool.iter().map(|unit| unit.amount.get()).sum::<i64>(), 2);
    counts.memo_lookup_calls
}

#[test]
fn devotion_beside_a_thousand_other_permanents_stays_linear() {
    let small = devotion_lookups(100);
    let large = devotion_lookups(1_000);
    assert!(small > 0 && large <= 20 * small, "{small} -> {large}");
}
