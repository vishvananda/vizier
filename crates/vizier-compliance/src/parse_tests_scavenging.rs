use super::*;

#[test]
fn death_history_and_counter_cost_operations_are_directly_typed() {
    let source = include_str!("testdata/parse-counter-paid-regeneration.mtg");
    let input = parse_input(source, "scavenging.mtg").expect("parse Scavenging fixture");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("Scavenging card")
    };
    assert_eq!(
        card.abilities[0].operations[0].operation_key,
        "each_end_step_add_source_counters_for_creatures_died_this_turn"
    );
    assert_eq!(
        card.abilities[1].operations[0].operation_key,
        "self_regenerate_removing_source_counter"
    );
    assert!(
        card.abilities[1]
            .activation_mana_cost
            .as_ref()
            .is_some_and(|cost| cost.requirements.is_empty())
    );
    crate::compile_local_definitions(&input.definitions).expect("Scavenging definition compiles");
}

#[test]
fn counter_paid_regeneration_rejects_an_extra_cost_block() {
    crate::corpus_keyword_spell_packet_tests::wither_target_control_and_temporary_stats_are_distinct();
    crate::corpus_keyword_spell_packet_tests::graveyard_activations_require_sorcery_timing_payment_and_the_source();
    let source = r#"
compliance = 3;
id = "foundation.effects.invalid_counter_paid_regeneration";
case = "Counter payment is the complete activation cost";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["foundation:5"];
covers = ["602.2b"];

definitions {
  card @scavenger {
    name = "Invalid Counter-Paid Scavenger";
    types = [creature]; power = 1; toughness = 1;
    abilities {
      activated self_regenerate removing_source_counter corpse 1 {
        mana_cost = [generic 1];
      }
    }
  }
}

state {
  card @scavenger as $scavenger { owner = A; controller = A; zone = battlefield; }
}

actions {
  A activate $scavenger ability printed 1;
}
"#;
    let error = parse_input(source, "counter-cost-block.mtg").expect_err("extra cost block");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}
