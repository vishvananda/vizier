//! Catalog-card counterexamples and a reusable duration witness.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const GUARDIAN: &str = include_str!("../../../compliance/cases/sets/DFT/greenbelt-guardian.mtg");
const SCRAPPER: &str = include_str!("../../../compliance/cases/sets/HOU/khenra-scrapper.mtg");
const TRAMPLE_EXPIRATION: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/target-trample-expires-at-cleanup.mtg"
);

fn with_actions(source: &str, actions: &str) -> String {
    let header = source.split_once("actions {").unwrap().0;
    format!("{header}actions {{ {actions} }}")
}

fn run(compiler: &CasePackCompiler, source: &str, category: CaseCategory) -> String {
    let parsed = parse_input(source, "exert-exhaust.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(result.report.category, category, "{:?}", result.report);
    // An earlier setup rejection cannot establish the intended counterexample.
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    let (last, earlier) = result.report.outcomes.split_last().unwrap();
    assert!(
        earlier
            .iter()
            .all(|outcome| outcome.result() != ActionResult::Rejected)
    );
    assert_eq!(
        last.result(),
        if category == CaseCategory::Illegal {
            ActionResult::Rejected
        } else {
            assert!(result.report.replay_checked);
            ActionResult::Committed
        }
    );
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

pub(crate) fn targeted_trample_expires_before_second_combat_damage() {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Greenbelt Guardian",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap();
    let output = run(&compiler, TRAMPLE_EXPIRATION, CaseCategory::Legal);
    assert!(output.contains("$first.zone = B.graveyard;"), "{output}");
    assert!(output.contains("$second.zone = B.graveyard;"), "{output}");
    assert!(output.contains("B.life = 19;"), "{output}");
}

pub(crate) fn guardian_exhaust_restriction_costs_and_unrestricted_trample_targets() {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Greenbelt Guardian",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap();
    let repeated = with_actions(
        GUARDIAN,
        "A activate $guardian ability printed 2; A activate $guardian ability printed 2;",
    );
    let output = run(&compiler, &repeated, CaseCategory::Illegal);
    assert!(
        output.contains("$guardian.counter[\"+1/+1\"] = 3;"),
        "{output}"
    );
    for target in ["$guardian", "$attacker", "$blocker"] {
        let source = with_actions(
            GUARDIAN,
            &format!("A activate $guardian ability printed 1 targeting {target};"),
        );
        run(&compiler, &source, CaseCategory::Legal);
    }
    let player = with_actions(
        GUARDIAN,
        "A activate $guardian ability printed 1 targeting B;",
    );
    run(&compiler, &player, CaseCategory::Illegal);
    for activation in [
        "A activate $guardian ability printed 1 targeting $attacker;",
        "A activate $guardian ability printed 2;",
    ] {
        let source =
            with_actions(GUARDIAN, activation).replace("colorless: 6, green: 4", "colorless: 10");
        run(&compiler, &source, CaseCategory::Illegal);
    }
    let short = with_actions(GUARDIAN, "A activate $guardian ability printed 2;")
        .replace("colorless: 6, green: 4", "colorless: 2, green: 1");
    run(&compiler, &short, CaseCategory::Illegal);
}

pub(crate) fn scrapper_declines_exert_and_rejects_single_menace_blocker() {
    let compiler = CasePackCompiler::for_named_cards(&["Khenra Scrapper"]).unwrap();
    let source = with_actions(
        SCRAPPER,
        "A attack [$subject] at B hold;
         A choose for $subject choice 0 = [];
         B block [$first -> $subject];",
    );
    let output = run(&compiler, &source, CaseCategory::Illegal);
    assert!(output.contains("$subject.power = 2;"), "{output}");
    assert!(output.contains("$subject.toughness = 3;"), "{output}");
}
