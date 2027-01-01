//! A condition that is part of a trigger event is tested once, as the event
//! happens (CR 603.2, 603.2e). Resolution does not test it again. A leaves or
//! dies event tests only facts that the departure cannot change (CR 603.10a);
//! the compiler refuses other conditions there.

use vizier_content_magic::{AbilityDefinition, TriggerDefinition, TriggerEventKind};
use vizier_core::PlayerId;
use vizier_rules::ProgramKind;

use super::parameters;
use crate::game::EngineFault;
use crate::game::command::BoundaryContext;
use crate::game::query::RulesQuery;
use crate::game::query_environment::RulesEnvironment;
use crate::game::triggers::ObservedTrigger;
use crate::state::{MagicState, ObjectReference, TypedValue};

/// Tests the triggers that one boundary event added, after its first
/// `observed` triggers, when all consequences of the event are staged.
pub(in crate::game) fn retain_boundary(
    state: &MagicState,
    context: &mut BoundaryContext<'_>,
    observed: usize,
) -> Result<(), EngineFault> {
    retain(state, context.queries, context.observed_triggers, observed)
}

/// Drops each new trigger whose event condition is false now. The work is
/// linear in the new triggers, with at most one program evaluation for each.
pub(in crate::game) fn retain(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    triggers: &mut Vec<ObservedTrigger>,
    from: usize,
) -> Result<(), EngineFault> {
    if triggers.len() <= from {
        return Ok(());
    }
    for observed in triggers.split_off(from) {
        if holds(state, queries, &observed)? {
            triggers.push(observed);
        }
    }
    Ok(())
}

fn holds(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    observed: &ObservedTrigger,
) -> Result<bool, EngineFault> {
    let Some(trigger) = &observed.ability.trigger else {
        return Ok(true);
    };
    if trigger.condition_program.is_none() {
        return Ok(true);
    }
    let query = queries
        .for_flow(state, observed.address)
        .map_err(|_| EngineFault::InvalidInFlightCursor)?;
    holds_in(query, observed)
}

/// The event condition of one observed trigger, in the flow of its address. A
/// collector that spends a use limit tests it first (CR 603.2h).
pub(in crate::game) fn holds_in(
    query: RulesQuery<'_>,
    observed: &ObservedTrigger,
) -> Result<bool, EngineFault> {
    holds_at(
        query,
        (&observed.source, observed.controller),
        &observed.ability,
        &observed.captured,
    )
}

/// The event condition of an ability of `source` that observed `captured`.
pub(in crate::game) fn holds_at(
    query: RulesQuery<'_>,
    (source, controller): (&ObjectReference, PlayerId),
    ability: &AbilityDefinition,
    captured: &[TypedValue],
) -> Result<bool, EngineFault> {
    let Some(trigger) = &ability.trigger else {
        return Ok(true);
    };
    let Some(program) = trigger.condition_program else {
        return Ok(true);
    };
    let (program, verification) = query
        .pack
        .verified_program(program)
        .ok_or(EngineFault::AbilityProgram)?;
    if program.kind != ProgramKind::TriggerEventCondition {
        return Ok(true);
    }
    let Some(parameters) = parameters::for_program(
        query, source, controller, trigger, program, captured, ability.id,
    )?
    else {
        return Ok(false);
    };
    crate::game::condition_program::evaluate(query, program, verification, parameters)
}

/// The answer for a later check of an event condition. It holds, because the
/// observer of every admitted event tested it. Another event has no such
/// observer, so it is a fault and not a trigger without its condition.
pub(super) fn tested_at_event(trigger: &TriggerDefinition) -> Result<bool, EngineFault> {
    std::iter::once(trigger.event)
        .chain(trigger.additional_events.iter().copied())
        .all(observer_tests_condition)
        .then_some(true)
        .ok_or(EngineFault::TriggerConditionProgramUnhandled)
}

fn observer_tests_condition(event: TriggerEventKind) -> bool {
    match event {
        TriggerEventKind::ZoneChange
        | TriggerEventKind::SpellCast
        | TriggerEventKind::SpellCopied
        | TriggerEventKind::DrawCard
        | TriggerEventKind::LifeGain
        | TriggerEventKind::LifeChange
        | TriggerEventKind::AttackersDeclared
        | TriggerEventKind::BecomesBlocking
        | TriggerEventKind::BecomesBlocked
        | TriggerEventKind::PermanentTapped
        | TriggerEventKind::BecomesUntapped
        | TriggerEventKind::AbilityActivated
        | TriggerEventKind::Damage
        // A state is its own event (CR 603.8).
        | TriggerEventKind::StateTrigger
        | TriggerEventKind::PlayerAction(_)
        // The step collector tests it as the step begins.
        | TriggerEventKind::StepOrPhase
        | TriggerEventKind::ObjectAct(_)
        | TriggerEventKind::FinalChapterTriggered => true,
        TriggerEventKind::DayNightChanged
        | TriggerEventKind::FinishVoting
        | TriggerEventKind::EvidenceCollected
        | TriggerEventKind::Reflexive
        | TriggerEventKind::LastCounterRemoved(_)
        | TriggerEventKind::CounterRemoved(_)
        | TriggerEventKind::CountersRemoved(_)
        | TriggerEventKind::AnyCountersRemoved
        | TriggerEventKind::CountersPlaced(_)
        | TriggerEventKind::AnyCountersPlaced
        | TriggerEventKind::CounterPlaced(_)
        | TriggerEventKind::MiracleRevealed
        | TriggerEventKind::RoomFullyUnlocked
        | TriggerEventKind::RoomDoorUnlocked
        | TriggerEventKind::TurnsFaceUp
        | TriggerEventKind::Transforms
        | TriggerEventKind::PhasesIn
        | TriggerEventKind::PhasesOut
        | TriggerEventKind::Mutates
        | TriggerEventKind::Specializes | TriggerEventKind::AttractionVisited
        | TriggerEventKind::BecomesMonstrous
        | TriggerEventKind::CombatBlock
        | TriggerEventKind::LandPlayed
        | TriggerEventKind::AttackerUnblocked
        | TriggerEventKind::ControllerChanged
        | TriggerEventKind::BecomesTarget
        | TriggerEventKind::BecomesPlotted
        | TriggerEventKind::ClassLevel(_)
        | TriggerEventKind::EnlistedAsAttacker
        | TriggerEventKind::ExertedAsAttacker
        | TriggerEventKind::CreatureBlocks
        | TriggerEventKind::SagaChapter(_)
        | TriggerEventKind::DungeonRoomEntered(_) => false,
    }
}
