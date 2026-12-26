//! A player leaves while a group that enters waits for an entry question
//! (rules 800.4a to 800.4d). Their cards leave the game, and a card that would
//! enter under their control stays where it is, so their questions go with
//! them and the resolution goes on with the other permanents.
//!
//! Work: a constant number of passes over the entrants of the waiting entry.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use super::inspect;
use crate::game::in_flight::InFlightSubject;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    ConditionalZoneMoveFollowup, ConditionalZoneMovePlan, EntryIntegerInstruction,
    EvaluationRequest, MagicEventKind, ProgramEvaluation, ResolutionMutation, TargetRef,
};
use vizier_core::{ObjectId, PlayerId};

/// Take what left with the player out of the waiting entry. `None` when the
/// copy answers cannot be matched to the entrants that stay; else whether an
/// object was taken out.
pub(in crate::game::resolution_evaluation) fn prune(
    view: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    leaving: PlayerId,
) -> Result<Option<bool>, EngineFault> {
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front_mut() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let gone = departed(view, &request.mutations, leaving)?;
    let Some(answers) = super::super::entry_copy::surviving_answers(
        view,
        request,
        &evaluation.entry_copy_answers,
        &gone,
    )?
    else {
        return Ok(None);
    };
    remove(view, request, &gone, leaving);
    evaluation.entry_copy_answers = answers;
    Ok(Some(!gone.is_empty()))
}

/// A recipient rebuilds a waiting entry from the program, on the state without
/// the player. Where a question stays, hold that rebuilt evaluation with the
/// answers that stay, so that both agree.
pub(in crate::game::resolution_evaluation) fn replayed(
    view: &MagicEngine,
    subject: InFlightSubject,
    evaluation: ProgramEvaluation,
) -> Result<ProgramEvaluation, EngineFault> {
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front() else {
        return Ok(evaluation);
    };
    let asks = super::question(view, request, &evaluation.entry_copy_answers)?.is_some()
        || super::defender::stage(view, request, subject.object()).is_some();
    if request.recorded.is_some() || !asks {
        return Ok(evaluation);
    }
    let answered = super::public::answered_in(view, request)?;
    super::public::rebuild_values(
        view,
        subject,
        &answered.integers,
        &answered.values,
        &answered.defenders,
        &evaluation.entry_copy_answers,
    )
}

/// The objects of the plan that do not move any more.
pub(in crate::game::resolution_evaluation) fn departed(
    view: &MagicEngine,
    mutations: &[ResolutionMutation],
    leaving: PlayerId,
) -> Result<BTreeSet<ObjectId>, EngineFault> {
    let mut gone = BTreeSet::new();
    inspect(mutations, &mut |operand| {
        let object = operand.object();
        if view.owner(object) == Some(leaving)
            || operand
                .entry(view)
                .is_some_and(|(controller, _)| controller == leaving)
        {
            gone.insert(object);
        }
        Ok(())
    })?;
    Ok(gone)
}

/// Take the objects out of the waiting entry, with what was answered for them
/// and every defender that left.
fn remove(
    view: &MagicEngine,
    request: &mut EntryIntegerInstruction,
    gone: &BTreeSet<ObjectId>,
    leaving: PlayerId,
) {
    retain(&mut request.mutations, gone);
    request.values.retain(|(object, _)| !gone.contains(object));
    request.answered.retain(|object| !gone.contains(object));
    request.defenders.retain(|(object, defender)| {
        !gone.contains(object)
            && match defender {
                TargetRef::Player(player) => *player != leaving,
                TargetRef::Object(defender) => view.owner(*defender) != Some(leaving),
                TargetRef::Team(_) => true,
            }
    });
    if let Some(recorded) = &mut request.recorded {
        recorded.retain(|object| !gone.contains(object));
    }
}

/// Whether the mutation changes nothing once the objects are out of it.
pub(in crate::game::resolution_evaluation) fn is_empty(mutation: &ResolutionMutation) -> bool {
    matches!(mutation, ResolutionMutation::Events(events) if events.is_empty())
        || matches!(mutation, ResolutionMutation::ZoneChanges(requests) if requests.is_empty())
}

pub(in crate::game::resolution_evaluation) fn retain(
    mutations: &mut Vec<ResolutionMutation>,
    gone: &BTreeSet<ObjectId>,
) {
    mutations.retain_mut(|mutation| match mutation {
        ResolutionMutation::ZoneChanges(requests) => {
            requests.retain(|request| !gone.contains(&request.object));
            true
        }
        ResolutionMutation::Events(events) => {
            events.retain(|event| {
                if let MagicEventKind::ObjectCreated { object, .. } = event {
                    !gone.contains(&object.id)
                } else {
                    true
                }
            });
            true
        }
        ResolutionMutation::ConditionalZoneMove(plan) => retain_plan(plan, gone),
        ResolutionMutation::EnterAttacking { target, .. }
        | ResolutionMutation::ReturnTransformed { target, .. }
        | ResolutionMutation::ApplyMovedObjectEffects { target, .. } => !gone.contains(target),
        ResolutionMutation::RevealKnowledge(_)
        | ResolutionMutation::Library(_)
        | ResolutionMutation::Reveal(_)
        | ResolutionMutation::MiracleReveal(_)
        | ResolutionMutation::Draw(_)
        | ResolutionMutation::RandomDiscard(_)
        | ResolutionMutation::ReleaseLinkedExiles { .. }
        | ResolutionMutation::CaptureTurnStart(_)
        | ResolutionMutation::CompleteOpeningRound => true,
    });
}

/// Whether the plan stays once the objects are out of it.
fn retain_plan(plan: &mut ConditionalZoneMovePlan, gone: &BTreeSet<ObjectId>) -> bool {
    match plan {
        ConditionalZoneMovePlan::Meld { requests, .. } => requests
            .iter()
            .all(|request| !gone.contains(&request.object)),
        ConditionalZoneMovePlan::Single { request, then } => {
            for followup in then {
                if let ConditionalZoneMoveFollowup::ZoneChanges(requests) = followup {
                    requests.retain(|request| !gone.contains(&request.object));
                }
            }
            !gone.contains(&request.object)
        }
        ConditionalZoneMovePlan::BatchWithDraws { requests } => {
            requests.retain(|(request, _)| !gone.contains(&request.object));
            true
        }
        ConditionalZoneMovePlan::BatchWithControlLoss { requests, .. } => {
            requests.retain(|request| !gone.contains(&request.object));
            true
        }
        ConditionalZoneMovePlan::AuraReanimation { request, .. } => request
            .as_ref()
            .is_none_or(|request| !gone.contains(&request.object)),
        ConditionalZoneMovePlan::AttachOnEntry { request, .. } => !gone.contains(&request.object),
        ConditionalZoneMovePlan::NoteLinkedExilePayment { exile, .. } => exile
            .as_ref()
            .is_none_or(|(request, _)| !gone.contains(&request.object)),
        ConditionalZoneMovePlan::ConsultLibrary { .. } => true,
    }
}
