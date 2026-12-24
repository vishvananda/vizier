//! A set of permanents exiled until the source leaves the battlefield. The
//! cards return together, each under its owner's control (CR 610.3c and
//! 610.3d).
use super::movement::{LinkedMove, Targets};
use super::{
    CardPack, CharacteristicRules, EffectId, EffectKind, EffectState, EngineFault,
    GRAVEYARD_EXILE_RETURN_OPERATION, HAND_EXILE_RETURN_OPERATION, MONARCH_EXILE_RETURN_OPERATION,
    MagicEngine, MagicEventKind, MagicState, ObjectReference, ObjectRole, RegionPlacement, Release,
    RulesSource, SET_EXILE_RETURN_OPERATION, SET_EXILE_RULE, ScheduledEffect, StackAbilityState,
    ZoneChangeContext, ZoneKind, object_is_in_exile, propose_zone_changes, return_request,
};
use crate::state::{ZoneChangeRequest, ZoneDestination};

pub(super) fn is_marker(scheduled: &ScheduledEffect) -> bool {
    scheduled.event_kind == SET_EXILE_RULE
        && [
            SET_EXILE_RETURN_OPERATION,
            HAND_EXILE_RETURN_OPERATION,
            GRAVEYARD_EXILE_RETURN_OPERATION,
            MONARCH_EXILE_RETURN_OPERATION,
        ]
        .contains(&scheduled.operation)
}

/// Exile the permanents, or the hand or graveyard cards, of the set. Until
/// the source leaves, nothing moves when it has already left (CR 610.3a and
/// 610.3b). Until an opponent becomes the monarch, the source is not asked.
pub(in crate::game) fn begin_set(
    engine: &MagicEngine,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    members: &[ObjectReference],
    until_monarch: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut events = vizier_engine::temporary_move::plan(
        &mut LinkedMove {
            engine,
            effect_ids,
            ability,
            targets: Targets::Set(members),
            include_attached_auras: false,
            event_kind: SET_EXILE_RULE,
            operation: if until_monarch {
                MONARCH_EXILE_RETURN_OPERATION
            } else {
                SET_EXILE_RETURN_OPERATION
            },
        },
        !until_monarch,
    )?;
    // A source that is a member leaves with the set, which ends the duration.
    let departed = match (&ability.source, events.first()) {
        (ObjectReference::Live(source), Some(MagicEventKind::ZoneChanged(batch))) => batch
            .transitions
            .iter()
            .find(|transition| transition.old_object == *source)
            .map(|transition| ObjectReference::LastKnown(transition.last_known.id)),
        _ => None,
    };
    if let Some(departed) = departed {
        for event in &mut events {
            if let MagicEventKind::EffectCreated(marker) = event
                && matches!(&marker.kind, EffectKind::Scheduled(scheduled) if is_marker(scheduled))
            {
                marker.source = RulesSource::Object(departed.clone());
            }
        }
    }
    Ok(events)
}

/// The moves of every card of the marker that is still in exile. One visit of
/// each.
pub(super) fn returning(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    effect: &EffectState,
    scheduled: &ScheduledEffect,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let mut requests = Vec::with_capacity(scheduled.tracked.len());
    for reference in &scheduled.tracked {
        let ObjectReference::Live(card) = reference else {
            continue;
        };
        if !object_is_in_exile(state, *card) {
            continue;
        }
        let owner = super::super::query::owner(state, *card).ok_or(EngineFault::CreatureOwner)?;
        // A card returns to the zone that it left (CR 610.3c).
        let back = if scheduled.operation == HAND_EXILE_RETURN_OPERATION {
            Some(ZoneKind::Hand)
        } else if scheduled.operation == GRAVEYARD_EXILE_RETURN_OPERATION {
            Some(ZoneKind::Graveyard)
        } else {
            None
        };
        let request = match back {
            Some(zone) => Some(ZoneChangeRequest::move_to(
                *card,
                state.active_game_id(),
                super::super::query::location(state, zone, Some(owner)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )),
            None => return_request(state, pack, rules, *card, owner, None)?,
        };
        let Some(mut request) = request else {
            continue;
        };
        if let Some(actor) = effect.controller {
            request = request.with_battlefield_actor(actor);
        }
        requests.push(request);
    }
    Ok(requests)
}

/// Return the cards together and retire the marker.
pub(super) fn release(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    release: &Release<'_>,
    returning: Vec<ZoneChangeRequest>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let Release {
        effect_id, effect, ..
    } = *release;
    let queries = super::super::query_environment::RulesEnvironment::new(pack, rules, None);
    let mut requests = Vec::with_capacity(returning.len());
    for request in returning {
        // The hosts come from the state before the set returns, so no Aura
        // can enchant a card that returns with it (CR 303.4f).
        // Only an Aura that enters the battlefield takes a host.
        if !matches!(&request.destination, ZoneDestination::Move { role, .. }
            if matches!(role.as_ref(), ObjectRole::Permanent(_)))
        {
            requests.push(request);
        } else if let Some(request) =
            super::super::aura_entry::forced_host(state, queries, request)?
        {
            requests.push(request);
        }
    }
    if requests.is_empty() {
        return Ok(vec![MagicEventKind::EffectRemoved {
            effect: effect_id,
            before: Box::new(effect.clone()),
        }]);
    }
    let context = ZoneChangeContext {
        catalog: pack.catalog(),
        characteristic_rules: rules,
    };
    let batch =
        propose_zone_changes(state, &context, &requests).map_err(|_| EngineFault::ZoneChange)?;
    let mut preview = state.clone();
    crate::state::apply_zone_change_batch_in_event(&mut preview, &batch)
        .map_err(|_| EngineFault::ZoneChange)?;
    let before = preview
        .active_effects()
        .find_map(|(id, effect)| (id == effect_id).then(|| effect.clone()))
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let attachments =
        super::super::aura_entry::requested_attachments(state, queries, &batch, &requests)?;
    let mut events = vec![MagicEventKind::ZoneChanged(batch)];
    events.extend(attachments);
    events.push(MagicEventKind::EffectRemoved {
        effect: effect_id,
        before: Box::new(before),
    });
    Ok(events)
}
