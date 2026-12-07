//! Shared temporary control is observed and replayed through both boundaries.

use crate::ExecutionPath;

fn verify(slugs: &[&str]) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let sources: Vec<_> = slugs
        .iter()
        .map(|slug| {
            std::fs::read(root.join(format!(
                "compliance/cases/foundation/05-effects/temporary-control-{slug}.mtg"
            )))
            .unwrap()
        })
        .collect();
    let references: Vec<_> = sources.iter().map(Vec::as_slice).collect();
    let mut execute = crate::adapter::fixture_session_for_sources(&references).unwrap();
    for (slug, source) in slugs.iter().zip(&sources) {
        let name = format!("temporary-control-{slug}.mtg");
        let check = std::fs::read_to_string(root.join(format!(
            "compliance/cases/foundation/05-effects/temporary-control-{slug}.check"
        )))
        .unwrap();
        let native = execute(source, &name, ExecutionPath::Native);
        let output = String::from_utf8_lossy(&native.output);
        assert_eq!(
            native.code,
            u8::from(check.starts_with("illegal;")),
            "{name}: {output}"
        );
        for expected in check
            .lines()
            .filter(|line| !line.is_empty() && *line != "illegal;")
        {
            assert!(
                output.lines().any(|line| line == expected),
                "{name}: missing {expected}\n{output}"
            );
        }
        let recipient = execute(source, &name, ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            native.code,
            "PlayerView {name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        if native.code == 0 {
            assert_eq!(
                recipient.output, native.output,
                "paired observations {name}"
            );
        }
    }
}

pub(crate) fn temporary_control_attack_and_tap_agree_through_player_view() {
    crate::temporary_control_role_packet_tests::fealty_roles_replace_persist_and_trigger_on_host_departure();
    verify(&["activated", "attack", "own-target-tap"]);
}

pub(crate) fn temporary_control_expiry_and_invalid_targets_agree_through_player_view() {
    crate::temporary_control_role_packet_tests::control_role_keeps_the_surviving_target_group();
    verify(&["cleanup", "noncreature-rejected", "departed-target"]);
}

pub(crate) fn temporary_control_scry_continuation_agrees_through_player_view() {
    crate::temporary_control_role_packet_tests::eye_can_decline_search_and_scry_can_keep_the_top_card();
    verify(&["scry"]);
}

pub(crate) fn temporary_control_exemplars_agree_through_player_view() {
    let compiler = crate::CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/temporary-control-exemplars.jsonl"
    ))
    .unwrap();
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    for relative in [
        "sets/AKH/limits-of-solidarity",
        "sets/BFZ/turn-against",
        "sets/M10/act-of-treason",
        "sets/THS/portent-of-betrayal",
    ] {
        let source =
            std::fs::read_to_string(root.join(format!("compliance/cases/{relative}.mtg"))).unwrap();
        let parsed = crate::parse_input(&source, relative).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let mut observations = Vec::new();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = crate::execute_fixture_with_path(
                crate::build_fixture(&input, pack.clone()).unwrap(),
                &input,
                path,
            )
            .unwrap();
            assert_eq!(
                result.report.category,
                crate::CaseCategory::Legal,
                "{relative} {path:?}: {:?}",
                result.report
            );
            assert!(result.report.replay_checked);
            observations.push(
                crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap(),
            );
        }
        assert_eq!(observations[0], observations[1], "{relative}");
    }
}

#[test]
fn sacrificed_artifact_control_source_original_remains_paired() {
    let source = include_str!("testdata/source-sacrifice-control-condition-original.mtg");
    let expected = include_str!("testdata/source-sacrifice-control-condition-original.check");
    let compiler = crate::CasePackCompiler::for_named_cards(&["Urza's Bauble"]).unwrap();
    crate::commander_foundation_tests::run_using(&compiler, source, expected);
}

#[test]
fn sacrificed_tapped_pump_source_originals_remain_paired() {
    let compiler = crate::CasePackCompiler::for_named_cards(&["Balduvian Bears"]).unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/source-sacrifice-tapped-duration-no-effect-original.mtg"),
            include_str!("testdata/source-sacrifice-tapped-duration-no-effect-original.check"),
        ),
        (
            include_str!(
                "testdata/source-sacrifice-tapped-duration-no-effect-at-cleanup-original.mtg"
            ),
            include_str!(
                "testdata/source-sacrifice-tapped-duration-no-effect-at-cleanup-original.check"
            ),
        ),
    ] {
        crate::commander_foundation_tests::run_using(&compiler, source, expected);
    }
}
