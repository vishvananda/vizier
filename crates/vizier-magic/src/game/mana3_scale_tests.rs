//! A mana ability offers the colors among legendary creature cards in its
//! controller's graveyard. Its predicate reads each card there once, so
//! permanents add no predicate work (rules 106.7 and 605.3b).
use super::test_support::{
    Driver, engine_with_card_source_and_opening, move_batch_to_zone, move_to_zone, object_in,
};
use crate::state::{
    DamageState, ManaKind, ManaPick, ObjectRole, PermanentState, Timestamp, ZoneKind,
};
use vizier_core::{CheckedI64, MatchId, ObjectId};

const HAVEN: &str = "00000000-0000-4000-8000-00000000097e";
const HERO: &str = "00000000-0000-4000-8000-00000000097f";
const FOREST: &str = "00000000-0000-4000-8000-000000000980";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000097e","name":"Generic Haven","layout":"normal","mana_cost":"","type_line":"Legendary Land","oracle_text":"{T}: Add one mana of any color among legendary creature cards in your graveyard.","keywords":[],"produced_mana":["W"]}
{"oracle_id":"00000000-0000-4000-8000-00000000097f","name":"Generic Hero","layout":"normal","mana_cost":"{W}","type_line":"Legendary Creature — Human","oracle_text":"","colors":["W"],"color_identity":["W"],"keywords":[],"power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000980","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#;

/// The predicate visits of one offer read beside `lands` Forests.
fn offer_visits(lands: usize) -> usize {
    let mut deck = vec![FOREST; lands];
    deck.extend([HAVEN, HERO]);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"mana-three-scale"),
        CARDS,
        &deck,
        &[FOREST; 8],
        0,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = engine.priority_holder().expect("priority");
    let library = engine.location(ZoneKind::Library, Some(player));
    let hero = object_in(&engine, Some(player), ZoneKind::Library, HERO);
    let permanents: Vec<ObjectId> = engine
        .objects_in(library)
        .iter()
        .copied()
        .filter(|object| *object != hero)
        .collect();
    assert_eq!(permanents.len(), lands + 1);
    let timestamp = engine.state.next_timestamp;
    move_batch_to_zone(
        &mut engine,
        &permanents,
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
        // No command of the driver takes these numbers.
        1_000_000,
    );
    move_to_zone(
        &mut engine,
        hero,
        ZoneKind::Graveyard,
        Some(player),
        ObjectRole::ZoneCard,
        1_000_001,
    );
    let haven = object_in(&engine, None, ZoneKind::Battlefield, HAVEN);
    crate::state::profile::begin_transition_counts();
    let offered: Vec<_> = engine
        .available_priority_mana_abilities(player)
        .into_iter()
        .filter(|offer| offer.source == haven)
        .map(|offer| offer.mana_kind)
        .collect();
    let counts = crate::state::profile::finish_transition_counts();
    assert_eq!(offered, [Some(ManaPick::Kind(ManaKind::White))]);
    counts.target_predicate_visits
}

#[test]
fn a_thousand_permanents_add_no_work_to_the_graveyard_colors() {
    let small = offer_visits(100);
    assert!(small > 0);
    assert_eq!(offer_visits(1_000), small);
}

const PRISM: &str = "00000000-0000-4000-8000-000000000981";
const PRISM_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000981","name":"Generic Prism","layout":"normal","mana_cost":"","type_line":"Artifact","oracle_text":"{T}: Add X mana in any combination of {W} and/or {G}, where X is the number of lands you control.","keywords":[]}"#;

/// The picks that a source of "any combination" offers beside `lands`
/// Forests, which are also the amount of its mana.
fn combination_offers(lands: usize) -> Vec<ManaPick> {
    let mut deck = vec![FOREST; lands];
    deck.push(PRISM);
    let cards = format!("{CARDS}\n{PRISM_CARD}");
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"mana-three-split"),
        &cards,
        &deck,
        &[FOREST; 8],
        0,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = engine.priority_holder().expect("priority");
    let permanents = engine.objects_in(engine.location(ZoneKind::Library, Some(player)));
    let permanents: Vec<ObjectId> = permanents.to_vec();
    assert_eq!(permanents.len(), lands + 1);
    let timestamp = engine.state.next_timestamp;
    move_batch_to_zone(
        &mut engine,
        &permanents,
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
    let prism = object_in(&engine, None, ZoneKind::Battlefield, PRISM);
    engine
        .available_priority_mana_abilities(player)
        .into_iter()
        .filter(|offer| offer.source == prism)
        .filter_map(|offer| offer.mana_kind)
        .collect()
}

#[test]
fn a_thousand_lands_offer_one_color_at_a_time() {
    // Two lands divide into the two colors alone and one of each.
    assert_eq!(combination_offers(2).len(), 3);
    // A thousand mana has more divisions than one ability offers.
    assert_eq!(
        combination_offers(1_000),
        [
            ManaPick::Kind(ManaKind::White),
            ManaPick::Kind(ManaKind::Green),
        ]
    );
}

/// The sources that a permanent reads from its own records beside `lands`
/// Forests. One of those Forests paid.
fn recorded_sources(lands: usize) -> usize {
    use crate::state::{
        DesignationOccurrenceId, DesignationState, Duration, ObjectReference, RulesSource,
        TypedValue,
    };
    let mut deck = vec![FOREST; lands];
    deck.push(HERO);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"mana-three-spent"),
        CARDS,
        &deck,
        &[FOREST; 8],
        0,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = engine.priority_holder().expect("priority");
    let library = engine.location(ZoneKind::Library, Some(player));
    let permanents: Vec<ObjectId> = engine.objects_in(library).to_vec();
    let timestamp = engine.state.next_timestamp;
    move_batch_to_zone(
        &mut engine,
        &permanents,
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
    let hero = object_in(&engine, None, ZoneKind::Battlefield, HERO);
    let forest = object_in(&engine, None, ZoneKind::Battlefield, FOREST);
    engine
        .state
        .objects_mut()
        .get_mut(hero)
        .expect("hero")
        .designations
        .push(DesignationState {
            id: DesignationOccurrenceId(1_000_000),
            kind: super::casting_mana::MARKER,
            slot: super::casting_mana::SOURCE_SLOT,
            value: TypedValue::Object(ObjectReference::Live(forest)),
            source: RulesSource::Rule(super::casting_mana::RULE),
            created_at: timestamp,
            duration: Duration::Permanent,
        });
    let sources = super::spent_mana_sources::of(engine.rules_query(), &ObjectReference::Live(hero))
        .expect("sources");
    assert_eq!(sources, [ObjectReference::Live(forest)]);
    sources.len()
}

/// The read takes the records of one object. No other permanent is read.
#[test]
fn a_thousand_permanents_leave_the_recorded_sources_of_one_object() {
    assert_eq!(recorded_sources(100), 1);
    assert_eq!(recorded_sources(1_000), 1);
}
