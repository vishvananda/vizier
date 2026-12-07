//! Wire round trips, independent roots, authority and replay for each draw.
use crate::player_view_retained_cost_tests::roots::truth;
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};

fn meta(engine: &MagicEngine, player: PlayerId, serial: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: engine
            .pending_command_id()
            .unwrap_or(ClientCommandId(serial)),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    }
}

fn pending() -> MagicEngine {
    let source = include_str!("../../../compliance/cases/foundation/dredge/chained-draws.mtg");
    let parsed = crate::parse_input(source, "dredge-root").unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains", "Island", "Swamp", "Mountain", "Forest",
    ])
    .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(1);
    let executed =
        crate::execute_fixture(crate::build_fixture(&input, pack).unwrap(), &input).unwrap();
    let mut engine = executed.fixture.engine;
    for player in [PlayerId(1), PlayerId(2)] {
        let m = meta(&engine, player, 700 + u64::from(player.0));
        let result = engine.submit(m, MagicCommand::PassPriority);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedReplacement(_)
            ),
            "{result:?}"
        );
    }
    assert!(engine.pending_replacement_decision().is_some());
    engine
}

pub(crate) fn dredge_choices_round_trip_and_resume_from_both_recipient_roots() {
    let mut engine = pending();
    for remaining in [2, 1] {
        let serialized = engine.serialization_record();
        let restored =
            MagicEngine::from_serialization_record(engine.card_pack().clone(), serialized.clone())
                .unwrap();
        assert_eq!(restored.serialization_record(), serialized);
        let checkpoint = vizier_magic_wire::encode_checkpoint_bytes(&engine);
        let restored =
            vizier_magic_wire::decode_checkpoint_bytes(&checkpoint, engine.card_pack().clone())
                .unwrap();
        assert_eq!(restored.serialization_record(), serialized);
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let decoded = vizier_magic_wire::decode_reference_graph(
                &vizier_magic_wire::encode_reference_graph(&graph).unwrap(),
                engine.card_pack(),
            )
            .unwrap();
            assert_eq!(decoded, graph);
            let mut root = MagicEngine::from_semantic_graph(
                MatchId([212; 16]),
                [213; 32],
                engine.card_pack().clone(),
                &decoded,
                &truth(&engine, &graph),
            )
            .unwrap_or_else(|e| panic!("viewer {viewer:?}, remaining {remaining}: {e:?}"));
            if viewer == PlayerId(1) {
                assert_eq!(
                    graph
                        .pending_draw_replacement
                        .as_ref()
                        .unwrap()
                        .remaining_draws,
                    Some(remaining)
                );
                for count in [Some(remaining + 10), None] {
                    let mut forged = graph.clone();
                    forged
                        .pending_draw_replacement
                        .as_mut()
                        .unwrap()
                        .remaining_draws = count;
                    assert!(
                        MagicEngine::from_semantic_graph(
                            MatchId([214; 16]),
                            [215; 32],
                            engine.card_pack().clone(),
                            &forged,
                            &truth(&engine, &forged)
                        )
                        .is_err()
                    );
                }
                let pending = root.pending_replacement_decision().unwrap();
                let command = pending.choose(pending.options[0].id).unwrap();
                let wrong_meta = meta(&root, PlayerId(2), 800);
                let before = root.serialization_record();
                assert!(matches!(
                    root.submit(wrong_meta, command.clone()),
                    MagicOutcome::Rejected(_)
                ));
                assert_eq!(root.serialization_record(), before);
                let m = meta(&root, PlayerId(1), 801);
                let outcome = root.submit(m, command.clone());
                assert!(
                    matches!(
                        outcome,
                        MagicOutcome::Committed(_) | MagicOutcome::SuspendedReplacement(_)
                    ),
                    "{outcome:?}"
                );
                let after = root.serialization_record();
                assert_eq!(root.submit(m, command), outcome);
                assert_eq!(root.serialization_record(), after);
            } else {
                assert!(graph.pending && graph.pending_draw_replacement.is_some());
                assert_eq!(
                    root.pending_replacement_decision().unwrap().authority,
                    PlayerId(1)
                );
            }
        }
        let decision = engine.pending_replacement_decision().unwrap();
        let m = meta(
            &engine,
            PlayerId(1),
            900 + u64::try_from(remaining).unwrap(),
        );
        let outcome = engine.submit(m, decision.choose(decision.options[0].id).unwrap());
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedReplacement(_)
            ),
            "{outcome:?}"
        );
    }
    assert!(engine.pending_replacement_decision().is_none());
    assert!(
        engine
            .semantic_reference_graph(PlayerId(1))
            .unwrap()
            .stack
            .is_empty()
    );
}
