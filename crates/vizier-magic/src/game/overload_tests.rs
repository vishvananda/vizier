use super::OVERLOAD_CAST;
use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::game::{MagicCommand, MagicOutcome, ManaPaymentChoice};
use crate::state::{
    CastMethod, ManaExpiry, ManaKind, ManaUnit, ObjectReference, ObjectRole, ZoneKind,
};
use crate::{MagicEngine, state::ModeId};
use vizier_core::{EventSeq, MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000009696";

fn setup(mana: i64, normal_cost: &str, overload_cost: &str) -> (MagicEngine, Driver) {
    let source = serde_json::json!({"oracle_id":SUBJECT, "name":"Generic Overload Payment Subject", "layout":"normal", "type_line":"Instant", "mana_cost":normal_cost, "oracle_text":format!("Target creature gets +2/+0 until end of turn.\nOverload {overload_cost}"), "keywords":["Overload"]});
    let mut engine = engine_with_card_source_and_opening(
        MatchId([0x96; 16]),
        &source.to_string(),
        &[SUBJECT; 4],
        &[SUBJECT; 4],
        4,
    );
    let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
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
        source: ObjectReference::Live(object),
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

fn select(engine: &mut MagicEngine, driver: &mut Driver) -> MagicOutcome {
    let object = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    let MagicOutcome::SuspendedModes(decision) = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("overload casting form decision");
    };
    driver.checkpoint(engine);
    driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::ChooseModes {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            modes: vec![ModeId(2)],
        },
        String::new(),
    )
}

pub(crate) fn overload_locks_cost_targetlessness_and_provenance_across_checkpoint() {
    let (mut engine, mut driver) = setup(3, "{1}", "{3}");
    let MagicOutcome::SuspendedPayment(payment) = select(&mut engine, &mut driver) else {
        panic!("overload payment");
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
    let object = object_in(&engine, None, ZoneKind::Stack, SUBJECT);
    let ObjectRole::Spell(spell) = &engine.state.objects().get(object).unwrap().role else {
        panic!("spell");
    };
    assert_eq!(spell.cast_via, CastMethod::Alternative(OVERLOAD_CAST));
    assert_eq!(spell.choices.modes, [ModeId(2)]);
    assert!(spell.choices.target_groups.is_empty());
    assert_eq!(
        engine
            .player(PlayerId(1))
            .unwrap()
            .mana
            .iter()
            .map(|unit| unit.amount.get())
            .sum::<i64>(),
        0
    );
    driver.checkpoint(&engine);
    driver.pass_window(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        1
    );
}

pub(crate) fn overload_insufficient_alternative_payment_keeps_card_in_hand() {
    let (mut engine, mut driver) = setup(1, "{1}", "{3}");
    let outcome = select(&mut engine, &mut driver);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
            String::new(),
        );
        assert!(matches!(outcome, MagicOutcome::Rejected(_)));
    } else {
        assert!(matches!(outcome, MagicOutcome::Rejected(_)));
    }
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .len(),
        4
    );
    assert_eq!(
        engine
            .player(PlayerId(1))
            .unwrap()
            .mana
            .iter()
            .map(|unit| unit.amount.get())
            .sum::<i64>(),
        1
    );
    driver.checkpoint(&engine);
}

pub(crate) fn cheaper_overload_is_offered_before_the_printed_cost_is_payable() {
    let (mut engine, mut driver) = setup(1, "{5}", "{1}");
    assert!(matches!(
        select(&mut engine, &mut driver),
        MagicOutcome::SuspendedPayment(_)
    ));
    driver.checkpoint(&engine);
}

pub(crate) fn variable_overload_uses_its_cost_for_range_validation_and_payment() {
    let (mut engine, mut driver) = setup(5, "{1}", "{X}");
    let MagicOutcome::SuspendedVariables(variable) = select(&mut engine, &mut driver) else {
        panic!("overload X");
    };
    assert_eq!(variable.variables[0].maximum.get(), 5);
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChooseVariables {
            decision_id: variable.id,
            decision_revision: variable.expected_revision,
            variables: vec![crate::VariableSelection {
                variable: crate::state::VariableId(0),
                value: 3.into(),
            }],
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("overload X payment {outcome:?}");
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
        2
    );
    driver.checkpoint(&engine);
    driver.pass_window(&mut engine);
}

pub(crate) fn overload_offers_bind_affordability_and_targets_to_one_form() {
    for (mana, normal, overload, offered) in [
        (1, "{5}", "{1}", true),
        (1, "{1}", "{3}", false),
        (3, "{1}", "{3}", true),
        (2, "{5}", "{3}", false),
        (5, "{1}", "{X}", true),
    ] {
        let (engine, _) = setup(mana, normal, overload);
        let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
        assert_eq!(
            engine.can_offer_cast(PlayerId(1), object),
            offered,
            "mana={mana}, printed={normal}, overload={overload}"
        );
    }
}
