//! Review: the packet composes existing typed pump/keyword contributions,
//! `ReorderRegionTop`, activated costs and entry triggers. Owners are
//! `compiler_pump_scry`, `compiler_continuous_effect`, `game/library_top_scry` and
//! the shared target/payment evaluators. The eight set cases prove positive
//! choices and combat; the tests below prove target and cost refusals, and
//! `foundation.effects.pump_keyword_scry_expires` proves cleanup after scry.
//! No representation changes. Recipient support remains unverified on this
//! lane; these native execution and replay tests do not prove `PlayerView` admission.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

const BELLOW: &str = include_str!("../../../compliance/cases/sets/DMU/furious-bellow.mtg");
const STANCE: &str = include_str!("../../../compliance/cases/sets/TMT/hamato-guardian-stance.mtg");
const SPRINT: &str = include_str!("../../../compliance/cases/sets/WAR/samut-s-sprint.mtg");
const AUTOMATON: &str = include_str!("../../../compliance/cases/sets/AER/watchful-automaton.mtg");
const TURTLE: &str = include_str!("../../../compliance/cases/sets/DMU/tidepool-turtle.mtg");
const STARFISH: &str = include_str!("../../../compliance/cases/sets/JOU/sigiled-starfish.mtg");
const LANTERN: &str = include_str!("../../../compliance/cases/sets/OGW/seer-s-lantern.mtg");

fn run(source: &str, actions: &str, category: CaseCategory) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Furious Bellow",
            "Air Elemental",
            "Balduvian Bears",
            "Squall Line",
            "Urza's Bauble",
            "Hamato Guardian Stance",
            "Gloomwidow",
            "Samut's Sprint",
            "Watchful Automaton",
            "Tidepool Turtle",
            "Sigiled Starfish",
            "Seer's Lantern",
            "Murder",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let header = source.split_once("actions {").unwrap().0;
    let source = format!("{header}actions {{ {actions} }}");
    let parsed = parse_input(&source, "pump-scry-counterexample.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(executed.report.category, category, "{:?}", executed.report);
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    if category == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
    }
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

fn facts(output: &str, expected: &str) {
    for fact in expected.lines() {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(crate) fn illegal_and_departing_targets_prevent_scry() {
    for (source, setup) in [
        (BELLOW, ""),
        (STANCE, ""),
        (SPRINT, "A cast $target_bottom;"),
    ] {
        let output = run(
            source,
            &format!("{setup} A cast $spell_bottom targeting A;"),
            CaseCategory::Illegal,
        );
        facts(
            &output,
            "$spell_bottom.zone = A.hand;\nA.library.objects = [$bottom, $first];",
        );
        let source = source.replace("state {", "state {\n  mana B = { black: 2, colorless: 1 };");
        let output = run(
            &source,
            &format!(
                "{setup} A cast $spell_bottom targeting $target_bottom hold; A pass priority; B cast \"Murder\" as $removal targeting $target_bottom;"
            ),
            CaseCategory::Legal,
        );
        facts(
            &output,
            "$spell_bottom.zone = A.graveyard;\n$target_bottom.zone = A.graveyard;\nA.library.objects = [$bottom, $first];\nstack.objects = [];",
        );
    }
}

pub(crate) fn scry_activations_require_colored_generic_and_tap_costs() {
    for source in [AUTOMATON, TURTLE] {
        for mana in ["blue: 0, colorless: 3", "blue: 1, colorless: 1"] {
            let source = source.replace("blue: 2, colorless: 4", mana);
            let output = run(
                &source,
                "A activate $source ability printed 1;",
                CaseCategory::Illegal,
            );
            facts(
                &output,
                "$source.tapped = false;\nA.library.objects = [$bottom, $first, $second];",
            );
        }
    }
    for (source, alias, ability) in [(STARFISH, "bottom_source", 1), (LANTERN, "scry_bottom", 2)] {
        let output = run(
            source,
            &format!(
                "A activate ${alias} ability printed {ability}; A choose for ${alias} choice 0 = []; A activate ${alias} ability printed {ability};"
            ),
            CaseCategory::Illegal,
        );
        facts(
            &output,
            &format!("${alias}.tapped = true;\nA.library.objects = [$bottom, $first, $second];"),
        );
    }
    let source = STARFISH.replace("state {", "state { mana A = { blue: 2 };").replace(
        "as $bottom_source { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }",
        "as $bottom_source { owner = A; controller = A; zone = A.hand; }",
    );
    let output = run(
        &source,
        "A cast $bottom_source; A activate $bottom_source ability printed 1;",
        CaseCategory::Illegal,
    );
    facts(
        &output,
        "$bottom_source.zone = battlefield;\n$bottom_source.tapped = false;\nA.library.objects = [$bottom, $first, $second];",
    );
}

pub(crate) fn pump_keyword_scry_foundation_expires_and_replays() {
    let source = include_str!(
        "../../../compliance/cases/foundation/05-effects/pump-keyword-scry-expires.mtg"
    );
    let expected = include_str!(
        "../../../compliance/cases/foundation/05-effects/pump-keyword-scry-expires.check"
    );
    let actions = source
        .split_once("actions {")
        .unwrap()
        .1
        .rsplit_once('}')
        .unwrap()
        .0;
    let output = run(source, actions, CaseCategory::Legal);
    facts(
        &output,
        expected.strip_prefix("legal;\n").unwrap().trim_end(),
    );
}
