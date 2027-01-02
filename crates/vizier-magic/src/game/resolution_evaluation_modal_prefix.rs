//! Rebuild the occurrence that waits without the earlier modes. A completed
//! mode is a finished prefix of the resolution: the state holds its moved
//! cards, created objects and continuous effects, and a later mode reads
//! none of its registers (rule 608.2c).
use super::context::Context;
use crate::game::{EngineFault, MagicEngine};
use crate::state::ProgramEvaluation;
use vizier_core::ObjectId;
use vizier_rules::{Operation, choice_prefix::ChoicePosition};

fn retained(engine: &MagicEngine, object: ObjectId) -> Option<&ProgramEvaluation> {
    engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject.object_opt() == Some(object))
        .and_then(|cursor| cursor.evaluation.as_ref())
}

pub(super) fn retained_position(engine: &MagicEngine, object: ObjectId) -> Option<u32> {
    retained(engine, object).and_then(|evaluation| evaluation.mode_ordinal)
}

/// The occurrence that waits: the known one, the one of the cursor, or the
/// selected mode that holds the instruction that waits. A root that a
/// recipient builds has no cursor. If two modes hold such an instruction,
/// only a wait in the first mode of the spell is rebuilt. The work is linear
/// in the operations of the selected modes.
pub(super) fn position(
    engine: &MagicEngine,
    context: &Context<'_>,
    object: ObjectId,
    known: Option<u32>,
    waits: &impl Fn(&Operation) -> bool,
) -> Result<Option<u32>, EngineFault> {
    if let Some(position) = known.or_else(|| retained_position(engine, object)) {
        return Ok(Some(position));
    }
    let query = engine.rules_query();
    let mut holders = Vec::new();
    for ordinal in 1..=super::modal::occurrences(query, context) {
        let (program, _) = super::modal::occurrence_program(query, context, ordinal)?;
        // A loop or a group that holds one has no position, but holds it.
        if ChoicePosition::find(&program.operations, waits).is_none_or(|found| !found.is_empty()) {
            holders.push(ordinal);
        }
    }
    match holders.as_slice() {
        [] => Ok(None),
        [only] => Ok(Some(*only)),
        [1, ..] => Ok(Some(1)),
        _ => Err(EngineFault::InvalidInFlightChoices),
    }
}

/// A new evaluation of the occurrence at `position`. No earlier mode is
/// evaluated, so no answer, mutation or proposal of one is applied again.
pub(super) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    position: Option<u32>,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    let context = Context::load(query, object)?;
    let Some(position) = position else {
        return context.new_evaluation(query);
    };
    let occurrences = super::modal::occurrences(query, &context);
    if position == 0 || position > occurrences || occurrences > 64 {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut evaluation = super::modal::new(query, &context, position)?;
    // The unused work of the completed modes is a budget, not a rules fact.
    // A root without a cursor starts with none of it; each later mode still
    // has its own budget.
    if let Some(waiting) = retained(engine, object)
        && waiting.mode_ordinal == Some(position)
    {
        let mut limit = 0_u64;
        for earlier in 1..position {
            let (_, work) = super::modal::occurrence_program(query, &context, earlier)?;
            limit = limit
                .checked_add(work)
                .ok_or(EngineFault::ProgramEvaluation)?;
        }
        if waiting.completed_mode_credit > limit {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        evaluation.completed_mode_credit = waiting.completed_mode_credit;
    }
    Ok(evaluation)
}
