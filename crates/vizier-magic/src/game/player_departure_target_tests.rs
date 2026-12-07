use super::*;

#[test]
fn departure_rebuilds_trigger_targets_or_removes_unplaceable_abilities() {
    trigger_targets(false);
}

#[test]
fn child_departure_rebuilds_trigger_targets_or_removes_unplaceable_abilities() {
    trigger_targets(true);
}

fn trigger_targets(child: bool) {
    for (own_choice, with_survivor) in [(false, false), (false, true), (true, true)] {
        let (mut engine, mut command) = engine_in_context(
            &[OUBLIETTE, BEARS, "fc04f621-338b-4d4c-bf57-5e5a00d990f0"],
            child,
        );
        let order = crate::game::mulligan::players(&engine.state);
        for player in engine
            .state
            .instances
            .get_mut(engine.state.active_game_id())
            .unwrap()
            .players
            .values_mut()
        {
            player.unlimited_mana = true;
        }
        let event = MagicEventKind::TurnChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before: engine.active_flow().turn.clone(),
            after: crate::game::turn::with_part(
                &engine.active_flow().turn,
                crate::state::PhaseKind::PrecombatMain,
                None,
            )
            .unwrap(),
        };
        fixture(&mut engine, vec![event]);
        let departing_target = permanent(&mut engine, order[1], order[1], BEARS);
        let survivor = with_survivor.then(|| permanent(&mut engine, order[2], order[2], BEARS));
        let card = object_in(&engine, Some(order[0]), ZoneKind::Hand, OUBLIETTE);
        submit(
            &mut engine,
            order[0],
            &mut command,
            MagicCommand::CastSpell { object: card },
        );
        for player in &order {
            pass(&mut engine, *player, &mut command);
        }
        let pending = engine.pending_target_decision().unwrap();
        let cursor = engine.in_flight.as_ref().unwrap();
        let original = engine.idempotency[&(cursor.meta.actor, cursor.meta.command_id)].clone();
        let mut stale_meta = meta(&engine, pending.player, cursor.meta.command_id.0);
        stale_meta.base_revision = cursor.meta.base_revision;
        let stale_answer = pending
            .choose_single(Target::Object(departing_target))
            .unwrap();
        let ability = engine.stack_objects()[0];
        let leaver = if own_choice { order[0] } else { order[1] };
        restored_concession(&mut engine, leaver, command);
        command += 1;
        assert_eq!(
            engine.submit(original.meta, original.command),
            original.outcome
        );
        let before = engine.state.clone();
        assert!(matches!(
            engine.submit(stale_meta, stale_answer),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.state, before);
        if !own_choice && let Some(target) = survivor {
            let pending = engine.pending_target_decision().unwrap();
            assert_eq!(pending.player, order[0]);
            assert!(
                pending
                    .choose_single(Target::Object(departing_target))
                    .is_none()
            );
            let cursor = engine.in_flight.as_ref().unwrap();
            let mut answer_meta = meta(&engine, pending.player, cursor.meta.command_id.0);
            answer_meta.base_revision = cursor.meta.base_revision;
            let answer = pending.choose_single(Target::Object(target)).unwrap();
            let outcome = engine.submit(answer_meta, answer.clone());
            committed(&outcome);
            assert_eq!(engine.submit(answer_meta, answer), outcome);
            for _ in 0..2 {
                let player = engine.priority_holder().unwrap();
                pass(&mut engine, player, &mut command);
            }
            let ObjectRole::Permanent(permanent) =
                &engine.state.objects().get(target).unwrap().role
            else {
                panic!("surviving target");
            };
            assert!(permanent.phased_out);
        }
        assert!(engine.pending_target_decision().is_none());
        assert!(engine.stack_objects().is_empty());
        assert!(engine.state.objects().get(ability).is_none());
        assert!(engine.priority_holder().is_some());
        assert_eq!(
            engine.state.active_game_id() != engine.state.root_game,
            child
        );
        turn::restore(&mut engine);
    }
}
