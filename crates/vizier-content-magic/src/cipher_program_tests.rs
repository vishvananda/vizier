use super::*;
use vizier_rules::{Register, ValueType};

pub(crate) fn encoding_keeps_the_prefix_and_allocates_a_distinct_continuation() {
    let prefix = crate::discard_followup_program(1, ProgramKind::Resolution).unwrap();
    let program = append_encoding(prefix.clone()).unwrap();
    assert!(vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).is_ok());
    let decoded = decode_encoding_prefix(&program).unwrap();
    assert_eq!(decoded.operations, prefix.operations);
    assert_eq!(decoded.parameters, prefix.parameters);
    assert_eq!(decoded.captures, prefix.captures);
    assert!(append_encoding(program.clone()).is_none());
    let mut missing = program.clone();
    missing.operations.remove(missing.operations.len() - 2);
    assert!(decode_encoding_prefix(&missing).is_none());
    let mut wrong_bound = program;
    let index = wrong_bound.operations.len() - 2;
    if let Operation::ApplyAction { item_bound, .. } = &mut wrong_bound.operations[index] {
        *item_bound = 2;
    }
    assert!(decode_encoding_prefix(&wrong_bound).is_none());
}

pub(crate) fn cipher_decoders_refuse_cast_copy_as_encoding_and_missing_capabilities() {
    let encoding = encoding_program();
    let copy = cast_copy_program();
    assert!(decode_encoding_prefix(&encoding).is_some());
    assert!(!is_cast_copy(&encoding));
    assert!(is_cast_copy(&copy));
    assert!(decode_encoding_prefix(&copy).is_none());
    for capability in ActionKind::CipherEncode.contract().required_capabilities {
        let mut mutant = encoding.clone();
        mutant.required_capabilities.remove(capability);
        assert!(decode_encoding_prefix(&mutant).is_none());
    }
    let mut mutant = copy;
    mutant.parameters.push(Register::new(0, ValueType::Player));
    assert!(!is_cast_copy(&mutant));
}

pub(crate) fn encoding_preserves_nested_choices_and_refuses_exhausted_slots() {
    let mut prefix = empty(ProgramKind::Resolution);
    prefix.operations.insert(
        0,
        Operation::If {
            condition: Register::new(0, ValueType::Bool),
            then_operations: vec![action(ActionKind::ReboundChoice, 7)],
            else_operations: Vec::new(),
        },
    );
    let program = append_encoding(prefix.clone()).unwrap();
    assert_eq!(program.operations[1], action(ActionKind::CipherEncode, 8));
    assert_eq!(
        decode_encoding_prefix(&program).unwrap().operations,
        prefix.operations
    );
    if let Operation::If {
        then_operations, ..
    } = &mut prefix.operations[0]
    {
        then_operations[0] = action(ActionKind::ReboundChoice, u16::MAX);
    }
    assert!(append_encoding(prefix).is_none());
}
