//! The number of counters that an entry program counts.
//!
//! The count is read as the permanent enters (rules 614.12 and 614.13): the
//! entering object is not on the battlefield yet. One entry runs one program,
//! linear in the objects that it counts.

use crate::game::evaluator::EvaluationContinuationExt as _;
use vizier_content_magic::ProgramId;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ValueType;

use super::EngineFault;
use super::evaluator::{EvaluationError, RuntimeValue, sequence};
use super::query::RulesQuery;
use crate::state::{EvaluationContinuation, ObjectReference, ObjectRole, TargetRef};

/// What the entry knows about the spell that becomes the permanent.
#[derive(Clone, Copy)]
pub(super) struct EntryCountSource<'a> {
    /// `None` is a permanent that has no object before it enters, such as a
    /// token.
    pub object: Option<&'a ObjectReference>,
    pub controller: PlayerId,
    /// The X of the spell (rule 107.3m).
    pub chosen_x: i64,
}

/// The number that `program` leaves in `register`. A program that refuses or
/// reads an object that is gone counts nothing.
pub(super) fn count(
    query: RulesQuery<'_>,
    program: ProgramId,
    register: u16,
    entry: EntryCountSource<'_>,
) -> Result<i64, EngineFault> {
    let (program, verification) = query
        .pack
        .verified_program(program)
        .ok_or(EngineFault::AbilityProgram)?;
    // No object has this identity, so no counted object is "this one".
    let unborn = ObjectId::from_parts(u32::MAX, u32::MAX);
    let (identity, source) = match entry.object {
        Some(object @ ObjectReference::Live(identity)) => (*identity, object.clone()),
        Some(object) => (unborn, object.clone()),
        None => (unborn, ObjectReference::Live(unborn)),
    };
    let kicked = match query.reference_object(&source).map(|object| &object.role) {
        Some(ObjectRole::Spell(spell)) => i64::from(spell.choices.times_kicked),
        _ => 0,
    };
    // Mana spent is asked of the spell that enters (rule 614.12).
    let query = query.of_entering(identity);
    let mut integers = [entry.chosen_x, kicked].into_iter();
    let parameters = program
        .parameters
        .iter()
        .map(|parameter| {
            if parameter.value_type == ValueType::Target {
                Ok(RuntimeValue::Target(TargetRef::Object(identity)))
            } else if parameter.value_type == ValueType::Object {
                Ok(RuntimeValue::Object(source.clone()))
            } else if parameter.value_type == ValueType::Player {
                Ok(RuntimeValue::Player(entry.controller))
            } else if parameter.value_type == ValueType::Int {
                integers
                    .next()
                    .map(RuntimeValue::Int)
                    .ok_or(EngineFault::AbilityProgram)
            } else {
                Err(EngineFault::AbilityProgram)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut continuation = EvaluationContinuation::new(
        program,
        parameters,
        verification.register_count,
        verification.worst_case_work,
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    let chunk =
        match continuation.resume(&query, query.pack.ruleset(), program, sequence::Mode::Drain) {
            Ok(chunk) => chunk,
            Err(EvaluationError::ExplicitFailure(_)) => return Ok(0),
            Err(_) => return Err(EngineFault::ProgramEvaluation),
        };
    if !chunk.complete || chunk.stop != sequence::Stop::Complete {
        return Err(EngineFault::ProgramEvaluation);
    }
    match continuation
        .registers
        .values
        .get(usize::from(register))
        .and_then(Option::as_ref)
    {
        Some(RuntimeValue::Int(value)) => Ok(*value),
        Some(_) => Err(EngineFault::ProgramEvaluation),
        None => Ok(0),
    }
}
