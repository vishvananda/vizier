use super::{DelayedTiming, ScheduledAction, ScheduledPlan};
use crate::{AbilitySpec, EffectSpec};

pub(super) fn analyze(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    let [
        EffectSpec::CreateToken { count, .. },
        EffectSpec::ScheduleEffect {
            unless_paid: None,
            boundary,
            effect: crate::ScheduledPayload::Resolve(effect),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if !matches!(effect.as_ref(), EffectSpec::RelocateTokensCreatedBySource)
        || !spec.targets.is_empty()
        || spec.mode_choice.is_some()
        || spec.duration.is_some()
    {
        return None;
    }
    let primary = match count {
        crate::ResolutionNumberExpression::SourcePower => {
            vizier_content_magic::token_lifecycle_program::source_power_batch(*boundary)
        }
        crate::ResolutionNumberExpression::Constant(count) => {
            vizier_content_magic::token_lifecycle_program::fixed_batch(*count, *boundary)?
        }
        _ => return None,
    };
    Some(ScheduledPlan::new(
        primary,
        DelayedTiming::Boundary(*boundary),
        ScheduledAction::MoveCapturedObjectSet(crate::ZoneMoveDestination::SharedRegion {
            region: vizier_rules::RegionKind::Exile,
            placement: crate::ZoneMovePlacement::Top,
        }),
    ))
}
