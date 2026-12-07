use prost::Message;
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ComplianceErrorKind, parse_input};

const TYPED_LOCAL_OPERATIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/spec/vectors/valid/typed-local-operations.mtg"
));

#[test]
fn mana_spend_restrictions_are_typed_codec_stable_and_compilable() {
    crate::craft_activated_foundation_tests::activation_limits_and_restricted_mana_match();
    crate::jump_foundation_tests::equipment_mana_and_its_near_misses_agree_at_both_boundaries();
    let input = parse_input(TYPED_LOCAL_OPERATIONS, "typed-local-operations.mtg")
        .expect("parse typed local operations");
    let ability = input
        .definitions
        .iter()
        .find_map(|definition| match &definition.kind {
            Some(proto::local_definition::Kind::Card(card))
                if card.name == "Vector Artifact Workshop" =>
            {
                card.abilities.first()
            }
            _ => None,
        })
        .expect("restricted mana ability");
    assert_eq!(
        ability.mana_spend_restrictions,
        [proto::ManaSpendRestriction {
            predicate_key: "cast_spell".to_owned(),
            card_type_key: "artifact".to_owned(),
        }]
    );
    assert_eq!(
        proto::ComplianceInput::decode(input.encode_to_vec().as_slice()).expect("decode"),
        input
    );
    crate::compile_local_definitions(&input.definitions).expect("restricted mana compiles");

    let missing_type = TYPED_LOCAL_OPERATIONS.replace(
        "spend_restriction = cast_spell artifact;",
        "spend_restriction = cast_spell;",
    );
    let error = parse_input(&missing_type, "missing-restriction-card-type.mtg")
        .expect_err("missing card type is rejected");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}
