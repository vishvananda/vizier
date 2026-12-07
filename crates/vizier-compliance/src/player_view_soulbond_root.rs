//! Source-bound pairing roots before choice, after pairing, and around delayed exile.
use vizier_core::{MatchId, PlayerId};
use vizier_magic::MagicEngine;
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

pub(crate) fn assert_roots(prefixes: &[usize]) {
    let source =
        include_str!("../../../compliance/cases/foundation/05-effects/soulbond-copy-exile.mtg");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains", "Island", "Swamp", "Mountain", "Forest",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "paired copy root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    for &prefix in prefixes {
        let mut selected = input.clone();
        selected.actions.truncate(prefix);
        let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
        let engine = if prefix == 0 {
            fixture.engine
        } else {
            let executed = crate::execute_fixture(fixture, &selected).unwrap();
            assert_eq!(
                executed.report.category,
                crate::CaseCategory::Legal,
                "prefix {prefix}: {:?}",
                executed.report
            );
            assert!(executed.report.replay_checked);
            executed.fixture.engine
        };
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let decoded = decode_reference_graph(
                &encode_reference_graph(&graph).unwrap(),
                engine.card_pack(),
            )
            .unwrap();
            assert_eq!(graph, decoded, "prefix {prefix}, viewer {viewer:?}");
            // An opponent's private continuation is a permitted wait, not an answerable root.
            if viewer == PlayerId(2) && [1, 4, 10].contains(&prefix) {
                continue;
            }
            let hypothesis =
                crate::player_view_retained_cost_tests::roots::truth(&engine, &decoded);
            let root = MagicEngine::from_semantic_graph(
                MatchId([95; 16]),
                [95; 32],
                engine.card_pack().clone(),
                &decoded,
                &hypothesis,
            )
            .unwrap_or_else(|error| panic!("prefix {prefix}, viewer {viewer:?}: {error:?}"));
            assert_eq!(
                root.semantic_reference_graph(viewer).unwrap(),
                graph,
                "prefix {prefix}, viewer {viewer:?}"
            );
            if viewer == PlayerId(1) && [1, 4, 10].contains(&prefix) {
                resume_pending(engine.clone(), root, viewer);
            }
        }
    }
}

fn resume_pending(mut native: MagicEngine, mut root: MagicEngine, viewer: PlayerId) {
    for engine in [&mut native, &mut root] {
        let (player, command) = if let Some(choice) = engine.pending_object_choice_decision() {
            (choice.player, choice.choose(choice.candidates[0]).unwrap())
        } else {
            let choice = engine.pending_trigger_order_decision().unwrap();
            (
                choice.player,
                choice.choose(choice.candidates.clone()).unwrap(),
            )
        };
        let meta = vizier_magic::MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: engine.pending_command_id().unwrap(),
            actor: vizier_core::ActorId(u64::from(viewer.0)),
            player,
            base_revision: engine.state().revision(),
            origin: vizier_magic::CommandOrigin::Player,
        };
        let outcome = engine.submit(meta, command);
        assert!(
            matches!(outcome, vizier_magic::MagicOutcome::Committed(_)),
            "{outcome:?}"
        );
    }
    assert_eq!(
        root.semantic_reference_graph(viewer).unwrap(),
        native.semantic_reference_graph(viewer).unwrap()
    );
}
