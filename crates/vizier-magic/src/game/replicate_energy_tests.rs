//! Elections reserve energy; final payment removes it once and survives replay.
use crate::game::test_support::{
    Driver, assert_recipient_roots, engine_with_card_source_and_opening, object_in,
};
use crate::state::{ObjectRole, RuleTag, RulesSource, TargetRef, ZoneKind};
use crate::{MagicCommand, MagicOutcome, ManaPaymentChoice};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn energy_elections_are_atomic_bounded_and_checkpointed() {
    const ID: &str = "00000000-0000-4000-8000-000000099121";
    let source = serde_json::json!({"oracle_id":ID,"name":"Generic Energy Repeat",
        "layout":"normal","type_line":"Instant","mana_cost":"{0}",
        "oracle_text":"Replicate—Pay {E}{E}{E}.\nYou gain 3 life.","keywords":["Replicate"]})
    .to_string();
    let mut engine =
        engine_with_card_source_and_opening(MatchId([96; 16]), &source, &[ID; 12], &[ID; 12], 6);
    let player = PlayerId(1);
    let mut driver = Driver::new();
    let mut events = Vec::new();
    crate::game::source_counter::change_target(
        &engine,
        &TargetRef::Player(player),
        vizier_content_magic::CounterKind::Energy.runtime_tag(),
        7,
        &mut events,
    )
    .unwrap();
    assert!(matches!(
        engine.commit(
            driver.meta(&engine, player),
            RulesSource::Rule(RuleTag(70256)),
            events
        ),
        MagicOutcome::Committed(_)
    ));
    driver.next_command += 1;
    let object = object_in(&engine, Some(player), ZoneKind::Hand, ID);
    let MagicOutcome::SuspendedPayment(mut pending) = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("payment");
    };
    let ability = pending.replicate_available[0];
    let state_hash = engine.state().canonical_hash();
    for _ in 0..2 {
        let old = pending.clone();
        let MagicOutcome::SuspendedPayment(next) = driver.submit(
            &mut engine,
            player,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: ManaPaymentChoice::Replicate { ability },
            },
            String::new(),
        ) else {
            panic!("election");
        };
        pending = next;
        assert_eq!(engine.state().canonical_hash(), state_hash);
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        let mut stale = engine.clone();
        let outcome = stale.submit(
            driver.meta(&stale, player),
            MagicCommand::ChoosePayment {
                decision_id: old.id,
                decision_revision: old.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        assert!(matches!(outcome, MagicOutcome::Rejected(_)));
    }
    let before = engine.serialization_record();
    let outcome = driver.submit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Replicate { ability },
        },
        String::new(),
    );
    assert!(matches!(outcome, MagicOutcome::Rejected(_)));
    assert_eq!(engine.serialization_record().state, before.state);
    assert_eq!(engine.serialization_record().in_flight, before.in_flight);
    let mut forged = crate::state::StackChoices::default();
    forged.extras_mut().replicate_payments.insert(ability, 3);
    assert!(
        super::plan(
            &engine,
            player,
            super::InFlightSubject::Cast(object),
            &forged,
            &[]
        )
        .is_none()
    );
    forged.extras_mut().replicate_payments.insert(ability, 1);
    let mut prior = Vec::new();
    crate::game::source_counter::change_target(
        &engine,
        &TargetRef::Player(player),
        vizier_content_magic::CounterKind::Energy.runtime_tag(),
        -5,
        &mut prior,
    )
    .unwrap();
    assert!(
        super::plan(
            &engine,
            player,
            super::InFlightSubject::Cast(object),
            &forged,
            &prior
        )
        .is_none()
    );
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    );
    assert_eq!(
        engine.active_game().players[&player].counters[&crate::game::counter_kind::ENERGY_COUNTER]
            .get(),
        1
    );
    let ObjectRole::Spell(spell) = &engine
        .state()
        .active_object(engine.stack_objects()[0])
        .unwrap()
        .role
    else {
        panic!("spell");
    };
    assert_eq!(spell.choices.replicate_payments()[&ability], 2);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.pass_window(&mut engine);
    assert_eq!(engine.stack_objects().len(), 3);
    while !engine.stack_objects().is_empty() {
        driver.resolve(&mut engine);
    }
    assert_eq!(engine.active_game().players[&player].life.get(), 29);
    assert_eq!(
        engine.active_game().players[&player]
            .turn_usage
            .spells_cast
            .get(),
        1
    );
}
