use super::*;

#[path = "parse_tests_gaea.rs"]
mod gaea;

#[test]
fn fastbond_operations_are_directly_typed() {
    let source = include_str!("testdata/fastbond-typed-original.mtg");
    let parsed = parse_input(source, "fastbond.mtg").expect("parse Fastbond forms");
    let Some(proto::local_definition::Kind::Card(card)) = &parsed.definitions[0].kind else {
        panic!("Fastbond card")
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "static_unlimited_land_plays"
    );
    assert_eq!(
        card.abilities[1].operations[0].operation_key,
        "land_play_after_first_damage_controller"
    );
    crate::compile_local_definitions(&parsed.definitions).expect("Fastbond forms compile");
}

#[test]
fn fastbond_forms_reject_operands_outside_the_portable_shape() {
    let source = r#"
compliance = 3;
id = "foundation.effects.invalid_fastbond";
case = "Fastbond forms have fixed shapes";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["foundation:5"];
covers = ["305.2"];

definitions {
  card @permission {
    name = "Invalid Land Permission";
    types = [enchantment];
    abilities { static source_controller_may_play_any_number_of_lands extra; }
  }
}

state {
  card @permission as $permission { owner = A; controller = A; zone = battlefield; }
}

actions { checkpoint; }
"#;
    let error = parse_input(source, "fastbond-invalid.mtg").expect_err("invalid permission");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}
