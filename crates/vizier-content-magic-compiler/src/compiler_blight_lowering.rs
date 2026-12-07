//! Blight suspends at its own instruction, after all preceding effects.
use crate::{AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{Program, ProgramKind};

pub(crate) fn lower_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::PerformBlight { amount } = effect else {
        return None;
    };
    program(*amount, kind, None)
}

pub(crate) fn lower_composed(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(draw),
            recipient: EffectRecipient::AbilityController,
        }),
        EffectSpec::PerformBlight { amount },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (*draw > 0).then_some(())?;
    program(*amount, spec.kind, Some(*draw))
}

fn program(amount: u16, kind: AbilityKind, draw: Option<i64>) -> Option<Program> {
    vizier_content_magic::blight_program(
        amount,
        match kind {
            AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
            AbilityKind::Triggered => ProgramKind::TriggerResolution,
            AbilityKind::Static => return None,
        },
        draw,
    )
}
