//! Keep exact proofs for custom keyword-filtered damage effects that do
//! not have a printed card equivalent. Their public set fixtures use printed
//! combat and targeting behavior instead.

use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const BELLIGERENT_SOURCE: &str = include_str!("testdata/m15-belligerent-sliver-original.mtg");
const BELLIGERENT_CHECK: &str = include_str!("testdata/m15-belligerent-sliver-original.check");
const MONGREL_SOURCE: &str = include_str!("testdata/m15-scrapyard-mongrel-original.mtg");
const MONGREL_CHECK: &str = include_str!("testdata/m15-scrapyard-mongrel-original.check");
const SERAPH_SOURCE: &str = include_str!("testdata/m15-seraph-of-the-masses-original.mtg");
const SERAPH_CHECK: &str = include_str!("testdata/m15-seraph-of-the-masses-original.check");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Blur Sliver",
            "Groundshaker Sliver",
            "Armored Warhorse",
            "Goblin Rimerunner",
            "Armored Warhorse",
            "Crimson Kobolds",
            "Kraken Hatchling",
            "Mountain Bandit",
            "Unsummon",
            "Lure",
            "Soraya the Falconer",
            "Whippoorwill",
            "Beast Walkers",
            "Melesse Spirit",
            "Deathlace",
            "Fault Line",
            "Rover Blades",
            "Clamorous Ironclad",
            "Balduvian Bears",
            "Deputized Protester",
            "Belligerent Sliver",
            "Spinneret Sliver",
            "Kraken Hatchling",
            "Seagraf Skaab",
            "Scrapyard Mongrel",
            "Urza's Bauble",
            "Giant Octopus",
            "Smelt",
            "Seraph of the Masses",
            "Dwarven Trader",
            "Eager Cadet",
            "Lotus Petal",
            "Plummet",
        ])
        .unwrap()
    })
}

fn battlefield_objects(line: &str) -> Option<Vec<&str>> {
    let list = line
        .strip_prefix("battlefield.objects = [")?
        .strip_suffix("];")?;
    let mut objects = list
        .split(", ")
        .filter(|object| !object.is_empty())
        .collect::<Vec<_>>();
    objects.sort_unstable();
    Some(objects)
}

fn verify(source: &str, expected: &str, filename: &str) {
    let parsed = parse_input(source, filename).unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap();
        assert_eq!(result.report.category, CaseCategory::Legal, "{path:?}");
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{path:?}"
        );
        assert!(result.report.replay_checked, "{path:?}");
        assert!(
            result
                .report
                .outcomes
                .iter()
                .all(|outcome| { outcome.result() == ActionResult::Committed }),
            "{path:?}: {:?}",
            result.report
        );
        let observation = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
        for assertion in expected.lines().skip(1).filter(|line| !line.is_empty()) {
            let expected_objects = battlefield_objects(assertion);
            assert!(
                observation.lines().any(|line| {
                    line == assertion
                        || expected_objects.as_ref().is_some_and(|expected| {
                            battlefield_objects(line).as_ref() == Some(expected)
                        })
                }),
                "{path:?}: missing {assertion}\n{observation}"
            );
        }
    }
}

#[test]
fn plummet_rejects_a_ground_creature_in_the_seraph_case_on_both_boundaries() {
    let source = include_str!("../../../compliance/cases/sets/M15/seraph-of-the-masses.mtg")
        .replace("targeting $seraph hold;", "targeting $helper_1 hold;");
    let parsed = parse_input(&source, "m15-seraph-plummet-ground-near-miss.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap();
        assert_eq!(result.report.category, CaseCategory::Illegal, "{path:?}");
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{path:?}"
        );
        let (last, preceding) = result.report.outcomes.split_last().unwrap();
        assert_eq!(last.result(), ActionResult::Rejected, "{path:?}");
        assert!(
            preceding.iter().all(|outcome| {
                outcome.result() == ActionResult::Committed
                    || outcome.result() == ActionResult::Suspended
            }),
            "{path:?}: {:?}",
            result.report
        );
        assert_eq!(
            result.report.diagnostic.as_deref(),
            Some("illegal_target_decision"),
            "{path:?}: {:?}",
            result.report
        );
    }
}

