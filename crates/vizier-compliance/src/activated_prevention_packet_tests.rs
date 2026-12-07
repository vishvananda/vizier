//! Counterexamples use the catalog cards from the canonical cases, never local
//! replacements for their Oracle abilities.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

fn fixture_session() -> impl FnMut(&[u8], &str) -> crate::AdapterResult {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Master Healer",
        "Serra Paladin",
        "Abuna Acolyte",
        "Samite Archer",
        "Squee's Toy",
        "Lux Cannon",
        "Aysen Bureaucrats",
        "Aphetto Alchemist",
        "Barrage of Expendables",
        "Eager Cadet",
        "Glorious Anthem",
        "Spikeshot Elder",
        "Urza's Bauble",
        "Voltaic Key",
        "Wall of Tanglecord",
        "Wastes",
        "Mountain",
        "Island",
        "Plains",
        "Swamp",
        "Forest",
    ])
    .expect("canonical Oracle cards");
    let mut packs = std::collections::BTreeMap::new();
    move |source, name| {
        let parsed = parse_input(std::str::from_utf8(source).unwrap(), name).expect("parse");
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).expect("compile overlay"))
            .clone();
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let fixture = build_fixture(&input, pack).expect("fixture");
        let result = execute_fixture(fixture, &input).expect("execute");
        // A rejected final action must not hide a failure of an earlier setup.
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{name}: {:?}",
            result.report
        );
        if result.report.category == CaseCategory::Illegal {
            assert!(
                result.report.outcomes[..input.actions.len() - 1]
                    .iter()
                    .all(|outcome| outcome.result()
                        == vizier_protocol::vizier::test::compliance::v1::ActionResult::Committed)
            );
        }
        let code = u8::from(result.report.category == CaseCategory::Illegal);
        let output = if code == 0 {
            assert!(result.report.replay_checked);
            serialize_observation(&observe(&result, &input).expect("observe")).expect("serialize")
        } else {
            result.report.diagnostic.unwrap_or_default()
        };
        crate::AdapterResult {
            code,
            output: output.into_bytes(),
        }
    }
}

pub(crate) fn assert_catalog_activation_contracts() {
    let mut run = fixture_session();
    artifact_creature_prevention_requires_both_types(&mut run);
    creature_prevention_rejects_players_and_noncreatures(&mut run);
    power_limited_tap_rejects_oversized_creatures_and_players(&mut run);
    counter_paid_destruction_rejects_two_counters(&mut run);
    vigilance_requires_two_white_mana_and_a_creature(&mut run);
    targeted_vigilance_expires_at_cleanup(&mut run);
    targeted_shield_retains_unused_amount_on_its_creature(&mut run);
    healer_pays_tap_cost(&mut run);
    paladin_pays_tap_cost(&mut run);
    acolyte_pays_tap_cost(&mut run);
    archer_pays_tap_cost(&mut run);
    toy_pays_tap_cost(&mut run);
    cannon_pays_tap_cost(&mut run);
    bureaucrats_pays_tap_cost(&mut run);
}

const HEALER: &str = include_str!("testdata/sets-UDS-master-healer-mutation.mtg");
const PALADIN: &str = include_str!("testdata/sets-HML-serra-paladin-mutation.mtg");
const ACOLYTE: &str = include_str!("../../../compliance/cases/sets/SOM/abuna-acolyte.mtg");
const ARCHER: &str = include_str!("../../../compliance/cases/sets/INV/samite-archer.mtg");
const TOY: &str = include_str!("testdata/sets-TMP-squee-s-toy-mutation.mtg");
const CANNON: &str = include_str!("../../../compliance/cases/sets/SOM/lux-cannon.mtg");
const BUREAUCRATS: &str = include_str!("testdata/sets-HML-aysen-bureaucrats-mutation.mtg");

fn with_actions(source: &str, actions: &str) -> String {
    let header = source.split_once("actions {").expect("canonical actions").0;
    format!("{header}actions {{ {actions} }}")
}

fn assert_result(result: &crate::AdapterResult, code: u8) -> String {
    let output = String::from_utf8_lossy(&result.output).into_owned();
    assert_eq!(result.code, code, "{output}");
    output
}

fn artifact_creature_prevention_requires_both_types(
    run: &mut impl FnMut(&[u8], &str) -> crate::AdapterResult,
) {
    let setup = ACOLYTE.replace(
        "state {",
        "state {\n  card \"Urza's Bauble\" as $noncreature { owner = A; controller = A; zone = battlefield; }",
    );
    for (target, code) in [
        ("$artifact_creature", 0),
        ("$acolyte", 1),
        ("$noncreature", 1),
        ("A", 1),
    ] {
        let source = with_actions(
            &setup,
            &format!("A activate $acolyte ability printed 2 targeting {target};"),
        );
        assert_result(
            &run(source.as_bytes(), "artifact-creature-target.mtg"),
            code,
        );
    }
}

fn creature_prevention_rejects_players_and_noncreatures(
    run: &mut impl FnMut(&[u8], &str) -> crate::AdapterResult,
) {
    let setup = TOY.replace(
        "state {",
        "state {\n  card \"Urza's Bauble\" as $noncreature { owner = A; controller = A; zone = battlefield; }",
    );
    for (target, code) in [("$creature", 0), ("A", 1), ("$noncreature", 1)] {
        let source = with_actions(
            &setup,
            &format!("A activate $toy ability printed 1 targeting {target};"),
        );
        assert_result(&run(source.as_bytes(), "creature-target.mtg"), code);
    }
}

