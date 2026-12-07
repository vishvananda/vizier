//! Counterexamples use the assigned cards, including their shared Oracle compiler.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

const CARDS: [(&str, &str, &str, &str); 7] = [
    (
        "Pressure Point",
        include_str!("testdata/sets-FRF-pressure-point-mutation.mtg"),
        "A",
        "$target",
    ),
    (
        "Captain's Defense",
        include_str!("testdata/sets-MSC-captain-s-defense-mutation.mtg"),
        "A",
        "$target",
    ),
    (
        "Gallantry",
        include_str!("testdata/sets-TMP-gallantry-mutation.mtg"),
        "A",
        "$target",
    ),
    (
        "Enter the Enigma",
        include_str!("testdata/sets-DSK-enter-the-enigma-mutation.mtg"),
        "A",
        "$attacker",
    ),
    (
        "Touch of Invisibility",
        include_str!("testdata/sets-ODY-touch-of-invisibility-mutation.mtg"),
        "A",
        "$attacker",
    ),
    (
        "Leap",
        include_str!("testdata/sets-STH-leap-mutation.mtg"),
        "B",
        "$blocker",
    ),
    (
        "Cloak of Feathers",
        include_str!("testdata/sets-POR-cloak-of-feathers-mutation.mtg"),
        "B",
        "$blocker",
    ),
];

fn session() -> impl FnMut(&str, &str, CaseCategory) -> String {
    let names = CARDS
        .iter()
        .map(|entry| entry.0)
        .chain([
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
            "Wastes",
            "Murder",
            "Might of the Old Ways",
            "Ornithopter",
            "Dwarven Trader",
            "Balduvian Bears",
            "Urza's Bauble",
            "Fault Line",
            "Bilbo's Deadly Slice",
        ])
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards(&names).expect("catalog cards");
    let mut packs = std::collections::BTreeMap::new();
    move |source, actions, category| {
        let header = source.split_once("actions {").unwrap().0;
        let source = format!("{header}actions {{ {actions} }}");
        let parsed = parse_input(&source, "cantrip-counterexample.mtg").unwrap();
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap())
            .clone();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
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

fn combat_setup(name: &str) -> &'static str {
    if matches!(name, "Captain's Defense" | "Gallantry") {
        "A attack [$attacker] at B hold; B block [$target -> $attacker, $other_blocker -> $attacker];"
    } else {
        ""
    }
}

fn assert_facts(output: &str, facts: &str) {
    for fact in facts.lines() {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(crate) fn illegal_targets_reject_the_entire_cantrip() {
    let mut run = session();
    for (name, source, caster, _) in CARDS {
        let output = run(
            source,
            &format!(
                "{} {caster} cast $spell targeting {caster};",
                combat_setup(name)
            ),
            CaseCategory::Illegal,
        );
        assert_facts(
            &output,
            &format!("$spell.zone = {caster}.hand;\n$drawn.zone = {caster}.library;"),
        );
    }
    for (name, source, _, _) in [CARDS[1], CARDS[2]] {
        let output = run(
            source,
            &format!(
                "{} A cast $spell targeting $nonblocker;",
                combat_setup(name)
            ),
            CaseCategory::Illegal,
        );
        assert_facts(&output, "$spell.zone = A.hand;\n$drawn.zone = A.library;");
    }
}

pub(crate) fn departing_targets_prevent_the_cantrip_draw() {
    let mut run = session();
    for (name, source, caster, target) in CARDS {
        let responder = if caster == "A" { "B" } else { "A" };
        let source = source.replace(
            "state {",
            &format!("state {{\n  card \"Swamp\" as $response_black_one {{ owner = {responder}; zone = battlefield; }}\n  card \"Swamp\" as $response_black_two {{ owner = {responder}; zone = battlefield; }}\n  card \"Wastes\" as $response_generic {{ owner = {responder}; zone = battlefield; }}"),
        );
        let output = run(
            &source,
            &format!(
                "{} {caster} cast $spell targeting {target} hold; {caster} pass priority; {responder} cast \"Murder\" as $removal targeting {target};",
                combat_setup(name)
            ),
            CaseCategory::Legal,
        );
        assert_facts(
            &output,
            &format!(
                "$spell.zone = {caster}.graveyard;\n$drawn.zone = {caster}.library;\nstack.objects = [];"
            ),
        );
    }
}

pub(crate) fn an_already_tapped_target_still_allows_the_draw() {
    let mut run = session();
    let source = CARDS[0].1.replace("tapped = false", "tapped = true");
    let output = run(
        &source,
        "A cast $spell targeting $target;",
        CaseCategory::Legal,
    );
    assert_facts(
        &output,
        "$target.tapped = true;\n$drawn.zone = A.hand;\n$spell.zone = A.graveyard;",
    );
}
