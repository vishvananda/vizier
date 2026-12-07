use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::game::{MagicCommand, MagicOutcome, ManaPaymentChoice};
use crate::state::{ModeId, ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000015301";
const FODDER: &str = "00000000-0000-4000-8000-000000015302";
const VARIABLE_SUBJECT: &str = "00000000-0000-4000-8000-000000015303";

fn fixture(power: i64) -> (crate::MagicEngine, Driver) {
    let source = [
        serde_json::json!({"oracle_id":SUBJECT,"name":"Generic Casualty Spell","layout":"normal","type_line":"Instant","mana_cost":"{0}","oracle_text":"Casualty 2\nYou gain 3 life.","keywords":["Casualty"]}),
        serde_json::json!({"oracle_id":FODDER,"name":"Generic Sacrifice Creature","layout":"normal","type_line":"Creature","mana_cost":"{0}","oracle_text":"","power":power.to_string(),"toughness":"4"}),
    ].map(|card| card.to_string()).join("\n");
    let mut engine = engine_with_card_source_and_opening(
        MatchId([153; 16]),
        &source,
        &[SUBJECT, FODDER, FODDER, SUBJECT],
        &[FODDER, FODDER, FODDER, FODDER],
        4,
    );
    let mut driver = Driver::new();
    let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, FODDER);
    driver.commit(&mut engine, PlayerId(1), MagicCommand::CastSpell { object });
    driver.resolve(&mut engine);
    (engine, driver)
}

fn variable_fixture() -> (crate::MagicEngine, Driver) {
    let source = [
        serde_json::json!({"oracle_id":VARIABLE_SUBJECT,"name":"Variable Casualty Spell","layout":"normal","type_line":"Sorcery","mana_cost":"{X}","oracle_text":"Casualty 3\nYou gain 3 life.","keywords":["Casualty"]}),
        serde_json::json!({"oracle_id":FODDER,"name":"Casualty Fodder","layout":"normal","type_line":"Creature","mana_cost":"{0}","oracle_text":"","power":"3","toughness":"4"}),
    ]
    .map(|card| card.to_string())
    .join("\n");
    let mut engine = engine_with_card_source_and_opening(
        MatchId([155; 16]),
        &source,
        &[VARIABLE_SUBJECT, FODDER, FODDER, VARIABLE_SUBJECT],
        &[FODDER, FODDER, FODDER, FODDER],
        4,
    );
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("instance")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .unlimited_mana = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let mut driver = Driver::new();
    let creature = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, FODDER);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: creature },
    );
    driver.resolve(&mut engine);
    (engine, driver)
}

fn variable_casualty_announcement_preserves_election_through_payment() {
    for mode in [ModeId(1), ModeId(2)] {
        assert_variable_casualty_election(mode);
    }
}

fn assert_variable_casualty_election(mode: ModeId) {
    let (mut engine, mut driver) = variable_fixture();
    let player = PlayerId(1);
    let object = object_in(&engine, Some(player), ZoneKind::Hand, VARIABLE_SUBJECT);
    let fodder = object_in(&engine, None, ZoneKind::Battlefield, FODDER);
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("casualty election")
    };
    let MagicOutcome::SuspendedVariables(variable) = driver.submit(
        &mut engine,
        player,
        modes.choose_modes(vec![mode]).unwrap(),
        String::new(),
    ) else {
        panic!("variable announcement")
    };
    driver.checkpoint(&engine);
    let MagicOutcome::SuspendedPayment(payment) = driver.submit(
        &mut engine,
        player,
        variable.choose_x(1_i64.into()).unwrap(),
        String::new(),
    ) else {
        panic!("casualty sacrifice payment")
    };
    let paid = mode == ModeId(2);
    assert_eq!(payment.sacrifices, if paid { vec![fodder] } else { vec![] });
    let cursor = engine.in_flight.as_ref().expect("cast payment");
    let crate::game::in_flight::InFlightStage::Payment(choices) = &cursor.stage else {
        panic!("payment-stage choices")
    };
    assert_eq!(choices.casualty_paid.is_paid(), paid);
    assert_eq!(choices.variables.len(), 1);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: if paid { vec![fodder] } else { vec![] },
            },
        },
    );
    driver.checkpoint(&engine);
    while !engine.stack_objects().is_empty() {
        driver.resolve(&mut engine);
    }
    assert_eq!(
        engine.active_game().players[&player].life.get(),
        if paid { 26 } else { 23 }
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .contains(&fodder),
        !paid
    );
    assert_eq!(
        engine.active_game().players[&player]
            .turn_usage
            .spells_cast
            .get(),
        2
    );
}

