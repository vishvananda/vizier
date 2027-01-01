//! Created zone changes tied to the object that actually arrives (rule 400.7).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_content_magic::RegionCardType;
use vizier_rules::{
    Capability, CapturedRuleKind, DurationKind, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind,
    RegionKind, SelectorKind, SpellGraveyard, ValueType,
};

use super::{Lowered, Lowering, Scope};
use crate::oracle_node::{bindings::Resolution, continuous, delayed, group, movement, objects};

pub(in crate::oracle_node) fn offered_destination(
    operation: &ir::Operation,
    played: u32,
) -> Option<SpellGraveyard> {
    let ir::Operation::CreateReplacement {
        event,
        limit: ir::ReplacementLimit::UntilExpired,
        duration: ir::Duration::Indefinite,
        body,
    } = operation
    else {
        return None;
    };
    let event: &ir::ReplacementEvent = event;
    let ir::ReplacementEvent::ZoneChange {
        from: Some(ir::EventZone::Stack),
        to: ir::EventZone::Graveyard,
        objects: ir::ObjectFilter::AllOf(parts),
    } = event
    else {
        return None;
    };
    let types = RegionCardType::Instant.runtime_bit() | RegionCardType::Sorcery.runtime_bit();
    let owned = |part: &ir::ObjectFilter| {
        matches!(
            part,
            ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    let spell = |part: &ir::ObjectFilter| {
        matches!(part, ir::ObjectFilter::InSet(set) if matches!(
            set.as_ref(),
            ir::ObjectSet::Transition { result, phase: ir::ObjectPhase::After } if result.0 == played
        ))
    };
    let [instruction] = body.instructions.as_slice() else {
        return None;
    };
    (parts.len() == 3
        && parts.iter().any(owned)
        && parts.iter().any(spell)
        && parts
            .iter()
            .any(|part| super::vocabulary::type_mask(part) == Some(types))
        && exiles(instruction))
    .then_some(SpellGraveyard::ExileOwnedInstantOrSorcery)
}

/// A rule about control reads each permanent when it would leave, not the
/// membership of the battlefield at resolution (rules 614.6, 603.7c).
pub(super) fn controlled_exile(
    lowering: &mut Lowering,
    scope: &mut Scope,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> Lowered<bool> {
    let ir::ReplacementEvent::ZoneChange {
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
        objects: ir::ObjectFilter::AllOf(parts),
    } = event
    else {
        return Ok(false);
    };
    if scope.resolution != Resolution::Spell
        || scope.scheduled.is_some()
        || !scope.emitter.body_is_empty()
        || !scope.final_step
        || !matches!(limit, ir::ReplacementLimit::UntilExpired)
        || !matches!(duration, ir::Duration::EndOfTurn)
        || parts.len() != 2
        || !parts.iter().any(|part| {
            matches!(
                part,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                ))
            )
        })
        || !parts
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::OwnedBy(ir::PlayerSet::All)))
    {
        return Ok(false);
    }
    let [change, ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
        return Ok(false);
    };
    let Some(destination) = delayed::next_end_step(operation).and_then(owner_return) else {
        return Ok(false);
    };
    if !exiles(change) {
        return Ok(false);
    }
    let mut later = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    let captured = later.emitter.parameter(ValueType::ObjectSet);
    later.emitter.begin_body();
    let exile = movement::resolve_region(&mut later, RegionKind::Exile, None);
    let present = later.emitter.register(ValueType::ObjectSet);
    later.emitter.require(Capability::CandidateSelection);
    later.emitter.push(Operation::Select {
        out: present,
        selector: SelectorKind::ObjectsInSetInRegion,
        inputs: vec![captured, exile],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    objects::Objects::Set(present, MAXIMUM_BOUNDED_ITEMS).each(
        lowering,
        &mut later,
        |lowering, scope, target| movement::lower_move(lowering, scope, target, destination, true),
    )?;
    let program = later.emitter.finish(ProgramKind::TriggerResolution);
    if !vizier_content_magic::delayed_arrivals::payload(&program) {
        return Ok(false);
    }
    scope.scheduled = Some(Box::new(group::scheduled_part(
        crate::TriggerStep::End,
        program,
    )));
    let controller = scope.controller();
    let subject = objects::as_target(scope, controller);
    continuous::apply_rule(
        scope,
        CapturedRuleKind::ExileControlledPermanentsUntilEndStep,
        subject,
        DurationKind::UntilEndOfTurn,
    );
    Ok(true)
}

fn owner_return(body: &ir::Program) -> Option<&ir::MovementDestination> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Move {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Query { objects, index: 0 }),
                    destination,
                    qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let ir::ObjectSet::InZone {
        objects,
        zone: ir::EventZone::Exile,
    } = objects.as_ref()
    else {
        return None;
    };
    let ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Owner,
        arrival,
    } = destination
    else {
        return None;
    };
    (matches!(
        objects.as_ref(),
        ir::ObjectSet::One(ir::ObjectRef::EventDestination)
    ) && qualifiers.is_empty()
        && arrival.controller.is_none()
        && !arrival.tapped
        && arrival.states.is_empty()
        && arrival.counters.is_empty())
    .then_some(destination)
}

fn exiles(instruction: &ir::Instruction) -> bool {
    matches!(
        super::modification(instruction),
        Some(ir::EventChange::SetDestination(ir::Destination::Exile))
    )
}
