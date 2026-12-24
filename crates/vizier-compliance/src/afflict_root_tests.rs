//! Afflict's public defender is retained across wire export and independent roots.
use crate::player_view_retained_cost_tests::roots::truth;
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

fn settle(engine: &mut MagicEngine) {
    let command_base = engine.state().revision().0 + 10_000;
    for next in command_base..command_base + 2 {
        let player = engine.project(PlayerId(1)).priority.holder.unwrap();
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(next),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state().revision(),
                origin: CommandOrigin::Player,
            },
            MagicCommand::PassPriority,
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

fn verify_roots(held: &MagicEngine) {
    let count = held
        .semantic_reference_graph(PlayerId(1))
        .unwrap()
        .stack
        .len();
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = held.semantic_reference_graph(viewer).expect("export");
        let decoded =
            decode_reference_graph(&encode_reference_graph(&graph).unwrap(), held.card_pack())
                .unwrap();
        assert_eq!(decoded, graph);
        let mut root = MagicEngine::from_semantic_graph(
            MatchId([131; 16]),
            [131; 32],
            held.card_pack().clone(),
            &decoded,
            &truth(held, &graph),
        )
        .expect("independent afflict root");
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
        if count == 0 {
            continue;
        }
        let mut native = held.clone();
        settle(&mut native);
        settle(&mut root);
        for recipient in [PlayerId(1), PlayerId(2)] {
            let expected = native.semantic_reference_graph(recipient).unwrap();
            let actual = root.semantic_reference_graph(recipient).unwrap();
            assert_eq!(actual.stack.len(), count - 1);
            assert_eq!(actual.players, expected.players);
            assert_eq!(actual.battlefield, expected.battlefield);
            assert_eq!(actual.zones, expected.zones);
            assert_eq!(actual.stack, expected.stack);
        }
    }
}

pub(crate) fn afflict_defender_and_departed_source_rebuild_for_both_recipients() {
    let compiler =
        CasePackCompiler::for_named_cards(&["Mountain", "Swamp", "Bilbo's Deadly Slice"]).unwrap();
    for (source, triggers) in [
        (include_str!("testdata/root-afflict-becomes-blocked.mtg"), 1),
        (include_str!("testdata/root-afflict-source-leaves.mtg"), 2),
    ] {
        let source = source.replace(
            "A cast \"Bilbo's Deadly Slice\" as $removal targeting $subject;",
            "A cast \"Bilbo's Deadly Slice\" as $removal targeting $subject hold;",
        );
        let parsed = parse_input(&source, "afflict-root.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        for actions in [0, 3] {
            let mut prefix = input.clone();
            prefix.actions.truncate(actions);
            let executed =
                execute_fixture(build_fixture(&input, pack.clone()).unwrap(), &prefix).unwrap();
            assert_eq!(
                executed.report.category,
                CaseCategory::Legal,
                "{:?}",
                executed.report
            );
            let mut held = executed.fixture.engine;
            if actions == 0 {
                verify_roots(&held);
                continue;
            }
            assert_eq!(
                held.semantic_reference_graph(PlayerId(1))
                    .unwrap()
                    .stack
                    .len(),
                triggers
            );
            // Rebuild before removal, after removal with Afflict still on the
            // stack, and after Afflict resolves. The defender remains captured.
            for _ in 0..=triggers {
                verify_roots(&held);
                if held
                    .semantic_reference_graph(PlayerId(1))
                    .unwrap()
                    .stack
                    .is_empty()
                {
                    break;
                }
                settle(&mut held);
            }
        }
    }
}
