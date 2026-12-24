use super::*;
use crate::game::rule_query_effect::{QueryEffectRequest, Subject, create};
use crate::game::test_support::{BEARS, CARDS, setup_battlefield};
use crate::state::{Duration, EffectKind, MagicEventKind, ObjectReference, TurnId};
use vizier_core::{MatchId, PlayerId};
use vizier_rules::{CapturedRuleKind, DurationKind};

pub(in crate::game) fn detain_restricts_only_its_object_and_expires_at_detainers_next_turn() {
    let (mut engine, _, mut driver, objects, others) = setup_battlefield(
        MatchId(*b"detain-lifetime1"),
        CARDS,
        &[BEARS, BEARS],
        &[BEARS],
    );
    let player = PlayerId(1);
    let detainer = PlayerId(2);
    driver.enter_attack_declaration(&mut engine);
    let victim = objects[0];
    let id = engine.state.effects().next_ids(1).unwrap()[0];
    let event = create(
        &engine,
        QueryEffectRequest {
            id,
            source: &ObjectReference::Live(others[0]),
            controller: detainer,
            program: crate::game::query::CORE_SPELL_PROGRAM,
            subject: Subject::Object(ObjectReference::Live(victim)),
            duration: DurationKind::Permanent,
            rule: CapturedRuleKind::Detain,
        },
    )
    .unwrap()
    .unwrap();
    let MagicEventKind::EffectCreated(effect) = event else {
        panic!("effect");
    };
    assert!(
        matches!(effect.duration, Duration::UntilNextTurn { player, .. } if player == detainer)
    );
    assert!(matches!(effect.kind, EffectKind::Query(_)));
    engine.state.effects_mut().insert_with(|_| *effect).unwrap();
    assert!(is_detained(&engine, victim));
    assert!(!is_detained(&engine, objects[1]));
    assert!(!engine.can_attack(victim, player));
    assert!(!engine.can_block(victim, player));
    assert!(engine.activated_abilities_prohibited(victim, detainer));
    assert!(engine.can_attack(objects[1], player));
    let turn = engine.active_flow().turn.turn;
    let flow = engine.active_flow_id();
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .flows
        .get_mut(flow)
        .unwrap()
        .turn
        .turn = TurnId(turn.0 + 1);
    assert!(
        is_detained(&engine, victim),
        "another turn of the victim's controller does not expire detain"
    );
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .flows
        .get_mut(flow)
        .unwrap()
        .turn
        .player = crate::state::TurnPlayer::Active(detainer);
    assert!(!is_detained(&engine, victim));
    assert!(!engine.activated_abilities_prohibited(victim, detainer));
    assert!(engine.can_block(victim, player));
}

pub(in crate::game) fn detain_survives_source_departure_and_control_change_but_not_zone_successors()
{
    use crate::state::{ObjectRole, RegionPlacement, RulesSource, ZoneChangeRequest, ZoneKind};
    let (mut engine, _, mut driver, objects, others) =
        setup_battlefield(MatchId(*b"detain-identity1"), CARDS, &[BEARS], &[BEARS]);
    let player = PlayerId(1);
    let detainer = PlayerId(2);
    driver.enter_main(&mut engine);
    let victim = objects[0];
    let source = others[0];
    let id = engine.state.effects().next_ids(1).unwrap()[0];
    let event = create(
        &engine,
        QueryEffectRequest {
            id,
            source: &ObjectReference::Live(source),
            controller: detainer,
            program: crate::game::query::CORE_SPELL_PROGRAM,
            subject: Subject::Object(ObjectReference::Live(victim)),
            duration: DurationKind::Permanent,
            rule: CapturedRuleKind::Detain,
        },
    )
    .unwrap()
    .unwrap();
    let MagicEventKind::EffectCreated(effect) = event else {
        panic!("effect");
    };
    engine.state.effects_mut().insert_with(|_| *effect).unwrap();
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(victim).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.base_controller = detainer;
    assert!(is_detained(&engine, victim));
    assert!(engine.activated_abilities_prohibited(victim, detainer));
    let game = engine.state.root_game;
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            source,
            game,
            engine.location(ZoneKind::Graveyard, Some(detainer)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let outcome = engine.commit(
        driver.meta(&engine, player),
        RulesSource::Rule(DETAIN),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, crate::game::MagicOutcome::Committed(_)));
    driver.next_command += 1;
    assert!(is_detained(&engine, victim), "source need not remain");
    let role = engine.state.objects().get(victim).unwrap().role.clone();
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            victim,
            game,
            engine.location(ZoneKind::Hand, Some(player)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let successor = batch.transitions[0].successors[0].object.id;
    let outcome = engine.commit(
        driver.meta(&engine, player),
        RulesSource::Rule(DETAIN),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, crate::game::MagicOutcome::Committed(_)));
    driver.next_command += 1;
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            successor,
            game,
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            role,
        )])
        .unwrap();
    let returned = batch.transitions[0].successors[0].object.id;
    let outcome = engine.commit(
        driver.meta(&engine, player),
        RulesSource::Rule(DETAIN),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, crate::game::MagicOutcome::Committed(_)));
    assert_ne!(returned, victim);
    assert!(!is_detained(&engine, returned));
    assert!(!engine.activated_abilities_prohibited(returned, detainer));
    assert!(engine.can_block(returned, detainer));
}
