//! A scheduled copy receives the predecessor of its creator's zone change.
//! Check the link, the step and the same frozen facts on both sides of the
//! registration, including while the parent waits for payment.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{DefinitionCatalog, ObjectReference, ProgramId, RulesQuery, TypedValue};
use crate::state::{
    DelayedTriggerEffect, Duration, EffectKind, EffectState, ObjectRole, RulesSource,
    SourceSnapshotPolicy, StackAbilityState, ZoneKind,
};
use vizier_content_magic::{
    AbilityDefinition, AbilityLinkRole, SCHEDULED_PREDECESSOR_CAPTURE, TargetPredicate,
    TriggerCapture, TriggerStep, TriggerSubject,
};
use vizier_core::PlayerId;

fn marked(catalog: &DefinitionCatalog, program: ProgramId) -> bool {
    catalog.program(program).is_some_and(|program| {
        program
            .captures
            .iter()
            .any(|capture| capture.tag == SCHEDULED_PREDECESSOR_CAPTURE)
    })
}

/// Look up only the printed pair. A program on another face or a second
/// trigger of the same source cannot authorize this reference.
fn producer<'a>(
    catalog: &'a DefinitionCatalog,
    payload: &AbilityDefinition,
) -> Option<&'a AbilityDefinition> {
    if payload.link?.role != AbilityLinkRole::Pair
        || payload.trigger.as_ref()?.step != Some(TriggerStep::End)
    {
        return None;
    }
    let origin = catalog.linked_ability_with_role(payload.id, AbilityLinkRole::LinkedReference)?;
    let creator = catalog.ability(origin)?;
    (marked(catalog, creator.programs.resolution?)
        && creator.owner == payload.owner
        && catalog.linked_ability_pair(origin) == Some(payload.id))
    .then_some(creator)
}

pub(in crate::game) fn registration_layout<O, C>(
    catalog: &DefinitionCatalog,
    program: ProgramId,
    delayed: &DelayedTriggerEffect,
    captured: &[TypedValue<O, C>],
) -> Option<bool> {
    let creator = catalog
        .ability(delayed.ability)
        .and_then(|child| producer(catalog, child));
    if creator.is_none() && !marked(catalog, program) {
        return None;
    }
    Some(
        creator.is_some_and(|origin| origin.programs.resolution == Some(program))
            && delayed.event_kind == super::NEXT_END_STEP_SCHEDULE
            && delayed.source_policy == SourceSnapshotPolicy::LastKnownAtTrigger
            && delayed.predicate.is_none()
            && delayed.cancellation_cost.is_none()
            && matches!(captured, [TypedValue::Object(_)]),
    )
}

pub(in crate::game) fn valid_registration(query: RulesQuery<'_>, effect: &EffectState) -> bool {
    let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
        return true;
    };
    let catalog = query.pack.catalog();
    let Some(creator) = catalog
        .ability(delayed.ability)
        .and_then(|child| producer(catalog, child))
    else {
        return !marked(catalog, effect.program);
    };
    let (RulesSource::Object(source), Some(controller)) = (&effect.source, effect.controller)
    else {
        return false;
    };
    effect.duration == Duration::Permanent
        && valid_subject(query, creator, source, controller, &effect.captured)
}

pub(in crate::game) fn valid_trigger(
    query: RulesQuery<'_>,
    definition: &AbilityDefinition,
    ability: &StackAbilityState,
) -> bool {
    let catalog = query.pack.catalog();
    let Some(link) = definition.link else {
        return true;
    };
    let creator = if link.role == AbilityLinkRole::LinkedReference
        && definition
            .programs
            .resolution
            .is_some_and(|id| marked(catalog, id))
    {
        definition
    } else if let Some(origin) = producer(catalog, definition) {
        origin
    } else {
        return true;
    };
    valid_subject(
        query,
        creator,
        &ability.source,
        ability.controller,
        &ability.captured,
    )
}

fn valid_subject(
    query: RulesQuery<'_>,
    creator: &AbilityDefinition,
    source: &ObjectReference,
    controller: PlayerId,
    captured: &[TypedValue],
) -> bool {
    let [TypedValue::Object(reference @ ObjectReference::LastKnown(id))] = captured else {
        return false;
    };
    let Some(known) = query.last_known(*id) else {
        return false;
    };
    let Some(trigger) = creator.trigger.as_ref() else {
        return false;
    };
    if trigger.captures != [TriggerCapture::ZoneChangePredecessor]
        || known.object.location != query.location(ZoneKind::Battlefield, None)
        || !matches!(known.object.role, ObjectRole::Permanent(_))
    {
        return false;
    }
    let same = source == reference;
    if trigger.subject == TriggerSubject::Source {
        // The condition on a source's former counters must also hold for
        // a reconstructed observation. Never test the card in the graveyard.
        return same
            && known.characteristics.controller == Some(controller)
            && crate::game::trigger_condition::boundary_holds_with_captures(
                query, source, controller, creator, captured,
            )
            .unwrap_or(false);
    }
    if same && (trigger.exclude_source || known.characteristics.controller != Some(controller)) {
        return false;
    }
    let matching = trigger.object_filter.as_ref().is_none_or(|filter| {
        let TargetPredicate::PermanentTypes(types) = filter else {
            return false;
        };
        types
            .iter()
            .any(|kind| known.characteristics.type_line.card_types.contains(kind))
    });
    let controlled = crate::game::triggers::trigger_controller::observation_matches_in(
        query.active_game(),
        trigger.controller_scope,
        controller,
        known.characteristics.controller,
    );
    crate::game::zone_trigger_subject::matches_filter_scope(
        trigger.subject,
        same,
        matching,
        controlled,
    )
}
