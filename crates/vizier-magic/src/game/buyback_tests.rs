use super::*;
use crate::game::MagicCommand;
use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::state::ZoneKind;
use vizier_core::MatchId;

const SUBJECT: &str = "00000000-0000-4000-8000-000000000bb2";

fn setup(oracle: &str) -> (MagicEngine, Driver) {
    let source = serde_json::json!({"oracle_id":SUBJECT, "name":"Generic Buyback Test Spell", "layout":"normal", "type_line":"Instant", "mana_cost":"{U}", "oracle_text":oracle, "keywords":["Buyback"]});
    let mut engine = engine_with_card_source_and_opening(
        MatchId([0xbb; 16]),
        &source.to_string(),
        &[SUBJECT; 4],
        &[SUBJECT; 4],
        4,
    );
    engine
        .state
        .instances
        .get_mut(engine.state.active_game_id())
        .expect("game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .unlimited_mana = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    (engine, Driver::new())
}

fn begin(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    subject: ObjectId,
) -> crate::game::PendingManaPaymentDecision {
    let outcome = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: subject },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}");
    };
    assert!(payment.buyback_available);
    payment
}

fn elect(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    payment: &crate::game::PendingManaPaymentDecision,
) -> crate::game::PendingManaPaymentDecision {
    let outcome = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::game::ManaPaymentChoice::Buyback,
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}");
    };
    assert!(!payment.buyback_available);
    payment
}

fn commit_payment(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    payment: &crate::game::PendingManaPaymentDecision,
) {
    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::game::ManaPaymentChoice::auto_pay(),
        },
    );
}

pub(crate) fn buyback_election_updates_fence_and_survives_payment_checkpoint() {
    let (mut engine, mut driver) = setup("Buyback {2}\nYou gain 2 life.");
    let subject = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    let original = begin(&mut engine, &mut driver, subject);
    let hash = engine.in_flight.as_ref().expect("pending").resume_hash;
    let elected = elect(&mut engine, &mut driver, &original);
    assert_eq!(
        elected.expected_revision.0,
        original.expected_revision.0 + 1
    );
    assert_ne!(
        engine.in_flight.as_ref().expect("pending").resume_hash,
        hash
    );
    driver.checkpoint(&engine);
    commit_payment(&mut engine, &mut driver, &elected);
    driver.checkpoint(&engine);
    driver.pass_window(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .len(),
        4
    );
    assert_eq!(engine.player(PlayerId(1)).expect("player").life.get(), 22);
}

pub(crate) fn buyback_election_does_not_leak_into_a_later_cast() {
    let (mut engine, mut driver) = setup("Buyback {2}\nYou gain 2 life.");
    let subject = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    let payment = begin(&mut engine, &mut driver, subject);
    let payment = elect(&mut engine, &mut driver, &payment);
    commit_payment(&mut engine, &mut driver, &payment);
    driver.pass_window(&mut engine);
    let returned = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    let payment = begin(&mut engine, &mut driver, returned);
    commit_payment(&mut engine, &mut driver, &payment);
    driver.pass_window(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        1
    );
    assert_eq!(engine.player(PlayerId(1)).expect("player").life.get(), 24);
}
