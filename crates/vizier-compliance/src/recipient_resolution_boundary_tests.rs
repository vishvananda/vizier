//! A pending instruction is not an SBA boundary, even on an independent root.
use crate::ExecutionPath;
use vizier_magic::SimulationError;
use vizier_protocol::vizier::test::compliance::v1 as proto;

const SAGA: &str =
    include_str!("../../../compliance/cases/foundation/saga/read-ahead-final-entry.mtg");
const SAGA_CHECK: &str =
    include_str!("../../../compliance/cases/foundation/saga/read-ahead-final-entry.check");
const AURA: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/unblocked-source-sacrifice-after-type-loss.mtg"
);
const AURA_CHECK: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/unblocked-source-sacrifice-after-type-loss.check"
);

#[test]
fn original_mid_resolution_fixtures_remain_pairwise_covered() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "foundation/05-effects/unblocked-source-sacrifice-after-type-loss-original",
            include_bytes!("testdata/unblocked-source-sacrifice-after-type-loss-original.mtg")
                .as_slice(),
            include_str!("testdata/unblocked-source-sacrifice-after-type-loss-original.check"),
        ),
        (
            "foundation/saga/saga-read-ahead-graveyard-entry-original",
            include_bytes!("testdata/saga-read-ahead-graveyard-entry-original.mtg").as_slice(),
            include_str!("testdata/saga-read-ahead-graveyard-entry-original.check"),
        ),
    ]);
}

#[test]
fn suspended_resolution_preserves_saga_and_aura_until_the_boundary() {
    for (name, source, check, permanent, legal_answer, invalid_answer, invalid_code) in [
        (
            "eureka-chapter-three",
            SAGA,
            SAGA_CHECK,
            "The Weatherseed Treaty",
            "B choose for $effect choice 0 = [$later];",
            "B choose for $effect choice 0 = [$forest];",
            2,
        ),
        (
            "mindstab-aura",
            AURA,
            AURA_CHECK,
            "One with the Stars",
            "B choose for $source choice 0 = [$first, $second, $third];",
            "B choose for $source choice 0 = [$first, $second, $source];",
            1,
        ),
    ] {
        pending_roots_keep_public_permanent(name, source, permanent);
        let mut run = crate::adapter::fixture_session_with_path();
        let native = run(source.as_bytes(), name, ExecutionPath::Native);
        let recipient = run(source.as_bytes(), name, ExecutionPath::PlayerView);
        for result in [&native, &recipient] {
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 0, "{name}: {output}");
            for fact in check.lines().filter(|line| line.contains(" = ")) {
                assert!(
                    output.lines().any(|line| line.trim() == fact.trim()),
                    "{name}: missing {fact}\n{output}"
                );
            }
        }
        // The checks above place the Saga/Aura in its graveyard after resolution.
        assert_eq!(native.output, recipient.output, "{name}");
        assert!(source.contains(legal_answer));
        let invalid = source.replace(legal_answer, invalid_answer);
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = run(invalid.as_bytes(), name, path);
            assert_eq!(
                result.code,
                invalid_code,
                "{name} invalid answer: {}",
                String::from_utf8_lossy(&result.output)
            );
            assert!(
                String::from_utf8_lossy(&result.output)
                    .contains("object-group answer is outside the pending choice"),
                "{name}: {}",
                String::from_utf8_lossy(&result.output)
            );
        }
    }
}

fn pending_roots_keep_public_permanent(name: &str, source: &str, permanent: &str) {
    let parsed = crate::parse_input(source, name).unwrap();
    let pack = crate::compile_fixture_pack(&parsed).unwrap();
    let definition = pack.id_for_name(permanent).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let count = input
        .actions
        .iter()
        .rposition(|action| {
            action.actor.as_deref() == Some("B")
                && matches!(action.kind, Some(proto::action::Kind::Choose(_)))
        })
        .unwrap();
    let fixture =
        crate::execute::prefix_test_support::native_prefix(fixture, &input, count).unwrap();
    assert_eq!(
        fixture
            .engine
            .pending_object_group_decision()
            .unwrap()
            .player,
        fixture.players["B"]
    );
    for viewer in fixture.engine.players() {
        let graph = fixture.engine.semantic_reference_graph(viewer).unwrap();
        assert!(
            graph
                .battlefield
                .iter()
                .any(|row| row.representation.card_definition() == Some(definition)),
            "{name}: {permanent} missing at the suspended boundary for {viewer:?}"
        );
        let root = crate::player_view_sequence_tests::rebuild(&fixture.engine, &graph);
        if graph.is_private_wait_for(viewer) {
            assert!(
                root.is_err_and(|error| error == SimulationError::IncompleteKnowledge),
                "{name}: a private wait must refuse executable reconstruction for {viewer:?}"
            );
            continue;
        }
        let root = root.unwrap_or_else(|error| panic!("{name}: root for {viewer:?}: {error:?}"));
        let rebuilt = root.semantic_reference_graph(viewer).unwrap();
        assert!(
            rebuilt
                .battlefield
                .iter()
                .any(|row| row.representation.card_definition() == Some(definition)),
            "{name}: {permanent} missing from independent root for {viewer:?}"
        );
    }
}
