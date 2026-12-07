//! A resolving direct copy may inherit an optional as-copy entry replacement.
use super::Step;
use crate::game::command::{InitialPlan, faulted};
use crate::game::copy_entry::{ProspectiveCopy, prepare_created};
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, EntryIntegerInstruction, EvaluationRequest, MagicEventKind, ObjectRole, ObjectState,
    ProgramEvaluation, ResolutionMutation, TargetRef,
};
use vizier_core::{ObjectId, PlayerId};

pub(super) struct Offer {
    player: PlayerId,
    pub(super) candidates: Vec<ObjectId>,
}

fn entrant(mutations: &mut [ResolutionMutation]) -> Result<&mut ObjectState, EngineFault> {
    let mut tokens = mutations
        .iter_mut()
        .filter_map(|mutation| {
            if let ResolutionMutation::Events(events) = mutation {
                Some(events.iter_mut())
            } else {
                None
            }
        })
        .flatten()
        .filter_map(|event| {
            if let MagicEventKind::ObjectCreated { object, .. } = event {
                Some(object)
            } else {
                None
            }
        });
    let token = tokens.next().ok_or(EngineFault::InvalidResolutionEffect)?;
    if tokens.next().is_some() {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    Ok(token)
}

fn prepare(
    engine: &MagicEngine,
    mutations: &mut [ResolutionMutation],
    answers: &[Option<ObjectId>],
) -> Result<Option<Offer>, EngineFault> {
    let token = entrant(mutations)?;
    let ObjectRole::Permanent(permanent) = &token.role else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let original = token
        .representation
        .card_like()
        .and_then(|card| card.copy.as_deref())
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    match prepare_created(engine, original, answers)? {
        ProspectiveCopy::Pending(candidates) => Ok(Some(Offer {
            player: permanent.base_controller,
            candidates,
        })),
        ProspectiveCopy::Ready(replacement) => {
            if let Some(replacement) = replacement {
                crate::game::token_creation::apply_entry_copy(engine, token, replacement)?;
            }
            Ok(None)
        }
    }
}

pub(super) enum FrozenEntry {
    Ready,
    Suspended(EvaluationRequest, Option<Offer>),
}

pub(super) fn freeze(
    engine: &MagicEngine,
    mut initial: InitialPlan,
    complete: bool,
    effects: &[crate::game::evaluator::ProgramEffect],
    answers: &[Option<ObjectId>],
) -> Result<FrozenEntry, EngineFault> {
    if matches!(
        effects,
        [crate::game::evaluator::ProgramEffect::CreateCopyToken {
            target: TargetRef::Object(_),
            ..
        }]
    ) {
        if let Some(offer) = prepare(engine, &mut initial.mutations, answers)? {
            let request = super::entry_integer::staged_request(engine, initial, complete)?;
            return Ok(FrozenEntry::Suspended(
                EvaluationRequest::EntryInteger(request),
                Some(offer),
            ));
        }
    } else if !answers.is_empty() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(match super::freeze_entry_plan(engine, initial, complete)? {
        Ok(_) => FrozenEntry::Ready,
        Err(request) => FrozenEntry::Suspended(request, None),
    })
}

pub(super) fn step(
    engine: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    offer: Offer,
) -> Result<Step, EngineFault> {
    let (state, initial, events) = super::stage_prepared(
        engine,
        object,
        cause,
        super::resolution_prefix(engine, object),
    )?;
    Ok(Step {
        state,
        initial,
        events,
        decision: Some((offer.player, stage(offer.candidates))),
        pending: None,
        complete: false,
        work_required: None,
    })
}

fn stage(candidates: Vec<ObjectId>) -> InFlightStage {
    InFlightStage::ObjectChoice {
        candidates,
        chosen: Vec::new(),
    }
}

pub(in crate::game) fn current(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, &[ObjectId])> {
    let cursor = engine.in_flight.as_ref()?;
    let InFlightStage::ObjectChoice { candidates, chosen } = &cursor.stage else {
        return None;
    };
    if cursor.subject.object_opt() != Some(object)
        || !chosen.is_empty()
        || !matches!(
            cursor.evaluation.as_ref()?.requests.front(),
            Some(EvaluationRequest::EntryInteger(_))
        )
    {
        return None;
    }
    // Checkpoint validation and command admission rederive the offer. Reading
    // the validated live projection needs no additional battlefield traversal.
    Some((cursor.decision_player, candidates))
}

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    answers: &[Option<ObjectId>],
) -> Result<(ProgramEvaluation, PlayerId, Vec<ObjectId>), EngineFault> {
    let context = super::context::Context::load(engine.rules_query(), object)?;
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    evaluation.entry_copy_answers = answers.to_vec();
    let work = evaluation.continuation.state.remaining_work;
    let step = super::evaluate_step(
        engine,
        object,
        &context,
        &mut evaluation,
        CauseRef::Command(vizier_core::ClientCommandId(0)),
        work,
        true,
    )?;
    let Some((player, InFlightStage::ObjectChoice { candidates, chosen })) = step.decision else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if !chosen.is_empty()
        || !matches!(
            evaluation.requests.front(),
            Some(EvaluationRequest::EntryInteger(_))
        )
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok((evaluation, player, candidates))
}

pub(super) fn validate(engine: &MagicEngine, cursor: &InFlightAction) -> Result<(), EngineFault> {
    let actual = cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let (evaluation, player, candidates) =
        rebuild(engine, cursor.subject.object(), &actual.entry_copy_answers)?;
    if actual != &evaluation
        || player != cursor.decision_player
        || cursor.stage != stage(candidates)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(in crate::game) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    selected: Option<ObjectId>,
    cursor: &InFlightAction,
) -> MagicOutcome {
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(EvaluationRequest::EntryInteger(EntryIntegerInstruction { mutations, .. })) =
        evaluation.requests.front_mut()
    else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    evaluation.entry_copy_answers.push(selected);
    let offer = match prepare(engine, mutations, &evaluation.entry_copy_answers) {
        Ok(offer) => offer,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor.clone());
    if let Some(offer) = offer {
        return super::choice::continue_choice(
            engine,
            offer.player,
            stage(offer.candidates),
            evaluation,
            true,
        );
    }
    super::run(engine, meta, object, evaluation, None)
}
