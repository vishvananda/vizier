//! One stat modification applied to each legal target in a bounded target group.
use crate::{AbilitySpec, EffectRecipient, EffectSpec};
use vizier_rules::{
    Capability, IterationAuthority, Operation, Program, Register, SelectorKind, ValueType,
};

pub(super) fn resolution(spec: &AbilitySpec) -> Option<Program> {
    let [group] = spec.targets.as_slice() else {
        return None;
    };
    if group.maximum <= 1 {
        return None;
    }
    let [
        EffectSpec::Pump {
            power,
            toughness,
            recipient: EffectRecipient::Target,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let mut program =
        super::power_toughness_resolution(power, Some(toughness), spec.duration.clone()?);
    let target = program.parameters.remove(0);
    let ability = *program.parameters.first()?;
    let targets = Register::new(
        crate::compiler_schedule::plan::maximum_register_index(&program).checked_add(1)?,
        ValueType::TargetSet,
    );
    if program.operations.pop()? != Operation::Return {
        return None;
    }
    let effects = std::mem::take(&mut program.operations);
    program.operations = vec![
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargets,
            inputs: vec![ability],
            maximum: group.maximum,
        },
        Operation::ForEach {
            collection: targets,
            item: target,
            maximum: group.maximum,
            authority: IterationAuthority::FiniteCollection,
            operations: effects,
        },
        Operation::Return,
    ];
    program
        .required_capabilities
        .insert(Capability::CandidateSelection);
    Some(program)
}
