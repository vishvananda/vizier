//! A temporary stat modifier on the object captured by a trigger, without targeting.
use crate::{AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Pump {
            power,
            toughness,
            recipient: EffectRecipient::ResolutionObject { index: 0 },
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Triggered
        || !spec.targets.is_empty()
        || !matches!(
            (power, toughness),
            (NumberExpr::Constant(_), NumberExpr::Constant(_))
        )
    {
        return None;
    }
    let mut program = crate::compiler_continuous_effect::pump_resolution(
        power,
        toughness,
        spec.duration.clone()?,
    );
    let target = program.parameters[0];
    let ability = program.parameters[1];
    // Put the captured object above the registers used by the shared pump builder.
    let object = Register::new(5, ValueType::Object);
    program.kind = ProgramKind::TriggerResolution;
    program.parameters = vec![object, ability];
    program
        .required_capabilities
        .remove(&Capability::TargetValidation);
    program.operations.splice(
        0..1,
        [Operation::AsTarget {
            out: target,
            input: object,
        }],
    );
    Some(program)
}
