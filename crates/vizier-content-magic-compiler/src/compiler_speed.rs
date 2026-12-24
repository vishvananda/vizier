//! Oracle speed-dependent card flow, lowered to the shared player-speed query.
use crate::{AbilityKind, EffectRecipient, EffectSpec, NumberExpr, NumberVariable};
use vizier_rules::Program;

pub(super) fn lower_composed(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count,
            recipient: EffectRecipient::AbilityController,
        }),
        EffectSpec::LoseLife {
            amount,
            recipient: EffectRecipient::AbilityController,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (spec.kind == AbilityKind::Triggered
        && spec.targets.is_empty()
        && *count == NumberExpr::Variable(NumberVariable::ControllerSpeed)
        && amount == count)
        .then(vizier_content_magic::speed_program::draw_and_lose_life)
}

/// Intrinsic keywords can require executable player-owned rule programs even
/// though they do not produce a card-owned ability in the catalog.
pub(super) fn required_capabilities(
    card: &crate::CompiledCard,
) -> std::collections::BTreeSet<vizier_rules::Capability> {
    if card
        .card
        .keywords
        .iter()
        .any(|name| name == "Start your engines!")
    {
        vizier_content_magic::speed_program::increase().required_capabilities
    } else {
        std::collections::BTreeSet::new()
    }
}
