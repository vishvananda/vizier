//! Bounded selected exile and return of its actual committed arrivals.
use super::{DelayedTiming, ScheduledAction, ScheduledPlan};
use crate::{
    AbilityKind, AbilitySpec, EffectPlayer, EffectRecipient, EffectSpec, ObjectSetSelector,
    ObjectSetTapHistory, ObjectSetZoneChangeFollowup, ObjectSetZoneChangeReason,
    ObjectSetZoneChangeSelection, PermanentType, ZoneMoveDestination, ZoneMovePlacement,
};
use vizier_rules::{RegionKind, ScheduleBoundaryKind, ScheduleStep};

pub(crate) fn effect() -> EffectSpec {
    EffectSpec::ObjectSetZoneChange {
        selection: ObjectSetZoneChangeSelection::Region(ObjectSetSelector {
            color: None,
            color_negated: false,
            region: RegionKind::Battlefield,
            region_owner: None,
            permanent_types: Vec::new(),
            controller: Some(EffectRecipient::AbilityController),
            owner: Some(EffectPlayer::AbilityController),
            required_subtypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            excluded_keywords: Vec::new(),
            nontoken: false,
            tapped: None,
            tap_history: ObjectSetTapHistory::Any,
            original_expansion: None,
            exclude_source: true,
        }),
        excluded_types: vec![PermanentType::Land],
        destination: ZoneMoveDestination::SharedRegion {
            region: RegionKind::Exile,
            placement: ZoneMovePlacement::Top,
        },
        reason: ObjectSetZoneChangeReason::Move,
        reveal: false,
        followup: ObjectSetZoneChangeFollowup::ChooseAndReturnExileArrivalsAtNextEndStep,
    }
}

pub(super) fn analyze(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if spec.kind != AbilityKind::Triggered
        || spec.activation.is_some()
        || !spec.targets.is_empty()
        || spec.effects.as_slice() != [effect()]
    {
        return None;
    }
    Some(ScheduledPlan::new(
        vizier_content_magic::selected_owned_nonland_exile_return_program(),
        DelayedTiming::Boundary(ScheduleBoundaryKind::any(ScheduleStep::End)),
        ScheduledAction::ReturnCapturedExileSetToControllerBattlefield,
    ))
}
