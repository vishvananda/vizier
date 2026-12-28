//! Backup reuses canonical counter proposals and temporary characteristic effects.
use super::{
    EvaluationError, ProgramCapture, ProgramCaptureValue, ProgramEffect, RegisterFile,
    RuntimeValue, int_value, object_value, require, target_value,
};
use crate::state::{ObjectReference, TargetRef};
use vizier_rules::{ActionKind, DurationKind, Register, ValueType};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [source, target, ability, count, grants] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Backup));
    };
    let source = object_value(registers, source.index)?;
    let target = target_value(registers, target.index)?;
    let count = int_value(registers, count.index)?;
    let RuntimeValue::Bool(grants) = require(registers, grants.index, ValueType::Bool)? else {
        unreachable!()
    };
    let TargetRef::Object(object) = target else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Backup));
    };
    if count < 0 {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Backup));
    }
    if count > 0 {
        effects.push(ProgramEffect::CounterChange {
            target: target.clone(),
            counter_kind: vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
            amount: count,
        });
    }
    if *grants && *source != ObjectReference::Live(*object) {
        effects.push(ProgramEffect::CreateContinuousEffect {
            resolution: None,
            ability: super::super::ability_value(registers, ability.index)?,
            duration: DurationKind::UntilEndOfTurn,
            captures: vec![ProgramCapture {
                tag: 0,
                value: ProgramCaptureValue::Target(target.clone()),
            }],
        });
    }
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::{
        DurationKind, ObjectReference, ProgramCapture, ProgramCaptureValue, ProgramEffect,
        Register, RegisterFile, RuntimeValue, TargetRef, evaluate,
    };
    use vizier_content_magic::AbilityDefId;
    use vizier_core::ObjectId;

    pub fn self_other_and_zero_keep_independent_counter_and_grant_semantics() {
        let source = ObjectId::from_parts(3, 1);
        let other = ObjectId::from_parts(4, 1);
        let ability = AbilityDefId::from_index(7);
        for (recipient, amount, grants, expected_grant) in [
            (source, 2, true, false),
            (other, 2, true, true),
            (other, 0, true, true),
            (other, 3, false, false),
            (ObjectId::from_parts(3, 2), 1, true, true),
        ] {
            let mut registers = RegisterFile::new(5);
            let values = [
                RuntimeValue::Object(ObjectReference::Live(source)),
                RuntimeValue::Target(TargetRef::Object(recipient)),
                RuntimeValue::Ability(ability),
                RuntimeValue::Int(amount),
                RuntimeValue::Bool(grants),
            ];
            let inputs = values
                .iter()
                .enumerate()
                .map(|(index, value)| {
                    Register::new(u16::try_from(index).unwrap(), value.value_type())
                })
                .collect::<Vec<_>>();
            for (index, value) in values.into_iter().enumerate() {
                registers.insert(u16::try_from(index).unwrap(), value);
            }
            let mut effects = Vec::new();
            evaluate(&inputs, &registers, &mut effects).unwrap();
            let mut expected = Vec::new();
            if amount > 0 {
                expected.push(ProgramEffect::CounterChange {
                    target: TargetRef::Object(recipient),
                    counter_kind: vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
                    amount,
                });
            }
            if expected_grant {
                expected.push(ProgramEffect::CreateContinuousEffect {
                    resolution: None,
                    ability,
                    duration: DurationKind::UntilEndOfTurn,
                    captures: vec![ProgramCapture {
                        tag: 0,
                        value: ProgramCaptureValue::Target(TargetRef::Object(recipient)),
                    }],
                });
            }
            assert_eq!(effects, expected);
        }
    }
}
