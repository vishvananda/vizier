//! Typed companion definitions for reflexive triggers after resolution payments.
use crate::{AbilityAst, AbilityKind, ResolutionPaymentCostSpec};
use vizier_rules::{Operation, Program, ProgramKind, Register, ValueType};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReflexiveSpec {
    pub ordinal: u32,
    pub ability: Box<AbilityAst>,
    pub syntax: &'static str,
    pub mechanic: &'static str,
}

pub(super) fn prepare(
    ast: &mut AbilityAst,
    index: usize,
) -> Option<(u32, AbilityAst, &'static str, &'static str)> {
    let AbilityAst::TriggeredEffects { trigger, .. } = ast else {
        return None;
    };
    let (ResolutionPaymentCostSpec::CollectEvidence {
        reflexive: Some(reflexive),
        ..
    }
    | ResolutionPaymentCostSpec::FixedReflexive { reflexive, .. }) =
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

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Triggered
        || !spec.effects.is_empty()
        || !spec.targets.is_empty()
        || !spec.resolution_payment.as_ref().is_some_and(|payment| {
            matches!(
                payment.cost,
                ResolutionPaymentCostSpec::CollectEvidence { .. }
                    | ResolutionPaymentCostSpec::FixedReflexive { .. }
            )
        })
    {
        return None;
    }
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: if matches!(
            spec.resolution_payment.as_ref()?.cost,
            ResolutionPaymentCostSpec::FixedReflexive { .. }
        ) {
            Vec::new()
        } else {
            vec![Register::new(0, ValueType::Object)]
        },
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::default(),
        operations: vec![Operation::Return],
    })
}
