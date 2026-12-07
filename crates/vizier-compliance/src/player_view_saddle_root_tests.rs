//! A retained Saddle payment reconstructs without tapping its helpers again.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    SemanticRootHypothesis,
};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

fn held_saddle(source: &str) -> MagicEngine {
    let compiler = CasePackCompiler::for_named_cards(&[]).unwrap();
    let parsed = parse_input(source, "held Saddle").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(1);
    let Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Activate(action)) =
        input.actions[0].kind.as_mut()
    else {
        panic!("Saddle activation");
    };
    action.hold = true;
    let fixture = build_fixture(&input, pack).unwrap();
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    result.fixture.engine
}

fn resolve(engine: &mut MagicEngine) {
    for command in 1000..1002 {
        let player = engine.project(PlayerId(1)).priority.holder.unwrap();
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        };
        let outcome = engine.submit(meta, MagicCommand::PassPriority);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

pub(crate) fn saddle_retained_payment_and_resolved_designation_roundtrip_for_both_recipients() {
    for source in [
        include_str!("../../../compliance/cases/foundation/saddle-combined-power.mtg"),
        include_str!("testdata/saddle-zero-power.mtg"),
    ] {
        let held = held_saddle(source);
        for resolved in [false, true] {
            let mut engine = held.clone();
            if resolved {
                resolve(&mut engine);
            }
            let restored = MagicEngine::from_serialization_record(
                engine.card_pack().clone(),
                engine.serialization_record(),
            )
            .unwrap();
            assert_eq!(
                engine.serialization_record(),
                restored.serialization_record()
            );
            for viewer in [PlayerId(1), PlayerId(2)] {
                let graph = engine.semantic_reference_graph(viewer).unwrap();
                let decoded = decode_reference_graph(
                    &encode_reference_graph(&graph).unwrap(),
                    engine.card_pack(),
                )
                .unwrap();
                assert_eq!(decoded, graph);
                let mut hypothesis = SemanticRootHypothesis {
                    rights: engine.recipient_hidden_rights(viewer).unwrap(),
                    ..Default::default()
                };
                for player in engine.players() {
                    hypothesis.hands.insert(player, Vec::new());
                    hypothesis.libraries.insert(player, Vec::new());
                }
                let mut rebuilt = MagicEngine::from_semantic_graph(
                    MatchId([171; 16]),
                    [171; 32],
                    engine.card_pack().clone(),
                    &decoded,
                    &hypothesis,
                )
                .expect("independent Saddle root");
                let mut native_engine = engine.clone();
                if !resolved {
                    resolve(&mut native_engine);
                    resolve(&mut rebuilt);
                }
                for recipient in [PlayerId(1), PlayerId(2)] {
                    let native = native_engine.semantic_reference_graph(recipient).unwrap();
                    let root = rebuilt.semantic_reference_graph(recipient).unwrap();
                    assert!(native.stack.is_empty() && root.stack.is_empty());
                    let designation = |graph: &vizier_magic::SemanticReferenceGraph| {
                        graph
                            .battlefield
                            .iter()
                            .flat_map(|card| &card.designations)
                            .filter(|d| d.kind == vizier_magic::state::SADDLED_DESIGNATION)
                            .count()
                    };
                    assert_eq!(designation(&native), 1);
                    assert_eq!(designation(&root), 1);
                }
            }
        }
    }
}
