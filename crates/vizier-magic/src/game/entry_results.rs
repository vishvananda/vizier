//! "As this enters, ... It enters with a +1/+1 counter on it for each ...":
//! the operation runs before the permanent is on the battlefield, and its
//! number counts the counters that the entry brings (rules 614.1c and 614.12).
//!
//! Work: one pass over the permanents and their counters, or one draw for
//! each die, at most the item bound.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefId, EntryResult};
use vizier_core::{ObjectId, PlayerId};

use super::command::InitialMutation;
use super::{EngineFault, MagicEngine};
use crate::state::{
    CauseRef, GameInt, MagicEventKind, ObjectReference, ObjectRole, RulesSource, TargetRef,
    VariableId, ZoneKind,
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
    for (result, each) in engine.pack.entry_results(abilities) {
        let current = view.as_ref().unwrap_or(engine);
        let (events, number) = give(current, entrant, controller, result)?;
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
    result: EntryResult,
) -> Result<(Vec<MagicEventKind>, i64), EngineFault> {
    match result {
        EntryResult::CountersRemovedFromAll => remove_every_counter(engine),
        EntryResult::DiceTotal { sides } => {
            let announced = engine.state.objects().get(entrant).and_then(|state| {
                let ObjectRole::Spell(spell) = &state.role else {
                    return None;
                };
                spell.cost.chosen_variables.get(&VariableId(0)).copied()
            });
            // A permanent that no spell brings has an X of zero (rule 107.3m).
            let dice = u16::try_from(announced.map_or(0, GameInt::get))
                .ok()
                .filter(|dice| *dice <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)
                .ok_or(EngineFault::ProgramEvaluation)?;
            let roll = super::resolution_evaluation::die::draw(engine, controller, sides, dice)?;
            Ok((roll.events, roll.total))
        }
    }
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
