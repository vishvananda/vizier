//! Derive effect-entry choices from the public resolver, retaining only answers.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{answer, inspect, next};
use crate::game::in_flight::InFlightAction;
use crate::game::in_flight::InFlightSubject;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{CauseRef, EvaluationRequest, GameInt, ProgramEvaluation};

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
    if crate::game::tribute::applicable(view, subject.object()) {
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
    if !matches!(
        subject,
        InFlightSubject::ResolutionSpell(_) | InFlightSubject::ResolutionAbility(_)
    ) || !view.rules_query().is_resolving_object(subject.object())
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
        super::defender::answer(view, request, subject.object(), defender.clone())?;
    }
    if next(view, request)?.is_none()
        && super::values::choice(view, request).is_none()
        && super::defender::next(view, request, Some(subject.object())).is_none()
    {
        return Err(EngineFault::InvalidInFlightCursor);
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
    // Earlier instruction chunks have already committed at this public boundary.
    // Reconstruct their verified cursor without applying their effects twice.
    for _ in 0..vizier_rules::MAXIMUM_BOUNDED_ITEMS {
        let work = evaluation.continuation.state.remaining_work;
        let step = super::super::evaluate_step(
            view,
            object,
            &context,
            &mut evaluation,
            CauseRef::Command(vizier_core::ClientCommandId(0)),
            work,
            true,
        )?;
        if matches!(
            step.decision,
            Some((
                _,
                crate::game::in_flight::InFlightStage::ObjectChoice { .. }
            ))
        ) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        if matches!(
            evaluation.requests.front(),
            Some(EvaluationRequest::EntryInteger(_))
        ) {
            break;
        }
        if step.complete || step.decision.is_some() || !evaluation.requests.is_empty() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    Ok(evaluation)
}

pub(in crate::game) fn history(
    view: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<EntryHistory, EngineFault> {
    let Some(EvaluationRequest::EntryInteger(request)) = cursor
        .evaluation
        .as_ref()
        .and_then(|evaluation| evaluation.requests.front())
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let mut answers = Vec::new();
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
        answers.push(value.ok_or(EngineFault::InvalidInFlightCursor)?);
    }
    let defenders = request
        .defenders
        .iter()
        .map(|(_, target)| target.clone())
        .collect::<Vec<_>>();
    let values = request
        .values
        .iter()
        .flat_map(|(_, values)| values.clone())
        .collect::<Vec<_>>();
    let entry_answers = &cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?
        .entry_copy_answers;
    let recovered = rebuild_values(
        view,
        cursor.subject,
        &answers,
        &values,
        &defenders,
        entry_answers,
    )?;
    if cursor.evaluation.as_ref() != Some(&recovered) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(EntryHistory {
        integers: answers,
        values,
        defenders,
    })
}
