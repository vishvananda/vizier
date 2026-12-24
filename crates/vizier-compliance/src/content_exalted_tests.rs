use super::local_card_input;
use crate::parse_input;

#[test]
pub(super) fn local_exalted_keyword_uses_the_oracle_trigger_and_stat_modifier() {
    let parsed = parse_input(
        include_str!("testdata/exalted-double-original.mtg"),
        "exalted.mtg",
    )
    .unwrap();
    let ruleset = vizier_content_magic::default_ruleset().unwrap();
    let [subject, _support] = parsed.definitions.as_slice() else {
        panic!("expected the exalted subject and support");
    };
    let local = local_card_input(subject)
        .unwrap()
        .compile(&ruleset)
        .unwrap();
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e083", "name": "Generic Exalted Support",
        "layout": "normal", "mana_cost":"{0}","type_line": "Creature", "oracle_text": "Exalted",
        "power": "1", "toughness": "1", "keywords": ["Exalted"]
    });
    let oracle = crate::oracle_fixture_compiler()
        .compile_json_line(&source.to_string(), &ruleset)
        .unwrap();
    assert_eq!(local.abilities.len(), 1);
    // Node lowering keeps the pump in the program and emits no effect
    // list; the local card's spec still carries the matcher's.
    let mut expected = local.abilities[0].spec.clone();
    expected.effects.clear();
    expected.duration = None;
    assert_eq!(expected, oracle.abilities[0].spec);
    assert_eq!(local.abilities[0].program, oracle.abilities[0].program);
    assert_eq!(
        local.abilities[0].continuous_programs,
        oracle.abilities[0].continuous_programs
    );
}

pub(super) fn exalted_resolves_on_a_creature_with_redundant_vigilance() {
    let source = include_str!("testdata/vigilance-exalted-composition.mtg").replacen(
        "keyword vigilance;\n      keyword vigilance;",
        "keyword vigilance;\n      keyword vigilance;\n      keyword exalted;",
        1,
    );
    let parsed = crate::parse_input(&source, "vigilance-exalted.mtg").unwrap();
    let pack = crate::compile_case_pack(&parsed.definitions).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    vizier_magic::fault_capture::arm();
    let result = crate::execute_fixture(fixture, &input);
    let notes = vizier_magic::fault_capture::notes();
    vizier_magic::fault_capture::disarm();
    let result = result.unwrap_or_else(|error| panic!("{error:?}; {notes:?}"));
    assert_eq!(result.report.category, crate::CaseCategory::Legal);
    let subject = result.fixture.objects["vigilant"];
    let stats = result
        .fixture
        .engine
        .current_characteristics(subject)
        .unwrap();
    assert_eq!(stats.power, Some(3.into()));
    assert_eq!(stats.toughness, Some(3.into()));
}

#[test]
fn private_redundant_vigilance_and_exalted_resolve() {
    let source = include_str!("testdata/redundant-vigilance-exalted.mtg");
    let parsed = crate::parse_input(source, "vigilance-exalted.mtg").unwrap();
    let pack = crate::compile_case_pack(&parsed.definitions).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    vizier_magic::fault_capture::arm();
    let result = crate::execute_fixture(fixture, &input);
    let notes = vizier_magic::fault_capture::notes();
    vizier_magic::fault_capture::disarm();
    let result = result.unwrap_or_else(|error| panic!("{error:?}; {notes:?}"));
    assert_eq!(result.report.category, crate::CaseCategory::Legal);
    let subject = result.fixture.objects["vigilant"];
    let stats = result
        .fixture
        .engine
        .current_characteristics(subject)
        .unwrap();
    assert_eq!(stats.power, Some(3.into()));
    assert_eq!(stats.toughness, Some(3.into()));
}
