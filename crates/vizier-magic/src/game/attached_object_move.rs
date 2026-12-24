use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted};
use super::resolve::{start_resolving, stop_resolving};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    Duration, MagicEventKind, ObjectLocation, ObjectReference, RelationEndpoint, RelationKind,
    RelationState, RulesSource, StackAbilityState, TargetRef, ZoneChangeRequest,
};

pub(super) struct Request<'a> {
    pub(super) source: &'a TargetRef,
    pub(super) destination: ObjectLocation,
    pub(super) controller: PlayerId,
    pub(super) tapped: bool,
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
    request: &Request<'_>,
) -> MagicOutcome {
    let TargetRef::Object(source) = request.source else {
        return finish_without_move(engine, meta, stack_object, ability);
    };
    let source_matches = match &ability.source {
        ObjectReference::Live(id) => id == source,
        ObjectReference::LastKnown(id) => engine
            .rules_query()
            .last_known(*id)
            .is_some_and(|snapshot| snapshot.object.id == *source),
    };
    if !source_matches {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let Some(target) =
        super::query::attached_object_for_reference(engine.rules_query(), &ability.source)
    else {
        return finish_without_move(engine, meta, stack_object, ability);
    };
    let Some(destination) =
        super::attached_object_return::owner_hand_destination(engine, target, request.destination)
    else {
        return finish_without_move(engine, meta, stack_object, ability);
    };
    let reattach = request.destination.region
        == engine
            .location(crate::state::ZoneKind::Battlefield, None)
            .region;
    let request = match super::zone_move::plan_with_tapped(
        engine.rules_query(),
        &TargetRef::Object(target),
        destination,
        request.controller,
        request.tapped,
    ) {
        Ok(Some(request)) => request,
        Ok(None) => return finish_without_move(engine, meta, stack_object, ability),
        Err(error) => return faulted(error),
    };
    if let Err(error) =
        super::entry_payment::refuse_unasked_request(&engine.pack, &engine.state, &request)
    {
        return faulted(error);
    }
    let old_relation = attachment(engine, *source)
        .filter(|relation| relation.to == RelationEndpoint::Object(target));
    if reattach && old_relation.is_none() {
        return finish_without_move(engine, meta, stack_object, ability);
    }
    let requests = vec![request, ZoneChangeRequest::retire(stack_object)];
    let Ok(batch) = engine.zone_batch(&requests) else {
        return faulted(EngineFault::ZoneChange);
    };
    let Some(successor) = batch
        .transitions
        .iter()
        .find(|transition| transition.old_object == target)
        .and_then(|transition| transition.successors.first())
        .map(|successor| successor.object.id)
    else {
        return faulted(EngineFault::ZoneChange);
    };
    let mut events = vec![
        start_resolving(engine, stack_object),
        MagicEventKind::ZoneChanged(batch),
    ];
    if let Some(old_relation) = old_relation.filter(|_| reattach) {
        let relation = match rehome_attachment(engine, &old_relation, *source, successor) {
            Ok(relation) => relation,
            Err(error) => return faulted(error),
        };
        events.push(MagicEventKind::RelationCreated(relation));
    }
    events.push(stop_resolving(engine, stack_object));
    engine.commit_with_state_based(
        meta,
        RulesSource::Object(ability.source.clone()),
        events,
        engine.priority_starter(),
    )
}

fn finish_without_move(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
) -> MagicOutcome {
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ability.source.clone()),
        BoundaryPlan {
            lifelink: None,
            reveal_grants: Vec::new(),
            payment_prefix: Vec::new(),
            before: vec![start_resolving(engine, stack_object)],
            before_zone_change_batches: Vec::new(),
            middle: Vec::new(),
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            ordered_draws: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches: vec![vec![ZoneChangeRequest::retire(stack_object)]],
            post_zone_change_library_edits: Vec::new(),
            after: vec![stop_resolving(engine, stack_object)],
            mana_activations: Vec::new(),
        },
        engine.priority_starter(),
    )
}

pub(super) fn attachment(engine: &MagicEngine, aura: ObjectId) -> Option<RelationState> {
    engine.state.relations().iter().find_map(|(_, relation)| {
        (relation.kind == RelationKind::Attachment
            && relation.from == RelationEndpoint::Object(aura))
        .then(|| relation.clone())
    })
}

pub(super) fn rehome_attachment(
    engine: &MagicEngine,
    old: &RelationState,
    aura: ObjectId,
    target: ObjectId,
) -> Result<RelationState, EngineFault> {
    rehome_attachment_to(engine, old, aura, RelationEndpoint::Object(target))
}

pub(super) fn rehome_attachment_to(
    engine: &MagicEngine,
    old: &RelationState,
    aura: ObjectId,
    target: RelationEndpoint,
) -> Result<RelationState, EngineFault> {
    let mut relations = engine.state.relations().allocation().clone();
    relations.remove(old.id).map_err(|_| EngineFault::Arena)?;
    let id = relations
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?
        .into_iter()
        .next()
        .ok_or(EngineFault::Arena)?;
    Ok(RelationState {
        id,
        game: engine.state.active_game_id(),
        kind: RelationKind::Attachment,
        from: RelationEndpoint::Object(aura),
        to: target,
        source: RulesSource::Object(ObjectReference::Live(aura)),
        created_at: engine.state.next_timestamp,
        duration: Duration::WhileSource(ObjectReference::Live(aura)),
    })
}
