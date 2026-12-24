//! Entry energy, an optional player-counter payment, then a separate reflexive trigger.
use crate::{AbilityAst, AbilityKind, ResolutionPaymentCostSpec};
use vizier_rules::{Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn prepare(
    ast: &mut AbilityAst,
    index: usize,
) -> Option<(u32, AbilityAst, &'static str, &'static str)> {
    let AbilityAst::TriggeredEffects { trigger, .. } = ast else {
        return None;
    };
    let ResolutionPaymentCostSpec::PlayerCounters { reflexive, .. } =
        &mut trigger.resolution_payment.as_mut()?.cost
    else {
        return None;
    };
    reflexive.ordinal = u32::MAX.checked_sub(u32::try_from(index).ok()?)?;
    Some((
        reflexive.ordinal,
        *reflexive.ability.clone(),
        reflexive.syntax,
        reflexive.mechanic,
    ))
}

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    (spec.kind == AbilityKind::Triggered
        && spec.effects.is_empty()
        && spec.targets.is_empty()
        && spec.resolution_payment.as_ref().is_some_and(|payment| {
            matches!(
                payment.cost,
                ResolutionPaymentCostSpec::PlayerCounters { .. }
            )
        }))
    .then_some(())?;
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![Register::new(0, ValueType::Object)],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::new(),
        operations: vec![Operation::Return],
    })
}
