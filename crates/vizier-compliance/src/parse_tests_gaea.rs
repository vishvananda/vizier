use super::*;

#[test]
fn gaea_operations_are_directly_typed() {
    let count_source = include_str!("testdata/gaea-forest-count-typed-original.mtg");
    let count = parse_input(count_source, "gaea-count.mtg").expect("parse Forest count");
    let Some(proto::local_definition::Kind::Card(card)) = &count.definitions[0].kind else {
        panic!("Forest-count card")
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "static_define_power_toughness_from_count"
    );
    crate::compile_local_definitions(&count.definitions).expect("Forest count compiles");

    let type_source = include_str!("testdata/source-bounded-basic-land-type-probe.mtg");
    let land_type = parse_input(type_source, "gaea-land-type.mtg").expect("parse land type");
    let Some(proto::local_definition::Kind::Card(card)) = &land_type.definitions[0].kind else {
        panic!("land-type card")
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "set_basic_land_type_until_source_leaves"
    );
    crate::compile_local_definitions(&land_type.definitions).expect("land type compiles");
}

#[test]
fn characteristic_count_adjustment_is_typed_and_compiles() {
    let source = include_str!("testdata/characteristic-expression-power-toughness-original.mtg");
    let input = parse_input(source, "characteristic-expression.mtg")
        .expect("parse characteristic expression");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("characteristic card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(
        operation.operation_key,
        "static_define_power_toughness_from_count"
    );
    assert!(matches!(
        operation.operands[0].kind.as_ref(),
        Some(proto::value::Kind::RuleKey(value)) if value == "opponents_artifacts"
    ));
    assert!(matches!(
        operation.operands[1].kind.as_ref(),
        Some(proto::value::Kind::Integer(1))
    ));
    crate::compile_local_definitions(&input.definitions)
        .expect("characteristic expression compiles");
}

#[test]
fn source_bounded_land_type_rejects_nonbasic_subtypes() {
    let source = r#"
compliance = 3;
id = "foundation.effects.invalid_source_bounded_land_type";
case = "Source-bounded land types are basic";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["foundation:5"];
covers = ["305.7"];

definitions {
  card @liege {
    name = "Invalid Land-Type Liege";
    types = [creature]; power = 1; toughness = 1;
    abilities {
      activated set_basic_land_type_until_source_leaves target land locus {
        mana_cost = [];
        taps_source = true;
      }
    }
  }
}

state {
  card @liege as $liege { owner = A; controller = A; zone = battlefield; }
}

actions { checkpoint; }
"#;
    let parsed = parse_input(source, "gaea-invalid.mtg").expect("portable grammar parses");
    let error =
        crate::compile_local_definitions(&parsed.definitions).expect_err("nonbasic land type");
    assert_eq!(error.kind(), ComplianceErrorKind::Unsupported);
}

#[test]
fn forest_count_with_damage_counter_remains_paired() {
    crate::commander_foundation_tests::run_using(
        &crate::CasePackCompiler::new().expect("published Oracle cards"),
        include_str!("testdata/gaea-damage-counter-typed-original.mtg"),
        include_str!("testdata/gaea-damage-counter-typed-original.check"),
    );
}