fn power_limited_tap_rejects_oversized_creatures_and_players(
    run: &mut impl FnMut(&[u8], &str) -> crate::AdapterResult,
) {
    for (target, code) in [("$limit_creature", 0), ("$larger_creature", 1), ("B", 1)] {
        let source = with_actions(
            BUREAUCRATS,
            &format!("A activate $bureaucrats ability printed 1 targeting {target};"),
        );
        assert_result(&run(source.as_bytes(), "power-limited-tap.mtg"), code);
    }
}

fn counter_paid_destruction_rejects_two_counters(
    run: &mut impl FnMut(&[u8], &str) -> crate::AdapterResult,
) {
    let prefix = "A activate $cannon ability printed 1;
        A activate $first_untapper ability printed 1 targeting $cannon;
        A activate $cannon ability printed 1;
        A activate $second_untapper ability printed 1 targeting $cannon;";
    let source = with_actions(CANNON, prefix);
    let output = assert_result(&run(source.as_bytes(), "two-counters.mtg"), 0);
    assert!(
        output.contains("$cannon.counter[\"charge\"] = 2;"),
        "{output}"
    );
    let source = with_actions(
        CANNON,
        &format!("{prefix} A activate $cannon ability printed 2 targeting $permanent;"),
    );
    assert_result(&run(source.as_bytes(), "insufficient-counters.mtg"), 1);
}

fn vigilance_requires_two_white_mana_and_a_creature(
    run: &mut impl FnMut(&[u8], &str) -> crate::AdapterResult,
) {
    let source = with_actions(
        PALADIN,
        "A activate $paladin ability printed 2 targeting $attacker;",
    );
    assert_result(&run(source.as_bytes(), "vigilance.mtg"), 0);
    let wrong_mana = source.replace("white: 2, colorless: 1", "white: 1, colorless: 2");
    assert_result(&run(wrong_mana.as_bytes(), "vigilance-wrong-mana.mtg"), 1);
    for target in ["A", "$pinger"] {
        let invalid = with_actions(
            PALADIN,
            &format!("A activate $paladin ability printed 2 targeting {target};"),
        );
        assert_result(&run(invalid.as_bytes(), "vigilance-wrong-target.mtg"), 1);
    }
}

fn targeted_vigilance_expires_at_cleanup(
    run: &mut impl FnMut(&[u8], &str) -> crate::AdapterResult,
) {
    let source = PALADIN
        .replace(
            "active = A; phase = precombat_main; step = none; upcoming = [B, A]",
            "active = B; phase = ending; step = end; upcoming = [A, B]",
        )
        .replace("mana A =", "mana B =")
        .replace(
            "card \"Serra Paladin\" as $paladin {\n    owner = A; controller = A;",
            "card \"Serra Paladin\" as $paladin {\n    owner = B; controller = B;",
        )
        .replace(
            "  player A { life = 20; }",
            "  player A { life = 20; }\n  card \"Island\" as $draw { owner = A; zone = library; }",
        )
        .replace(
            "holder = A; started_with = A",
            "holder = B; started_with = B",
        );
    let source = with_actions(
        &source,
        "B activate $paladin ability printed 2 targeting $attacker;
        B pass priority; A pass priority; A attack [$attacker] at B hold;",
    );
    let output = assert_result(&run(source.as_bytes(), "vigilance-cleanup.mtg"), 0);
    assert!(output.contains("$attacker.tapped = true;"), "{output}");
}

fn targeted_shield_retains_unused_amount_on_its_creature(
    run: &mut impl FnMut(&[u8], &str) -> crate::AdapterResult,
) {
    let source = with_actions(
        HEALER,
        "A activate $second_healer ability printed 1 targeting $creature;
        A activate $pinger ability printed 1 targeting $creature;
        A activate $pinger ability printed 1 targeting $creature;",
    );
    let output = assert_result(&run(source.as_bytes(), "creature-shield.mtg"), 0);
    assert!(output.contains("$creature.damage = 2;"), "{output}");
}

macro_rules! tap_cost_case {
    ($name:ident, $source:ident, $activation:literal) => {
        fn $name(run: &mut impl FnMut(&[u8], &str) -> crate::AdapterResult) {
            let source = with_actions($source, $activation);
            assert_result(&run(source.as_bytes(), "tap-once.mtg"), 0);
            let repeated = with_actions($source, concat!($activation, $activation));
            assert_result(&run(repeated.as_bytes(), "tap-twice.mtg"), 1);
        }
    };
}

tap_cost_case!(
    healer_pays_tap_cost,
    HEALER,
    "A activate $healer ability printed 1 targeting A;"
);
tap_cost_case!(
    paladin_pays_tap_cost,
    PALADIN,
    "A activate $paladin ability printed 1 targeting A;"
);
tap_cost_case!(
    acolyte_pays_tap_cost,
    ACOLYTE,
    "A activate $acolyte ability printed 1 targeting A;"
);
tap_cost_case!(
    archer_pays_tap_cost,
    ARCHER,
    "A activate $archer ability printed 2 targeting B;"
);
tap_cost_case!(
    toy_pays_tap_cost,
    TOY,
    "A activate $toy ability printed 1 targeting $creature;"
);
tap_cost_case!(
    cannon_pays_tap_cost,
    CANNON,
    "A activate $cannon ability printed 1;"
);
tap_cost_case!(
    bureaucrats_pays_tap_cost,
    BUREAUCRATS,
    "A activate $bureaucrats ability printed 1 targeting $limit_creature;"
);