pub(crate) fn sacrifice_is_atomic_and_copy_is_not_cast() {
    let (mut engine, mut driver) = fixture(2);
    let player = PlayerId(1);
    let object = object_in(&engine, Some(player), ZoneKind::Hand, SUBJECT);
    let fodder = object_in(&engine, None, ZoneKind::Battlefield, FODDER);
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("casualty election")
    };
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        player,
        modes.choose_modes(vec![ModeId(2)]).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("sacrifice payment: {outcome:?}")
    };
    assert_eq!(payment.sacrifices, [fodder]);
    let hash = engine.state().canonical_hash();
    let pending = engine.in_flight.clone();
    let invalid = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: ManaPaymentChoice::AutoPay {
            sacrifices: vec![object],
        },
    };
    assert!(matches!(
        driver.submit(&mut engine, player, invalid, String::new()),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(engine.state().canonical_hash(), hash);
    assert_eq!(engine.in_flight, pending);
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![fodder],
            },
        },
    );
    assert_eq!(engine.stack_objects().len(), 2);
    let original = engine.stack_objects()[0];
    assert!(
        matches!(&engine.state.objects().get(original).unwrap().role,
        ObjectRole::Spell(spell) if spell.choices.casualty_paid.is_paid())
    );
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    driver.pass_window(&mut engine);
    assert_eq!(engine.stack_objects().len(), 2);
    while !engine.stack_objects().is_empty() {
        driver.resolve(&mut engine);
    }
    assert_recipient_roots(&engine);
    assert_eq!(engine.active_game().players[&player].life.get(), 26);
    assert_eq!(
        engine.active_game().players[&player]
            .turn_usage
            .spells_cast
            .get(),
        2
    );
}

pub(crate) fn threshold_filters_current_power_and_controller() {
    let (mut engine, mut driver) = fixture(1);
    assert!(
        super::cost_for_subject(
            &engine,
            crate::game::in_flight::InFlightSubject::TurnBoundary
        )
        .is_none()
    );
    assert!(
        super::cost_for_subject(
            &engine,
            crate::game::in_flight::InFlightSubject::CombatDamage
        )
        .is_none()
    );
    let player = PlayerId(1);
    let fodder = object_in(&engine, None, ZoneKind::Battlefield, FODDER);
    assert!(!super::matches(&engine, player, 2, fodder));
    assert!(super::matches(&engine, player, 1, fodder));
    assert!(!super::matches(&engine, PlayerId(2), 1, fodder));
    let object = object_in(&engine, Some(player), ZoneKind::Hand, SUBJECT);
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("election")
    };
    driver.commit(
        &mut engine,
        player,
        modes.choose_modes(vec![ModeId(1)]).unwrap(),
    );
    driver.resolve(&mut engine);
    assert_eq!(engine.active_game().players[&player].life.get(), 23);
    assert_eq!(
        engine.objects_in(engine.location(ZoneKind::Battlefield, None)),
        [fodder]
    );
}

fn assert_recipient_roots(engine: &crate::MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("permitted graph");
        let result = crate::MagicEngine::from_semantic_graph_with_bindings(
            MatchId([154; 16]),
            [154; 32],
            engine.card_pack().clone(),
            &graph,
            &crate::game::test_support::recipient_truth(engine, &graph),
        );
        if graph.pending && graph.pending_modes.is_none() && graph.pending_payment.is_none() {
            assert_eq!(viewer, PlayerId(2));
            assert!(
                matches!(result, Err(crate::SimulationError::IncompleteKnowledge)),
                "an observer must not reconstruct the deciding player's private continuation"
            );
            continue;
        }
        let (root, _) =
            result.unwrap_or_else(|error| panic!("casualty recipient root {viewer:?}: {error:?}"));
        assert_eq!(root.stack_objects().len(), engine.stack_objects().len());
        for player in [PlayerId(1), PlayerId(2)] {
            assert_eq!(
                root.active_game().players[&player].life,
                engine.active_game().players[&player].life
            );
        }
    }
}

#[test]
fn concurrent_casts_keep_paid_and_declined_casualty_independent() {
    crate::game::casualty_variable::tests::announced_x_payment_and_copy_exceptions();
    variable_casualty_announcement_preserves_election_through_payment();
    let (mut engine, mut driver) = fixture(2);
    let player = PlayerId(1);
    let object = object_in(&engine, Some(player), ZoneKind::Hand, SUBJECT);
    let fodder = object_in(&engine, None, ZoneKind::Battlefield, FODDER);
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("casualty election")
    };
    let MagicOutcome::SuspendedPayment(payment) = driver.submit(
        &mut engine,
        player,
        modes.choose_modes(vec![ModeId(2)]).unwrap(),
        String::new(),
    ) else {
        panic!("casualty sacrifice")
    };
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![fodder],
            },
        },
    );
    let paid = engine.stack_objects()[0];
    assert_recipient_roots(&engine);
    let object = object_in(&engine, Some(player), ZoneKind::Hand, SUBJECT);
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("second casualty election")
    };
    driver.commit(
        &mut engine,
        player,
        modes.choose_modes(vec![ModeId(1)]).unwrap(),
    );
    assert_eq!(engine.stack_objects().len(), 3);
    assert!(matches!(&engine.state.objects().get(paid).unwrap().role,
        ObjectRole::Spell(spell) if spell.choices.casualty_paid.is_paid()));
    let declined = *engine.stack_objects().last().unwrap();
    assert!(
        matches!(&engine.state.objects().get(declined).unwrap().role,
        ObjectRole::Spell(spell) if !spell.choices.casualty_paid.is_paid())
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    while !engine.stack_objects().is_empty() {
        driver.resolve(&mut engine);
    }
    assert_eq!(engine.active_game().players[&player].life.get(), 29);
    assert_eq!(
        engine.active_game().players[&player]
            .turn_usage
            .spells_cast
            .get(),
        3
    );
    assert_recipient_roots(&engine);
}
