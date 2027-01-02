use super::{
    ActionKind, EvaluationError, ProgramCapture, ProgramCaptureValue, ProgramEffect, Register,
    RegisterFile, RuntimeValue, ability_value, duration_value, int_value, program_captures,
    target_value,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    captures: &BTreeMap<u16, RuntimeValue>,
    invalid_captures: &BTreeSet<u16>,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    // A fourth operand is the index of the payload.
    let (ability, subject, duration, index) = match inputs {
        [ability, subject, duration] => (ability, subject, duration, None),
        [ability, subject, duration, index] => (
            ability,
            subject,
            duration,
            Some(int_value(registers, index.index)?),
        ),
        _ => {
            return Err(EvaluationError::UnsupportedAction(
                ActionKind::CreateDelayedTriggeredAbility,
            ));
        }
    };
    // A payload with an index takes only the value that was captured for it.
    // An illegal target of another instruction does not stop it, and no value
    // of that instruction travels with it (rule 608.2b).
    let own = |tag: &u16| {
        *tag == vizier_rules::SCHEDULED_REFERENCE_CAPTURE
            || vizier_rules::kept_by_created_ability(*tag)
    };
    let apart = index.is_some();
    if invalid_captures.iter().any(|tag| !apart || own(tag)) {
        return Ok(());
    }
    // A dedicated creation receipt travels as one operand even when empty.
    // Sets that other instructions gathered remain local to their frame.
    let captures = if apart {
        let own = captures
            .iter()
            .filter(|(tag, _)| own(tag))
            .map(|(tag, value)| (*tag, value.clone()))
            .collect();
        program_captures(&own)?
    } else if let Some(RuntimeValue::ObjectSet(objects)) =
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
            .filter(|(_, value)| {
                !matches!(
                    value.value_type(),
                    vizier_rules::ValueType::ObjectSet | vizier_rules::ValueType::PlayerSet
                )
            })
            .map(|(tag, value)| (*tag, value.clone()))
            .collect();
        program_captures(&local)?
    };
    effects.push(ProgramEffect::CreateDelayedTriggeredAbility {
        ability: ability_value(registers, ability.index)?,
        second: index == Some(1),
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

/// A creation with an index keeps only its own value, and an illegal target
/// of another instruction does not stop it (rule 608.2b).
#[cfg(test)]
#[test]
fn a_payload_index_takes_only_the_value_kept_for_it() {
    use super::TargetRef;
    use vizier_content_magic::AbilityDefId;
    use vizier_core::ObjectId;
    use vizier_rules::{DurationKind, SCHEDULED_REFERENCE_CAPTURE as OWN, ValueType};

    const OTHER: u16 = 7;
    let object = |slot| RuntimeValue::Target(TargetRef::Object(ObjectId::from_parts(slot, 1)));
    let mut registers = RegisterFile::new(4);
    registers.insert(0, RuntimeValue::Ability(AbilityDefId::from_index(3)));
    registers.insert(1, object(11));
    registers.insert(2, RuntimeValue::Duration(DurationKind::UntilEndOfTurn));
    let inputs = [
        Register::new(0, ValueType::Ability),
        Register::new(1, ValueType::Target),
        Register::new(2, ValueType::Duration),
        Register::new(3, ValueType::Int),
    ];
    let captures = BTreeMap::from([(OTHER, object(12)), (OWN, object(13))]);
    let mut created = |inputs: &[Register], index: i64, invalid: &[u16]| {
        registers.insert(3, RuntimeValue::Int(index));
        let mut effects = Vec::new();
        let invalid = invalid.iter().copied().collect();
        evaluate(inputs, &registers, &captures, &invalid, &mut effects).unwrap();
        effects.into_iter().next().map(|effect| {
            let ProgramEffect::CreateDelayedTriggeredAbility {
                second, captures, ..
            } = effect
            else {
                panic!("one creation: {effect:?}");
            };
            (
                second,
                captures.iter().map(|kept| kept.tag).collect::<Vec<_>>(),
            )
        })
    };
    assert_eq!(
        created(&inputs[..3], 0, &[]),
        Some((false, vec![OTHER, OWN]))
    );
    assert_eq!(created(&inputs[..3], 0, &[OTHER]), None);
    assert_eq!(created(&inputs, 0, &[OTHER]), Some((false, vec![OWN])));
    assert_eq!(created(&inputs, 1, &[OTHER]), Some((true, vec![OWN])));
    assert_eq!(created(&inputs, 0, &[OWN]), None);
}
