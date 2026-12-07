//! Paid teamwork announcements rebuild independently for both recipients.
use crate::player_view_retained_cost_tests::roots::{held_case, truth};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

fn settle(engine: &mut MagicEngine, passes: u64) {
    for next in 1_000..1_000 + passes {
        let player = engine
            .project(PlayerId(1))
            .priority
            .holder
            .expect("priority");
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

#[test]
fn paid_teamwork_rebuilds_for_both_recipients() {
    for (source, passes, paid) in [
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/teamwork-combined-power.mtg"
            ),
            2,
            true,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/teamwork-single-exceeds.mtg"
            ),
            2,
            true,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/teamwork-only-expensive-target.mtg"
            ),
            2,
            true,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/teamwork-conditional-exile.mtg"
            ),
            2,
            false,
        ),
    ] {
        let source = source.replace("  A pass priority;\n  B pass priority;\n", "");
        let held = held_case(&source);
        let restored = MagicEngine::from_serialization_record(
            held.card_pack().clone(),
            held.serialization_record(),
        )
        .expect("checkpoint");
        assert_eq!(restored.serialization_record(), held.serialization_record());
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = held.semantic_reference_graph(viewer).expect("export");
            let choices = graph.stack[0]
                .references
                .choices
                .as_ref()
                .expect("announcement");
            assert_eq!(choices.teamwork_paid.is_paid(), paid);
            assert_eq!(choices.times_kicked, 0);
            assert_eq!(!graph.stack[0].references.ordered.is_empty(), paid);
            let decoded = decode_reference_graph(
                &encode_reference_graph(&graph).expect("encode"),
                held.card_pack(),
            )
            .expect("decode");
            assert_eq!(decoded, graph);
            let mut root = MagicEngine::from_semantic_graph(
                MatchId([166; 16]),
                [166; 32],
                held.card_pack().clone(),
                &decoded,
                &truth(&held, &graph),
            )
            .expect("independent teamwork root");
            assert_eq!(
                root.semantic_reference_graph(viewer)
                    .expect("re-export")
                    .stack,
                graph.stack
            );
            let mut native = held.clone();
            settle(&mut native, passes);
            settle(&mut root, passes);
            for recipient in [PlayerId(1), PlayerId(2)] {
                let native = native
                    .semantic_reference_graph(recipient)
                    .expect("native outcome");
                let root = root
                    .semantic_reference_graph(recipient)
                    .expect("root outcome");
                assert!(native.stack.is_empty() && root.stack.is_empty());
                assert_eq!(native.players, root.players);
                assert_eq!(native.battlefield.len(), root.battlefield.len());
            }
        }
    }
}
