//! A linked end-step or upkeep ability consumes the public arrivals from one committed move.
use crate::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, DefinitionCatalog, ProgramId,
    TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::{
    ActionKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS as MAX, Operation, Program, ProgramKind,
    ProposalKind, QueryKind, RegionKind, Register, ScheduleBoundaryKind, ScheduleStep,
    SelectorKind, ValueType,
};

/// The one capture of a program that moves cards face up to exile and then
/// schedules one later ability, which receives them.
#[must_use]
pub fn capture(program: &Program) -> Option<u16> {
    registration(program).map(|(tag, _)| tag)
}

/// The schedule that receives the arrivals.
#[must_use]
pub fn schedule(program: &Program) -> Option<ScheduleBoundaryKind> {
    registration(program).map(|(_, boundary)| boundary)
}

/// A move result is a set even for one target. Check the producer of the
/// capture and which action consumes it, independently of target selection.
/// Other instructions can stand before and after: the program declares no
/// other capture, so the schedule receives these arrivals alone. The work is
/// linear in the program.
fn registration(program: &Program) -> Option<(u16, ScheduleBoundaryKind)> {
    let [spec] = program.captures.as_slice() else {
        return None;
    };
    let operations = program.operations.as_slice();
    let schedules = |operation: &Operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                ..
            }
        )
    };
    let at = operations.iter().position(schedules)?;
    let (before, rest) = operations.split_at(at);
    let [
        Operation::ApplyAction {
            inputs,
            continuation_slot: None,
            item_bound: 1,
            ..
        },
        after @ ..,
    ] = rest
    else {
        return None;
    };
    let [ability, when] = inputs.as_slice() else {
        return None;
    };
    let value = before.iter().find_map(|operation| {
        let Operation::ConstScheduleBoundary { out, value } = operation else {
            return None;
        };
        (out == when).then_some(*value)
    })?;
    let moved = before.windows(2).find_map(|pair| {
        let [
            Operation::ProposeEventWithResult {
                out,
                kind: ProposalKind::ZoneMove,
                inputs,
            },
            Operation::LoadCapture {
                out: arrivals,
                capture_tag,
            },
        ] = pair
        else {
            return None;
        };
        (vizier_rules::zone_move_arrivals_capture(*out) == Some(*spec)
            && *capture_tag == spec.tag
            && arrivals.value_type == ValueType::ObjectSet)
            .then_some(inputs)
    })?;
    let [_, region, player, owned, tapped] = moved.as_slice() else {
        return None;
    };
    let no = |register: &Register| {
        before.iter().any(|operation| {
            matches!(operation, Operation::ConstBool { out, value: false } if out == register)
        })
    };
    let exile = before.iter().any(|operation| {
        matches!(
            operation,
            Operation::ResolveRegion { out, kind: RegionKind::Exile, owner: None } if out == region
        )
    });
    (no(owned)
        && no(tapped)
        && exile
        && program.parameters.contains(player)
        && program.parameters.contains(ability)
        && matches!(value.step, ScheduleStep::End | ScheduleStep::Upkeep)
        && !after.iter().any(schedules))
    .then_some((spec.tag, value))
}

/// A captured public group must be tested for continued exile membership
/// before each card's owner is read (CR 400.7, 603.7c).
#[must_use]
pub fn owner_return(program: &Program) -> bool {
    let [objects] = program.parameters.as_slice() else {
        return false;
    };
    if countered_owner_return(program, *objects) {
        return true;
    }
    let [
        Operation::ResolveRegion {
            out: exile,
            kind: RegionKind::Exile,
            owner: None,
        },
        Operation::Select {
            out: present,
            selector: SelectorKind::ObjectsInSetInRegion,
            inputs,
            maximum: MAX,
        },
        Operation::Simultaneous {
            maximum: MAX,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let [
        Operation::ForEach {
            collection,
            item,
            maximum: MAX,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
    ] = operations.as_slice()
    else {
        return false;
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ResolveRegion {
            out: field,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Query {
            kind: QueryKind::Owner,
            out: owner,
            inputs: query,
        },
        state @ ..,
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: movement,
        },
    ] = operations.as_slice()
    else {
        return false;
    };
    let [recipient, region, controller, extra @ ..] = movement.as_slice() else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && objects.value_type == ValueType::ObjectSet
        && inputs.as_slice() == [*objects, *exile]
        && present == collection
        && item == input
        && query.as_slice() == [*target]
        && target == recipient
        && field == region
        && owner == controller
        && (state.is_empty() && extra.is_empty()
            || matches!(state,[Operation::ConstBool{out,value:true}] if extra==[*out]))
}

/// The same return with entry counters: one action moves the cards that are
/// still in exile, each under its owner's control.
fn countered_owner_return(program: &Program, objects: Register) -> bool {
    let [
        Operation::ResolveRegion {
            out: exile,
            kind: RegionKind::Exile,
            owner: None,
        },
        Operation::Select {
            out: present,
            selector: SelectorKind::ObjectsInSetInRegion,
            inputs,
            maximum: MAX,
        },
        constants @ ..,
        Operation::ApplyAction {
            kind: ActionKind::CounteredObjectRelocation,
            inputs: action,
            continuation_slot: None,
            item_bound: MAX,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let [set, owners, tapped, counter, amount] = action.as_slice() else {
        return false;
    };
    let flag = |register: &Register| {
        constants.iter().find_map(|operation| {
            let Operation::ConstBool { out, value } = operation else {
                return None;
            };
            (out == register).then_some(*value)
        })
    };
    let number = |register: &Register| {
        constants.iter().any(
            |operation| matches!(operation, Operation::ConstInt { out, .. } if out == register),
        )
    };
    program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && objects.value_type == ValueType::ObjectSet
        && inputs.as_slice() == [objects, *exile]
        && constants.len() == 4
        && set == present
        && flag(owners) == Some(true)
        && flag(tapped).is_some()
        && number(counter)
        && number(amount)
}

#[must_use]
pub fn producer(
    catalog: &DefinitionCatalog,
    child: &AbilityDefinition,
) -> Option<(ProgramId, u16)> {
    let trigger = child.trigger.as_ref()?;
    let pair = child
        .link
        .filter(|link| link.role == AbilityLinkRole::Pair)?;
    if child.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.subject != TriggerSubject::Any
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || !child.targets.is_empty()
        || !owner_return(catalog.program(child.programs.resolution?)?)
    {
        return None;
    }
    let source = catalog
        .ability(catalog.linked_ability_with_role(child.id, AbilityLinkRole::LinkedReference)?)?;
    if source.owner != child.owner
        || source.link?.group != pair.group
        || catalog.linked_ability_pair(source.id) != Some(child.id)
    {
        return None;
    }
    let id = source.programs.resolution?;
    let program = catalog.program(id)?;
    let kind = match source.kind {
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => return None,
    };
    if program.kind != kind {
        return None;
    }
    let (tag, boundary) = registration(program)?;
    (trigger.step == Some(TriggerStep::from(boundary.step))).then_some((id, tag))
}
