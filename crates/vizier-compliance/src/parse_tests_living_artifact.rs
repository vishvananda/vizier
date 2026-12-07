use super::*;

#[path = "parse_tests_fastbond.rs"]
mod fastbond;

#[test]
fn damage_and_upkeep_operations_are_directly_typed() {
    let damage_source = include_str!("testdata/living-damage-original.mtg");
    let damage = parse_input(damage_source, "living-damage.mtg").expect("parse damage trigger");
    let Some(proto::local_definition::Kind::Card(card)) = &damage.definitions[0].kind else {
        panic!("damage reservoir card")
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "controller_damage_add_source_counters"
    );
    crate::compile_local_definitions(&damage.definitions).expect("damage reservoir compiles");

    let upkeep_source = include_str!("testdata/living-upkeep-original.mtg");
    let upkeep = parse_input(upkeep_source, "living-upkeep.mtg").expect("parse upkeep trigger");
    let Some(proto::local_definition::Kind::Card(card)) = &upkeep.definitions[0].kind else {
        panic!("upkeep reservoir card")
    };
    assert_eq!(
        card.abilities[1].operations[0].operation_key,
        "upkeep_optional_remove_source_counter_gain_life"
    );
    crate::compile_local_definitions(&upkeep.definitions).expect("upkeep reservoir compiles");
}

#[test]
fn living_artifact_forms_reject_unregistered_counter_kinds() {
    crate::corpus_keyword_spell_packet_tests::second_spell_compositions_agree_through_both_recipients();
    let source = r#"
compliance = 3;
id = "foundation.effects.invalid_living_counter";
case = "Living Artifact forms use vitality counters";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["foundation:5"];
covers = ["122.1"];

definitions {
  card @reservoir {
    name = "Invalid Living Reservoir";
    types = [artifact];
    abilities {
      trigger source_controller_is_dealt_damage effect add_source_counters_equal_to_damage corpse;
    }
  }
}

state {
  card @reservoir as $reservoir { owner = A; controller = A; zone = battlefield; }
}

actions { checkpoint; }
"#;
    let error = parse_input(source, "living-invalid-counter.mtg").expect_err("invalid counter");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}
