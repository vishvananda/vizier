//! An offered sacrifice reads each candidate one time and takes the one that
//! the player names (rules 118.12, 608.2d and 701.21a). The state is too large
//! for a `PlayerView` export, so no compliance case can hold it.
use super::test_support::{
    Driver, engine_with_card_source_and_opening, move_batch_to_zone, object_in,
};
use super::{MagicCommand, MagicOutcome, PLUS_ONE_PLUS_ONE_COUNTER};
use crate::state::{
    DamageState, DecisionValue, ObjectRole, PermanentState, PriorityState, Timestamp, ZoneKind,
};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

const VAMPIRE: &str = "00000000-0000-4000-8000-00000000d201";
const BEAR: &str = "00000000-0000-4000-8000-00000000d202";
const FOREST: &str = "00000000-0000-4000-8000-00000000d203";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d201","name":"Generic Vampire","layout":"normal","mana_cost":"{3}{B}{B}","type_line":"Creature — Vampire","oracle_text":"Flying\nAt the beginning of your upkeep, you may sacrifice a nonartifact creature. If you do, put a +1/+1 counter on this creature. If you don't, tap this creature.","keywords":["Flying"],"power":"3","toughness":"3"}
{"oracle_id":"00000000-0000-4000-8000-00000000d202","name":"Generic Bear","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","keywords":[],"power":"2","toughness":"2"}
{"oracle_id":"00000000-0000-4000-8000-00000000d203","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#;

#[test]
fn an_offered_sacrifice_takes_the_named_one_of_a_thousand_creatures() {
    let mut deck = vec![BEAR; 999];
    deck.push(VAMPIRE);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"offered-sac-scal"),
        CARDS,
        &[FOREST; 8],
        &deck,
        0,
    );
    let player = PlayerId(2);
    let library = engine.location(ZoneKind::Library, Some(player));
    let cards: Vec<ObjectId> = engine.objects_in(library).to_vec();
    assert_eq!(cards.len(), 1_000);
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
    let vampire = object_in(&engine, None, ZoneKind::Battlefield, VAMPIRE);
    let bear = object_in(&engine, None, ZoneKind::Battlefield, BEAR);

    let mut driver = Driver::new();
    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(player));
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("upkeep priority")
    };
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second upkeep priority")
    };
    let outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        "resolve the upkeep trigger".to_owned(),
    );
    let offer = engine
        .pending_value_decision()
        .unwrap_or_else(|| panic!("offer: {outcome:?}"));
    let outcome = driver.submit(
        &mut engine,
        offer.player,
        MagicCommand::ChooseValue {
            decision_id: offer.id,
            decision_revision: offer.expected_revision,
            value: DecisionValue::Bool(true),
        },
        "take the offer".to_owned(),
    );
    let MagicOutcome::SuspendedObjectGroup(selection) = outcome else {
        panic!("selection: {outcome:?}")
    };
    assert_eq!(selection.candidates.len(), 1_000);
    let outcome = driver.submit(
        &mut engine,
        selection.player,
        selection
            .choose(vec![bear])
            .expect("a creature to sacrifice"),
        "sacrifice it".to_owned(),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.state.objects().get(bear).is_none());
    let vampire = engine.state.objects().get(vampire).expect("vampire");
    assert_eq!(vampire.counters[&PLUS_ONE_PLUS_ONE_COUNTER].get(), 1);
    assert!(matches!(
        &vampire.role,
        ObjectRole::Permanent(permanent) if !permanent.tapped
    ));
}
