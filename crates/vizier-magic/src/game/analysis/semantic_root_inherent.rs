//! Source-less player abilities reconstructed through production queue/object owners.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{RootBinder, SemanticSetup, SimulationError, setup_error};
use crate::state::{
    MagicEventKind, PendingTrigger, PendingTriggerOrigin, RegionPlacement, TriggerId,
    TriggerPlacement,
};
use crate::{MagicEngine, SemanticInherentAnnouncement, SemanticObjectReferences};
use vizier_core::ObjectId;

pub(super) fn pending(
    engine: &MagicEngine,
    announcement: &SemanticInherentAnnouncement,
    binder: &mut RootBinder<'_>,
    trigger: TriggerId,
    placement: TriggerPlacement,
) -> Result<PendingTrigger, SimulationError> {
    use crate::state::InherentAbilityKind;
    let captured = match announcement.kind {
        InherentAbilityKind::MonarchTransfer => vec![crate::state::TypedValue::Object(
            crate::SemanticEffectBinder::object(
                binder,
                announcement
                    .subject
                    .as_ref()
                    .ok_or(SimulationError::InvalidObservation)?,
            )?,
        )],
        InherentAbilityKind::IncreaseSpeed
        | InherentAbilityKind::MonarchDraw
        | InherentAbilityKind::TakeInitiative(_)
        | InherentAbilityKind::VentureIntoUndercity
        | InherentAbilityKind::Radiation
        | InherentAbilityKind::Planeswalking
            if announcement.subject.is_none() =>
        {
            Vec::new()
        }
        InherentAbilityKind::IncreaseSpeed
        | InherentAbilityKind::MonarchDraw
        | InherentAbilityKind::TakeInitiative(_)
        | InherentAbilityKind::VentureIntoUndercity
        | InherentAbilityKind::Radiation
        | InherentAbilityKind::Planeswalking => {
            return Err(SimulationError::InvalidObservation);
        }
    };
    if trigger.0 < engine.state.next_trigger.0 || engine.player(announcement.controller).is_none() {
        return Err(SimulationError::InvalidObservation);
    }
    let recipient = match announcement.kind {
        crate::state::InherentAbilityKind::TakeInitiative(player) => player,
        crate::state::InherentAbilityKind::IncreaseSpeed
        | crate::state::InherentAbilityKind::VentureIntoUndercity
        | crate::state::InherentAbilityKind::MonarchDraw
        | crate::state::InherentAbilityKind::MonarchTransfer
        | crate::state::InherentAbilityKind::Radiation
        | crate::state::InherentAbilityKind::Planeswalking => announcement.controller,
    };
    if engine.player(recipient).is_none() {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(PendingTrigger {
        id: trigger,
        origin: PendingTriggerOrigin::Inherent(announcement.kind),
        placement,
        controller: announcement.controller,
        caused_by: engine.state.next_event,
        captured,
    })
}

pub(super) fn announce(
    setup: &mut SemanticSetup,
    references: &SemanticObjectReferences,
    binder: &mut RootBinder<'_>,
) -> Result<ObjectId, SimulationError> {
    if !references.valid_inherent_shape() {
        return Err(SimulationError::InvalidObservation);
    }
    let announcement = references
        .inherent
        .as_ref()
        .ok_or(SimulationError::InvalidObservation)?;
    let engine = setup.engine();
    let (game, flow) = (engine.state.active_game_id(), engine.active_flow_id());
    let trigger = pending(
        engine,
        announcement,
        binder,
        engine.state.next_trigger,
        TriggerPlacement::Ready,
    )?;
    let before = engine.active_flow().pending_triggers.clone();
    let mut queued = before.clone();
    queued.push_back(trigger.clone());
    setup
        .stage(vec![MagicEventKind::PendingTriggersChanged {
            game,
            flow,
            before: before.clone(),
            after: queued.clone(),
        }])
        .map_err(setup_error)?;
    let engine = setup.engine();
    let id = engine
        .state
        .objects()
        .next_ids_with_limit(1, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| SimulationError::WorkBudget)?[0];
    let object = crate::game::speed::stack_object(&engine.state, id, &trigger, announcement.kind);
    setup
        .stage(vec![
            MagicEventKind::PendingTriggersChanged {
                game,
                flow,
                before: queued,
                after: before,
            },
            MagicEventKind::ObjectCreated {
                object: Box::new(object),
                placement: RegionPlacement::Top,
            },
        ])
        .map_err(setup_error)?;
    Ok(id)
}
