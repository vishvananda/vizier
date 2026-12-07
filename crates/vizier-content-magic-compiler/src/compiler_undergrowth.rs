//! Undergrowth is an ability word (CR 207.2c); the clause supplies its rule.
use crate::{AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, NumberQuery};
use vizier_content_magic::graveyard_count_program::{self, Outcome};
use vizier_rules::{Program, ProgramKind};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [effect] = spec.effects.as_slice() else {
        return None;
    };
    let (card_type, outcome) = match effect {
        EffectSpec::EntersWithCounters {
            counter,
            count:
                crate::EntryCounterAmount::Expression(NumberExpr::Extension(
                    NumberQuery::GraveyardCardTypeCount(card_type),
                )),
        } => (*card_type, Outcome::Entry(*counter)),
        EffectSpec::Primitive(EffectPrimitive::DealDamage {
            amount: NumberExpr::Extension(NumberQuery::GraveyardCardTypeCount(card_type)),
            recipient: EffectRecipient::Target,
            ..
        }) => (*card_type, Outcome::Damage),
        _ => return None,
    };
    let kind = match spec.kind {
        crate::AbilityKind::Static => ProgramKind::Replacement,
        crate::AbilityKind::Triggered => ProgramKind::TriggerResolution,
        _ => ProgramKind::Resolution,
    };
    Some(graveyard_count_program::program(card_type, outcome, kind))
}

#[cfg(test)]
#[path = "compiler_undergrowth_tests.rs"]
pub(crate) mod tests;
