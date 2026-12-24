//! "That much" and "this way" read what the committed events did (rules
//! 608.2c, 614.1a and 615.1). A thousand damaged creatures give one amount,
//! and the work grows with their number, not with its square. This state is
//! too large for a `PlayerView` export, so no compliance case can hold it.
use super::test_support::{
    Driver, engine_with_cardpack_and_opening, move_batch_to_zone, move_to_zone, node_fixture_pack,
    object_in,
};
use super::{MagicCommand, MagicOutcome};
use crate::state::{DamageState, ObjectRole, PermanentState, Timestamp, ZoneKind};
use vizier_core::{CheckedI64, MatchId, ObjectId};

const SEAR: &str = "00000000-0000-4000-8000-00000000097e";
const OX: &str = "00000000-0000-4000-8000-00000000097f";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000097e","name":"Generic Searing Wind","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Generic Searing Wind deals 1 damage to each creature. You gain life equal to the damage dealt this way.","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-00000000097f","name":"Generic Ox","layout":"normal","mana_cost":"{G}","type_line":"Creature — Ox","oracle_text":"","keywords":[],"power":"1","toughness":"4"}"#;

/// The characteristic lookups of the resolution beside `creatures` creatures.
fn resolution_lookups(creatures: usize) -> usize {
    let mut deck = vec![OX; creatures];
    deck.push(SEAR);
    let mut engine = engine_with_cardpack_and_opening(
        MatchId(*b"performed-totals"),
        node_fixture_pack(CARDS),
        &deck,
        &[OX; 8],
        0,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = engine.priority_holder().expect("priority");
    let spell = [ZoneKind::Library, ZoneKind::Hand]
        .into_iter()
        .find_map(|zone| {
            let region = engine.location(zone, Some(player));
            let definition = engine.pack.id_for_oracle(SEAR).expect("definition");
            engine
                .objects_in(region)
                .iter()
                .copied()
                .find(|object| engine.card_definition(*object) == Some(definition))
                .map(|object| (zone, object))
        })
        .expect("the sorcery");
    if spell.0 == ZoneKind::Library {
        move_to_zone(
            &mut engine,
            spell.1,
            ZoneKind::Hand,
            Some(player),
            ObjectRole::ZoneCard,
            // No command of the driver takes this number.
            1_000_000,
        );
    }
    let library = engine.location(ZoneKind::Library, Some(player));
    let oxen: Vec<ObjectId> = engine.objects_in(library).to_vec();
    assert_eq!(oxen.len(), creatures);
    let timestamp = engine.state.next_timestamp;
    move_batch_to_zone(
        &mut engine,
        &oxen,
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
        1_000_001,
    );
    let life = engine.player(player).expect("player").life.get();
    let card = object_in(&engine, Some(player), ZoneKind::Hand, SEAR);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: card },
    );
    driver.commit(&mut engine, player, MagicCommand::PassPriority);
    let other = engine.priority_holder().expect("priority");
    let meta = driver.meta(&engine, other);
    crate::state::profile::begin_transition_counts();
    let outcome = engine.submit(meta, MagicCommand::PassPriority);
    let counts = crate::state::profile::finish_transition_counts();
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.stack_objects().is_empty());
    let dealt = i64::try_from(creatures).expect("count");
    assert_eq!(
        engine.player(player).expect("player").life.get(),
        life + dealt
    );
    counts.memo_lookup_calls
}

#[test]
fn a_thousand_damaged_creatures_give_one_amount_without_square_work() {
    let small = resolution_lookups(100);
    let large = resolution_lookups(1_000);
    // Ten times the creatures. Quadratic work would be a hundred times.
    assert!(small > 0 && large <= 20 * small, "{small} -> {large}");
}
