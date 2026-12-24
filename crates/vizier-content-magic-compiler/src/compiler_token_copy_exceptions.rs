//! Printed self-copy exceptions lower into copiable values and a delayed companion.
use crate::{AbilityKind, AbilitySpec, EffectSpec};

pub(crate) fn schedule(spec: &AbilitySpec) -> Option<crate::compiler_schedule::ScheduledPlan> {
    if !matches!(spec.kind, AbilityKind::Triggered | AbilityKind::Activated)
        || !spec.targets.is_empty()
    {
        return None;
    }
    let [
        EffectSpec::TokenCopyWithKeywordException {
            keyword,
            loses_soulbond,
            boundary,
            ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(crate::compiler_schedule::ScheduledPlan::new(
        vizier_content_magic::token_copy_program::program(
            keyword.runtime_tag(),
            *loses_soulbond,
            *boundary,
            match spec.kind {
                AbilityKind::Activated => vizier_rules::ProgramKind::Resolution,
                AbilityKind::Triggered => vizier_rules::ProgramKind::TriggerResolution,
                AbilityKind::Spell | AbilityKind::Static => return None,
            },
        ),
        crate::compiler_schedule::DelayedTiming::Boundary(*boundary),
        crate::compiler_schedule::ScheduledAction::MoveCapturedObject(
            crate::ZoneMoveDestination::SharedRegion {
                region: vizier_rules::RegionKind::Exile,
                placement: crate::ZoneMovePlacement::Top,
            },
        ),
    ))
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::TokenCopyWithKeywordException {
        token,
        keyword,
        loses_soulbond,
        boundary,
    } = effect
    else {
        return false;
    };
    hash.bytes(b"effect.create-source-copy-token-v1");
    hash.i64(keyword.runtime_tag());
    hash.bool(*loses_soulbond);
    hash.tag(boundary.tag());
    crate::hash::hash_token_spec(hash, &crate::ResolutionNumberExpression::Constant(1), token);
    true
}
