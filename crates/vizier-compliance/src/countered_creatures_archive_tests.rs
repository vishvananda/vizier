//! Exact unprinted counter qualifiers and damage filters behind the portable
//! countered-creature fixtures.

use crate::ExecutionPath;

macro_rules! archived {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!(
                "testdata/countered-creatures-original/",
                $name,
                ".mtg"
            )),
            include_str!(concat!(
                "testdata/countered-creatures-original/",
                $name,
                ".check"
            )),
        )
    };
}

#[test]
fn unprinted_conclave_witness_filters_damage_after_trample_expires() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "conclave-guildmage-damage-filter",
        include_bytes!("testdata/conclave-guildmage-original.mtg"),
        include_str!("testdata/conclave-guildmage-original.check"),
    )]);
}

#[test]
fn unprinted_other_controller_trample_source_exclusion_remains_paired() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "other-controller-trample-excludes-source-original",
        include_bytes!("testdata/other-controller-trample-excludes-source-original.mtg"),
        include_str!("testdata/other-controller-trample-excludes-source-original.check"),
    )]);
}

#[test]
fn unprinted_aura_reattachment_between_activations_remains_paired() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "activated-attached-counter-resolution-original",
        include_bytes!("testdata/activated-attached-counter-resolution-original.mtg"),
        include_str!("testdata/activated-attached-counter-resolution-original.check"),
    )]);
}

#[test]
fn unprinted_saga_witness_filters_damage_by_first_strike() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "era-of-enlightenment-damage-filter",
        include_bytes!("testdata/era-of-enlightenment-hand-of-enlightenment-original.mtg"),
        include_str!("testdata/era-of-enlightenment-hand-of-enlightenment-original.check"),
    )]);
}

#[test]
fn exact_unprinted_countered_creature_cases_agree_through_both_adapters() {
    let cases = [
        archived!("counter-added"),
        archived!("last-counter-removed"),
        archived!("source-leaves"),
        archived!("trample-two"),
        archived!("draw-two"),
        archived!("menace-grant"),
        archived!("drix-fatemaker"),
    ];
    let sources = cases.map(|(_, source, _)| source.as_bytes());
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, check) in cases {
        let (category, assertions) = check.split_once('\n').unwrap();
        let native = run(source.as_bytes(), name, ExecutionPath::Native);
        let recipient = run(source.as_bytes(), name, ExecutionPath::PlayerView);
        if category == "illegal;" {
            let prefix = source.replace("  B block [$blocker -> $ally];\n", "");
            assert_ne!(prefix, source, "{name}: missing one-blocker action");
            for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
                let setup = run(prefix.as_bytes(), name, path);
                assert_eq!(setup.code, 0, "{name} {path:?}: {:?}", setup.output);
            }
            for result in [native, recipient] {
                assert_eq!(result.code, 1, "{name}: {:?}", result.output);
                assert_eq!(
                    String::from_utf8_lossy(&result.output).trim(),
                    "illegal_blocker",
                    "{name}"
                );
            }
        } else {
            assert_eq!(category, "legal;", "{name}");
            assert_eq!(native.code, 0, "{name}: {:?}", native.output);
            assert_eq!(recipient.code, 0, "{name}: {:?}", recipient.output);
            assert_eq!(native.output, recipient.output, "{name}");
            let observation = String::from_utf8_lossy(&native.output);
            for fact in assertions.lines().filter(|line| !line.is_empty()) {
                assert!(
                    observation.lines().any(|line| line == fact),
                    "{name}: missing {fact}\n{observation}"
                );
            }
        }
    }
}

#[test]
fn trollbred_original_adapt_and_trample_filter_agree_through_both_adapters() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "trollbred-guardian-trample-original",
        include_bytes!("testdata/trollbred-guardian-trample-original.mtg"),
        include_str!("testdata/trollbred-guardian-trample-original.check"),
    )]);
}
