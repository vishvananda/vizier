//! These cards compose existing entry choices, mana, cycling and hexproof.
//! Owners: `compiler_chosen_player`, `compiler_mana_chosen_color{,_choice}`,
//! `chosen_color_mana` and ordinary target filtering. Positive set cases and
//! their negative variants below exercise the existing shapes locally through
//! both recipients; unified integration recipient admission remains unverified.

use crate::ExecutionPath;

const NIGHT: &str = include_str!("../../../compliance/cases/sets/DFT/night-market.mtg");
const LAIR: &str = include_str!("../../../compliance/cases/sets/DSK/valgavoth-s-lair.mtg");
const GROVE: &str = include_str!("../../../compliance/cases/sets/JMP/thriving-grove.mtg");
const HEATH: &str = include_str!("../../../compliance/cases/sets/JMP/thriving-heath.mtg");
const ISLE: &str = include_str!("../../../compliance/cases/sets/JMP/thriving-isle.mtg");
const MOOR: &str = include_str!("../../../compliance/cases/sets/JMP/thriving-moor.mtg");

fn with_actions(source: &str, actions: &str) -> String {
    let (setup, _) = source.split_once("actions {").unwrap();
    format!("{setup}actions {{ {actions} }}")
}

fn run_cases(cases: &[(String, u8, &[&str])]) {
    let sources = cases
        .iter()
        .map(|(source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (index, (source, expected, facts)) in cases.iter().enumerate() {
        let mut observations = Vec::new();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute(source.as_bytes(), "chosen-color-land-review", path);
            let output = String::from_utf8(result.output).unwrap();
            assert_eq!(result.code, *expected, "case {index}, {path:?}: {output}");
            for fact in *facts {
                assert!(
                    output.contains(fact),
                    "case {index}, {path:?}: missing {fact}: {output}"
                );
            }
            observations.push(output);
        }
        if *expected == 0 {
            assert_eq!(observations[0], observations[1], "case {index}");
        }
    }
}

#[test]
fn chosen_color_lands_match_their_cases_through_both_recipients() {
    let cases = [
        (
            NIGHT,
            include_str!("../../../compliance/cases/sets/DFT/night-market.check"),
        ),
        (
            LAIR,
            include_str!("../../../compliance/cases/sets/DSK/valgavoth-s-lair.check"),
        ),
        (
            GROVE,
            include_str!("../../../compliance/cases/sets/JMP/thriving-grove.check"),
        ),
        (
            HEATH,
            include_str!("../../../compliance/cases/sets/JMP/thriving-heath.check"),
        ),
        (
            ISLE,
            include_str!("../../../compliance/cases/sets/JMP/thriving-isle.check"),
        ),
        (
            MOOR,
            include_str!("../../../compliance/cases/sets/JMP/thriving-moor.check"),
        ),
    ];
    let facts = cases.map(|(_, check)| {
        check
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
            .collect::<Vec<_>>()
    });
    let runs = cases
        .iter()
        .zip(&facts)
        .map(|((source, _), facts)| ((*source).to_owned(), 0, facts.as_slice()))
        .collect::<Vec<_>>();
    run_cases(&runs);
}

#[test]
fn thriving_lands_refuse_each_excluded_color() {
    let cases = [(GROVE, 5), (HEATH, 1), (ISLE, 2), (MOOR, 3)].map(|(source, excluded)| {
        (
            with_actions(
                source,
                &format!("A play $entered; A choose for $entered choice 0 = {excluded};"),
            ),
            1,
            &[][..],
        )
    });
    run_cases(&cases);
}

#[test]
fn lair_hexproof_and_night_market_cycling_cost_are_enforced() {
    let lair = LAIR.replace("state {", "state { mana B = { blue: 1 };");
    run_cases(&[
        (
            with_actions(
                &lair,
                "A play $entered; A choose for $entered choice 0 = 1; A pass priority; B cast \"Twiddle\" as $hostile targeting $entered;",
            ),
            1,
            &[],
        ),
        (
            with_actions(
                &NIGHT.replace("blue: 1, colorless: 3", "blue: 0, colorless: 2"),
                "A activate $cycler ability printed 4;",
            ),
            1,
            &[],
        ),
        (
            with_actions(
                NIGHT,
                "A play $entered; A choose for $entered choice 0 = 1; A activate $entered ability printed 3;",
            ),
            1,
            &[],
        ),
    ]);
}

/// Prismatic Lace selects nonempty color sets for a locked permanent target.
#[test]
fn prismatic_lace_color_sets_and_target_departure_match_both_recipients() {
    const SOURCE: &str = include_str!("../../../fixtures/cards/foundation-prismatic-lace.jsonl");
    let oracle: vizier_content_magic::CardSource = serde_json::from_str(SOURCE).unwrap();
    let single = include_str!(
        "../../../compliance/cases/foundation/05-effects/prismatic-lace-color-set.mtg"
    );
    let multi = single.replace(
        "  A choose for $lace choice 0 = false;",
        "  A choose for $lace choice 0 = true;\n  A choose for $lace choice 0 = 4;\n  A choose for $lace choice 0 = false;",
    );
    let departing = single
        .replace(
            "  mana A = { blue: 1 };",
            "  card oracle \"4457ed35-7c10-48c8-9776-456485fdf070\" as $bolt { owner = B; zone = hand; }\n  mana A = { blue: 1 };\n  mana B = { red: 1 };",
        )
        .replace(
            "  A cast $lace targeting $target;\n  A choose for $lace choice 0 = 2;\n  A choose for $lace choice 0 = false;",
            "  A cast $lace targeting $target hold;\n  A pass priority;\n  B cast $bolt targeting $target;",
        );
    let sources = [single.as_bytes(), multi.as_bytes(), departing.as_bytes()];
    let mut execute = crate::adapter::fixture_session_for_sources_with_oracle(&sources, &[oracle])
        .expect("compile the exact Prismatic Lace source");
    for (label, source, fact) in [
        ("one color", single, "$target.colors = [blue];"),
        (
            "two colors",
            multi.as_str(),
            "$target.colors = [blue, red];",
        ),
        (
            "target left",
            departing.as_str(),
            "$target.zone = B.graveyard;",
        ),
    ] {
        let native = execute(source.as_bytes(), label, ExecutionPath::Native);
        let recipient = execute(source.as_bytes(), label, ExecutionPath::PlayerView);
        assert_eq!(native.code, 0, "{label}: {:?}", native.output);
        assert_eq!(recipient.code, 0, "{label}: {:?}", recipient.output);
        assert_eq!(native.output, recipient.output, "{label}");
        let observed = String::from_utf8_lossy(&native.output);
        assert!(observed.contains(fact), "{label}: {observed}");
        assert!(
            observed.contains("$lace.zone = A.graveyard;"),
            "{label}: {observed}"
        );
    }
}
