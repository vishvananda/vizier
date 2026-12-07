//! Independent, wire-round-tripped recipients at each fading resolution boundary.
use crate::player_view_retained_cost_tests::roots::truth;
use crate::{CaseCategory, build_fixture, elaborate_input, execute_fixture, parse_input};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

fn held(source: &str, spell: bool) -> MagicEngine {
    let parsed = parse_input(source, "fading-root").unwrap();
    let pack = super::compiler().compile_fixture(&parsed).unwrap();
    let mut input = elaborate_input(parsed, &pack).unwrap();
    if spell {
        input.actions.truncate(1);
        let Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Cast(cast)) =
            input.actions[0].kind.as_mut()
        else {
            panic!("cast");
        };
        cast.hold = true;
    } else {
        input.actions.truncate(5);
    }
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(result.report.category, CaseCategory::Legal);
    assert!(result.report.replay_checked);
    assert_eq!(
        result
            .fixture
            .engine
            .semantic_reference_graph(PlayerId(1))
            .unwrap()
            .stack
            .len(),
        1,
        "spell: {spell}, source: {source}"
    );
    result.fixture.engine
}
fn settle(engine: &mut MagicEngine) {
    for id in 1000..1002 {
        let player = engine.project(PlayerId(1)).priority.holder.unwrap();
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(id),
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
pub(crate) fn fading_spell_and_both_upkeep_branches_rebuild_independently_for_both_recipients() {
    for (source, spell) in [
        (
            include_str!("../../../compliance/cases/foundation/fading/lifetime.mtg"),
            true,
        ),
        (
            include_str!("../../../compliance/cases/foundation/fading/last-counter.mtg"),
            false,
        ),
        (
            include_str!("../../../compliance/cases/foundation/fading/empty-sacrifice.mtg"),
            false,
        ),
    ] {
        let engine = held(source, spell);
        let restored = MagicEngine::from_serialization_record(
            engine.card_pack().clone(),
            engine.serialization_record(),
        )
        .unwrap();
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let decoded = decode_reference_graph(
                &encode_reference_graph(&graph).unwrap(),
                engine.card_pack(),
            )
            .unwrap();
            assert_eq!(decoded, graph);
            let mut root = MagicEngine::from_semantic_graph(
                MatchId([232; 16]),
                [232; 32],
                engine.card_pack().clone(),
                &decoded,
                &truth(&engine, &graph),
            )
            .unwrap();
            assert_eq!(
                root.semantic_reference_graph(viewer).unwrap().stack,
                graph.stack
            );
            let mut native = engine.clone();
            settle(&mut native);
            settle(&mut root);
            for recipient in [PlayerId(1), PlayerId(2)] {
                let native = native.semantic_reference_graph(recipient).unwrap();
                let root = root.semantic_reference_graph(recipient).unwrap();
                assert!(native.stack.is_empty() && root.stack.is_empty());
                assert_eq!(native.players, root.players);
                assert_eq!(native.battlefield, root.battlefield);
                assert_eq!(native.zones, root.zones);
            }
        }
    }
}
