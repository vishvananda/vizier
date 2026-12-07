use prost::Message;
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ComplianceErrorKind, parse_input};

const NUMERIC_ACTIVATION_CONDITION: &str =
    include_str!("testdata/parse-numeric-activation-condition.mtg");

#[test]
fn numeric_activation_conditions_are_typed_and_codec_stable() {
    let input = parse_input(
        NUMERIC_ACTIVATION_CONDITION,
        "numeric-activation-condition.mtg",
    )
    .expect("parse numeric activation condition");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("card")
    };
    assert_eq!(
        card.abilities[0].activation_conditions,
        [proto::ActivationCondition {
            value_key: "activator_hand_size".to_owned(),
            comparison_key: "equal".to_owned(),
            operand: 7,
        }]
    );
    assert_eq!(
        proto::ComplianceInput::decode(input.encode_to_vec().as_slice()).expect("decode"),
        input
    );
    crate::compile_local_definitions(&input.definitions).expect("typed condition compiles");

    let missing_operand = NUMERIC_ACTIVATION_CONDITION.replace(
        "condition = activator_hand_size equal 7;",
        "condition = activator_hand_size equal;",
    );
    let error = parse_input(&missing_operand, "missing-condition-operand.mtg")
        .expect_err("missing operand is rejected");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}
