//! Native action registrations must reconstruct without re-arming their effect.
use super::{projected_view, truth};
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::Driver;
use crate::{MagicEngine, MagicOutcome, SemanticTriggerCapture, ViewerProjection};
use vizier_content_magic::{BasicLandType, CounterKind};
use vizier_core::{MatchId, PlayerId};

#[test]
fn recurring_cleanup_rebuilds_both_recipients_and_resumes_once() {
    for (counter, land) in [
        (CounterKind::Mire, BasicLandType::Swamp),
        (CounterKind::Charge, BasicLandType::Forest),
    ] {
        let (engine, driver, target) =
            crate::game::marked_land_tests::pending_cleanup(counter, land, false);
        for viewer in [PlayerId(1), PlayerId(2)] {
            let mut projection = ViewerProjection::for_player_view(viewer, 7);
            let view = super::try_projected_view_with_projection(&engine, viewer, &mut projection)
                .expect("cleanup recipient view");
            let graph = view.recipient().graph();
            let captures = &graph.stack[0]
                .references
                .triggered
                .as_ref()
                .expect("trigger")
                .captures;
            assert!(matches!(captures.as_slice(),
                [SemanticTriggerCapture::Integer(tag), SemanticTriggerCapture::Object(_)]
                    if tag.get() == counter.runtime_tag()));
            let (mut root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
                MatchId([221; 16]),
                [222; 32],
                engine.card_pack().clone(),
                graph,
                &truth(&engine, graph),
            )
            .expect("independent cleanup root");
            let (context, _) = Context::semantic_seed(&root, &bindings, viewer).expect("context");
            assert_eq!(
                super::super::export(&root, &context).expect("reexport"),
                *graph
            );
            assert_eq!(
                root.state.active_effects().count(),
                engine.state.active_effects().count()
            );
            let handle = graph
                .battlefield
                .iter()
                .find(|row| projection.resolve(row.handle.0) == Some(target))
                .expect("tracked land")
                .handle;
            let mut native = engine.clone();
            let mut native_driver = Driver::new();
            let mut root_driver = Driver::new();
            native_driver.next_command = driver.next_command;
            root_driver.next_command = driver.next_command;
            for (state, commands, land) in [
                (&mut native, &mut native_driver, target),
                (&mut root, &mut root_driver, bindings[&handle]),
            ] {
                assert!(matches!(
                    commands.pass_holder(state),
                    MagicOutcome::Committed(_)
                ));
                let MagicOutcome::SuspendedObjectChoice(choice) = commands.pass_holder(state)
                else {
                    panic!("cleanup choice");
                };
                assert_eq!(choice.candidates, vec![land]);
                commands.commit(
                    state,
                    PlayerId(1),
                    choice.choose(land).expect("land answer"),
                );
                assert!(
                    !state
                        .state
                        .objects()
                        .get(land)
                        .expect("land")
                        .counters
                        .contains_key(&crate::game::source_counter::kind_id(counter))
                );
            }
            assert_eq!(
                root.semantic_reference_graph(viewer).expect("root result"),
                native
                    .semantic_reference_graph(viewer)
                    .expect("native result"),
            );
        }
    }
}

#[test]
fn recurring_cleanup_hides_library_twins_and_rejects_forged_captures() {
    let (engine, _, _) = crate::game::marked_land_tests::pending_cleanup(
        CounterKind::Mire,
        BasicLandType::Swamp,
        false,
    );
    let graph = projected_view(&engine, PlayerId(1))
        .recipient()
        .graph()
        .clone();
    let mut hypothesis = truth(&engine, &graph);
    let mountain = engine
        .card_pack()
        .id_for_name("Mountain")
        .expect("Mountain");
    hypothesis
        .libraries
        .get_mut(&PlayerId(2))
        .expect("hidden library")
        .fill(mountain);
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([223; 16]),
        [224; 32],
        engine.card_pack().clone(),
        &graph,
        &hypothesis,
    )
    .expect("hidden twin root");
    let (context, _) = Context::semantic_seed(&root, &bindings, graph.viewer).expect("context");
    assert_eq!(
        super::super::export(&root, &context).expect("twin graph"),
        graph
    );
    for mutation in 0..5 {
        let mut forged = graph.clone();
        let captures = &mut forged.stack[0]
            .references
            .triggered
            .as_mut()
            .expect("trigger")
            .captures;
        match mutation {
            0 => captures[0] = SemanticTriggerCapture::Integer(31.into()),
            1 => captures[0] = SemanticTriggerCapture::Player(PlayerId(1)),
            2 => {
                captures.pop();
            }
            3 => captures.push(captures[1].clone()),
            4 => captures.push(SemanticTriggerCapture::Integer(0.into())),
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph_with_bindings(
                MatchId([225; 16]),
                [226; 32],
                engine.card_pack().clone(),
                &forged,
                &truth(&engine, &graph),
            )
            .is_err(),
            "forgery {mutation}"
        );
    }
}
