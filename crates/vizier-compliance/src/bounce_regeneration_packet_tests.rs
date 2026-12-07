//! Counterexamples for the reviewed regeneration and permanent-return packet.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use std::collections::BTreeMap;

const LEAVE: &str = include_str!("../../../compliance/cases/sets/AER/leave-in-the-dust.mtg");
const EJECT: &str = include_str!("../../../compliance/cases/sets/FIN/eject.mtg");
const WIPE: &str = include_str!("../../../compliance/cases/sets/TSP/wipe-away.mtg");
const ADEPT: &str = include_str!("../../../compliance/cases/sets/UDS/temporal-adept.mtg");

fn session() -> impl FnMut(&str, &str, CaseCategory) -> String {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Leave in the Dust",
        "Eject",
        "Wipe Away",
        "Temporal Adept",
        "Mind Stone",
        "Fountain of Youth",
        "Blessed Wine",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap();
    let mut packs = BTreeMap::new();
    move |source, actions, category| {
        let header = source.split_once("actions {").unwrap().0;
        let source = format!("{header}actions {{ {actions} }}");
        let parsed = parse_input(&source, "bounce-counterexample.mtg").unwrap();
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap())
            .clone();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result = execute_fixture(
            build_fixture(&input, pack).unwrap_or_else(|error| panic!("{actions}: {error:?}")),
            &input,
        )
        .unwrap();
        assert_eq!(
            result.report.category, category,
            "{actions}: {:?}",
            result.report.diagnostic
        );
        if category == CaseCategory::Legal {
            assert!(result.report.replay_checked);
        }
        serialize_observation(&observe(&result, &input).unwrap()).unwrap()
    }
}

fn facts(output: &str, expected: &str) {
    for fact in expected.lines() {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(crate) fn catalog_target_and_split_second_restrictions() {
    let mut run = session();
    for source in [LEAVE, EJECT] {
        let output = run(
            source,
            "A cast $cantrip targeting $land;",
            CaseCategory::Illegal,
        );
        facts(&output, "$cantrip.zone = A.hand;\n$drawn.zone = A.library;");
    }
    for response in [
        "A cast \"Blessed Wine\" as $response;",
        "A activate $ability ability printed 1;",
    ] {
        let output = run(
            WIPE,
            &format!("A cast $wipe targeting $target hold; {response}"),
            CaseCategory::Illegal,
        );
        facts(
            &output,
            "$wipe.zone = stack;\n$target.zone = battlefield;\nA.life = 20;",
        );
    }
    for (source, actions) in [
        (
            ADEPT.to_owned(),
            "A activate $adept ability printed 1 targeting $target; A activate $adept ability printed 1 targeting $adept;",
        ),
        (
            ADEPT
                .replace(
                    "owner = A; controller = A; zone = battlefield;",
                    "owner = A; zone = hand;",
                )
                .replace("controlled_since = before_current_turn;", ""),
            "A cast $adept; A activate $adept ability printed 1 targeting $target;",
        ),
        (
            ADEPT.replace("blue: 6", "blue: 2, green: 1"),
            "A activate $adept ability printed 1 targeting $target;",
        ),
    ] {
        let output = run(&source, actions, CaseCategory::Illegal);
        facts(&output, "$adept.zone = battlefield;");
    }
}

pub(crate) fn cantrip_resolution_boundaries() {
    let mut run = session();
    for source in [LEAVE, EJECT] {
        let actions = source
            .split_once("actions {")
            .unwrap()
            .1
            .trim_end()
            .trim_end_matches('}');
        let output = run(source, actions, CaseCategory::Legal);
        facts(
            &output,
            "$cantrip.zone = A.graveyard;\n$fizzle.zone = A.graveyard;\n$drawn.zone = A.hand;\n$undrawn.zone = A.library;\nstack.objects = [];",
        );
    }
    let actions = WIPE
        .split_once("actions {")
        .unwrap()
        .1
        .trim_end()
        .trim_end_matches('}');
    let output = run(WIPE, actions, CaseCategory::Legal);
    facts(
        &output,
        "$device.tapped = true;\n$response.zone = A.graveyard;\nA.life = 22;\nstack.objects = [];",
    );
}
