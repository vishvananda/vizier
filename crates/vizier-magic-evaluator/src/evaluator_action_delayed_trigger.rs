use super::{
    ActionKind, EvaluationError, ProgramCapture, ProgramCaptureValue, ProgramEffect, Register,
    RegisterFile, RuntimeValue, ability_value, duration_value, program_captures, target_value,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    captures: &BTreeMap<u16, RuntimeValue>,
    invalid_captures: &BTreeSet<u16>,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    // A fourth operand is the index of the second payload.
    let (ability, subject, duration, second) = match inputs {
        [ability, subject, duration] => (ability, subject, duration, false),
        [ability, subject, duration, _] => (ability, subject, duration, true),
        _ => {
            return Err(EvaluationError::UnsupportedAction(
                ActionKind::CreateDelayedTriggeredAbility,
            ));
        }
    };
    if !invalid_captures.is_empty() {
        return Ok(());
    }
    // A dedicated creation receipt travels as one operand even when empty.
    // Object sets of other instructions remain local to their frame.
    let captures = if let Some(RuntimeValue::ObjectSet(objects)) =
        captures.get(&vizier_rules::CREATED_OBJECTS_CAPTURE)
        && captures.contains_key(&vizier_content_magic::token_copy_program::EXPLICIT_SOURCE.tag)
    {
        if objects.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return Err(EvaluationError::SelectionBoundExceeded {
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                actual: objects.len(),
            });
        }
        vec![ProgramCapture {
            tag: vizier_rules::CREATED_OBJECTS_CAPTURE,
            value: ProgramCaptureValue::ObjectSet(objects.clone()),
        }]
    } else {
        let local = captures
            .iter()
            .filter(|(_, value)| value.value_type() != vizier_rules::ValueType::ObjectSet)
            .map(|(tag, value)| (*tag, value.clone()))
            .collect();
        program_captures(&local)?
    };
    effects.push(ProgramEffect::CreateDelayedTriggeredAbility {
        ability: ability_value(registers, ability.index)?,
        second,
        subject: target_value(registers, subject.index)?.clone(),
        duration: duration_value(registers, duration.index)?,
        captures,
    });
    Ok(())
}

#[test]
fn departure_receipt_is_one_operand_even_when_empty() {
    use super::TargetRef;
    use crate::state::ObjectReference;
    use vizier_content_magic::AbilityDefId;
    use vizier_core::ObjectId;
    use vizier_rules::{CREATED_OBJECTS_CAPTURE, DurationKind, MAXIMUM_BOUNDED_ITEMS, ValueType};

    let ability = AbilityDefId::from_index(3);
    let source = ObjectId::from_parts(11, 1);
    let inputs = [
        Register::new(0, ValueType::Ability),
        Register::new(1, ValueType::Target),
        Register::new(2, ValueType::Duration),
    ];
    let mut registers = RegisterFile::new(3);
    registers.insert(0, RuntimeValue::Ability(ability));
    registers.insert(1, RuntimeValue::Target(TargetRef::Object(source)));
    registers.insert(2, RuntimeValue::Duration(DurationKind::Permanent));
    for count in [0, 1, 3, MAXIMUM_BOUNDED_ITEMS, MAXIMUM_BOUNDED_ITEMS + 1] {
        let objects = (0..count)
            .map(|index| ObjectReference::Live(ObjectId::from_parts(u32::from(index), 2)))
            .collect::<Vec<_>>();
        let captures = BTreeMap::from([
            (
                vizier_content_magic::token_copy_program::EXPLICIT_SOURCE.tag,
                RuntimeValue::Object(ObjectReference::Live(source)),
            ),
            (
                CREATED_OBJECTS_CAPTURE,
                RuntimeValue::ObjectSet(objects.clone()),
            ),
        ]);
        let mut effects = Vec::new();
        let result = evaluate(
            &inputs,
            &registers,
            &captures,
            &BTreeSet::new(),
            &mut effects,
        );
        if count > MAXIMUM_BOUNDED_ITEMS {
            assert!(result.is_err());
            assert!(effects.is_empty());
        } else {
            result.unwrap();
            assert_eq!(
                effects,
                [ProgramEffect::CreateDelayedTriggeredAbility {
                    ability,
                    second: false,
                    subject: TargetRef::Object(source),
                    duration: DurationKind::Permanent,
                    captures: vec![ProgramCapture {
                        tag: CREATED_OBJECTS_CAPTURE,
                        value: ProgramCaptureValue::ObjectSet(objects),
                    }],
                }]
            );
        }
    }
}
