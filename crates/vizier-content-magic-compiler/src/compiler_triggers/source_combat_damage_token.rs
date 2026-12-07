use crate::{EffectSpec, TargetSpecPredicate, TriggerSubject};

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    (spec.kind == crate::AbilityKind::Triggered && spec.targets.is_empty()).then_some(())?;
    let trigger = spec.trigger.as_ref()?;
    (trigger.event == crate::TriggerEventKind::Damage
        && trigger.subject == TriggerSubject::SourceCombatDamage
        && trigger.object_filter == Some(TargetSpecPredicate::Player))
    .then_some(())?;
    if let [
        EffectSpec::CountedObjects {
            amount,
            consumer: crate::ability_spec::ObjectCountConsumer::CreateTokens { token },
        },
    ] = spec.effects.as_slice()
    {
        return crate::compiler_token::lower_counted(spec.kind, amount, token, true);
    }
    let [
        EffectSpec::CreateToken {
            count: count @ crate::ResolutionNumberExpression::Constant(_),
            token,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (token.entry_mode == crate::TokenEntryMode::Standard && !token.copy_target).then_some(())?;
    let mut program = crate::compiler_token::lower(count);
    program.kind = vizier_rules::ProgramKind::TriggerResolution;
    // The first player consumes the damaged player observation. Token ownership
    // belongs to the controller captured when the granted ability triggered.
    let controller = vizier_rules::Register::new(3, vizier_rules::ValueType::Player);
    program.parameters.push(controller);
    for operation in &mut program.operations {
        if let vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::CreateToken,
            inputs,
        } = operation
        {
            inputs[1] = controller;
        }
    }
    Some(program)
}