#[test]
fn belligerent_sliver_original_menace_filter_is_retained_on_both_boundaries() {
    verify(
        BELLIGERENT_SOURCE,
        BELLIGERENT_CHECK,
        "m15-belligerent-sliver-original.mtg",
    );
}

#[test]
fn scrapyard_mongrel_original_trample_filter_is_retained_on_both_boundaries() {
    verify(
        MONGREL_SOURCE,
        MONGREL_CHECK,
        "m15-scrapyard-mongrel-original.mtg",
    );
}

#[test]
fn seraph_of_the_masses_original_flying_filter_is_retained_on_both_boundaries() {
    verify(
        SERAPH_SOURCE,
        SERAPH_CHECK,
        "m15-seraph-of-the-masses-original.mtg",
    );
}

#[test]
fn blur_sliver_original_haste_filter_and_tap_life_are_retained_on_both_boundaries() {
    verify(
        include_str!("testdata/m14-blur-sliver-original.mtg"),
        include_str!("testdata/m14-blur-sliver-original.check"),
        "m14-blur-sliver-original.mtg",
    );
}

#[test]
fn groundshaker_sliver_original_trample_filter_is_retained_on_both_boundaries() {
    verify(
        include_str!("testdata/m14-groundshaker-sliver-original.mtg"),
        include_str!("testdata/m14-groundshaker-sliver-original.check"),
        "m14-groundshaker-sliver-original.mtg",
    );
}

#[test]
fn deputized_protester_original_menace_filter_is_retained_on_both_boundaries() {
    verify(
        include_str!("testdata/cn2-deputized-protester-original.mtg"),
        include_str!("testdata/cn2-deputized-protester-original.check"),
        "cn2-deputized-protester-original.mtg",
    );
}

#[test]
fn goblin_rimerunner_original_haste_filter_and_expiration_are_retained_on_both_boundaries() {
    verify(
        include_str!("testdata/csp-goblin-rimerunner-original.mtg"),
        include_str!("testdata/csp-goblin-rimerunner-original.check"),
        "csp-goblin-rimerunner-original.mtg",
    );
}

#[test]
fn clamorous_ironclad_original_menace_filter_is_retained_on_both_boundaries() {
    verify(
        include_str!("testdata/dft-clamorous-ironclad-original.mtg"),
        include_str!("testdata/dft-clamorous-ironclad-original.check"),
        "dft-clamorous-ironclad-original.mtg",
    );
}

#[test]
fn rover_blades_original_double_strike_filter_is_retained_on_both_boundaries() {
    verify(
        include_str!("testdata/dft-rover-blades-original.mtg"),
        include_str!("testdata/dft-rover-blades-original.check"),
        "dft-rover-blades-original.mtg",
    );
}

#[test]
fn melesse_original_colorless_aura_and_reach_filter_are_retained_on_both_boundaries() {
    verify(
        include_str!("testdata/mir-melesse-spirit-original.mtg"),
        include_str!("testdata/mir-melesse-spirit-original.check"),
        "mir-melesse-spirit-original.mtg",
    );
}

#[test]
fn beast_walkers_original_banding_filter_is_retained_on_both_boundaries() {
    verify(
        include_str!("testdata/hml-beast-walkers-original.mtg"),
        include_str!("testdata/hml-beast-walkers-original.check"),
        "hml-beast-walkers-original.mtg",
    );
}

#[test]
fn soraya_original_noncreature_bird_selector_is_retained_on_both_boundaries() {
    verify(
        include_str!("testdata/hml-soraya-original.mtg"),
        include_str!("testdata/hml-soraya-original.check"),
        "hml-soraya-original.mtg",
    );
}
