//! A resolution-selected reveal followed by one symbol-scaled life proposal.
use crate::{AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, NumberQuery};

pub(super) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    let [
        EffectSpec::Primitive(EffectPrimitive::Reveal),
        EffectSpec::Primitive(EffectPrimitive::LifeGain {
            amount: NumberExpr::Extension(NumberQuery::SelectedManaSymbols { color, per_symbol }),
            recipient: EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(vizier_content_magic::chroma_reveal::program(
        *color,
        *per_symbol,
    ))
}
