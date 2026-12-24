//! One watcher among many other permanents observes one placement once.
use super::MINUS_ONE_MINUS_ONE_COUNTER;
use super::counter_placement_triggers::collect;
use super::test_support::{
    Driver, engine_with_card_source_and_opening, move_batch_to_zone, object_in,
};
use crate::state::{
    DamageState, MagicEventKind, ObjectReference, ObjectRole, PermanentState, RuleTag, RulesSource,
    Timestamp, ZoneKind,
};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

const WATCHER: &str = "00000000-0000-4000-8000-000000006301";
const BYSTANDER: &str = "00000000-0000-4000-8000-000000006302";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006301","name":"Generic Counter Watcher","layout":"normal","type_line":"Artifact","oracle_text":"Whenever one or more -1/-1 counters are put on a creature, you gain 1 life.","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006302","name":"Generic Bystander","layout":"normal","type_line":"Creature","power":"3","toughness":"3","oracle_text":"","keywords":[]}"#,
);

/// Rule 603.2c: the trigger does not depend on the permanents that do not
/// watch, of which there are 1,000 here. That is more than a puzzle holds.
#[test]
fn one_watcher_among_a_thousand_others_triggers_once() {
    let mut deck = vec![BYSTANDER; 1_000];
    deck.push(WATCHER);
    let mut engine =
        engine_with_card_source_and_opening(MatchId([64; 16]), CARDS, &deck, &[BYSTANDER; 8], 0);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = PlayerId(1);
    let library = engine.location(ZoneKind::Library, Some(player));
    let cards: Vec<ObjectId> = engine.objects_in(library).to_vec();
    assert_eq!(cards.len(), 1_001);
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
    let watcher = object_in(&engine, None, ZoneKind::Battlefield, WATCHER);
    let creature = object_in(&engine, None, ZoneKind::Battlefield, BYSTANDER);
    let event = crate::state::CommittedEvent {
        sequence: engine.state.next_event,
        provenance: crate::state::EventProvenance {
            source: RulesSource::Rule(RuleTag(70301)),
            cause: crate::state::CauseRef::Rule(RuleTag(70301)),
            parent: None,
            transaction: engine.state.next_transaction,
        },
        visibility: crate::state::VisibilityScope::Public,
        kind: MagicEventKind::ObjectCounterChanged {
            object: creature,
            kind: MINUS_ONE_MINUS_ONE_COUNTER,
            before: CheckedI64::new(0),
            after: CheckedI64::new(3),
            by: None,
        },
    };
    let mut observed = Vec::new();
    let mut writes = Vec::new();
    collect(
        &engine.state,
        engine.query_environment(),
        &engine.pack,
        &event,
        &mut observed,
        &mut writes,
    )
    .unwrap();
    let [trigger] = observed.as_slice() else {
        panic!("{}", observed.len());
    };
    assert_eq!(trigger.source, ObjectReference::Live(watcher));
    assert!(writes.is_empty());
}
