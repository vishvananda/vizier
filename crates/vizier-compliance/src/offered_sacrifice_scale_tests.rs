//! An offered sacrifice (rules 118.12, 608.2d and 701.21a) reads every
//! creature of its player. One thousand candidates exceed the permanent
//! bound of a recipient root, so this runs the native boundary alone.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use std::fmt::Write as _;

const CARDS: &str = r#"{"oracle_id":"2c029419-3601-4158-b10f-45a19de7faa3","name":"Ravenous Vampire","layout":"normal","mana_cost":"{3}{B}{B}","type_line":"Creature — Vampire","oracle_text":"Flying\nAt the beginning of your upkeep, you may sacrifice a nonartifact creature. If you do, put a +1/+1 counter on this creature. If you don't, tap this creature.","power":"3","toughness":"3","keywords":["Flying"]}
{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","keywords":[]}"#;

fn case_source(bears: usize) -> String {
    let mut source = String::from(
        r#"compliance = 5;
id = "foundation.scale.offered_sacrifice";
case = "Ravenous Vampire takes the one named creature of many";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["foundation:5"];
covers = ["118.12", "608.2d", "701.21a"];

state {
  turn { number = 2; active = B; phase = ending; step = end; upcoming = [A, B]; }
  priority { holder = B; started_with = B; passed = []; }
  card oracle "2c029419-3601-4158-b10f-45a19de7faa3" as $vampire { owner = A; controller = A; zone = battlefield; }
"#,
    );
    for index in 0..bears {
        writeln!(
            source,
            "  card oracle \"14c8f55d-d177-4c25-a931-ebeb9e6062a0\" as $bears_{index} {{ owner = A; controller = A; zone = battlefield; }}"
        )
        .unwrap();
    }
    write!(
        source,
        r"}}

actions {{
  B pass priority;
  A pass priority;
  A pass priority;
  B pass priority;
  A choose for $vampire choice 0 = true;
  checkpoint;
  A choose for $vampire choice 0 = [$bears_{}];
}}
",
        bears - 1
    )
    .unwrap();
    source
}

#[test]
fn an_offered_sacrifice_takes_the_one_named_creature_of_a_thousand() {
    let source = case_source(1_000);
    let compiler = CasePackCompiler::for_oracle_sources(CARDS).unwrap();
    let parsed = parse_input(&source, "offered-sacrifice-scale.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let executed = execute_fixture_with_path(fixture, &input, ExecutionPath::Native).unwrap();
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
    let text = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
    for assertion in [
        "$bears_999.zone = A.graveyard;",
        "$bears_0.zone = battlefield;",
        "$vampire.counter[\"+1/+1\"] = 1;",
        "$vampire.tapped = false;",
        "stack.objects = [];",
    ] {
        assert!(
            text.lines().any(|line| line == assertion),
            "missing {assertion}"
        );
    }
}
