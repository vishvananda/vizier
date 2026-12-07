//! Independent optional destruction targets use the shared selector grammar.
use crate::{EffectRecipient, EffectSpec};

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    let maximum = u16::try_from(spec.targets.len()).ok()?;
    (spec.kind == crate::AbilityKind::Spell
        && (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(&maximum)
        && spec.targets.len() == spec.effects.len()
        && spec
            .targets
            .iter()
            .all(|t| t.minimum == 0 && t.maximum == 1 && t.distinct)
        && spec.effects.iter().all(|effect| {
            matches!(
                effect,
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: true
                }
            )
        }))
    .then(|| crate::compiler_effects::announced_target_destruction(maximum, true))
}
