use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ATTACHED_UNTAP, parse_input};
use crate::ComplianceErrorKind;

const TYPED_LOCAL_OPERATIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/spec/vectors/valid/typed-local-operations.mtg"
));

#[test]
fn artifact_untap_maximum_remains_typed() {
    let input = parse_input(TYPED_LOCAL_OPERATIONS, "typed-local-operations.mtg").expect("parse");
    let definition = input
        .definitions
        .iter()
        .find(|definition| definition.alias == "static_artifact_untap_maximum")
        .expect("static artifact untap maximum definition");
    let Some(proto::local_definition::Kind::Card(card)) = &definition.kind else {
        panic!("card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "static_untap_maximum");
    assert!(matches!(
        operation.operands[0].kind.as_ref(),
        Some(proto::value::Kind::CardType(value)) if value == "artifact"
    ));
}

#[test]
fn source_tapped_target_untap_restriction_is_composed_and_typed() {
    let source = r#"
compliance = 3;
id = "foundation.effects.generic_untap_step_restriction";
case = "Source-tapped untap-step restriction";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["foundation:5"];
covers = ["611.2a"];

definitions {
  card @generic_gremlin {
    name = "Generic Gremlin";
    mana_cost = [generic 2, colored black 1];
    types = [creature];
    subtypes = [gremlin];
    power = 1;
    toughness = 1;
    abilities {
      activated tap_and_restrict_untap_step target card_types [artifact] duration while_source_tapped {
        mana_cost = [];
        taps_source = true;
      }
    }
  }
}

state {
  card @generic_gremlin as $source { owner = A; controller = A; zone = battlefield; }
}

actions { checkpoint; }
"#;
    let input = parse_input(source, "generic-gremlin.mtg").expect("parse");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "tap_and_restrict_untap_step");
    assert!(matches!(
        operation.operands[1].kind.as_ref(),
        Some(proto::value::Kind::CardType(value)) if value == "artifact"
    ));
    assert!(matches!(
        operation.operands.last().and_then(|value| value.kind.as_ref()),
        Some(proto::value::Kind::RuleKey(value)) if value == "while_source_tapped"
    ));
    crate::compile_local_definitions(&input.definitions).expect("typed operation compiles");

    let invalid = source.replace("while_source_tapped", "until_end_of_turn");
    parse_input(&invalid, "invalid-generic-gremlin.mtg")
        .expect_err("unsupported duration is rejected by the typed parser");
}

const ONCE_EACH_TURN_PUMP: &str =
    include_str!("testdata/self-pump-once-each-turn-rejects-second-activation.mtg");

#[test]
fn once_each_turn_is_one_typed_field_on_any_activated_block() {
    let input = parse_input(ONCE_EACH_TURN_PUMP, "once-pump.mtg").expect("parse");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("card")
    };
    assert!(card.abilities[0].once_each_turn);
    crate::compile_local_definitions(&input.definitions).expect("once-each-turn pump compiles");

    let duplicate = ONCE_EACH_TURN_PUMP.replace(
        "once_each_turn = true;",
        "once_each_turn = true; once_each_turn = false;",
    );
    let error = parse_input(&duplicate, "once-duplicate.mtg").expect_err("duplicate field");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);

    // The attached untap already tracks one activation each turn on its own.
    let tracked = ATTACHED_UNTAP.replace(
        "mana_cost = [];",
        "mana_cost = [];\n        once_each_turn = true;",
    );
    let input = parse_input(&tracked, "attached-untap-once.mtg").expect("parse tracked form");
    let error =
        crate::compile_local_definitions(&input.definitions).expect_err("double tracking rejected");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}
