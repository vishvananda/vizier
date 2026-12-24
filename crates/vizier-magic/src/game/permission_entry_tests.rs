//! The entry term of a graveyard permission reaches the permanent, also when
//! the graveyard holds many cards.
use super::MagicCommand;
use super::test_support::{
    Driver, engine_with_card_source_and_opening, move_batch_to_zone, object_in,
};
use crate::state::{DamageState, ObjectRole, PermanentState, Timestamp, ZoneKind};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

const SOURCE: &str = "00000000-0000-4000-8000-000000006311";
const RELIC: &str = "00000000-0000-4000-8000-000000006312";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006311","name":"Generic Recasting Forge","layout":"normal","type_line":"Artifact","mana_cost":"{2}","oracle_text":"Once during each of your turns, you may cast an artifact spell from your graveyard. If you cast a spell this way, that artifact enters tapped.","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006312","name":"Generic Relic","layout":"normal","type_line":"Artifact","mana_cost":"{0}","oracle_text":"{T}: Add {C}.","keywords":[]}"#,
);

/// Rules 601.3 and 614.1d: one cast from a graveyard of 1,000 cards, which is
/// more than a puzzle holds, gives a tapped permanent.
#[test]
fn a_cast_from_a_thousand_card_graveyard_enters_tapped() {
    let mut deck = vec![RELIC; 1_000];
    deck.push(SOURCE);
    let mut engine =
        engine_with_card_source_and_opening(MatchId([65; 16]), CARDS, &deck, &[RELIC; 8], 0);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = PlayerId(1);
    let library = engine.location(ZoneKind::Library, Some(player));
    let source = object_in(&engine, Some(player), ZoneKind::Library, SOURCE);
    let relics: Vec<ObjectId> = engine
        .objects_in(library)
        .iter()
        .copied()
        .filter(|object| *object != source)
        .collect();
    assert_eq!(relics.len(), 1_000);
    // No command of the driver takes these numbers.
    move_batch_to_zone(
        &mut engine,
        &relics,
        ZoneKind::Graveyard,
        Some(player),
        ObjectRole::ZoneCard,
        1_000_000,
    );
    let timestamp = engine.state.next_timestamp;
    move_batch_to_zone(
        &mut engine,
        &[source],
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
    let relic = object_in(&engine, Some(player), ZoneKind::Graveyard, RELIC);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: relic },
    );
    driver.resolve(&mut engine);
    let entered = object_in(&engine, None, ZoneKind::Battlefield, RELIC);
    assert!(matches!(
        engine.state.objects().get(entered).map(|object| &object.role),
        Some(ObjectRole::Permanent(permanent)) if permanent.tapped
    ));
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(player)))
            .len(),
        999
    );
}
