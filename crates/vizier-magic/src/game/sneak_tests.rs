use crate::game::test_support::{Driver, engine_with_card_source_and_opening};
use crate::game::{MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice};
use crate::state::{AttackOrigin, CastMethod, ModeId, ObjectRole, StepKind, ZoneKind};
use vizier_core::{MatchId, ObjectId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ID: &str = "00000000-0000-4000-8000-00000000a190";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a190","name":"Generic Sneak Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature — Ninja","oracle_text":"Sneak {0}\nHaste","power":"2","toughness":"3","keywords":["Sneak","Haste"]}"#;

fn board() -> (MagicEngine, Driver, ObjectId, ObjectId) {
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"sneak-runtime-01"),
        SOURCE,
        &[ID; 12],
        &[ID; 12],
        3,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let hand = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(A)))
        .to_vec();
    driver.commit(&mut engine, A, MagicCommand::CastSpell { object: hand[0] });
    driver.resolve(&mut engine);
    let attacker = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    assert!(
        matches!(&engine.state.active_object(attacker).unwrap().role, ObjectRole::Permanent(value) if !value.tapped)
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        A,
        MagicCommand::DeclareAttackers {
            attackers: vec![attacker],
            defender: B,
            bands: Vec::new(),
            attacker_defenders: Vec::new(),
        },
    );
    driver.pass_window(&mut engine);
    driver.commit(
        &mut engine,
        B,
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    (engine, driver, attacker, hand[1])
}

fn sneak_cost_and_entry_survive_checkpoint() {
    let (mut engine, mut driver, attacker, subject) = board();
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        A,
        MagicCommand::CastSpell { object: subject },
        "sneak election".to_owned(),
    ) else {
        panic!("sneak election");
    };
    driver.checkpoint(&engine);
    let MagicOutcome::SuspendedPayment(payment) = driver.submit(
        &mut engine,
        A,
        modes.choose_modes(vec![ModeId(2)]).unwrap(),
        "sneak cost".to_owned(),
    ) else {
        panic!("sneak return cost");
    };
    assert_eq!(payment.sacrifices, vec![attacker]);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![attacker],
            },
        },
    );
    let stack = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::Spell(spell) = &engine.state.active_object(stack).unwrap().role else {
        panic!("spell");
    };
    assert_eq!(spell.cast_via, CastMethod::Alternative(super::SNEAK_CAST));
    assert!(spell.choices.sneak.is_some());
    assert!(spell.choices.sneak_defender().is_some());
    assert!(engine.state.active_object(attacker).is_none());
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    let permanent = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    assert!(
        matches!(&engine.state.active_object(permanent).unwrap().role, ObjectRole::Permanent(value) if value.tapped)
    );
    let attack = engine
        .active_flow()
        .combat
        .as_ref()
        .unwrap()
        .attackers
        .iter()
        .find(|attack| attack.attacker == permanent)
        .unwrap();
    assert_eq!(attack.origin, AttackOrigin::PutAttacking);
    assert_eq!(attack.defending_player, B);
    driver.checkpoint(&engine);
}

fn sneak_rejects_other_steps_and_other_controllers() {
    let (mut engine, mut driver, attacker, subject) = board();
    assert!(
        !engine.subject_requires_cost_choice(crate::game::in_flight::InFlightSubject::CombatDamage)
    );
    assert!(
        engine
            .additional_costs_for_subject(
                crate::game::in_flight::InFlightSubject::CombatDamage,
                &crate::state::StackChoices::default(),
            )
            .is_none()
    );
    let cast = crate::game::in_flight::InFlightSubject::Cast(subject);
    assert!(engine.unblocked_attacker_cost_matches(A, cast, attacker));
    assert!(!engine.unblocked_attacker_cost_matches(B, cast, attacker));
    for step in [StepKind::CombatDamage, StepKind::EndOfCombat] {
        driver.pass_window(&mut engine);
        assert_eq!(engine.active_flow().turn.step, Some(step));
        assert!(!super::can_elect(&engine, subject, A));
        assert!(!engine.unblocked_attacker_cost_matches(A, cast, attacker));
    }
}

pub(in crate::game) fn assert_sneak_regressions() {
    sneak_cost_and_entry_survive_checkpoint();
    sneak_rejects_other_steps_and_other_controllers();
    crate::state::assert_sneak_choices_contract();
}

fn pay_sneak(engine: &mut MagicEngine, driver: &mut Driver, subject: ObjectId, attacker: ObjectId) {
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        engine,
        A,
        MagicCommand::CastSpell { object: subject },
        "sneak election".to_owned(),
    ) else {
        panic!("sneak election");
    };
    let MagicOutcome::SuspendedPayment(payment) = driver.submit(
        engine,
        A,
        modes.choose_modes(vec![ModeId(2)]).unwrap(),
        "sneak cost".to_owned(),
    ) else {
        panic!("sneak payment");
    };
    assert!(payment.sacrifices.contains(&attacker));
    driver.commit(
        engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![attacker],
            },
        },
    );
    driver.checkpoint(engine);
}

#[test]
fn repeated_sneak_returns_exact_incarnations_and_rejects_two_alternatives() {
    let (mut engine, mut driver, attacker, subject) = board();
    let initial_hand = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(A)))
        .to_vec();
    pay_sneak(&mut engine, &mut driver, subject, attacker);
    driver.resolve(&mut engine);
    let first_entry = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let returned = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(A)))
        .iter()
        .copied()
        .find(|object| !initial_hand.contains(object))
        .unwrap();
    assert_ne!(returned, attacker);
    pay_sneak(&mut engine, &mut driver, returned, first_entry);
    let stack = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::Spell(spell) = &engine.state.active_object(stack).unwrap().role else {
        panic!("sneak spell");
    };
    let mut forged = spell.choices.clone();
    forged.warped = crate::state::WarpCost::Paid;
    assert!(crate::state::validate_stack_choices(&forged).is_err());
    assert!(engine.state.active_object(attacker).is_none());
    assert!(engine.state.active_object(first_entry).is_none());
    driver.resolve(&mut engine);
    let second_entry = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    assert_ne!(second_entry, first_entry);
    let combat = engine.active_flow().combat.as_ref().unwrap();
    assert_eq!(combat.attackers.len(), 1);
    assert_eq!(combat.attackers[0].attacker, second_entry);
    assert_eq!(combat.attackers[0].defending_player, B);
    driver.checkpoint(&engine);
}
