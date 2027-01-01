use super::{ProgramEffect, Register, RegisterFile, evaluate};
use crate::RuntimeValue;
use crate::state::{LastKnownId, ObjectReference};
use vizier_content_magic::TokenDefId;
use vizier_core::PlayerId;
use vizier_rules::ValueType;

pub fn copy_batch_preserves_last_known_source_and_refuses_out_of_bound_counts() {
    let source = ObjectReference::LastKnown(LastKnownId::from_index(8));
    let token = TokenDefId::from_index(3);
    let mut registers = RegisterFile::new(8);
    registers.insert(0, RuntimeValue::Object(source.clone()));
    registers.insert(1, RuntimeValue::TokenDefinition(token));
    registers.insert(2, RuntimeValue::Player(PlayerId(1)));
    let inputs = [
        Register::new(0, ValueType::Object),
        Register::new(1, ValueType::Definition),
        Register::new(2, ValueType::Player),
        Register::new(3, ValueType::Int),
    ];
    for count in [
        -1_i64,
        0,
        1,
        2,
        i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS),
        i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1,
        65536,
    ] {
        registers.insert(3, RuntimeValue::Int(count));
        let mut effects = Vec::new();
        let result = evaluate(&inputs, &registers, &mut effects);
        if (0..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(&count) {
            result.unwrap();
            assert!(
                matches!(effects.as_slice(), [ProgramEffect::CopyObjectTokens { size: None, copied, definition, controller: PlayerId(1), count: n, tapped: false, attacking: false }] if copied == &source && *definition == token && i64::from(*n) == count)
            );
        } else {
            assert!(result.is_err());
            assert!(effects.is_empty());
        }
    }
    let mut sized = inputs.to_vec();
    sized.extend([
        Register::new(4, ValueType::Bool),
        Register::new(5, ValueType::Bool),
        Register::new(6, ValueType::Int),
        Register::new(7, ValueType::Int),
    ]);
    registers.insert(3, RuntimeValue::Int(2));
    registers.insert(4, RuntimeValue::Bool(false));
    registers.insert(5, RuntimeValue::Bool(false));
    registers.insert(6, RuntimeValue::Int(-1));
    registers.insert(7, RuntimeValue::Int(3));
    let mut effects = Vec::new();
    assert!(evaluate(&sized[..7], &registers, &mut effects).is_err());
    assert!(effects.is_empty());
    evaluate(&sized, &registers, &mut effects).unwrap();
    assert!(
        matches!(effects.as_slice(), [ProgramEffect::CopyObjectTokens {
        copied, size: Some((-1, 3)), count: 2, ..
    }] if *copied == source)
    );
}
