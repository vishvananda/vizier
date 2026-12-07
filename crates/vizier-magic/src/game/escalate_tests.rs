use super::*;
use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::game::{MagicCommand, MagicOutcome, ManaPaymentChoice};
use crate::state::{ManaExpiry, ManaKind, ManaUnit, ModeId, ObjectReference, ZoneKind};
use vizier_core::{EventSeq, MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000e5cb";

fn setup(mana: i64, three: bool) -> (MagicEngine, Driver) {
    let oracle = format!(
        "Escalate {{2}}\nChoose one or more —\n• You gain 2 life.\n• You gain 3 life.{}",
        if three { "\n• You gain 4 life." } else { "" }
    );
    let source = serde_json::json!({"oracle_id":SUBJECT, "name":"Generic Escalate Test Spell", "layout":"normal", "type_line":"Instant", "mana_cost":"{1}", "oracle_text":oracle, "keywords":["Escalate"]});
    let mut engine = engine_with_card_source_and_opening(
        MatchId([0xe5; 16]),
        &source.to_string(),
        &[SUBJECT; 4],
        &[SUBJECT; 4],
        4,
    );
    let subject = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    engine
        .state
        .instances
        .get_mut(engine.state.active_game_id())
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .mana = vec![ManaUnit {
        kind: ManaKind::Colorless,
        amount: mana.into(),
        source: ObjectReference::Live(subject),
        produced_by: EventSeq(0),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Step,
    }];
    engine.initial_state = crate::game::share_state(engine.state.clone());
    (engine, Driver::new())
}

fn select(engine: &mut MagicEngine, driver: &mut Driver, modes: Vec<ModeId>) -> MagicOutcome {
    let object = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    let MagicOutcome::SuspendedModes(decision) = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("modal cast");
    };
    driver.checkpoint(engine);
    driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::ChooseModes {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            modes,
        },
        String::new(),
    )
}

pub(crate) fn selected_modes_lock_cost_and_checkpoint_resolution() {
    for (modes, life, remaining) in [
        (vec![ModeId(1)], 22, 2),
        (vec![ModeId(2)], 23, 2),
        (vec![ModeId(2), ModeId(1)], 25, 0),
    ] {
        let (mut engine, mut driver) = setup(3, false);
        let MagicOutcome::SuspendedPayment(payment) = select(&mut engine, &mut driver, modes)
        else {
            panic!("payment");
        };
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        assert_eq!(
            engine
                .player(PlayerId(1))
                .unwrap()
                .mana
                .iter()
                .map(|unit| unit.amount.get())
                .sum::<i64>(),
            remaining
        );
        driver.checkpoint(&engine);
        driver.pass_window(&mut engine);
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), life);
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
                .len(),
            1
        );
    }
}

pub(crate) fn insufficient_payment_keeps_spell_and_fence() {
    let (mut engine, mut driver) = setup(2, false);
    let MagicOutcome::SuspendedPayment(payment) =
        select(&mut engine, &mut driver, vec![ModeId(1), ModeId(2)])
    else {
        panic!("payment");
    };
    driver.checkpoint(&engine);
    let before = engine.state().canonical_hash();
    let fence = engine.in_flight.as_ref().unwrap().resume_hash;
    let result = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
        String::new(),
    );
    assert!(matches!(result, MagicOutcome::Rejected(_)), "{result:?}");
    assert_eq!(engine.state().canonical_hash(), before);
    assert_eq!(engine.in_flight.as_ref().unwrap().resume_hash, fence);
    assert_eq!(engine.pending_payment().unwrap(), payment);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 20);
}

pub(crate) fn three_modes_pay_twice_and_any_subset_is_legal() {
    for (modes, life, remaining) in [
        (vec![ModeId(1), ModeId(3)], 26, 2),
        (vec![ModeId(3), ModeId(2), ModeId(1)], 29, 0),
    ] {
        let (mut engine, mut driver) = setup(5, true);
        let MagicOutcome::SuspendedPayment(payment) = select(&mut engine, &mut driver, modes)
        else {
            panic!("payment");
        };
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        assert_eq!(
            engine
                .player(PlayerId(1))
                .unwrap()
                .mana
                .iter()
                .map(|unit| unit.amount.get())
                .sum::<i64>(),
            remaining
        );
        driver.pass_window(&mut engine);
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), life);
    }
}
