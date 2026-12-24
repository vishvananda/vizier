//! Undergrowth is an ability word (CR 207.2c); the clause supplies its rule.
use crate::{AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, NumberQuery};
use vizier_content_magic::graveyard_count_program;
use vizier_rules::{Program, ProgramKind};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [effect] = spec.effects.as_slice() else {
        return None;
    };
    let EffectSpec::Primitive(EffectPrimitive::DealDamage {
        amount: NumberExpr::Extension(NumberQuery::GraveyardCardTypeCount(card_type)),
        recipient: EffectRecipient::Target,
        ..
    }) = effect
    else {
        return None;
    };
    let kind = if spec.kind == crate::AbilityKind::Triggered {
        ProgramKind::TriggerResolution
    } else {
        ProgramKind::Resolution
    };
    Some(graveyard_count_program::program(*card_type, kind))
}

#[cfg(test)]
#[path = "compiler_undergrowth_tests.rs"]
pub(crate) mod tests;
