//! A loop over objects and a repeated process beside many permanents. The work
//! grows with the number of permanents, not with its square (rules 608.2c and
//! 608.2f). These states are too large for a `PlayerView` export, so no
//! compliance case can hold them.
use super::MagicEngine;
use super::test_support::{Driver, engine_with_card_source_and_opening, move_batch_to_zone};
use crate::Target;
use crate::state::{DamageState, ObjectRole, PermanentState, Timestamp, ZoneKind};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

const TITHE: &str = "00000000-0000-4000-8000-000000000b71";
const GRIND: &str = "00000000-0000-4000-8000-000000000b72";
const BEAR: &str = "00000000-0000-4000-8000-000000000b73";
const FOREST: &str = "00000000-0000-4000-8000-000000000b74";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000b71","name":"Generic Tithe","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Exile all creatures. For each creature exiled this way, its controller draws a card.","keywords":[],"colors":["W"]}
{"oracle_id":"00000000-0000-4000-8000-000000000b72","name":"Generic Grind","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Target player mills two cards. If two cards that share a color were milled this way, repeat this process.","keywords":[],"colors":["U"]}
{"oracle_id":"00000000-0000-4000-8000-000000000b73","name":"Generic Bear","layout":"normal","mana_cost":"{G}","type_line":"Creature — Bear","oracle_text":"","keywords":[],"colors":["G"],"power":"2","toughness":"2"}
{"oracle_id":"00000000-0000-4000-8000-000000000b74","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#;

/// The first player's engine with `spell` in hand and `count` copies of
/// `permanent` on the battlefield, with a library of as many cards. The second
/// player's deck holds only Bears.
fn position(spell: &str, permanent: &str, count: usize) -> (MagicEngine, Driver, ObjectId) {
    let mut deck = vec![spell; 8];
    deck.extend(std::iter::repeat_n(permanent, count));
    deck.extend(std::iter::repeat_n(spell, count + 8));
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"player-loop-work"),
        CARDS,
        &deck,
        &[BEAR; 30],
        8,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = engine.priority_holder().expect("priority");
    let definition = engine.pack.id_for_oracle(permanent).expect("definition");
    let library = engine.location(ZoneKind::Library, Some(player));
    let hand = engine.location(ZoneKind::Hand, Some(player));
    let cards: Vec<ObjectId> = engine
        .objects_in(library)
        .iter()
        .chain(engine.objects_in(hand))
        .copied()
        .filter(|object| engine.card_definition(*object) == Some(definition))
        .collect();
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
        // No command of the driver takes this number.
        1_000_000,
    );
    let wanted = engine.pack.id_for_oracle(spell).expect("definition");
    let spell = engine
        .objects_in(hand)
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(wanted))
        .expect("spell in hand");
    (engine, driver, spell)
}

fn resolved_lookups(engine: &mut MagicEngine, driver: &mut Driver) -> usize {
    crate::state::profile::begin_transition_counts();
    driver.resolve(engine);
    crate::state::profile::finish_transition_counts().memo_lookup_calls
}

/// The lookups of one loop over `creatures` creatures.
fn object_loop_lookups(creatures: usize) -> usize {
    let (mut engine, mut driver, spell) = position(TITHE, BEAR, creatures);
    let player = engine.priority_holder().expect("priority");
    driver.commit(
        &mut engine,
        player,
        crate::MagicCommand::CastSpell { object: spell },
    );
    let hand = engine.location(ZoneKind::Hand, Some(player));
    let held = engine.objects_in(hand).len();
    let lookups = resolved_lookups(&mut engine, &mut driver);
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    assert!(engine.objects_in(battlefield).is_empty());
    assert_eq!(engine.objects_in(hand).len(), held + creatures);
    lookups
}

/// The lookups of a mill of the whole library of the second player, two cards
/// for each pass, beside `lands` Forests.
fn repeat_lookups(lands: usize) -> usize {
    let (mut engine, mut driver, spell) = position(GRIND, FOREST, lands);
    let player = engine.priority_holder().expect("priority");
    let opponent = PlayerId(2);
    assert_ne!(player, opponent);
    let library = engine.location(ZoneKind::Library, Some(opponent));
    driver.cast_target(&mut engine, player, spell, Target::Player(opponent));
    let lookups = resolved_lookups(&mut engine, &mut driver);
    assert!(engine.objects_in(library).is_empty());
    lookups
}

#[test]
fn a_loop_over_creatures_is_linear_work() {
    let few = object_loop_lookups(10);
    let many = object_loop_lookups(1_000);
    assert!(
        many <= few + 100 * 990,
        "lookups with 10 creatures: {few}, with 1,000: {many}"
    );
}

#[test]
fn a_repeated_process_is_linear_in_the_permanents() {
    let few = repeat_lookups(10);
    let many = repeat_lookups(1_000);
    assert!(
        many <= few + 200 * 990,
        "lookups beside 10 permanents: {few}, beside 1,000: {many}"
    );
}
