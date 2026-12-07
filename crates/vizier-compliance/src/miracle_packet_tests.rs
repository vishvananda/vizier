//! The printed exemplars and generic variants cross the issued recipient boundary.
pub(super) fn paired_proofs() {
    let cases = [
        (
            "miracle-creature",
            include_str!("../../../compliance/cases/foundation/02-casting/miracle-creature.mtg"),
        ),
        (
            "miracle-first-of-two",
            include_str!(
                "../../../compliance/cases/foundation/02-casting/miracle-first-of-two.mtg"
            ),
        ),
        (
            "miracle-variable",
            include_str!("../../../compliance/cases/foundation/02-casting/miracle-variable.mtg"),
        ),
        (
            "miracle-decline-reveal",
            include_str!(
                "../../../compliance/cases/foundation/02-casting/miracle-decline-reveal.mtg"
            ),
        ),
        (
            "miracle-decline-cast",
            include_str!(
                "../../../compliance/cases/foundation/02-casting/miracle-decline-cast.mtg"
            ),
        ),
        (
            "miracle-opponent-turn",
            include_str!(
                "../../../compliance/cases/foundation/02-casting/miracle-opponent-turn.mtg"
            ),
        ),
        (
            "miracle-second-draw",
            include_str!("../../../compliance/cases/foundation/02-casting/miracle-second-draw.mtg"),
        ),
        (
            "miracle-normal-cast",
            include_str!("../../../compliance/cases/foundation/02-casting/miracle-normal-cast.mtg"),
        ),
        (
            "thunderous-wrath",
            include_str!("../../../compliance/cases/sets/AVR/thunderous-wrath.mtg"),
        ),
        (
            "reforge-the-soul",
            include_str!("../../../compliance/cases/sets/AVR/reforge-the-soul.mtg"),
        ),
        (
            "miracle-turn-draw",
            include_str!("../../../compliance/cases/foundation/02-casting/miracle-turn-draw.mtg"),
        ),
        (
            "miracle-double-variable",
            include_str!("testdata/miracle/double-variable.mtg"),
        ),
        (
            "miracle-waits-for-trigger",
            include_str!(
                "../../../compliance/cases/foundation/02-casting/miracle-waits-for-trigger.mtg"
            ),
        ),
    ];
    let additional = include_str!("../../../fixtures/cards/foundation-miracle.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &[
            "Thunderous Wrath",
            "Reforge the Soul",
            "Mystic Archaeologist",
            "Archivist",
            "Welding Jar",
            "Zephyrim",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ],
        &additional,
    )
    .unwrap();
    for (name, source) in cases {
        let parsed = crate::parse_input(source, name).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let mut outputs = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = crate::execute_fixture_with_path(
                crate::build_fixture(&input, pack.clone()).unwrap(),
                &input,
                path,
            );
            if name == "miracle-waits-for-trigger" && path == crate::ExecutionPath::PlayerView {
                let Err(error) = result else {
                    panic!("no miracle cast may be issued before resolution");
                };
                assert_eq!(error.kind(), crate::ComplianceErrorKind::RecipientRejected);
                continue;
            }
            let executed = result.unwrap_or_else(|error| panic!("{name} {path:?}: {error}"));
            let expected = if name == "miracle-waits-for-trigger" {
                crate::CaseCategory::Illegal
            } else {
                crate::CaseCategory::Legal
            };
            assert_eq!(
                executed.report.category, expected,
                "{name} {path:?}: {:?}",
                executed.report
            );
            if expected == crate::CaseCategory::Illegal {
                continue;
            }
            assert!(executed.report.replay_checked);
            outputs.push(
                crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap(),
            );
        }
        if outputs.len() == 2 {
            assert_eq!(outputs[0], outputs[1], "paired Miracle facts: {name}");
        }
    }
}

#[test]
fn unprinted_repeated_variable_miracle_preserves_exact_facts() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "repeated-variable miracle",
        include_bytes!("testdata/miracle/double-variable.mtg"),
        include_str!("testdata/miracle/double-variable.check"),
    )]);
}

#[test]
fn synthetic_zero_miracle_preserves_exact_facts() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "zero miracle",
        include_bytes!("testdata/miracle/zero.mtg"),
        include_str!("testdata/miracle/zero.check"),
    )]);
}

#[test]
fn printed_miracle_uses_the_announced_token_quantity_on_both_boundaries() {
    let oracle = serde_json::from_str(include_str!(
        "../../vizier-content-magic-compiler/src/testdata/entreat-the-angels-exact.jsonl"
    ))
    .unwrap();
    let cases = [
        (
            "entreat-x-two",
            include_bytes!("testdata/miracle/entreat-x-two.mtg").as_slice(),
            include_str!("testdata/miracle/entreat-x-two.check"),
        ),
        (
            "entreat-x-zero",
            include_bytes!("testdata/miracle/entreat-x-zero.mtg").as_slice(),
            include_str!("testdata/miracle/entreat-x-zero.check"),
        ),
    ];
    let sources = cases.map(|(_, source, _)| source);
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &[oracle]).unwrap();
    for (name, source, check) in cases {
        let native = run(source, name, crate::ExecutionPath::Native);
        let player_view = run(source, name, crate::ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            player_view.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&player_view.output)
        );
        assert_eq!(native.output, player_view.output, "{name}");
        let facts = String::from_utf8(native.output).unwrap();
        for fact in check.lines().skip(1) {
            assert!(
                facts.lines().any(|line| line == fact),
                "{name}: {fact}\n{facts}"
            );
        }
    }
}

#[test]
fn synthetic_variable_miracle_preserves_the_creature_entry() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "variable creature miracle",
        include_bytes!("testdata/miracle/variable-creature-original.mtg"),
        include_str!("testdata/miracle/variable-creature-original.check"),
    )]);
}
