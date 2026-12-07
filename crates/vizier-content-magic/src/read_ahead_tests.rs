use super::{CHAPTER_SLOT, choice, decode};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

fn program(chapter: u32) -> Program {
    let declaration = choice(chapter).unwrap();
    let slot = Register::new(0, ValueType::Int);
    let minimum = Register::new(1, ValueType::Int);
    let maximum = Register::new(2, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([Capability::CoreAction(
            ActionKind::ChooseEntryObjectInteger,
        )]),
        operations: vec![
            Operation::ConstInt {
                out: slot,
                value: i64::from(declaration.slot),
            },
            Operation::ConstInt {
                out: minimum,
                value: declaration.minimum,
            },
            Operation::ConstInt {
                out: maximum,
                value: declaration.maximum,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryObjectInteger,
                inputs: vec![slot, minimum, maximum],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn chapter_declaration_is_bounded_and_distinct_from_other_entry_choices() {
    assert_ne!(CHAPTER_SLOT, crate::riot::COUNTER_CHOICE_SLOT);
    assert_ne!(CHAPTER_SLOT, crate::tribute::PAID_SLOT);
    for chapter in [1, 3, 4, 32] {
        assert_eq!(decode(&program(chapter)).unwrap(), choice(chapter));
    }
    for chapter in [0, 33, u32::MAX] {
        assert!(choice(chapter).is_none());
    }
    for slot in [
        0,
        crate::riot::COUNTER_CHOICE_SLOT,
        crate::tribute::PAID_SLOT,
    ] {
        let mut ordinary = program(3);
        let Operation::ConstInt { value, .. } = &mut ordinary.operations[0] else {
            panic!("slot");
        };
        *value = i64::from(slot);
        assert!(
            crate::decode_entry_stored_integer(&ordinary)
                .unwrap()
                .is_some()
        );
        assert!(decode(&ordinary).unwrap().is_none());
    }
    for (index, invalid) in [(1, 0), (1, 2), (2, 0), (2, 33)] {
        let mut malformed = program(3);
        let Operation::ConstInt { value, .. } = &mut malformed.operations[index] else {
            panic!("bound");
        };
        *value = invalid;
        assert!(decode(&malformed).is_err());
    }
}
