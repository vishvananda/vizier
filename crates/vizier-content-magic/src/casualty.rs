//! Canonical fixed-count copies of a captured stack object.
use crate::{AbilityDefinition, AbilityTrait, TriggerEventKind};

/// Identifies the copy of one captured object, including its new-target continuation.
#[must_use]
pub fn is_copy_program(program: &Program) -> bool {
    let [source] = program.parameters.as_slice() else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && source.value_type == ValueType::Object
        && program.captures.is_empty()
        && matches!(
            program.operations.as_slice(),
            [
                Operation::ConstInt { out: count, value: 1 },
                Operation::ApplyAction {
                    kind: ActionKind::CopyStackObject,
                    inputs,
                    continuation_slot: Some(0),
                    item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ] if inputs.as_slice() == [*source, *count]
        )
}

/// Identifies the controller's optional decision before copying an observed spell.
#[must_use]
pub fn is_optional_observed_copy(ability: &AbilityDefinition, program: &Program) -> bool {
    ability.traits.contains(&AbilityTrait::OptionalResolution)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::SpellCast
                && trigger.captures.is_empty()
                && trigger.condition_program.is_none()
                && trigger.intervening_condition.is_none()
        })
        && ability.targets.is_empty()
        && ability.mode_choice.is_none()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_number_choice.is_none()
        && is_copy_program(program)
}

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};
#[must_use]
pub fn copy_program() -> Program {
    copy_program_with_kind(ActionKind::CopyStackObject)
}

#[must_use]
pub fn copy_with_loyalty_x_program() -> Program {
    copy_program_with_kind(ActionKind::CasualtyLoyaltyCopy)
}

fn copy_program_with_kind(kind: ActionKind) -> Program {
    let source = Register::new(0, ValueType::Object);
    let count = Register::new(1, ValueType::Int);
    let mut required_capabilities =
        std::collections::BTreeSet::from([Capability::CoreAction(kind)]);
    required_capabilities.extend(kind.contract().required_capabilities.iter().copied());
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities,
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ApplyAction {
                kind,
                inputs: vec![source, count],
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}
