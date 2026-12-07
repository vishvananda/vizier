//! Reanimate an Aura's exact graveyard host and watch the resulting incarnation.

use super::command::{BoundaryContext, stage_boundary_events};
use super::core_action_plan::{CoreActionSink, CoreActionSource, ResolutionSite};
use super::query::RulesQuery;
use super::{EngineFault, MAXIMUM_LIVE_ARENA_ENTRIES};
use crate::state::{
    AuraReanimationBinding, CauseRef, CommittedEvent, ConditionalZoneMovePlan, Duration,
    EffectKind, EventTransaction, MagicEventKind, ObjectReference, ObjectRole, RelationEndpoint,
    RelationKind, RelationState, RulesSource, TargetRef, TypedValue, ZoneKind,
};
use vizier_content_magic::AbilityDefId;
use vizier_core::{EventSeq, ObjectId, PlayerId};

pub(super) fn plan(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    ability: AbilityDefId,
    controller: PlayerId,
    tapped: bool,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    use vizier_content_magic::aura_reanimation::{enters_tapped, linked_sacrifice};
    let catalog = query.pack.catalog();
    if source.site != ResolutionSite::Trigger
        || source.controller != controller
        || catalog.program(source.program).and_then(enters_tapped) != Some(tapped)
        || catalog
            .ability(ability)
            .and_then(|definition| definition.programs.resolution)
            != Some(source.program)
    {
        return Err(EngineFault::AbilityDefinition);
    }
    let departure = linked_sacrifice(catalog, ability).ok_or(EngineFault::AbilityDefinition)?;
    let ObjectReference::Live(aura) = source.source else {
        return Ok(());
    };
    if !is_live_permanent(query, aura) {
        return Ok(());
    }
    let host = super::query::attached_object_for_reference(query, &source.source).filter(|host| {
        query.object(*host).is_some_and(|object| {
            matches!(object.role, ObjectRole::ZoneCard)
                && query
                    .active_game()
                    .regions
                    .get(object.location.region)
                    .is_some_and(|region| region.kind == ZoneKind::Graveyard)
        })
    });
    let request = if let Some(host) = host {
        super::zone_move::plan_with_tapped(
            query,
            &TargetRef::Object(host),
            query.location(ZoneKind::Battlefield, None),
            controller,
            tapped,
        )?
    } else {
        None
    };
    sink.conditional_zone_moves
        .push(ConditionalZoneMovePlan::AuraReanimation {
            request,
            binding: AuraReanimationBinding {
                effect: sink.effect_ids.next().ok_or(EngineFault::EffectIdentity)?,
                aura,
                controller,
                program: source.program,
                departure,
            },
        });
    Ok(())
}

pub(super) fn finish_arrival(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    mut events: Vec<CommittedEvent>,
    arrival: Option<ObjectId>,
    binding: &AuraReanimationBinding,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    use super::schedule::{self, DelayedTriggerSpec};

    let query = context.queries.query(transaction.state());
    if !is_live_permanent(query, binding.aura) {
        return Ok(events);
    }
    let source = ObjectReference::Live(binding.aura);
    let captured = arrival
        .into_iter()
        .map(|arrival| TypedValue::Object(ObjectReference::Live(arrival)))
        .chain(std::iter::once(TypedValue::Object(source.clone())))
        .collect();
    let registration = schedule::effect_event(
        query,
        binding.effect,
        DelayedTriggerSpec {
            source: source.clone(),
            controller: binding.controller,
            program: binding.program,
            ability: binding.departure,
            event_kind: schedule::CATALOG_EVENT_SCHEDULE,
            captured,
            cancellation_cost: None,
            duration: Duration::Permanent,
        },
    );
    let (cause, parent) = last_cause(&events, cause, parent);
    events.extend(stage_boundary_events(
        transaction,
        context,
        cause,
        parent,
        vec![registration],
    )?);

    let Some(arrival) = arrival else {
        return Ok(events);
    };
    let state = transaction.state();
    let query = context.queries.query(state);
    if !query.can_attach_aura(binding.aura, arrival) {
        return Ok(events);
    }
    let attachment = RelationEndpoint::Object(arrival);
    let id = state
        .relations()
        .allocation()
        .next_ids_with_limit(1, MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?
        .into_iter()
        .next()
        .ok_or(EngineFault::Arena)?;
    let relation = RelationState {
        id,
        game: query.address().game,
        kind: RelationKind::Attachment,
        from: RelationEndpoint::Object(binding.aura),
        to: attachment,
        source: RulesSource::Object(source.clone()),
        created_at: query.next_timestamp(),
        duration: Duration::WhileSource(source),
    };
    let (cause, parent) = last_cause(&events, cause, parent);
    events.extend(stage_boundary_events(
        transaction,
        context,
        cause,
        parent,
        vec![MagicEventKind::RelationCreated(relation)],
    )?);
    Ok(events)
}

/// Does the granted enchant restriction replace the Aura's original graveyard
/// restriction, and does it allow this exact candidate?
pub(super) fn restriction(query: RulesQuery<'_>, aura: ObjectId, target: ObjectId) -> Option<bool> {
    let source = ObjectReference::Live(aura);
    let mut has_binding = false;
    for (_, effect) in query.effects() {
        let EffectKind::DelayedTrigger(trigger) = &effect.kind else {
            continue;
        };
        if effect.source != RulesSource::Object(source.clone())
            || effect.flow != Some(query.address().flow)
            || trigger.event_kind != super::schedule::CATALOG_EVENT_SCHEDULE
            || !registration_matches(query.pack.catalog(), effect.program, trigger)
        {
            continue;
        }
        has_binding = true;
        if let [
            TypedValue::Object(ObjectReference::Live(arrival)),
            TypedValue::Object(watched),
        ] = effect.captured.as_slice()
            && *arrival == target
            && *watched == source
        {
            return Some(true);
        }
    }
    has_binding.then_some(false)
}

pub(in crate::game) fn registration_matches(
    catalog: &vizier_content_magic::DefinitionCatalog,
    program: vizier_content_magic::ProgramId,
    trigger: &crate::state::DelayedTriggerEffect,
) -> bool {
    use vizier_content_magic::aura_reanimation::return_for_sacrifice;
    trigger.event_kind == super::schedule::CATALOG_EVENT_SCHEDULE
        && trigger.source_policy == crate::state::SourceSnapshotPolicy::LastKnownAtTrigger
        && trigger.predicate.is_none()
        && trigger.cancellation_cost.is_none()
        && return_for_sacrifice(catalog, trigger.ability)
            .and_then(|ability| catalog.ability(ability))
            .is_some_and(|definition| definition.programs.resolution == Some(program))
}

fn is_live_permanent(query: RulesQuery<'_>, object: ObjectId) -> bool {
    query.object(object).is_some_and(|object| {
        matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            && object.location == query.location(ZoneKind::Battlefield, None)
    })
}

fn last_cause(
    events: &[CommittedEvent],
    cause: CauseRef,
    parent: Option<EventSeq>,
) -> (CauseRef, Option<EventSeq>) {
    events.last().map_or((cause, parent), |event| {
        (CauseRef::Event(event.sequence), Some(event.sequence))
    })
}
