//! An announced trigger target uses the canonical movement program, not an event capture.
use crate::{
    AbilityKind, AbilitySpec, EffectPrimitive, EffectSpec, ZoneMoveDestination, ZoneMovePlacement,
};
use vizier_rules::{
    Capability, IterationAuthority, Operation, Program, RegionKind, Register, SelectorKind,
    ValueType,
};

pub(super) fn lower_trigger(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    if spec.kind != AbilityKind::Triggered || target.maximum != 1 {
        return None;
    }
    let [EffectSpec::Primitive(EffectPrimitive::MoveTarget(movement))] = spec.effects.as_slice()
    else {
        return None;
    };
    let mut program = super::zone_move_program(movement)?;
    program.kind = vizier_rules::ProgramKind::TriggerResolution;
    match target.minimum {
        1 => Some(program),
        0 if movement.destination
            == (ZoneMoveDestination::OwnerRegion {
                region: RegionKind::Library,
                placement: ZoneMovePlacement::Top,
            })
            && !movement.optional
            && movement.granted.is_none()
            && !movement.exile_on_departure =>
        {
            use_announced_targets(program)
        }
        _ => None,
    }
}

fn use_announced_targets(mut program: Program) -> Option<Program> {
    let [target, controller, ability] = program.parameters.as_slice() else {
        return None;
    };
    let mut operations = std::mem::take(&mut program.operations);
    let Some(Operation::Return) = operations.pop() else {
        return None;
    };
    let targets = Register::new(11, ValueType::TargetSet);
    program
        .required_capabilities
        .insert(Capability::CandidateSelection);
    program.operations = vec![
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargets,
            inputs: vec![*ability],
            maximum: 1,
        },
        Operation::ForEach {
            collection: targets,
            item: *target,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ];
    program.parameters = vec![*controller, *ability];
    Some(program)
}
