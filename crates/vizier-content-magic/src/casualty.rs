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

/// One copy of one captured object that keeps its targets (rule 707.10).
#[must_use]
pub fn is_same_targets_copy_program(program: &Program) -> bool {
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
                Operation::ConstBool { out: retarget, value: false },
                Operation::ApplyAction {
                    kind: ActionKind::CopyStackObject,
                    inputs,
                    continuation_slot: Some(0),
                    item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ] if inputs.as_slice() == [*source, *count, *retarget]
        )
}

/// Identifies the controller's optional decision before copying an observed spell.
#[must_use]
pub fn is_optional_observed_copy(ability: &AbilityDefinition, program: &Program) -> bool {
    ability.traits.contains(&AbilityTrait::OptionalResolution)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::SpellCast && trigger.captures.is_empty()
        })
        && ability.targets.is_empty()
        && ability.mode_choice.is_none()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_object_choice.is_none()
        && ability.resolution_number_choice.is_none()
        && (is_copy_program(program)
            || is_same_targets_copy_program(program)
            || is_marked_copy_program(program))
}

/// Whether the program copies once beside the record of a use limit and has
/// no other effect. The copy procedure commits the record with its copy, so a
/// declined copy uses nothing (rule 603.2h).
#[must_use]
pub fn is_marked_copy_program(program: &Program) -> bool {
    let sites = vizier_rules::inspect_invocations(program);
    sites
        .actions
        .iter()
        .any(|site| site.kind == ActionKind::CopyStackObject)
        && vizier_rules::actions_are_isolated_beside(program, ActionKind::TakeAbilityAction)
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
