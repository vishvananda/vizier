//! Cloak uses the issued face-down and mana-cost turn-up recipient actions.
pub(crate) const STANDALONE_RECLOAK: &str =
    include_str!("testdata/cloak-recloak-standalone-original.mtg");

#[test]
fn unprinted_standalone_recloak_keeps_the_same_object_subset() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "cloak-recloak-standalone",
        include_bytes!("testdata/cloak-recloak-standalone-original.mtg"),
        include_str!("testdata/cloak-recloak-standalone-original.check"),
    )]);
}

fn cloak_foundations_agree_through_both_player_views() {
    compare_cases(&[
        ("foundation/05-effects/cloak-hand", 0),
        ("foundation/05-effects/cloak-combat-hand", 0),
        ("foundation/05-effects/cloak-combat-counters", 0),
        ("foundation/05-effects/cloak-combat-empty-hand", 0),
        ("foundation/05-effects/cloak-combat-other-turn", 0),
        ("sets/MKM/vannifar-evolved-enigma", 0),
        ("foundation/05-effects/cloak-library-one", 0),
        ("foundation/05-effects/cloak-creature-turn-up", 0),
        ("foundation/05-effects/cloak-noncreature-cannot-turn-up", 1),
        ("foundation/05-effects/cloak-near-miss-draw", 0),
        ("foundation/05-effects/cloak-ward-paid", 0),
        ("foundation/05-effects/cloak-ward-declined", 0),
        ("foundation/05-effects/cloak-own-spell-no-ward", 0),
        ("foundation/05-effects/cloak-face-up-no-ward", 0),
    ]);
}

fn cloaked_creature_rebuilds_and_turns_up_in_both_independent_recipient_roots() {
    crate::player_view_face_down_tests::roots::turn_up_roots(
        include_str!("../../../compliance/cases/foundation/05-effects/cloak-creature-turn-up.mtg"),
        // The prefix ends with the land activations, which fill the pool that
        // the turn-up spends.
        12,
        0,
    );
}

fn cloak_inspection_short_empty_and_refused_choices_agree_through_player_view() {
    compare_cases(&[
        ("foundation/05-effects/cloak-inspected-two", 0),
        ("foundation/05-effects/cloak-inspected-empty", 0),
        ("foundation/05-effects/cloak-inspected-short", 0),
        (
            "foundation/05-effects/cloak-inspected-rejects-uninspected",
            1,
        ),
        ("foundation/05-effects/cloak-inspected-rejects-duplicate", 1),
        ("foundation/05-effects/cloak-library-two", 0),
        ("sets/MKM/hide-in-plain-sight", 0),
    ]);
}

// Unlike publication, focused tests can compile these canonical Oracle inputs
// before all of the assignment's other exemplars have been implemented.
fn compare_cases(cases: &[(&str, u8)]) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = cases
        .iter()
        .map(|(name, code)| {
            let path = root.join(format!("compliance/cases/{name}.mtg"));
            (
                name,
                std::fs::read(&path).unwrap(),
                std::fs::read_to_string(path.with_extension("check")).unwrap(),
                *code,
            )
        })
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _, _)| source.as_slice())
        .collect::<Vec<_>>();
    let oracle = include_str!("cloak_oracle_test_sources.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    for (name, source, expected, code) in cases {
        let mut observations = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = run(&source, name, path);
            let output = String::from_utf8(result.output).unwrap();
            assert_eq!(result.code, code, "{name} {path:?}: {output}");
            if code == 0 {
                for assertion in expected
                    .lines()
                    .filter(|line| !line.is_empty() && *line != "legal;")
                {
                    assert!(
                        output.lines().any(|line| line == assertion),
                        "{name} {path:?}: missing {assertion}\n{output}"
                    );
                }
            }
            observations.push(output);
        }
        if code == 0 {
            assert_eq!(observations[0], observations[1], "{name}");
        }
    }
}

pub(crate) fn assert_cloak_recipient_contract() {
    crate::player_view_face_down_tests::roots::cloak_choices::assert_pending_roots();
    cloak_recloak_cases_agree();
    cloak_pile_cases_agree();
    cloak_foundations_agree_through_both_player_views();
    cloaked_creature_rebuilds_and_turns_up_in_both_independent_recipient_roots();
    cloak_inspection_short_empty_and_refused_choices_agree_through_player_view();
}

fn cloak_pile_cases_agree() {
    compare_cases(&[
        ("foundation/05-effects/cloak-target-and-library", 0),
        ("foundation/05-effects/cloak-target-empty-library", 0),
        ("foundation/05-effects/cloak-target-wrong-owner", 1),
        ("sets/ACR/become-anonymous", 0),
    ]);
}

fn cloak_recloak_cases_agree() {
    compare_cases(&[
        ("foundation/05-effects/cloak-forced-creature", 0),
        ("foundation/05-effects/cloak-forced-land", 0),
        ("foundation/05-effects/cloak-forced-instant", 0),
        ("foundation/05-effects/cloak-recloak-rejects-duplicate", 1),
        ("foundation/05-effects/cloak-recloak-rejects-opponent", 1),
        ("foundation/05-effects/cloak-recloak-rejects-hidden", 1),
        ("foundation/05-effects/cloak-recloak-rejects-plain", 1),
        ("foundation/05-effects/cloak-recloak-both", 0),
        ("foundation/05-effects/cloak-recloak-first", 0),
        ("foundation/05-effects/cloak-recloak-second", 0),
        ("foundation/05-effects/cloak-recloak-zero", 0),
        ("sets/MKM/expose-the-culprit", 0),
    ]);
}
