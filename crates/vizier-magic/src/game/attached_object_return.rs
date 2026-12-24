use super::command::{BoundaryPlan, faulted};
use super::resolve::{start_resolving, stop_resolving};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    EvaluatedProposal, EvaluatedZoneMove, MagicEventKind, ObjectLocation, ObjectReference,
    RulesSource, StackAbilityState, TargetRef, ZoneChangeRequest, ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};

pub(super) struct Request<'a> {
    pub(super) attached_source: &'a TargetRef,
    pub(super) attached_destination: ObjectLocation,
    pub(super) controller: PlayerId,
    pub(super) tapped: bool,
    pub(super) source_move: &'a EvaluatedZoneMove,
}

pub(super) fn handles(effects: &[super::evaluator::ProgramEffect]) -> bool {
    matches!(
        effects,
        [super::evaluator::ProgramEffect::MoveAttachedObject { .. }]
            | [
                super::evaluator::ProgramEffect::MoveAttachedObject { .. },
                super::evaluator::ProgramEffect::Proposal(EvaluatedProposal::ZoneMove(_))
            ]
    )
}

pub(super) fn resolve_effects(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
    effects: &[super::evaluator::ProgramEffect],
) -> MagicOutcome {
    match effects {
        [
            super::evaluator::ProgramEffect::MoveAttachedObject {
                source,
                destination,
                controller,
                tapped,
            },
        ] => super::attached_object_move::resolve(
            engine,
            meta,
            stack_object,
            ability,
            &super::attached_object_move::Request {
                source,
                destination: *destination,
                controller: *controller,
                tapped: *tapped,
            },
        ),
        [
            super::evaluator::ProgramEffect::MoveAttachedObject {
                source: attached_source,
                destination: attached_destination,
                controller,
                tapped,
            },
            super::evaluator::ProgramEffect::Proposal(EvaluatedProposal::ZoneMove(source_move)),
        ] => resolve(
            engine,
            meta,
            stack_object,
            ability,
            &Request {
                attached_source,
                attached_destination: *attached_destination,
                controller: *controller,
                tapped: *tapped,
                source_move,
            },
        ),
        _ => unreachable!("attached movement resolver receives a handled effect shape"),
    }
}

fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
    request: &Request<'_>,
) -> MagicOutcome {
    let attached_source = request.attached_source;
    let source_target = &request.source_move.target;
    let TargetRef::Object(source_id) = attached_source else {
        return finish_without_move(engine, meta, stack_object, ability);
    };
    if source_target != attached_source {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let source_matches = match &ability.source {
        ObjectReference::Live(id) => id == source_id,
        ObjectReference::LastKnown(id) => engine
            .rules_query()
            .last_known(*id)
            .is_some_and(|snapshot| snapshot.object.id == *source_id),
    };
    if !source_matches {
        return faulted(EngineFault::ProgramEvaluation);
    }
    // An unavailable incarnation cancels only its own move (CR 609.3).
    let mut requests = Vec::new();
    if let Some(attached) =
        super::query::attached_object_for_reference(engine.rules_query(), &ability.source)
        && let Some(destination) =
            owner_hand_destination(engine, attached, request.attached_destination)
    {
        match super::zone_move::plan_with_tapped(
            engine.rules_query(),
            &TargetRef::Object(attached),
            destination,
            request.controller,
            request.tapped,
        ) {
            Ok(Some(request)) => requests.push(request),
            Ok(None) => {}
            Err(error) => return faulted(error),
        }
    }
    match super::zone_move::plan_evaluated(engine.rules_query(), request.source_move) {
        Ok(Some(request)) => requests.push(request),
        Ok(None) => {}
        Err(error) => return faulted(error),
    }
    for request in &requests {
        if let Err(error) =
            super::entry_payment::refuse_unasked_request(&engine.pack, &engine.state, request)
        {
            return faulted(error);
        }
    }
    requests.push(ZoneChangeRequest::retire(stack_object));
    let Ok(batch) = engine.zone_batch(&requests) else {
        return faulted(EngineFault::ZoneChange);
    };
    engine.commit_with_state_based(
        meta,
        RulesSource::Object(ability.source.clone()),
        vec![
            start_resolving(engine, stack_object),
            MagicEventKind::ZoneChanged(batch),
            stop_resolving(engine, stack_object),
        ],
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

pub(super) fn owner_hand_destination(
    engine: &MagicEngine,
    attached: ObjectId,
    destination: ObjectLocation,
) -> Option<ObjectLocation> {
    if engine
        .rules_query()
        .active_game()
        .regions
        .get(destination.region)?
        .kind
        != ZoneKind::Hand
    {
        return Some(destination);
    }
    let owner = engine.object_owner(attached)?;
    Some(engine.location(ZoneKind::Hand, Some(owner)))
}
