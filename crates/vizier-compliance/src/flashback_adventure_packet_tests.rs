//! Counterexamples retain the assigned catalog cards and their Oracle compiler.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const OIL: &str = include_str!("../../../compliance/cases/sets/DKA/burning-oil.mtg");
const GIFT: &str =
    include_str!("testdata/sets-ELD-faerie-guidemother-gift-of-the-fae-mutation.mtg");
const PARRY: &str =
    include_str!("../../../compliance/cases/sets/WOE/obyra-s-attendants-desperate-parry.mtg");

fn run(source: &str, body: &str, category: CaseCategory) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Burning Oil",
            "Faerie Guidemother // Gift of the Fae",
            "Obyra's Attendants // Desperate Parry",
            "Fault Line",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let prefix = source.split_once("actions {").unwrap().0;
    let source = format!("{prefix}actions {{ {body} }}");
    let parsed = parse_input(&source, "flashback-adventure-counterexample.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(result.report.category, category, "{:?}", result.report);
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    if category == CaseCategory::Illegal {
        assert_eq!(
            result.report.diagnostic.as_deref(),
            Some("no_legal_targets")
        );
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
    } else {
        assert!(result.report.replay_checked);
    }
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

pub(crate) fn burning_oil_rejects_idle_creatures_and_players() {
    for target in ["$attacker", "B"] {
        let body = format!("A cast $oil targeting {target};");
        facts(
            &run(OIL, &body, CaseCategory::Illegal),
            &[
                "$oil.zone = A.hand;",
                "$attacker.damage = 0;",
                "B.life = 20;",
            ],
        );
    }
}

pub(crate) fn desperate_parry_exiles_and_its_power_reduction_expires() {
    let source = PARRY.replace(
        "state {",
        "state {\n turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }\n priority { holder = A; started_with = A; passed = []; }",
    );
    let cast =
        "A cast $attendants choosing { mode_group 1 = [mode 2]; target_group 1 = [$victim]; };";
    facts(
        &run(&source, cast, CaseCategory::Legal),
        &[
            "$attendants.zone = exile;",
            "$victim.power = 2;",
            "$victim.toughness = 5;",
        ],
    );
    facts(
        &run(
            &source,
            &format!("{cast} A pass priority; B pass priority;"),
            CaseCategory::Legal,
        ),
        &[
            "$attendants.zone = exile;",
            "$victim.power = 6;",
            "$victim.toughness = 5;",
            "turn.number = 3;",
        ],
    );
}

pub(crate) fn gift_of_the_fae_exiles_and_both_grants_expire() {
    let source = GIFT.replace(
        "state {",
        "state {\n turn { number = 2; active = A; phase = postcombat_main; step = none; upcoming = [B, A]; }\n priority { holder = A; started_with = A; passed = []; }\n card \"Mountain\" as $mountain_one { owner = B; zone = battlefield; }\n card \"Mountain\" as $mountain_two { owner = B; zone = battlefield; }\n card \"Mountain\" as $mountain_three { owner = B; zone = battlefield; }",
    );
    let cast = "A cast $faerie choosing { mode_group 1 = [mode 2]; target_group 1 = [$ally]; };";
    let damage = r#"cast "Fault Line" as $damage choosing { variable x = 1; };"#;
    facts(
        &run(&source, &format!("{cast} A {damage}"), CaseCategory::Legal),
        &[
            "$faerie.zone = exile;",
            "$ally.power = 4;",
            "$ally.toughness = 4;",
            "$ally.damage = 0;",
            "$ground.damage = 1;",
        ],
    );
    facts(
        &run(
            &source,
            &format!(
                "{cast} A pass priority; B pass priority; A pass priority; B pass priority; B {damage}"
            ),
            CaseCategory::Legal,
        ),
        &[
            "$faerie.zone = exile;",
            "$ally.power = 2;",
            "$ally.toughness = 3;",
            "$ally.damage = 1;",
            "$ground.damage = 1;",
            "turn.number = 3;",
        ],
    );
}
