//! Reconstruct entry and sacrifice history from permitted typed objects and IR.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{choices, current, spell_evaluation};
use crate::game::in_flight::{InFlightSubject, ObjectGroupSelection};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CauseRef, DevourEntry, EntryDevourInstruction, EvaluationRequest, ObjectRole, ProgramEvaluation,
};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    prior: &[ObjectGroupSelection],
    entry_answers: &[Option<ObjectId>],
) -> Result<(ProgramEvaluation, Vec<PlayerId>), EngineFault> {
    rebuild_from(
        engine,
        object,
        initial(engine, object, entry_answers)?,
        chooser,
        prior,
    )
}

pub(in crate::game) fn rebuild_from(
    engine: &MagicEngine,
    object: ObjectId,
    mut evaluation: ProgramEvaluation,
    chooser: PlayerId,
    prior: &[ObjectGroupSelection],
) -> Result<(ProgramEvaluation, Vec<PlayerId>), EngineFault> {
    let Some(EvaluationRequest::EntryDevour(request)) = evaluation.requests.front_mut() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if prior.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut players = Vec::new();
    for selection in prior {
        let (player, expected) =
            current(engine, object, request)?.ok_or(EngineFault::InvalidInFlightChoices)?;
        if selection.choice != expected {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        players.push(player);
        request.answers.push(selection.objects.clone());
        current(engine, object, request)?;
    }
    if current(engine, object, request)?.map(|(player, _)| player) != Some(chooser)
        || request.answers.len() >= choices(engine, &request.entry)?.len()
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok((evaluation, players))
}

pub(in crate::game) fn initial(
    engine: &MagicEngine,
    object: ObjectId,
    entry_answers: &[Option<ObjectId>],
) -> Result<ProgramEvaluation, EngineFault> {
    if let Some(evaluation) = super::super::library_mill::rebuild_retained_entry(engine, object)? {
        if evaluation.entry_copy_answers != entry_answers {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        return Ok(evaluation);
    }
    let state = engine
        .state
        .objects()
        .get(object)
        .ok_or(EngineFault::StackObject)?;
    let evaluation = match &state.role {
        ObjectRole::Spell(spell) => {
            // The spell keeps no copy that was chosen as it resolves. The
            // one answer of that choice derives it.
            let chosen = match entry_answers {
                [Some(source)] => crate::game::copy_entry::prepared_copy(
                    engine,
                    object,
                    spell.controller,
                    &[*source],
                ),
                _ => None,
            };
            let copy = chosen.as_ref().or_else(|| {
                state
                    .representation
                    .card_like()
                    .and_then(|card| card.copy.as_deref())
            });
            if super::applicable(engine, object, copy) {
                let mut evaluation = spell_evaluation(engine, object, copy)?;
                if chosen.is_some() {
                    evaluation.entry_copy_answers = entry_answers.to_vec();
                }
                evaluation
                    .requests
                    .push_back(EvaluationRequest::EntryDevour(EntryDevourInstruction {
                        entry: DevourEntry::Spell {
                            object,
                            controller: spell.controller,
                            copy: copy.cloned().map(Box::new),
                            // The records of the spell join the permanent as
                            // it enters, not in the question.
                            designations: Vec::new(),
                        },
                        answers: Vec::new(),
                    }));
                evaluation
            } else if let Some(evaluation) =
                super::super::sequential_entry::initial(engine, object)?
            {
                evaluation
            } else {
                evaluated(engine, object, entry_answers)?
            }
        }
        ObjectRole::StackAbility(_) => evaluated(engine, object, entry_answers)?,
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return Err(EngineFault::StackObject),
    };
    if evaluation.entry_copy_answers != entry_answers
        || !matches!(
            evaluation.requests.front(),
            Some(EvaluationRequest::EntryDevour(_))
        )
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(evaluation)
}

fn evaluated(
    engine: &MagicEngine,
    object: ObjectId,
    entry_answers: &[Option<ObjectId>],
) -> Result<ProgramEvaluation, EngineFault> {
    if !engine.rules_query().is_resolving_object(object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let context = super::super::context::Context::load(engine.rules_query(), object)?;
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    evaluation.entry_copy_answers = entry_answers.to_vec();
    super::super::evaluate_step(
        engine,
        object,
        &context,
        &mut evaluation,
        CauseRef::Command(vizier_core::ClientCommandId(0)),
        16_384,
        true,
    )?;
    Ok(evaluation)
}

pub(in crate::game) fn validate_history(
    engine: &MagicEngine,
    cursor: &crate::game::in_flight::InFlightAction,
) -> Result<Vec<PlayerId>, EngineFault> {
    match cursor.subject {
        InFlightSubject::ResolutionSpell(_) | InFlightSubject::ResolutionAbility(_) => {}
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return Err(EngineFault::InvalidInFlightCursor),
    }
    let (evaluation, players) = rebuild(
        engine,
        cursor.subject.object(),
        cursor.decision_player,
        &cursor.object_group_selections,
        &cursor
            .evaluation
            .as_ref()
            .ok_or(EngineFault::InvalidInFlightCursor)?
            .entry_copy_answers,
    )?;
    if cursor.evaluation.as_ref() != Some(&evaluation) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(players)
}
