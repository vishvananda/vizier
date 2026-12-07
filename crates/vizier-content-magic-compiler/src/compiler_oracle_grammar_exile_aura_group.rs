//! Exile a host and its Auras, then return the actual arrivals in order.

use oracle_ir_grammar::model::{ir, mtg_types::SubType};

use crate::{
    ResolutionPaymentOutcome,
    compiler_linked_exile::{retain_target_and_auras, return_attached_group_at_end_step},
};

use super::super::{
    Lowered, activation, aura, delayed_events, payment, single_target, spell_program, unannounced,
};
use ir::{
    BattlefieldArrival, BattlefieldState, EntryController, EventSpec, EventZone, Instruction,
    MovementDestination, ObjectEvent, ObjectFilter, ObjectKind, ObjectPhase, ObjectRef, ObjectSet,
    Operation, PlayerRef, ResultId, ZoneScope,
};

#[derive(Clone, Copy)]
enum Host<'a> {
    Target,
    Recorded(&'a ResultId),
}

impl Host<'_> {
    fn matches(self, object: &ObjectRef) -> bool {
        match (self, object) {
            (
                Self::Target,
                ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0,
                },
            ) => true,
            (Self::Recorded(note), ObjectRef::Recorded { result, by: None }) => note.0 == result.0,
            _ => false,
        }
    }

    fn matches_aura(self, filter: &ObjectFilter) -> bool {
        let ObjectFilter::AllOf(filters) = filter else {
            return false;
        };
        let aura = |filter: &ObjectFilter| matches!(filter, ObjectFilter::Subtype(SubType::Aura));
        let attached = |filter: &ObjectFilter| {
            matches!(filter,
            ObjectFilter::AttachedTo(host) if matches!(host.as_ref(), ObjectFilter::SameObject(object)
                if self.matches(object)))
        };
        matches!(filters.as_slice(), [left, right]
            if (aura(left) && attached(right)) || (attached(left) && aura(right)))
    }

    fn matches_group(self, objects: &ObjectSet) -> bool {
        let aura_zone = |objects: &ObjectSet| {
            matches!(objects, ObjectSet::Zone {
            kind: ObjectKind::Permanent,
            scope: ZoneScope::Shared(EventZone::Battlefield),
            filter,
        } if self.matches_aura(filter))
        };
        let host_one =
            |objects: &ObjectSet| matches!(objects, ObjectSet::One(object) if self.matches(object));
        match objects {
            ObjectSet::Zone {
                kind: ObjectKind::Permanent,
                scope: ZoneScope::Shared(EventZone::Battlefield),
                filter: ObjectFilter::AnyOf(filters),
            } => {
                let host = |filter: &ObjectFilter| {
                    matches!(filter, ObjectFilter::SameObject(object)
                    if self.matches(object))
                };
                matches!(filters.as_slice(), [left, right] if
                    (host(left) && self.matches_aura(right)) || (self.matches_aura(left) && host(right)))
            }
            ObjectSet::Union(sets) => matches!(sets.as_slice(), [left, right] if
                (host_one(left) && aura_zone(right)) || (aura_zone(left) && host_one(right))),
            _ => false,
        }
    }

    fn matches_exile_arrival(self, objects: &ObjectSet, movement: &ResultId) -> bool {
        matches!(objects, ObjectSet::One(ObjectRef::MoveArrivalFrom {
            result, departure, zone: EventZone::Exile,
        }) if result.0 == movement.0 && self.matches(departure))
    }
}

