//! Derive effect-entry choices from the public resolver, retaining only answers.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{answer, inspect, next};
use crate::game::in_flight::InFlightAction;
use crate::game::in_flight::InFlightSubject;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CauseRef, EntryIntegerInstruction, EvaluationRequest, GameInt, ProgramEvaluation,
};

#[derive(Default)]
pub(in crate::game) struct EntryHistory {
    pub integers: Vec<GameInt>,
    pub defenders: Vec<crate::state::TargetRef>,
    pub values: Vec<Option<crate::state::TypedValue>>,
}

pub(in crate::game) fn rebuild_values(
    view: &MagicEngine,
    subject: InFlightSubject,
    answers: &[GameInt],
    values: &[Option<crate::state::TypedValue>],
    defenders: &[crate::state::TargetRef],
    entry_answers: &[Option<vizier_core::ObjectId>],
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild_values_from(
        view,
        subject,
        answers,
        values,
        defenders,
        entry_answers,
        None,
    )
}

pub(in crate::game) fn rebuild_values_from(
    view: &MagicEngine,
    subject: InFlightSubject,
    answers: &[GameInt],
    values: &[Option<crate::state::TypedValue>],
    defenders: &[crate::state::TargetRef],
    entry_answers: &[Option<vizier_core::ObjectId>],
    initial: Option<ProgramEvaluation>,
) -> Result<ProgramEvaluation, EngineFault> {
    let mut evaluation = answered_again(
        view,
        subject,
        answers,
        values,
        defenders,
        entry_answers,
        initial,
    )?;
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front_mut() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    // A tribute asks once, and its answer can be the last of the entry.
    if !matches!(subject, InFlightSubject::ReturnEntry(_))
        && crate::game::tribute::applicable(view, subject.object())
    {
        return Ok(evaluation);
    }
    if super::super::entry_copy::offer(view, request, entry_answers)?.is_none()
        && next(view, request)?.is_none()
        && super::values::choice(view, request).is_none()
        && !super::host::open(view, request)?
        && super::defender::next(view, request, Some(subject.object())).is_none()
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(evaluation)
}

