//! Stack edits preserve real spell/ability payloads and their references.
use std::collections::BTreeSet;
use vizier_core::{ObjectId, PlayerId};

use super::{PositionEditError, SemanticSetup};
use crate::state::{
    MagicEventKind, ObjectRole, PriorityState, RegionOrder, RegionReorderEvent, ZoneChangeRequest,
    ZoneKind,
};

pub(super) fn boundary(setup: &SemanticSetup) -> Result<(), PositionEditError> {
    let engine = setup.engine();
    if engine.active_flow().stack.resolving.is_some()
        || !matches!(engine.active_flow().priority, PriorityState::Window { .. })
    {
        return Err(PositionEditError::InvalidStack);
    }
    Ok(())
}

pub(super) fn copy_spell(
    setup: &mut SemanticSetup,
    object: ObjectId,
    controller: PlayerId,
) -> Result<(), PositionEditError> {
    boundary(setup)?;
    let engine = setup.engine();
    if engine.player(controller).is_none() {
        return Err(PositionEditError::MissingPlayer);
    }
    let entry = engine
        .state
        .active_object(object)
        .ok_or(PositionEditError::MissingObject)?;
    if entry.location != engine.location(ZoneKind::Stack, None) {
        return Err(PositionEditError::InvalidStack);
    }
    let ObjectRole::Spell(spell) = &entry.role else {
        return Err(PositionEditError::InvalidStack);
    };
    let id = engine
        .state
        .objects()
        .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| PositionEditError::Bounds)?[0];
    let copy = crate::game::copy_spell_object::create(
        engine,
        &crate::state::ObjectReference::Live(object),
        controller,
        id,
        spell.choices.clone(),
        None,
    )
    .ok_or(PositionEditError::InvalidStack)?;
    setup
        .stage(vec![MagicEventKind::ObjectCreated {
            object: Box::new(copy),
            placement: crate::state::RegionPlacement::Top,
        }])
        .map_err(|_| PositionEditError::InvalidPosition)?;
    reopen_priority(setup)
}

/// Reuse the typed stack constructor; this is creation, never another activation.
pub(super) fn copy_ability(
    setup: &mut SemanticSetup,
    object: ObjectId,
    controller: PlayerId,
) -> Result<(), PositionEditError> {
    boundary(setup)?;
    let engine = setup.engine();
    if engine.player(controller).is_none() {
        return Err(PositionEditError::MissingPlayer);
    }
    let source = engine
        .state
        .active_object(object)
        .ok_or(PositionEditError::MissingObject)?;
    if source.location != engine.location(ZoneKind::Stack, None) {
        return Err(PositionEditError::InvalidStack);
    }
    let ObjectRole::StackAbility(ability) = &source.role else {
        return Err(PositionEditError::InvalidStack);
    };
    let id = engine
        .state
        .objects()
        .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| PositionEditError::Bounds)?[0];
    let object = crate::game::copy_spell_object::create(
        engine,
        &crate::state::ObjectReference::Live(object),
        controller,
        id,
        ability.choices.clone(),
        None,
    )
    .ok_or(PositionEditError::InvalidStack)?;
    setup
        .stage(vec![MagicEventKind::ObjectCreated {
            object: Box::new(object),
            placement: crate::state::RegionPlacement::Top,
        }])
        .map_err(|_| PositionEditError::InvalidPosition)?;
    reopen_priority(setup)
}

pub(super) fn reorder(
    setup: &mut SemanticSetup,
    objects: &[ObjectId],
) -> Result<(), PositionEditError> {
    boundary(setup)?;
    let engine = setup.engine();
    let location = engine.location(ZoneKind::Stack, None);
    let region = engine
        .active_game()
        .regions
        .get(location.region)
        .ok_or(PositionEditError::InvalidStack)?;
    if region.order != RegionOrder::TopAtEnd
        || objects.len() != region.loose_objects.len()
        || objects.iter().copied().collect::<BTreeSet<_>>()
            != region
                .loose_objects
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
    {
        return Err(PositionEditError::InvalidOrder);
    }
    if region.loose_objects.as_slice() == objects {
        return Ok(());
    }
    let event = MagicEventKind::RegionReordered(RegionReorderEvent {
        game: engine.state.active_game_id(),
        region: location.region,
        before: region.loose_objects.to_vec(),
        after: objects.to_vec(),
        affected: objects.to_vec(),
        before_identity_epoch: region.identity_epoch,
        after_identity_epoch: region
            .identity_epoch
            .checked_add(1)
            .ok_or(PositionEditError::Bounds)?,
    });
    setup
        .stage(vec![event])
        .map_err(|_| PositionEditError::InvalidPosition)?;
    reopen_priority(setup)
}

pub(super) fn remove(setup: &mut SemanticSetup, object: ObjectId) -> Result<(), PositionEditError> {
    boundary(setup)?;
    let engine = setup.engine();
    let entry = engine
        .state
        .active_object(object)
        .ok_or(PositionEditError::MissingObject)?;
    if entry.location != engine.location(ZoneKind::Stack, None)
        || !matches!(
            entry.role,
            ObjectRole::Spell(_) | ObjectRole::StackAbility(_) | ObjectRole::InherentAbility(_)
        )
    {
        return Err(PositionEditError::InvalidStack);
    }
    if entry.representation.card_like().is_some() {
        setup
            .remove_physical_card(object)
            .map_err(|_| PositionEditError::InvalidPosition)?;
    } else {
        let event = engine
            .zone_batch(&[ZoneChangeRequest::retire(object)])
            .map_err(|_| PositionEditError::InvalidPosition)?;
        setup
            .stage(vec![MagicEventKind::ZoneChanged(event)])
            .map_err(|_| PositionEditError::InvalidPosition)?;
    }
    reopen_priority(setup)
}

pub(super) fn reopen_priority(setup: &mut SemanticSetup) -> Result<(), PositionEditError> {
    let engine = setup.engine();
    let before = engine.active_flow().priority.clone();
    let PriorityState::Window { holder, .. } = before else {
        return Err(PositionEditError::InvalidStack);
    };
    let event = MagicEventKind::PriorityChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before,
        after: PriorityState::Window {
            holder,
            started_with: holder,
            passed: Vec::new(),
            revision: engine.state.revision,
        },
    };
    setup
        .stage(vec![event])
        .map_err(|_| PositionEditError::InvalidPosition)
}
