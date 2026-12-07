//! Retain the search owner's typed selection across ability envelopes.
use crate::{EffectPrimitive, EffectSpec, LibrarySearchPlan, ResolutionObjectChoiceSpec};

pub(crate) fn choice(effects: &[EffectSpec]) -> Option<ResolutionObjectChoiceSpec> {
    let [
        EffectSpec::Primitive(EffectPrimitive::SearchRegion {
            plan: LibrarySearchPlan::Selected { choice, .. },
            ..
        }),
    ] = effects
    else {
        return None;
    };
    Some((**choice).clone())
}

pub(super) fn lower(effect: &EffectSpec) -> Option<vizier_rules::Program> {
    let EffectSpec::Primitive(EffectPrimitive::SearchRegion {
        plan: LibrarySearchPlan::Selected { owner, choice },
        destination,
        optional,
    }) = effect
    else {
        return None;
    };
    if choice.minimum > choice.maximum {
        return None;
    }
    super::lower_effect(&EffectSpec::Primitive(EffectPrimitive::SearchRegion {
        plan: LibrarySearchPlan::Fixed {
            owner: *owner,
            count: choice.maximum,
        },
        destination: *destination,
        optional: *optional,
    }))
}
