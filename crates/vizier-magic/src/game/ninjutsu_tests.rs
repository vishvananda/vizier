use crate::game::test_support::{Driver, engine_with_card_source_and_opening, move_to_zone};
use crate::game::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice};
use crate::state::{
    AttackOrigin, DefenderRef, KnowledgeMask, ObjectReference, ObjectRole, StepKind, TargetRef,
    TypedValue, ZoneKind,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000a049";
pub(crate) const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a049","name":"Generic Ninjutsu Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature — Ninja","oracle_text":"Ninjutsu {0}\nHaste","power":"1","toughness":"3","keywords":["Ninjutsu","Haste"]}"#;

fn board() -> (MagicEngine, Driver, ObjectId, ObjectId) {
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"ninjutsu-proof01"),
        SOURCE,
        &[SUBJECT; 12],
        &[SUBJECT; 12],
        3,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let hand = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: hand[0] },
    );
    driver.resolve(&mut engine);
    let attacker = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let source = hand[1];
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.pass_window(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    (engine, driver, attacker, source)
}

fn activate(engine: &mut MagicEngine, driver: &mut Driver, source: ObjectId, attacker: ObjectId) {
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    };
    let MagicOutcome::SuspendedPayment(payment) =
        engine.submit(driver.meta(engine, PlayerId(1)), command)
    else {
        panic!("ninjutsu return cost");
    };
    assert!(payment.sacrifices.contains(&attacker));
    let view = engine.project(PlayerId(1));
    let offers = view.payment.unwrap().sacrifices;
    assert!(!offers.is_empty());
    assert!(offers.iter().all(|offer| offer.label == "Return to hand"));

    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![attacker],
            },
        },
    );
}

fn cost_reveals_hand_source_and_returns_attacker_before_resolution() {
    let (mut engine, mut driver, attacker, source) = board();
    assert!(
        !engine
            .rules_query()
            .object_knowledge(PlayerId(2), source)
            .contains(KnowledgeMask::DEFINITION)
    );
    activate(&mut engine, &mut driver, source, attacker);
    assert!(engine.state.objects().get(attacker).is_none());
    assert_eq!(
        engine.state.objects().get(source).unwrap().location,
        engine.location(ZoneKind::Hand, Some(PlayerId(1)))
    );
    assert!(
        engine
            .rules_query()
            .object_knowledge(PlayerId(2), source)
            .contains(KnowledgeMask::DEFINITION)
    );
    let ObjectRole::StackAbility(ability) = &engine
        .state
        .objects()
        .get(engine.stack_objects()[0])
        .unwrap()
        .role
    else {
        panic!("ability");
    };
    assert_eq!(
        ability.captured,
        [
            TypedValue::Player(PlayerId(2)),
            TypedValue::Player(PlayerId(2))
        ]
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    let entering = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    assert_ne!(entering, source);
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(entering).unwrap().role
    else {
        panic!("permanent");
    };
    assert!(permanent.tapped);
    let combat = engine.active_flow().combat.as_ref().unwrap();
    assert_eq!(combat.attackers.len(), 1);
    assert_eq!(combat.attackers[0].attacker, entering);
    assert_eq!(combat.attackers[0].origin, AttackOrigin::PutAttacking);
    assert_eq!(
        combat.attackers[0].current_defender,
        Some(DefenderRef::Player(PlayerId(2)))
    );
    assert!(engine.stack_objects().is_empty());
    driver.pass_window(&mut engine);
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 19);
}

fn can_activate_after_damage_and_does_not_deal_damage_again() {
    let (mut engine, mut driver, attacker, source) = board();
    driver.pass_window(&mut engine);
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 19);
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::CombatDamage));
    activate(&mut engine, &mut driver, source, attacker);
    driver.resolve(&mut engine);
    driver.pass_window(&mut engine);
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 19);
}

fn source_departure_prevents_returning_its_successor() {
    let (mut engine, mut driver, attacker, source) = board();
    activate(&mut engine, &mut driver, source, attacker);
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    driver.resolve(&mut engine);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .is_empty()
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        1
    );
}

fn defender_capture_preserves_planeswalker_incarnation() {
    let (mut engine, _driver, attacker, _source) = board();
    // The admitted engine has no Battles. An object defender is a planeswalker;
    // capturing it must preserve the incarnation even if it later departs.
    let defender = ObjectId::from_parts(999, 1);
    let address = engine.state.active_flow_address();
    engine
        .state
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap()
        .combat
        .as_mut()
        .unwrap()
        .attackers[0]
        .current_defender = Some(DefenderRef::Planeswalker(ObjectReference::Live(defender)));
    let choices = crate::state::StackChoices {
        ordered_objects: vec![ObjectReference::Live(attacker)],
        ..Default::default()
    };
    let values = super::capture_defender(engine.rules_query(), PlayerId(1), &choices).unwrap();
    assert_eq!(
        values,
        [
            TypedValue::Object(ObjectReference::Live(defender)),
            TypedValue::Player(PlayerId(2))
        ]
    );
    let entry = super::AttackingEntry {
        controller: PlayerId(1),
        defender: TargetRef::Object(defender),
        defending_player: PlayerId(2),
    };
    let events = super::enter_attacking(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        attacker,
        &entry,
    )
    .unwrap();
    assert!(
        events.is_empty(),
        "a departed defender does not make the entering creature attacking"
    );
}

/// Rule 506.3b: a permanent of a player who is not attacking is never an
/// attacking creature, also when an instruction puts it in "attacking".
fn a_player_who_is_not_attacking_gets_no_attacking_creature() {
    let (engine, _, attacker, _) = board();
    let query = engine.rules_query();
    let combat = query.active_flow().combat.as_ref().expect("combat");
    let entry = crate::state::AttackingEntry {
        controller: PlayerId(2),
        defender: TargetRef::Player(PlayerId(1)),
        defending_player: PlayerId(1),
    };
    let events = super::enter_attacking_in_combat(query, attacker, &entry, combat).expect("entry");
    assert!(events.is_empty());
}

fn return_cost_requires_own_hand_source_and_unblocked_attacker() {
    let (engine, _, attacker, source) = board();
    let subject = super::super::in_flight::InFlightSubject::ActivatedAbility(AbilityActivation {
        source,
        ability_ordinal: 0,
    });
    assert!(engine.ninjutsu_cost_matches(PlayerId(1), subject, attacker));
    assert!(!engine.ninjutsu_cost_matches(PlayerId(2), subject, attacker));
    assert!(!engine.ninjutsu_cost_matches(PlayerId(1), subject, source));
}

pub(crate) fn assert_ninjutsu_regressions() {
    return_cost_requires_own_hand_source_and_unblocked_attacker();
    a_player_who_is_not_attacking_gets_no_attacking_creature();
    cost_reveals_hand_source_and_returns_attacker_before_resolution();
    can_activate_after_damage_and_does_not_deal_damage_again();
    source_departure_prevents_returning_its_successor();
    defender_capture_preserves_planeswalker_incarnation();
}
