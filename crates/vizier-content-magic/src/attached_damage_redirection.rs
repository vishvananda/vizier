use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, ValueType};

#[must_use]
pub fn is_attached_damage_redirection_to_target(program: &Program) -> bool {
    let [target] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::RedirectAttachedDamageToTarget,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::Resolution
        && program.captures.is_empty()
        && program
            .required_capabilities
            .contains(&Capability::TargetValidation)
        && program
            .required_capabilities
            .contains(&Capability::CoreAction(
                ActionKind::RedirectAttachedDamageToTarget,
            ))
        && target.value_type == ValueType::Target
        && validated == target
        && inputs.as_slice() == [*target]
}
