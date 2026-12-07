use super::MagicEngine;
use super::casting_form::CLEAVE_CAST;
use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::game::{MagicCommand, MagicOutcome, ManaPaymentChoice};
use crate::state::{
    CastMethod, DamageState, ManaExpiry, ManaKind, ManaUnit, ModeId, ObjectReference, ObjectRole,
    PermanentState, ZoneKind,
};
use vizier_core::{EventSeq, MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000007148";

const HOST: &str = "00000000-0000-4000-8000-000000007149";

fn setup(mana: i64, normal_cost: &str, cleave_cost: &str) -> (MagicEngine, Driver) {
    let source = serde_json::json!({"oracle_id":SUBJECT, "name":"Generic Cleave Payment Subject", "layout":"normal", "type_line":"Instant", "mana_cost":normal_cost, "oracle_text":format!("Cleave {cleave_cost}\nTarget creature [you control] gets +2/+2 until end of turn."), "keywords":["Cleave"]});
    let host = serde_json::json!({"oracle_id":HOST, "name":"Generic Cleave Host", "layout":"normal", "type_line":"Creature", "mana_cost":"{0}", "oracle_text":"", "power":"2", "toughness":"2"});
    let mut engine = engine_with_card_source_and_opening(
        MatchId([0x96; 16]),
        &format!("{source}\n{host}"),
        &[SUBJECT, SUBJECT, SUBJECT, HOST],
        &[HOST; 4],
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
    for player in [PlayerId(1), PlayerId(2)] {
        let object = object_in(&engine, Some(player), ZoneKind::Hand, HOST);
        let timestamp = engine.state.next_timestamp;
        crate::game::test_support::move_to_zone(
            &mut engine,
            object,
            ZoneKind::Battlefield,
            None,
            ObjectRole::Permanent(PermanentState {
                base_controller: player,
                controlled_since: timestamp,
                tapped: false,
                tap_state_epoch: timestamp,
                phased_out: false,
                damage: DamageState {
                    marked: 0.into(),
                    deathtouch_sources: Vec::new(),
                    last_marked_at: None,
                },
                battlefield_timestamp: timestamp,
                last_declared_attacker_turn: None,
            }),
            u64::from(player.0),
        );
    }
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    (engine, Driver::new())
}

pub(crate) fn cleave_locks_cost_form_and_provenance_across_checkpoints() {
    for (mode, controller, remaining, cast_via) in [
        (ModeId(1), PlayerId(1), 2, CastMethod::Normal),
        (
            ModeId(2),
            PlayerId(2),
            0,
            CastMethod::Alternative(CLEAVE_CAST),
        ),
    ] {
        let (mut engine, mut driver) = setup(3, "{1}", "{3}");
        let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
        let MagicOutcome::SuspendedModes(decision) = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object },
            String::new(),
        ) else {
            panic!("casting-form decision");
        };
        driver.checkpoint(&engine);
        let MagicOutcome::Suspended(targets) = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChooseModes {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                modes: vec![mode],
            },
            String::new(),
        ) else {
            panic!("cleave targets");
        };
        driver.checkpoint(&engine);
        let target = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|object| engine.owner(*object) == Some(controller))
            .unwrap();
        let MagicOutcome::SuspendedPayment(payment) = driver.submit(
            &mut engine,
            PlayerId(1),
            targets
                .choose_single(crate::Target::Object(target))
                .unwrap(),
            String::new(),
        ) else {
            panic!("cleave payment");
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
        assert_eq!(spell.cast_via, cast_via);
        assert_eq!(spell.choices.modes, [mode]);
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
        assert_eq!(
            engine
                .rules_query()
                .current_characteristics_shared(target)
                .unwrap()
                .power
                .unwrap()
                .get(),
            4
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
                .len(),
            1
        );
    }
}

pub(crate) fn cleave_offer_and_payment_use_the_same_alternative_cost() {
    for (mana, normal, alternative, offered) in [
        (1, "{5}", "{1}", true),
        (1, "{5}", "{3}", false),
        (1, "{1}", "{3}", true),
    ] {
        let (engine, _) = setup(mana, normal, alternative);
        let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
        assert_eq!(engine.can_offer_cast(PlayerId(1), object), offered);
    }
    let (mut engine, mut driver) = setup(1, "{1}", "{3}");
    let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    let MagicOutcome::SuspendedModes(decision) = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("casting-form decision");
    };
    let mut outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChooseModes {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            modes: vec![ModeId(2)],
        },
        String::new(),
    );
    if let MagicOutcome::Suspended(targets) = outcome {
        let target = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
        outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            targets
                .choose_single(crate::Target::Object(target))
                .unwrap(),
            String::new(),
        );
    }
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let rejected = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
            String::new(),
        );
        assert!(matches!(rejected, MagicOutcome::Rejected(_)));
    } else {
        assert!(matches!(outcome, MagicOutcome::Rejected(_)));
    }
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .len(),
        3
    );
    driver.checkpoint(&engine);
}