pub(in super::super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    let [
        first,
        second,
        Instruction::Effect {
            operation: delayed, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let activation = activation::fixed_activation(cost, limits)?;
    if activation.source_disposition.leaves_battlefield() {
        return None;
    }
    if let Instruction::Effect {
        result: note,
        operation:
            Operation::NoteObjects {
                objects: ObjectSet::One(ObjectRef::AttachedToCurrentOrLastKnown(source)),
            },
    } = first
    {
        if activation.taps_source
            || !unannounced(announcement)
            || !aura_host.is_some_and(aura::Host::creature)
            || !matches!(source.as_ref(), ObjectRef::Source)
        {
            return None;
        }
        let host = Host::Recorded(note);
        let exile = exile_group(second, host)?;
        return_group(delayed_events::next_end_step(delayed)?, host, exile, false)?;
        return Some(return_attached_group_at_end_step(activation));
    }
    let Instruction::Effect {
        operation: Operation::Note(ir::NoteKind::CountersOn(subject)),
        ..
    } = second
    else {
        return None;
    };
    let host = Host::Target;
    if !activation.taps_source || !host.matches(subject) {
        return None;
    }
    let target = spell_program::creature_filter(single_target(announcement)?)?;
    let exile = exile_group(first, host)?;
    return_group(return_on_source_leave_or_untap(delayed)?, host, exile, true)?;
    Some(retain_target_and_auras(activation, target))
}

fn exile_group<'a>(instruction: &'a Instruction, host: Host<'_>) -> Option<&'a ResultId> {
    let Instruction::Effect {
        result,
        operation:
            Operation::Move {
                objects,
                destination:
                    MovementDestination::Exile {
                        visibility: ir::ExileVisibility::FaceUp,
                        arrival,
                    },
                qualifiers,
            },
    } = instruction
    else {
        return None;
    };
    (arrival.states.is_empty()
        && arrival.counters.is_empty()
        && qualifiers.is_empty()
        && host.matches_group(objects))
    .then_some(result)
}

fn return_on_source_leave_or_untap(operation: &Operation) -> Option<&ir::Program> {
    let Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        body,
    } = operation
    else {
        return None;
    };
    let EventSpec::AnyOf(events) = event.as_ref() else {
        return None;
    };
    let [first, second] = events.as_slice() else {
        return None;
    };
    let observes = |event: &EventSpec, expected| {
        matches!(event, EventSpec::Object {
            event, objects: ObjectFilter::SameObject(ObjectRef::Source),
        } if *event == expected)
    };
    ((observes(first, ObjectEvent::LeavesBattlefield)
        && observes(second, ObjectEvent::BecomesUntapped))
        || (observes(second, ObjectEvent::LeavesBattlefield)
            && observes(first, ObjectEvent::BecomesUntapped)))
    .then_some(body)
}

fn return_group(
    program: &ir::Program,
    host: Host<'_>,
    exile: &ResultId,
    restore_counters: bool,
) -> Option<()> {
    let (PlayerRef::AbilityController, cost, ResolutionPaymentOutcome::Paid, attachments) =
        payment::payment_branch(&program.instructions, false)?
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: PlayerRef::AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let (returned_host, exiled_host, host_arrival) = owner_return(body)?;
    if !host.matches_exile_arrival(exiled_host, exile)
        || host_arrival.tapped != restore_counters
        || !match host_arrival.states.as_slice() {
            [BattlefieldState::NotedCounters] => restore_counters,
            [] => !restore_counters,
            _ => false,
        }
    {
        return None;
    }
    let (_, exiled_auras, aura_arrival) = owner_return(attachments)?;
    let ObjectSet::Difference { objects, excluding } = exiled_auras else {
        return None;
    };
    (!aura_arrival.tapped
        && matches!(aura_arrival.states.as_slice(),
            [BattlefieldState::AttachedTo(ObjectRef::MoveArrivalAt { result, zone: EventZone::Battlefield })]
                if result.0 == returned_host.0)
        && matches!(objects.as_ref(), ObjectSet::Transition { result, phase: ObjectPhase::After }
            if result.0 == exile.0)
        && host.matches_exile_arrival(excluding, exile))
    .then_some(())
}

fn owner_return(program: &ir::Program) -> Option<(&ResultId, &ObjectSet, &BattlefieldArrival)> {
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::Move {
                    objects:
                        ObjectSet::InZone {
                            objects,
                            zone: EventZone::Exile,
                        },
                    destination:
                        MovementDestination::Battlefield {
                            controller: EntryController::Owner,
                            arrival,
                        },
                    qualifiers,
                },
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    (arrival.controller.is_none() && arrival.counters.is_empty() && qualifiers.is_empty())
        .then_some((result, objects, arrival))
}
