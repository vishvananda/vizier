//! Case solving uses one designation and the existing ability/recipient owners.
use crate::player_view_sequence_tests::{checkpoint, rebuild};

pub(crate) fn case_foundation_agrees_through_both_recipient_views() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/case/solve", 0),
        ("foundation/case/library-back-land", 0),
        ("foundation/case/below-threshold", 0),
        ("foundation/case/opponent-end", 0),
        ("foundation/case/recheck", 1),
        ("foundation/case/persists", 0),
    ]);
}
pub(crate) fn pending_solve_and_solved_roots_round_trip_for_both_recipients() {
    let source = include_str!("../../../compliance/cases/foundation/case/solve.mtg");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Case of the Locked Hothouse",
        "Dwarven Trader",
        "Forest",
        "Mystic Subdual",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "Case roots.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    for prefix in [0, 2, 4, 5] {
        let mut input = input.clone();
        let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
        input.actions.truncate(prefix);
        let engine = if prefix == 0 {
            fixture.engine
        } else {
            let executed = crate::execute_fixture(fixture, &input).unwrap();
            assert_eq!(
                executed.report.category,
                crate::CaseCategory::Legal,
                "prefix {prefix}"
            );
            executed.fixture.engine
        };
        let restored = checkpoint(&engine);
        for recipient in engine.players() {
            let graph = engine.semantic_reference_graph(recipient).unwrap();
            let root = rebuild(&engine, &graph)
                .unwrap_or_else(|error| panic!("prefix {prefix}, {recipient:?}: {error:?}"));
            assert_eq!(root.semantic_reference_graph(recipient).unwrap(), graph);
            assert_eq!(restored.semantic_reference_graph(recipient).unwrap(), graph);
        }
    }
}

fn hothouse_input() -> (
    vizier_protocol::vizier::test::compliance::v1::ComplianceInput,
    vizier_magic::CardPack,
) {
    let source = include_str!("../../../compliance/cases/sets/MKM/case-of-the-locked-hothouse.mtg");
    let oracle = serde_json::from_str(include_str!(
        "../../../fixtures/cards/foundation-case.jsonl"
    ))
    .unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &[
            "Case of the Locked Hothouse",
            "Wild Growth",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ],
        &[oracle],
    )
    .unwrap();
    let parsed = crate::parse_input(source, "Hothouse.mtg").unwrap();
    let pack = compiler
        .compile_fixture_with_candidates(&parsed, &["Case of the Locked Hothouse".to_owned()])
        .unwrap();
    (crate::elaborate_input(parsed, &pack).unwrap(), pack)
}
pub(crate) fn hothouse_uses_recipient_actions_and_rebuilds_its_library_permission() {
    let (input, pack) = hothouse_input();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let executed = crate::execute_fixture_with_path(
            crate::build_fixture(&input, pack.clone()).unwrap(),
            &input,
            path,
        )
        .unwrap();
        assert_eq!(
            executed.report.category,
            crate::CaseCategory::Legal,
            "{path:?}: {:?}",
            executed.report
        );
        assert!(executed.report.replay_checked);
    }
    for prefix in [1, 5, 7, 22, 23, 25] {
        let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
        let mut prefix_input = input.clone();
        prefix_input.actions.truncate(prefix);
        let executed = crate::execute_fixture(fixture, &prefix_input).unwrap();
        assert_eq!(
            executed.report.category,
            crate::CaseCategory::Legal,
            "prefix {prefix}"
        );
        let engine = executed.fixture.engine;
        for recipient in engine.players() {
            let graph = engine.semantic_reference_graph(recipient).unwrap();
            let root = rebuild(&engine, &graph)
                .unwrap_or_else(|e| panic!("Hothouse prefix {prefix}, {recipient:?}: {e:?}"));
            assert_eq!(root.semantic_reference_graph(recipient).unwrap(), graph);
        }
    }
}

pub(crate) fn case_library_types_agree_through_both_recipient_views() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/case/library-types", 0),
        ("foundation/case/library-type-rejected", 1),
    ]);
}

#[test]
fn solved_activated_and_triggered_abilities_follow_the_case_state() {
    use crate::ExecutionPath;

    macro_rules! fixture {
        ($name:literal) => {
            (
                $name,
                include_bytes!(concat!("testdata/case-", $name, "-generic.mtg")).as_slice(),
                include_str!(concat!("testdata/case-", $name, "-generic.check")),
            )
        };
    }
    let fixtures = [
        fixture!("solve"),
        fixture!("recheck"),
        fixture!("triggered"),
    ];
    let sources = fixtures.map(|(_, source, _)| source);
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, check) in fixtures {
        let expected = u8::from(check.starts_with("illegal;"));
        let native = run(source, name, ExecutionPath::Native);
        let recipient = run(source, name, ExecutionPath::PlayerView);
        for result in [&native, &recipient] {
            assert_eq!(
                result.code,
                expected,
                "{name}: {}",
                String::from_utf8_lossy(&result.output)
            );
        }
        if expected == 0 {
            assert_eq!(native.output, recipient.output, "{name}");
            let text = String::from_utf8_lossy(&native.output);
            for expected in check.lines() {
                assert!(text.lines().any(|line| line == expected), "{name}: {text}");
            }
        }
    }
}

pub(crate) fn library_back_land_roots_preserve_both_selected_faces() {
    let source = include_str!("../../../compliance/cases/foundation/case/library-back-land.mtg");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Case of the Locked Hothouse",
        "Devoted Hero",
        "Seal of Strength",
        "Tangled Florahedron // Tangled Vale",
        "Urza's Bauble",
        "Welding Jar",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "Case library back land.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    for prefix in [22, 23] {
        let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
        let mut partial = input.clone();
        partial.actions.truncate(prefix);
        let executed = crate::execute_fixture(fixture, &partial).unwrap();
        assert_eq!(executed.report.category, crate::CaseCategory::Legal);
        let engine = executed.fixture.engine;
        for recipient in engine.players() {
            let graph = engine.semantic_reference_graph(recipient).unwrap();
            let root = rebuild(&engine, &graph)
                .unwrap_or_else(|e| panic!("back land prefix {prefix}, {recipient:?}: {e:?}"));
            assert_eq!(root.semantic_reference_graph(recipient).unwrap(), graph);
        }
    }
}
