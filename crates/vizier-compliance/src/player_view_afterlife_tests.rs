//! Afterlife composes existing death snapshots and token creation across recipients.
use crate::player_view_retained_cost_tests::{compare_cases, roots::held_case};
use crate::player_view_sequence_tests::{checkpoint, pass, rebuild};
use vizier_core::PlayerId;

pub(crate) fn afterlife_foundations_agree_through_player_view() {
    compare_cases(&[
        ("foundation/afterlife/quantity-1", 0),
        ("foundation/afterlife/quantity-2", 0),
        ("foundation/afterlife/quantity-3", 0),
        ("foundation/afterlife/separate-sources", 0),
        ("foundation/afterlife/not-death", 0),
        ("foundation/afterlife/departed-source", 0),
        ("foundation/afterlife/replaced-death", 0),
    ]);
}

#[test]
fn afterlife_hypothetical_counts_agree_through_player_view() {
    let cases: [(&str, &[u8], &str); 2] = [
        (
            "afterlife-quantity-0",
            include_bytes!("testdata/afterlife-quantity-0.mtg"),
            include_str!("testdata/afterlife-quantity-0.check"),
        ),
        (
            "afterlife-independent-instances",
            include_bytes!("testdata/afterlife-independent-instances.mtg"),
            include_str!("testdata/afterlife-independent-instances.check"),
        ),
    ];
    let mut run = crate::adapter::fixture_session_for_sources(&cases.map(|(_, source, _)| source))
        .expect("afterlife fixture compiler");
    for (name, source, check) in cases {
        let native = run(source, name, crate::ExecutionPath::Native);
        let player_view = run(source, name, crate::ExecutionPath::PlayerView);
        let output = String::from_utf8(native.output).unwrap();
        assert_eq!(native.code, 0, "{name}: {output}");
        assert_eq!(player_view.code, 0, "{name}: {:?}", player_view.output);
        assert_eq!(output.as_bytes(), player_view.output.as_slice(), "{name}");
        for fact in check.lines().filter(|line| !line.is_empty()) {
            let expected = fact.replace(" = [white, black];", " = [black, white];");
            assert!(
                output.lines().any(|line| line == expected),
                "{name}: missing {expected}\n{output}"
            );
        }
    }
}

#[test]
fn hypothetical_afterlife_unearth_replacement_does_not_trigger() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "afterlife-unearth-replacement",
        include_bytes!("testdata/afterlife-unearth-replacement.mtg"),
        include_str!("testdata/afterlife-unearth-replacement.check"),
    )]);
}

pub(crate) fn afterlife_exemplars_agree_through_player_view() {
    let compiler = crate::CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/afterlife-foundation-exemplars.jsonl"
    ))
    .unwrap();
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    for slug in [
        "debtors-transport",
        "ministrant-of-obligation",
        "syndicate-messenger",
        "imperious-oligarch",
    ] {
        let source =
            std::fs::read_to_string(root.join(format!("compliance/cases/sets/RNA/{slug}.mtg")))
                .unwrap();
        let parsed = crate::parse_input(&source, slug).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let mut observations = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
            let executed = crate::execute_fixture_with_path(fixture, &input, path).unwrap();
            assert_eq!(
                executed.report.category,
                crate::CaseCategory::Legal,
                "{slug}: {path:?}: {:?}",
                executed.report
            );
            assert!(executed.report.replay_checked);
            observations.push(crate::observe(&executed, &input).unwrap());
        }
        assert_eq!(observations[0], observations[1], "{slug}");
    }
}

pub(crate) fn afterlife_death_trigger_and_tokens_rebuild_for_both_recipients() {
    let source = include_str!("../../../compliance/cases/foundation/afterlife/quantity-2.mtg");
    let (removal, witness) = source
        .split_once("  %{restore?};\n")
        .expect("checkpoint follows the removal");
    let (_, suffix) = witness.split_once('\n').expect("witness cast");
    let source = [removal, suffix].concat();
    let mut engine = held_case(&source);
    // Held removal; then the death snapshot and afterlife trigger; then tokens.
    for stage in 0..3 {
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine.semantic_reference_graph(viewer).expect("export");
            let mut root = rebuild(&engine, &graph).expect("independent recipient root");
            let mut native = checkpoint(&engine);
            assert_eq!(
                root.semantic_reference_graph(viewer).unwrap().stack,
                graph.stack
            );
            if stage < 2 {
                pass(&mut native);
                pass(&mut native);
                pass(&mut root);
                pass(&mut root);
            }
            for recipient in [PlayerId(1), PlayerId(2)] {
                let expected = native.semantic_reference_graph(recipient).unwrap();
                let actual = root.semantic_reference_graph(recipient).unwrap();
                assert_eq!(actual.players, expected.players);
                assert_eq!(actual.stack.len(), expected.stack.len());
                assert_eq!(actual.battlefield.len(), expected.battlefield.len());
                assert_eq!(actual.battlefield.len(), if stage == 0 { 0 } else { 2 });
            }
        }
        if stage < 2 {
            pass(&mut engine);
            pass(&mut engine);
        }
    }
}
