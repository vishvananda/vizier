//! Execute the registered source-excluding damage proofs independently of set compilation.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

#[test]
fn entry_other_damage_foundations_execute_natively_and_through_recipients() {
    let compiler = CasePackCompiler::new().unwrap();
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/05-effects"
    ));
    for slug in [
        "entry-other-creature-damage-1",
        "entry-other-creature-damage-3",
        "entry-other-creature-damage-4",
        "entry-other-creature-damage-near-miss",
        "entry-energy-other-damage-pay-one",
        "entry-energy-other-damage-pay-all",
        "entry-energy-other-damage-prior-energy",
        "entry-energy-other-damage-declined",
        "entry-energy-other-damage-source-leaves",
        "entry-energy-other-damage-near-miss",
        "entry-energy-other-damage-reject-zero",
        "entry-energy-other-damage-reject-excess",
    ] {
        let path = root.join(format!("{slug}.mtg"));
        let source = std::fs::read_to_string(&path).unwrap();
        let expected = std::fs::read_to_string(path.with_extension("check")).unwrap();
        assert_case(&compiler, &source, &expected, path.to_str().unwrap());
    }
}

#[test]
fn fixed_entry_other_damage_exemplars_execute_natively_and_through_recipients() {
    let oracle =
        include_str!("../../../fixtures/cards/foundation/entry-other-damage-exemplars.jsonl")
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Chaos Maw",
            "Raging Swordtooth",
            "Crater Hellion",
            "Territorial Aetherkite",
            "Staunch Shieldmate",
            "Fervor",
            "Devoted Hero",
            "Dwarven Trader",
            "Aegis Turtle",
            "Ageless Guardian",
            "Cathodion",
            "Mountain",
        ],
        &oracle,
    )
    .unwrap();
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets"
    ));
    for slug in [
        "HOU/chaos-maw",
        "XLN/raging-swordtooth",
        "USG/crater-hellion",
        "DRC/territorial-aetherkite",
    ] {
        let path = root.join(format!("{slug}.mtg"));
        let source = std::fs::read_to_string(&path).unwrap();
        let expected = std::fs::read_to_string(path.with_extension("check")).unwrap();
        assert_case(&compiler, &source, &expected, path.to_str().unwrap());
    }
}

fn assert_case(compiler: &CasePackCompiler, source: &str, expected: &str, slug: &str) {
    let parsed = parse_input(source, slug).unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let executed =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap_or_else(|error| panic!("{slug} {path:?}: {error:?}"));
        let category = if expected.starts_with("illegal;") {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
        };
        assert_eq!(
            executed.report.category, category,
            "{slug} {path:?}: {:?}",
            executed.report
        );
        if category == CaseCategory::Illegal {
            continue;
        }
        assert!(executed.report.replay_checked);
        let text = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
        for assertion in expected
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            assert!(
                if let Some(field) = assertion.strip_suffix(" = absent;") {
                    !text
                        .lines()
                        .any(|line| line.starts_with(&format!("{field} = ")))
                } else {
                    text.lines().any(|line| line == assertion)
                },
                "{slug} {path:?}: missing {assertion}\n{text}"
            );
        }
        observations.push(text);
    }
    if observations.len() == 2 {
        assert_eq!(observations[0], observations[1], "{slug}");
    }
}
