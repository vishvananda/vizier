use super::*;

#[test]
fn departure_rebuilds_surviving_trigger_orders() {
    trigger_orders(false);
}

#[test]
fn child_departure_rebuilds_surviving_trigger_orders() {
    trigger_orders(true);
}

fn trigger_orders(child: bool) {
    for (own_choice, prior_order) in [(false, false), (true, false), (false, true), (true, true)] {
        let (mut engine, mut command) = engine_in_context(
            &[END_CLOCK, END_CLOCK, "fc04f621-338b-4d4c-bf57-5e5a00d990f0"],
            child,
        );
        let order = crate::game::mulligan::players(&engine.state);
        for player in &order {
            for _ in 0..2 {
                permanent(&mut engine, *player, *player, END_CLOCK);
            }
        }
        let after = crate::game::turn::with_part(
            &engine.active_flow().turn,
            crate::state::PhaseKind::PostcombatMain,
            None,
        )
        .unwrap();
        let event = MagicEventKind::TurnChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before: engine.active_flow().turn.clone(),
            after,
        };
        fixture(&mut engine, vec![event]);
        for player in &order {
            pass(&mut engine, *player, &mut command);
        }
        if prior_order {
            let pending = engine.pending_trigger_order_decision().unwrap();
            let answer_meta = meta(
                &engine,
                pending.player,
                engine.in_flight.as_ref().unwrap().meta.command_id.0,
            );
            let outcome = engine.submit(
                answer_meta,
                pending.choose(pending.candidates.clone()).unwrap(),
            );
            committed(&outcome);
        }
        let pending = engine.pending_trigger_order_decision().unwrap();
        assert_eq!(pending.player, order[usize::from(prior_order)]);
        let cursor = engine.in_flight.as_ref().unwrap();
        let original = engine.idempotency[&(cursor.meta.actor, cursor.meta.command_id)].clone();
        let mut stale_meta = meta(&engine, pending.player, cursor.meta.command_id.0);
        stale_meta.base_revision = cursor.meta.base_revision;
        let stale_answer = pending.choose(pending.candidates.clone()).unwrap();
        let leaver = if own_choice {
            pending.player
        } else if prior_order {
            order[0]
        } else {
            order[2]
        };
        let survivors = order
            .iter()
            .copied()
            .filter(|player| *player != leaver)
            .collect::<Vec<_>>();
        let remaining = survivors
            .iter()
            .copied()
            .filter(|player| !prior_order || *player != order[0])
            .collect::<Vec<_>>();
        restored_concession(&mut engine, leaver, command);
        let next = engine.pending_trigger_order_decision().unwrap();
        assert_eq!(next.player, remaining[0]);
        assert_eq!(
            engine.submit(original.meta, original.command),
            original.outcome
        );
        assert_ne!(next.expected_revision, pending.expected_revision);
        let before = engine.state.clone();
        assert!(matches!(
            engine.submit(stale_meta, stale_answer),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.state, before);
        for player in &remaining {
            turn::restore(&mut engine);
            let pending = engine.pending_trigger_order_decision().unwrap();
            assert_eq!(pending.player, *player);
            let mut answer_meta = meta(
                &engine,
                *player,
                engine.in_flight.as_ref().unwrap().meta.command_id.0,
            );
            answer_meta.base_revision = engine.in_flight.as_ref().unwrap().meta.base_revision;
            let mut candidates = pending.candidates.clone();
            candidates.reverse();
            let answer = pending.choose(candidates).unwrap();
            let outcome = engine.submit(answer_meta, answer.clone());
            committed(&outcome);
            assert_eq!(engine.submit(answer_meta, answer), outcome);
        }
        assert!(engine.pending_trigger_order_decision().is_none());
        let controllers = engine
            .stack_objects()
            .iter()
            .map(|object| {
                let ObjectRole::StackAbility(ability) =
                    &engine.state.objects().get(*object).unwrap().role
                else {
                    panic!("trigger");
                };
                ability.controller
            })
            .collect::<Vec<_>>();
        assert_eq!(
            controllers,
            vec![survivors[0], survivors[0], survivors[1], survivors[1]]
        );
        assert_eq!(
            engine.state.active_game_id() != engine.state.root_game,
            child
        );
        turn::restore(&mut engine);
    }
}
