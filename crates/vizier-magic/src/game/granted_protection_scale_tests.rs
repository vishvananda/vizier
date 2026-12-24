//! A permanent has protection from red that another permanent grants. The
//! target legality of a red spell reads it, and the work grows with the
//! number of unrelated permanents, not with its square (rules 613.1f and
//! 702.16b). This state is too large for a `PlayerView` export, so no
//! compliance case can hold it.
use super::test_support::{
    Driver, engine_with_card_source_and_opening, move_batch_to_zone, object_in,
};
use super::{MagicCommand, MagicOutcome};
use crate::Target;
use crate::state::{DamageState, ObjectRole, PermanentState, Timestamp, ZoneKind};
use vizier_core::{CheckedI64, MatchId, ObjectId};

const WARDEN: &str = "00000000-0000-4000-8000-000000000a71";
const BEARER: &str = "00000000-0000-4000-8000-000000000a72";
const BURN: &str = "00000000-0000-4000-8000-000000000a73";
const FOREST: &str = "00000000-0000-4000-8000-000000000a74";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000a71","name":"Generic Warden","layout":"normal","mana_cost":"{W}","type_line":"Enchantment","oracle_text":"Creatures you control have protection from red.","keywords":[],"colors":["W"]}
{"oracle_id":"00000000-0000-4000-8000-000000000a72","name":"Generic Bearer","layout":"normal","mana_cost":"{G}","type_line":"Creature — Bear","oracle_text":"","keywords":[],"colors":["G"],"power":"2","toughness":"2"}
{"oracle_id":"00000000-0000-4000-8000-000000000a73","name":"Generic Burn","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Generic Burn deals 2 damage to target creature.","keywords":[],"colors":["R"]}
{"oracle_id":"00000000-0000-4000-8000-000000000a74","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#;

/// The characteristic lookups of one cast beside `lands` Forests.
fn cast_lookups(lands: usize) -> usize {
    // The opening hand is the top of the deck, at either end.
    let mut deck = vec![BURN; 8];
    deck.extend(std::iter::repeat_n(FOREST, lands));
    deck.extend([WARDEN, BEARER]);
    deck.extend([BURN; 8]);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"granted-protect!"),
        CARDS,
        &deck,
        &[FOREST; 16],
        8,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = engine.priority_holder().expect("priority");
    let library = engine.location(ZoneKind::Library, Some(player));
    let hand = engine.location(ZoneKind::Hand, Some(player));
    let burn = engine.pack.id_for_oracle(BURN).expect("definition");
    let cards: Vec<ObjectId> = engine
        .objects_in(library)
        .iter()
        .chain(engine.objects_in(hand))
        .copied()
        .filter(|object| engine.card_definition(*object) != Some(burn))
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
    let bearer = object_in(&engine, None, ZoneKind::Battlefield, BEARER);
    let spell = object_in(&engine, Some(player), ZoneKind::Hand, BURN);
    let meta = driver.meta(&engine, player);
    crate::state::profile::begin_transition_counts();
    let outcome = engine.submit(meta, MagicCommand::CastSpell { object: spell });
    let counts = crate::state::profile::finish_transition_counts();
    match outcome {
        MagicOutcome::Suspended(decision) => assert!(
            !decision.groups[0]
                .legal_targets
                .contains(&Target::Object(bearer))
        ),
        // The Bearer is the only creature.
        MagicOutcome::Rejected(crate::CommandRejection::NoLegalTargets) => {}
        outcome => panic!("target decision: {outcome:?}"),
    }
    counts.memo_lookup_calls
}

#[test]
fn granted_protection_is_read_in_linear_work() {
    let few = cast_lookups(10);
    let many = cast_lookups(1_000);
    assert!(
        many <= few + 40 * 990,
        "lookups beside 10 permanents: {few}, beside 1,000: {many}"
    );
}
