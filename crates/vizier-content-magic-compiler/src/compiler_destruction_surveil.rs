//! Compose targeted destruction with the existing surveil action sequence.
use crate::{AbilityKind, AbilitySpec, EffectRecipient, EffectSpec};
use vizier_rules::{Operation, Program, Register, ValueType};

pub(super) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    let [
        destroy @ EffectSpec::DestroyObject {
            recipient: EffectRecipient::Target,
            ..
        },
        tail,
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Spell || spec.targets.len() != 1 {
        return None;
    }
    let mut tail_spec = spec.clone();
    tail_spec.effects = vec![tail.clone()];
    let mut tail_program = crate::compiler_ordered_zones::lower_effects(&tail_spec)?;
    let mut program = crate::compiler_effects::lower_destruction(destroy)?;
    // The controller is a second parameter; the destruction policy becomes a local.
    let controller = Register::new(1, ValueType::Player);
    let boolean = Register::new(2, ValueType::Bool);
    program.parameters.push(controller);
    for operation in &mut program.operations {
        match operation {
            Operation::ConstBool { out, .. } => *out = boolean,
            Operation::ApplyAction { inputs, .. } => inputs[1] = boolean,
            _ => {}
        }
    }
    let EffectSpec::ReorderRegionTop { count, .. } = tail else {
        return None;
    };
    tail_program.operations = crate::compiler_ordered_zones::surveil::operations(
        controller,
        Register::new(3, ValueType::Region),
        Register::new(4, ValueType::Region),
        Register::new(5, ValueType::Int),
        *count,
    );
    program.operations.pop();
    program.operations.extend(tail_program.operations);
    program
        .required_capabilities
        .extend(tail_program.required_capabilities);
    Some(program)
}