/// The entry with the answers that it has, also when none of its questions
/// is left.
pub(in crate::game::resolution_evaluation) fn answered_again(
    view: &MagicEngine,
    subject: InFlightSubject,
    answers: &[GameInt],
    values: &[Option<crate::state::TypedValue>],
    defenders: &[crate::state::TargetRef],
    entry_answers: &[Option<vizier_core::ObjectId>],
    initial: Option<ProgramEvaluation>,
) -> Result<ProgramEvaluation, EngineFault> {
    // A return from temporary exile has no program to replay.
    let returning = matches!(subject, InFlightSubject::ReturnEntry(_));
    let initial = match initial {
        None if returning => Some(crate::game::linked_exile::entry::initial(view)?),
        given => given,
    };
    if !returning && crate::game::tribute::applicable(view, subject.object()) {
        let mut evaluation = crate::game::tribute::initial(view, subject.object())?;
        let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front_mut() else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if !values.is_empty() {
            super::values::answer(view, request, values)?;
        }
        for value in answers {
            answer(view, request, *value)?;
        }
        if !defenders.is_empty() || !entry_answers.is_empty() || initial.is_some() {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        return Ok(evaluation);
    }
    let resolving = matches!(
        subject,
        InFlightSubject::ResolutionSpell(_) | InFlightSubject::ResolutionAbility(_)
    ) && view.rules_query().is_resolving_object(subject.object());
    if !(returning || resolving)
        || defenders.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || answers.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || values.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) * 16
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut evaluation = if let Some(evaluation) = initial {
        evaluation
    } else if let Some(evaluation) =
        super::super::library_mill::rebuild_retained_entry(view, subject.object())?
    {
        evaluation
    } else if let Some(evaluation) =
        super::super::sequential_entry::initial(view, subject.object())?
    {
        evaluation
    } else {
        rebuild_program(view, subject.object(), entry_answers)?
    };
    if evaluation.entry_copy_answers.is_empty() && !entry_answers.is_empty() {
        // A recorded or retained entry starts before the first copy answer.
        let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front_mut() else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        super::super::entry_copy::settle(view, request, entry_answers)?;
        evaluation.entry_copy_answers = entry_answers.to_vec();
    }
    if evaluation.entry_copy_answers != entry_answers {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front_mut() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let mut remaining_values = values;
    while !remaining_values.is_empty() {
        let count = super::values::choice(view, request)
            .ok_or(EngineFault::InvalidInFlightChoices)?
            .declarations
            .len();
        if remaining_values.len() < count {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let (chosen, remaining) = remaining_values.split_at(count);
        super::values::answer(view, request, chosen)?;
        remaining_values = remaining;
    }
    for value in answers {
        answer(view, request, *value)?;
    }
    for defender in defenders {
        if next(view, request)?.is_some() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        super::answer_entry_target(view, request, subject.object(), defender.clone())?;
    }
    Ok(evaluation)
}

fn rebuild_program(
    view: &MagicEngine,
    object: vizier_core::ObjectId,
    entry_answers: &[Option<vizier_core::ObjectId>],
) -> Result<ProgramEvaluation, EngineFault> {
    let context = super::super::context::Context::load(view.rules_query(), object)?;
    let mut evaluation = context.new_evaluation(view.rules_query())?;
    evaluation.entry_copy_answers = entry_answers.to_vec();
    super::super::staged_prefix::start_entry(view, &context, object, &mut evaluation)?;
    continue_to_entry(view, object, &context, &mut evaluation)?;
    Ok(evaluation)
}

/// The evaluation of the waiting instruction, before it runs.
pub(in crate::game::resolution_evaluation) fn restart(
    view: &MagicEngine,
    object: vizier_core::ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    let context = super::super::context::Context::load(view.rules_query(), object)?;
    let mut evaluation = context.new_evaluation(view.rules_query())?;
    super::super::staged_prefix::start_entry(view, &context, object, &mut evaluation)?;
    Ok(evaluation)
}

/// Evaluate from the cursor to the entry that asks.
pub(in crate::game::resolution_evaluation) fn continue_to_entry(
    view: &MagicEngine,
    object: vizier_core::ObjectId,
    context: &super::super::context::Context<'_>,
    evaluation: &mut ProgramEvaluation,
) -> Result<(), EngineFault> {
    // Earlier instruction chunks have already committed at this public boundary.
    // Reconstruct their verified cursor without applying their effects twice.
    for _ in 0..vizier_rules::MAXIMUM_BOUNDED_ITEMS {
        let work = evaluation.continuation.state.remaining_work;
        let step = super::super::evaluate_step(
            view,
            object,
            context,
            evaluation,
            CauseRef::Command(vizier_core::ClientCommandId(0)),
            work,
            true,
        )?;
        // The entry may ask for a copy, which is a choice of an object.
        if matches!(
            evaluation.requests.front(),
            Some(EvaluationRequest::EntryInteger(_) | EvaluationRequest::ObjectSelection(_))
        ) {
            break;
        }
        if matches!(
            step.decision,
            Some((
                _,
                crate::game::in_flight::InFlightStage::ObjectChoice { .. }
            ))
        ) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        if step.complete || step.decision.is_some() || !evaluation.requests.is_empty() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        // An entry of a later mode asks after the modes before it (CR 608.2c).
        if evaluation.continuation.cursor.complete
            && let Some(next) = super::super::modal::next(view.rules_query(), context, evaluation)?
        {
            *evaluation = next;
        }
    }
    Ok(())
}

/// The answers that the waiting request holds, in the order of its questions.
pub(super) fn answered_in(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
) -> Result<EntryHistory, EngineFault> {
    let mut integers = Vec::new();
    for object in &request.answered {
        let mut value = None;
        inspect(&request.mutations, &mut |operand| {
            if operand.object() == *object {
                let choice = operand
                    .choice(view)?
                    .ok_or(EngineFault::InvalidInFlightCursor)?;
                value = operand.integer(choice.declaration.slot);
            }
            Ok(())
        })?;
        integers.push(value.ok_or(EngineFault::InvalidInFlightCursor)?);
    }
    Ok(EntryHistory {
        integers,
        defenders: request
            .defenders
            .iter()
            .map(|(_, target)| target.clone())
            .collect(),
        values: request
            .values
            .iter()
            .flat_map(|(_, values)| values.clone())
            .collect(),
    })
}

/// The waiting request and the answers that it holds.
fn recorded_answers<'a>(
    view: &MagicEngine,
    cursor: &'a InFlightAction,
) -> Result<(&'a EntryIntegerInstruction, EntryHistory), EngineFault> {
    let Some(EvaluationRequest::EntryInteger(request)) = cursor
        .evaluation
        .as_ref()
        .and_then(|evaluation| evaluation.requests.front())
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    Ok((request, answered_in(view, request)?))
}

/// The evaluation of a waiting entry, read again from the current state with
/// the recorded answers. An event committed inside the question changes the
/// identities that the evaluation reserves.
pub(in crate::game) fn reread(
    view: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<ProgramEvaluation, EngineFault> {
    let (request, answers) = recorded_answers(view, cursor)?;
    // A recorded request holds what the program replay cannot derive.
    if request.recorded.is_some() {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let entry_answers = &cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?
        .entry_copy_answers;
    rebuild_values(
        view,
        cursor.subject,
        &answers.integers,
        &answers.values,
        &answers.defenders,
        entry_answers,
    )
}

pub(in crate::game) fn history(
    view: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<EntryHistory, EngineFault> {
    let (request, answers) = recorded_answers(view, cursor)?;
    let entry_answers = &cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?
        .entry_copy_answers;
    // A recorded request holds what the program replay cannot derive.
    if request.recorded.is_none() {
        let recovered = rebuild_values(
            view,
            cursor.subject,
            &answers.integers,
            &answers.values,
            &answers.defenders,
            entry_answers,
        )?;
        // A rebuild that starts past completed effects does not compute the
        // values that only they read.
        let same = cursor.evaluation.as_ref().is_some_and(|waiting| {
            *waiting == recovered
                || waiting.requests == recovered.requests
                    && super::super::staged_prefix::progress(view).is_some()
        });
        if !same {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    Ok(answers)
}
