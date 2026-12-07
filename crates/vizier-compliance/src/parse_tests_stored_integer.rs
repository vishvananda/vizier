use super::{ComplianceErrorKind, parse_input, proto};

const ENTRY_CHARACTERISTIC: &str =
    include_str!("testdata/stored-integer-characteristic-entry-original.mtg");

#[test]
fn stored_integer_choices_and_independent_characteristic_axes_parse_and_compile() {
    crate::read_ahead_foundation_tests::later_counters_and_refusals_agree_through_both_recipient_roots();
    let parsed = parse_input(ENTRY_CHARACTERISTIC, "stored-integer.mtg").expect("parsed source");
    let Some(proto::local_definition::Kind::Card(card)) = &parsed.definitions[0].kind else {
        panic!("local definition is a card");
    };
    let operations = card
        .abilities
        .iter()
        .map(|ability| ability.operations[0].operation_key.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        operations,
        [
            "enters_choose_stored_integer",
            "upkeep_choose_stored_integer",
            "static_define_power_toughness",
        ]
    );
    crate::compile_local_definitions(&parsed.definitions)
        .expect("stored integer foundation compiles");
}

#[test]
fn characteristic_definition_requires_one_complete_axis() {
    let source = ENTRY_CHARACTERISTIC.replace(
        "power stored_integer 0 0 toughness subtract constant 7 stored_integer 0 0",
        "power none toughness none",
    );
    let error =
        parse_input(&source, "missing-characteristic-axes.mtg").expect_err("both axes absent");
    assert_eq!(error.kind(), ComplianceErrorKind::Invalid);
}
