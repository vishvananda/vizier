use super::*;

const CONDITIONAL_BLAST: &str =
    include_str!("testdata/conditional-blast-spares-other-color-original.mtg");

/// The conditional blast keeps the modal blast's operation key and color, and
/// adds one rule key that moves the color check into the resolution.
pub(super) fn assert_conditional_blast_adds_a_mode_key_and_rejects_an_unknown_one() {
    let input =
        parse_input(CONDITIONAL_BLAST, "conditional-blast.mtg").expect("conditional modal blast");
    let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
        panic!("conditional modal blast card")
    };
    let operation = &card.abilities[0].operations[0];
    assert_eq!(operation.operation_key, "counter_or_destroy_target");
    assert!(matches!(
        operation.operands[0].kind,
        Some(proto::value::Kind::Color(value)) if value == proto::Color::Red as i32
    ));
    assert!(matches!(
        operation.operands[1].kind,
        Some(proto::value::Kind::RuleKey(ref value)) if value == "conditional"
    ));
    crate::compile_local_definitions(&input.definitions)
        .expect("conditional blast definition compiles");

    let unknown = CONDITIONAL_BLAST.replace("red conditional", "red maybe");
    assert_eq!(
        parse_input(&unknown, "conditional-blast-mode.mtg")
            .expect_err("unknown conditional mode")
            .kind(),
        ComplianceErrorKind::Invalid
    );
}
