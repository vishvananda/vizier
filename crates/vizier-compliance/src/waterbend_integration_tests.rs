//! Shared self-directed temporary effects retain their exact source incarnation.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

const BASE: &str = include_str!("testdata/waterbend-self-base-stats-hypothetical.mtg");

#[test]
fn repeated_waterbend_effects_are_source_local_and_expire_after_restore() {
    crate::hellbent_activation_packet_tests::waterbend_rejects_opponents_turn_and_pump_expires();

    let source = BASE.replace("Waterbend {1}: This creature has base power and toughness 7/3 until end of turn.", "Waterbend {0}: This creature has base power and toughness 7/3 until end of turn.\\nWaterbend {0}: This creature has base power and toughness 5/2 until end of turn.")
        .replace("definitions {", "definitions {\n card @remove { name = \"Generic Source Departure\"; types = [instant]; mana_cost = [generic 0]; oracle_text = \"Destroy target creature.\"; }\n card @return { name = \"Generic Source Reentry\"; types = [instant]; mana_cost = [generic 0]; oracle_text = \"Return target creature card from your graveyard to the battlefield.\"; }")
        .replace("state {", "state {\n  turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }\n  priority { holder = A; started_with = A; passed = []; }\n  card @subject as $other { owner = A; controller = A; zone = battlefield; }");
    let compiler = CasePackCompiler::for_named_cards(&[]).unwrap();
    let run = |actions: &str| {
        let source = format!(
            "{}actions {{ {actions} }}",
            source.split_once("actions {").unwrap().0
        );
        let parsed = parse_input(&source, "waterbend-integration.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input)
            .unwrap_or_else(|error| panic!("{actions}: {error}"));
        assert_eq!(
            result.report.category,
            CaseCategory::Legal,
            "{:?}",
            result.report
        );
        assert!(result.report.replay_checked);
        serialize_observation(&observe(&result, &input).unwrap()).unwrap()
    };
    let actions = "A activate $subject ability printed 1; A activate $other ability printed 1; A activate $subject ability printed 2; checkpoint;";
    run(
        "A activate $subject ability printed 1; A activate $other ability printed 1; A activate $subject ability printed 2;",
    );
    let active = run(actions);
    for fact in [
        "$subject.power = 5;",
        "$subject.toughness = 2;",
        "$other.power = 7;",
        "$other.toughness = 3;",
        "$helper.power = 2;",
    ] {
        assert!(active.contains(fact), "{fact}: {active}");
    }
    let returned = run(&format!(
        "{actions} A cast @remove as $remove targeting $subject; A cast @return as $return targeting $subject; checkpoint;"
    ));
    for fact in [
        "$subject.zone = battlefield;",
        "$subject.power = 1;",
        "$subject.toughness = 4;",
        "$other.power = 7;",
        "$other.toughness = 3;",
    ] {
        assert!(returned.contains(fact), "{fact}: {returned}");
    }
    let expired = run(&format!("{actions} A pass priority; B pass priority;"));
    for fact in [
        "$subject.power = 1;",
        "$subject.toughness = 4;",
        "$other.power = 1;",
        "$other.toughness = 4;",
    ] {
        assert!(expired.contains(fact), "{fact}: {expired}");
    }
}

#[test]
fn hypothetical_waterbend_preserves_non_generic_and_base_cost_requirements() {
    let cases: [(&str, &[u8]); 3] = [
        (
            "waterbend-cannot-pay-colored",
            include_bytes!("testdata/waterbend-cannot-pay-colored.mtg"),
        ),
        (
            "waterbend-cannot-pay-colorless",
            include_bytes!("testdata/waterbend-cannot-pay-colorless.mtg"),
        ),
        (
            "waterbend-cannot-pay-base-generic",
            include_bytes!("testdata/waterbend-cast-cannot-pay-base-generic-hypothetical.mtg"),
        ),
    ];
    let sources = cases.map(|(_, source)| source);
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source) in cases {
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = execute(source, name, path);
            assert_eq!(result.code, 1, "{name} {path:?}: {:?}", result.output);
        }
    }
}
