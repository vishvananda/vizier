//! Temporary target changes followed by attached predefined token creation.
use crate::{AbilityKind, AbilitySpec, EffectRecipient, EffectSpec};
use vizier_rules::{
    ActionKind, Capability, IterationAuthority, Operation, Program, Register, SelectorKind,
    ValueType,
};

pub(crate) fn primary(spec: &AbilitySpec) -> Option<AbilitySpec> {
    let [
        first,
        EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached {
            recipient: EffectRecipient::Target,
            ..
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Spell
        || spec.targets.len() != 1
        || spec.duration.is_none()
        || !matches!(
            first,
            EffectSpec::Pump {
                recipient: EffectRecipient::Target,
                ..
            } | EffectSpec::GrantKeyword {
                recipient: EffectRecipient::Target,
                ..
            }
        )
    {
        return None;
    }
    let mut primary = spec.clone();
    primary.effects.pop();
    Some(primary)
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let primary = primary(spec)?;
    let mut program = match &primary.effects[0] {
        EffectSpec::Pump {
            power, toughness, ..
        } => {
            crate::compiler_continuous_effect::pump_resolution(power, toughness, primary.duration?)
        }
        EffectSpec::GrantKeyword { keyword, .. } => {
            crate::compiler_continuous_effect::keyword_resolution(*keyword, primary.duration?)
        }
        _ => return None,
    };
    let target = program.parameters[0];
    let ability = program.parameters[1];
    let next = crate::compiler_schedule::plan::maximum_register_index(&program).checked_add(1)?;
    let definition = Register::new(next, ValueType::Definition);
    let controller = Register::new(next.checked_add(1)?, ValueType::Player);
    program.parameters.extend([definition, controller]);
    if program.operations.pop()? != Operation::Return {
        return None;
    }
    program.operations.push(Operation::ApplyAction {
        kind: ActionKind::TokenCreationAttached,
        inputs: vec![target, definition, controller],
        continuation_slot: None,
        item_bound: 1,
    });
    program.required_capabilities.extend([
        Capability::CoreAction(ActionKind::TokenCreationAttached),
        Capability::CreateTokenProposal,
    ]);
    let maximum = spec.targets[0].maximum;
    if maximum > 1 {
        program.parameters.remove(0);
        let targets = Register::new(next.checked_add(2)?, ValueType::TargetSet);
        let operations = std::mem::take(&mut program.operations);
        program.operations = vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum,
            },
            Operation::ForEach {
                collection: targets,
                item: target,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations,
            },
        ];
        program
            .required_capabilities
            .insert(Capability::CandidateSelection);
    }
    program.operations.push(Operation::Return);
    Some(program)
}
