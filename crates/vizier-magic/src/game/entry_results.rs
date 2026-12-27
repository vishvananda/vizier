//! "As this enters, ... It enters with a +1/+1 counter on it for each ...":
//! the operation runs before the permanent is on the battlefield, and its
//! number counts the counters that the entry brings (rules 614.1c and 614.12).
//!
//! Work: one pass over the permanents and their counters, or one draw for
//! each die, at most the item bound.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefId, EntryProducer, EntryReader};
use vizier_core::{ObjectId, PlayerId};

use super::command::InitialMutation;
use super::{EngineFault, MagicEngine};
use crate::state::{
    CauseRef, GameInt, MagicEventKind, ObjectReference, ObjectRole, ResolutionMutation,
    RulesSource, TargetRef, VariableId, ZoneKind,
};

/// What the entry operations of one entrant do and give.
pub(super) struct EntryResults {
    /// What happens before the entry.
    pub(super) changes: Vec<InitialMutation>,
    /// The +1/+1 counters that the entry brings.
    pub(super) counters: GameInt,
}

/// Run the operations of `abilities` for `entrant`, each after the ones
/// before it.
pub(super) fn run(
    engine: &MagicEngine,
    entrant: ObjectId,
    controller: PlayerId,
    abilities: &[AbilityDefId],
) -> Result<EntryResults, EngineFault> {
    let mut changes = Vec::new();
    let mut counters = 0_i64;
    let mut view = None::<MagicEngine>;
    for (producer, reader) in engine.pack.entry_results(abilities) {
        // Only a number is given without a choice.
        let EntryReader::Counters { each } = reader else {
            return Err(EngineFault::UnsupportedSpellProgram);
        };
        let current = view.as_ref().unwrap_or(engine);
        let (events, number) = give(current, entrant, controller, producer)?;
        counters = number
            .checked_mul(i64::from(each))
            .and_then(|more| counters.checked_add(more))
            .ok_or(EngineFault::ProgramEvaluation)?;
        if !events.is_empty() {
            let change = InitialMutation::Events(events);
            view = Some(after(current, entrant, std::slice::from_ref(&change))?);
            changes.push(change);
        }
    }
    Ok(EntryResults {
        changes,
        counters: GameInt::new(counters),
    })
}

/// The game with the planned token `entrant` in it, for what reads an entrant
/// before it enters (rules 614.12 and 614.13). As a card that waits to enter,
/// it is an object that is not on the battlefield, so no operation takes it
/// among the permanents. `None` when the entrant is an object already.
pub(super) fn with_planned(
    engine: &MagicEngine,
    entrant: ObjectId,
    mutations: &[ResolutionMutation],
) -> Result<Option<MagicEngine>, EngineFault> {
    if engine.state.objects().get(entrant).is_some() {
        return Ok(None);
    }
    // The arena gives identities in order, so the tokens that were planned
    // before this one wait with it.
    let mut waiting = Vec::new();
    for mutation in mutations {
        let ResolutionMutation::Events(events) = mutation else {
            continue;
        };
        for event in events {
            let mut event = event.clone();
            let MagicEventKind::ObjectCreated { object, .. } = &mut event else {
                continue;
            };
            let found = object.id == entrant;
            if engine.state.objects().get(object.id).is_none() {
                object.location = engine.location(ZoneKind::Exile, None);
                object.role = ObjectRole::ZoneCard;
                waiting.push(event);
            }
            if found {
                return after(engine, entrant, &[InitialMutation::Events(waiting)]).map(Some);
            }
        }
    }
    Err(EngineFault::InvalidResolutionEffect)
}

/// The game after `changes`, so that a later operation reads them.
pub(super) fn after(
    engine: &MagicEngine,
    entrant: ObjectId,
    changes: &[InitialMutation],
) -> Result<MagicEngine, EngineFault> {
    let (state, _) = engine.preview_initial_mutations(
        &engine.state,
        RulesSource::Object(ObjectReference::Live(entrant)),
        CauseRef::Command(vizier_core::ClientCommandId(0)),
        changes.to_vec(),
    )?;
    let mut view = engine.clone();
    view.state = state;
    Ok(view)
}

fn give(
    engine: &MagicEngine,
    entrant: ObjectId,
    controller: PlayerId,
    producer: EntryProducer,
) -> Result<(Vec<MagicEventKind>, i64), EngineFault> {
    match producer {
        EntryProducer::Sacrificed(_) | EntryProducer::Exiled { .. } => {
            Err(EngineFault::UnsupportedSpellProgram)
        }
        EntryProducer::CountersRemovedFromAll => remove_every_counter(engine),
        EntryProducer::DiceTotal { sides } => {
            let dice = u16::try_from(announced(engine, entrant))
                .ok()
                .filter(|dice| *dice <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                .ok_or(EngineFault::ProgramEvaluation)?;
            let roll = super::resolution_evaluation::die::draw(engine, controller, sides, dice)?;
            Ok((roll.events, roll.total))
        }
    }
}

/// The X of the spell that enters. A permanent that no spell brings has an X
/// of zero (rule 107.3m).
pub(super) fn announced(engine: &MagicEngine, entrant: ObjectId) -> i64 {
    engine
        .state
        .objects()
        .get(entrant)
        .and_then(|state| {
            let ObjectRole::Spell(spell) = &state.role else {
                return None;
            };
            spell.cost.chosen_variables.get(&VariableId(0)).copied()
        })
        .map_or(0, GameInt::get)
}

/// The removals, and how many counters they take.
fn remove_every_counter(engine: &MagicEngine) -> Result<(Vec<MagicEventKind>, i64), EngineFault> {
    let mut events = Vec::new();
    let mut removed = 0_i64;
    for &object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        let mut own = Vec::new();
        super::counter_remove_all::plan(
            engine,
            &super::evaluator::CoreActionEffect::RemoveAllCountersFromObject {
                target: TargetRef::Object(object),
            },
            &mut own,
        )?;
        for event in &own {
            if let MagicEventKind::ObjectCounterChanged { before, after, .. } = event {
                removed = before
                    .get()
                    .checked_sub(after.get())
                    .and_then(|taken| removed.checked_add(taken))
                    .ok_or(EngineFault::ProgramEvaluation)?;
            }
        }
        events.append(&mut own);
    }
    Ok((events, removed))
}
