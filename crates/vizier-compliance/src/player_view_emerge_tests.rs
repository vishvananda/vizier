//! The casting election, public sacrifice and entry history agree through recipient execution.
use crate::player_view_retained_cost_tests::compare_cases;

pub(crate) fn foundation_costs_and_entry_history_agree_through_player_view() {
    compare_cases(&[
        ("foundation/02-casting/emerge-colored", 0),
        ("foundation/02-casting/emerge-generic", 0),
        ("foundation/02-casting/emerge-colored-floor", 0),
        ("foundation/02-casting/emerge-ordinary", 0),
        ("foundation/02-casting/emerge-entry-paid", 0),
        ("foundation/02-casting/emerge-entry-last-known-toughness", 0),
        ("foundation/02-casting/emerge-entry-ordinary", 0),
        ("foundation/02-casting/emerge-rejects-artifact", 1),
        ("foundation/02-casting/emerge-rejects-opponent", 1),
        ("foundation/02-casting/emerge-rejects-hand", 1),
        ("foundation/02-casting/emerge-requires-color", 1),
    ]);
    generic_only_hypothetical_agrees_through_both_recipients();
}

#[test]
fn generic_only_hypothetical_agrees_through_both_recipients() {
    let source = include_bytes!("testdata/emerge-generic-hypothetical.mtg");
    let expected = include_str!("testdata/emerge-generic-hypothetical.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_slice()]).unwrap();
    let native = run(
        source,
        "emerge-generic-hypothetical.mtg",
        crate::ExecutionPath::Native,
    );
    let recipient = run(
        source,
        "emerge-generic-hypothetical.mtg",
        crate::ExecutionPath::PlayerView,
    );
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(native.output, recipient.output);
    let output = String::from_utf8(native.output).unwrap();
    for fact in expected
        .lines()
        .filter(|line| !line.is_empty() && *line != "legal;")
    {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(crate) fn paid_sacrifice_and_entry_rebuild_for_both_recipients() {
    use crate::player_view_retained_cost_tests::roots::truth;
    use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
    use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
    use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};
    let source =
        include_str!("../../../compliance/cases/foundation/02-casting/emerge-entry-paid.mtg");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Adipose Offspring",
        "Kithkin Billyrider",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "emerge root").unwrap();
    let pack = compiler.compile(&parsed.definitions).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    let Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Cast(cast)) =
        input.actions.last_mut().unwrap().kind.as_mut()
    else {
        panic!("emerge cast");
    };
    cast.hold = true;
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Legal);
    assert!(executed.report.replay_checked);
    let held = executed.fixture.engine;
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = held
            .semantic_reference_graph(viewer)
            .expect("export public emerge history");
        assert!(
            graph.stack[0]
                .references
                .choices
                .as_ref()
                .unwrap()
                .emerged
                .is_paid()
        );
        assert_eq!(graph.stack[0].references.ordered.len(), 1);
        let decoded =
            decode_reference_graph(&encode_reference_graph(&graph).unwrap(), held.card_pack())
                .unwrap();
        assert_eq!(decoded, graph);
        let mut root = MagicEngine::from_semantic_graph(
            MatchId([119; 16]),
            [119; 32],
            held.card_pack().clone(),
            &decoded,
            &truth(&held, &graph),
        )
        .expect("independent emerge root");
        let mut native = held.clone();
        for next in 1000..1004 {
            for engine in [&mut native, &mut root] {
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
        for recipient in [PlayerId(1), PlayerId(2)] {
            let native = native.semantic_reference_graph(recipient).unwrap();
            let root = root.semantic_reference_graph(recipient).unwrap();
            assert!(native.stack.is_empty() && root.stack.is_empty());
            assert_eq!(native.battlefield.len(), 4);
            assert_eq!(native.battlefield.len(), root.battlefield.len());
            assert_eq!(native.players, root.players);
        }
    }
}

pub(crate) fn canonical_exemplar_agrees_through_player_view() {
    let compiler = crate::CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/adipose-offspring.jsonl"
    ))
    .unwrap();
    let source = include_str!("../../../compliance/cases/sets/WHO/adipose-offspring.mtg");
    let parsed = crate::parse_input(source, "set.WHO.adipose-offspring").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let mut outcomes = Vec::new();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
        let executed = crate::execute_fixture_with_path(fixture, &input, path).unwrap();
        assert_eq!(
            executed.report.category,
            crate::CaseCategory::Legal,
            "{:?}",
            executed.report
        );
        assert!(executed.report.replay_checked);
        let graph = executed
            .fixture
            .engine
            .semantic_reference_graph(vizier_core::PlayerId(1))
            .unwrap();
        assert_eq!(graph.battlefield.len(), 6);
        outcomes.push(
            crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap(),
        );
    }
    assert_eq!(outcomes[0], outcomes[1]);
}
