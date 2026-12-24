use super::*;
use crate::state::{EffectId, PhaseKind, TurnId};

fn until_departed(engine: &MagicEngine, player: PlayerId, step: Option<StepKind>) -> Duration {
    let game = engine.state.active_game_id();
    let flow = engine.active_flow_id();
    let created_during = engine.active_flow().turn.turn;
    match step {
        Some(step) => Duration::UntilNextStep {
            game,
            flow,
            player,
            step,
            created_during,
        },
        None => Duration::UntilNextTurn {
            game,
            flow,
            player,
            created_during,
        },
    }
}

fn assert_next_untap_restriction_expires_at_the_affected_controllers_upkeep() {
    let mut engine = engine_with_players(&[PlayerId(1), PlayerId(2), PlayerId(3)]);
    let source = permanent(&mut engine, PlayerId(1), PlayerId(1), RELIC);
    let target = permanent(&mut engine, PlayerId(2), PlayerId(2), BEARS);
    let later = permanent(&mut engine, PlayerId(3), PlayerId(3), BEARS);
    tap(&mut engine, target);
    tap(&mut engine, later);
    extra_turns(&mut engine, source, &[]);
    let ids = engine.state.effects().next_ids(3).unwrap();
    let events = ids
        .iter()
        .zip([target, target, later])
        .map(|(id, object)| {
            crate::game::untap_step_restriction::effect_event(
                &engine,
                *id,
                &ObjectReference::Live(source),
                PlayerId(1),
                crate::game::query::CORE_SPELL_PROGRAM,
                object,
                crate::game::untap_step_restriction::UntapDeadline::NextTargetControllerUntap,
            )
        })
        .collect();
    fixture(&mut engine, events);
    turn::restore(&mut engine);
    let mut command = 1;
    turn::finish_turn(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    assert!(
        tapped(&engine, target),
        "both restrictions skip the same untap"
    );
    assert!(engine.state.effects().get(ids[0]).is_none());
    assert!(engine.state.effects().get(ids[1]).is_none());
    assert!(
        engine.state.effects().get(ids[2]).is_some(),
        "another controller's deadline remains pending"
    );
    turn::finish_turn(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(PlayerId(3)));
    assert!(tapped(&engine, later));
    assert!(engine.state.effects().get(ids[2]).is_none());
    turn::finish_turn(&mut engine, &mut command);
    turn::finish_turn(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    assert!(!tapped(&engine, target), "the second untap is ordinary");
    turn::finish_turn(&mut engine, &mut command);
    assert!(!tapped(&engine, later));
}

fn timed_control(engine: &mut MagicEngine, target: ObjectId, duration: Duration) -> EffectId {
    control(engine, target, target, PlayerId(1), PlayerId(1));
    let (id, before) = engine.state.active_effects().last().unwrap();
    let mut after = before.clone();
    after.duration = duration;
    let event = MagicEventKind::EffectChanged {
        effect: id,
        before: Box::new(before.clone()),
        after: Box::new(after),
    };
    fixture(engine, vec![event]);
    id
}

fn tap(engine: &mut MagicEngine, object: ObjectId) {
    let ObjectRole::Permanent(before) = &engine.state.objects().get(object).unwrap().role else {
        panic!("permanent");
    };
    let mut after = before.clone();
    after.set_tapped(true, engine.state.next_timestamp);
    let event = MagicEventKind::PermanentChanged {
        object,
        before: before.clone(),
        after,
        tapped_by: None,
    };
    fixture(engine, vec![event]);
}

fn tapped(engine: &MagicEngine, object: ObjectId) -> bool {
    matches!(&engine.state.objects().get(object).unwrap().role, ObjectRole::Permanent(p) if p.tapped)
}

fn extra_turns(engine: &mut MagicEngine, source: ObjectId, players: &[PlayerId]) {
    let mut after = engine.active_flow().turn.clone();
    after.phase = PhaseKind::Ending;
    after.step = Some(StepKind::End);
    for player in players.iter().rev() {
        crate::game::turn::push_extra_turn(
            &mut after,
            ObjectReference::Live(source),
            *player,
            engine.state.next_timestamp,
        );
    }
    let event = MagicEventKind::TurnChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: engine.active_flow().turn.clone(),
        after,
    };
    fixture(engine, vec![event]);
}

#[test]
fn departed_duration_expires_at_would_begin_before_survivor_untap() {
    assert_next_untap_restriction_expires_at_the_affected_controllers_upkeep();
    for step in [
        None,
        Some(StepKind::Untap),
        Some(StepKind::Upkeep),
        Some(StepKind::End),
    ] {
        let mut engine = engine_with_players(&[PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]);
        let target = permanent(&mut engine, PlayerId(3), PlayerId(3), BEARS);
        let duration = until_departed(&engine, PlayerId(2), step);
        let control = timed_control(&mut engine, target, duration.clone());
        tap(&mut engine, target);
        let ObjectRole::Permanent(permanent) = &engine.state.objects().get(target).unwrap().role
        else {
            panic!("creature");
        };
        let damage = MagicEventKind::DamageChanged {
            object: target,
            before: permanent.damage.clone(),
            after: DamageState {
                marked: 1_i64.into(),
                deathtouch_sources: Vec::new(),
                last_marked_at: Some(engine.state.next_event),
            },
        };
        fixture(&mut engine, vec![damage]);
        let id = engine.state.effects().next_ids(1).unwrap()[0];
        let mut event = crate::game::untap_step_restriction::effect_event(
            &engine,
            id,
            &ObjectReference::Live(target),
            PlayerId(1),
            crate::game::query::CORE_SPELL_PROGRAM,
            target,
            crate::game::untap_step_restriction::UntapDeadline::ProgramDuration(
                vizier_rules::DurationKind::Permanent,
            ),
        );
        let MagicEventKind::EffectCreated(effect) = &mut event else {
            unreachable!()
        };
        effect.duration = duration;
        fixture(&mut engine, vec![event]);
        extra_turns(&mut engine, target, &[]);
        restored_concession(&mut engine, PlayerId(2), 1);
        assert_eq!(engine.controller(target), Some(PlayerId(1)));
        assert!(engine.state.effects().get(control).is_some());
        assert!(engine.state.effects().get(id).is_some());
        assert!(tapped(&engine, target));
        let mut command = 2;
        turn::finish_turn(&mut engine, &mut command);
        assert_eq!(engine.active_player(), Some(PlayerId(3)));
        assert_eq!(engine.active_flow().turn.turn, TurnId(2));
        assert!(engine.state.effects().get(control).is_none());
        assert!(engine.state.effects().get(id).is_none());
        assert_eq!(engine.controller(target), Some(PlayerId(3)));
        assert!(
            !tapped(&engine, target),
            "expired restriction must not suppress untap"
        );
        let batch = engine.batches().last().unwrap();
        let expired = batch.events.iter().position(|event| {
            matches!(event.kind, MagicEventKind::EffectRemoved { effect, .. } if effect == control)
        }).unwrap();
        let started = batch.events.iter().position(|event| {
            matches!(&event.kind, MagicEventKind::TurnChanged { after, .. } if after.turn == TurnId(2))
        }).unwrap();
        assert!(expired < started);
    }
}

#[test]
fn departed_extra_turns_are_consumed_without_starting_or_expiring_later_positions_early() {
    let mut engine = engine_with_players(&[PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]);
    let bear = permanent(&mut engine, PlayerId(3), PlayerId(3), BEARS);
    let relic = permanent(&mut engine, PlayerId(3), PlayerId(3), RELIC);
    let first_duration = until_departed(&engine, PlayerId(2), None);
    let first = timed_control(&mut engine, bear, first_duration);
    let later_duration = until_departed(&engine, PlayerId(4), Some(StepKind::End));
    let later = timed_control(&mut engine, relic, later_duration);
    extra_turns(
        &mut engine,
        bear,
        &[PlayerId(3), PlayerId(2), PlayerId(4), PlayerId(3)],
    );
    restored_concession(&mut engine, PlayerId(2), 1);
    restored_concession(&mut engine, PlayerId(4), 2);
    let mut command = 3;
    turn::finish_turn(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(PlayerId(3)));
    assert_eq!(engine.active_flow().turn.turn, TurnId(2));
    assert_eq!(engine.active_flow().turn.normal_turn_player, PlayerId(1));
    assert!(engine.state.effects().get(first).is_some());
    assert!(engine.state.effects().get(later).is_some());
    turn::finish_turn(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(PlayerId(3)));
    assert_eq!(engine.active_flow().turn.turn, TurnId(3));
    assert_eq!(engine.active_flow().turn.normal_turn_player, PlayerId(1));
    assert_eq!(engine.active_flow().turn.upcoming_turns_len(), 0);
    assert!(engine.state.effects().get(first).is_none());
    assert!(engine.state.effects().get(later).is_none());
    assert_eq!(engine.controller(bear), Some(PlayerId(3)));
    assert_eq!(engine.controller(relic), Some(PlayerId(3)));
    turn::finish_turn(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(PlayerId(3)));
    assert_eq!(engine.active_flow().turn.normal_turn_player, PlayerId(3));
    assert_eq!(engine.active_flow().turn.turn, TurnId(4));
    turn::finish_turn(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(PlayerId(1)));
    assert_eq!(engine.active_flow().turn.turn, TurnId(5));
}

#[test]
fn skipped_turn_replacement_uses_control_after_departed_duration_expires() {
    for skip in [false, true] {
        let mut engine = engine_with_hand(&[PlayerId(1), PlayerId(2), PlayerId(3)], &[TURN_VESSEL]);
        let vessel = permanent(&mut engine, PlayerId(3), PlayerId(3), TURN_VESSEL);
        tap(&mut engine, vessel);
        let duration = until_departed(&engine, PlayerId(2), None);
        let effect = timed_control(&mut engine, vessel, duration);
        extra_turns(&mut engine, vessel, &[]);
        restored_concession(&mut engine, PlayerId(2), 1);
        let mut command = 2;
        pass(&mut engine, PlayerId(1), &mut command);
        let result = engine.submit(
            meta(&engine, PlayerId(3), command),
            MagicCommand::PassPriority,
        );
        let MagicOutcome::SuspendedReplacement(decision) = result else {
            panic!("{result:?}")
        };
        assert_eq!(
            decision.player,
            PlayerId(3),
            "expired control must not offer A's turn instead"
        );
        assert_eq!(decision.options.len(), 1);
        assert_eq!(decision.options[0].source, Some(vessel));
        turn::restore(&mut engine);
        let choice = decision
            .choose(if skip { decision.options[0].id } else { 0 })
            .unwrap();
        let metadata = meta(&engine, decision.player, command);
        let result = engine.submit(metadata, choice.clone());
        committed(&result);
        assert_eq!(engine.submit(metadata, choice), result);
        turn::restore(&mut engine);
        assert_eq!(
            engine.active_player(),
            Some(if skip { PlayerId(1) } else { PlayerId(3) })
        );
        assert_eq!(engine.controller(vessel), Some(PlayerId(3)));
        assert_eq!(tapped(&engine, vessel), !skip);
        assert!(engine.state.effects().get(effect).is_none());
        if skip {
            let events = &engine.batches().last().unwrap().events;
            let expiry = events
                .iter()
                .position(|event| {
                    matches!(event.kind,
                MagicEventKind::EffectRemoved { effect: id, .. } if id == effect)
                })
                .unwrap();
            let untap = events
                .iter()
                .position(|event| {
                    matches!(event.kind,
                MagicEventKind::PermanentChanged { object, .. } if object == vessel)
                })
                .unwrap();
            assert!(
                expiry < untap,
                "the skipped departed turn precedes the selected replacement"
            );
        }
    }
}
