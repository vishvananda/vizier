//! Rebuild a vote from pinned code and authenticate its public ballot prefix.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{pending_meta, record_pending_command, restore_subject};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::state::{
    EvaluationRequest, LastKnownId, ObjectReference, ObjectRole, VoteChoice, VotingInstruction,
};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, SemanticObjectReference, SemanticPendingSubject,
    SemanticPendingVoting, SemanticReferenceGraph, SemanticResolvingReference,
    SemanticSnapshotHandle, SemanticVoteAnswer, SemanticVotingSubject, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: &BTreeMap<SemanticSnapshotHandle, LastKnownId>,
    players: &[PlayerId],
    choice: &SemanticPendingVoting,
) -> Result<(), SimulationError> {
    use SimulationError::InvalidObservation as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
    {
        return Err(Error);
    }
    let object = rebuild_subject(engine, graph, bindings, snapshots, choice.subject)?;
    let mut evaluation = crate::game::resolution_evaluation::rebuild_voting_prefix(engine, object)
        .map_err(|_| Error)?;
    let Some(EvaluationRequest::Vote(mut request)) = evaluation.requests.pop_front() else {
        return Err(Error);
    };
    request.partner =
        crate::game::resolution_evaluation::voting::partner(engine, object, &request.domain)
            .map_err(|_| Error)?;
    let expected_objects = if request.domain.over_objects() {
        request.objects.clone()
    } else {
        Vec::new()
    };
    let objects = choice
        .objects
        .iter()
        .map(|handle| {
            bindings
                .get(handle)
                .copied()
                .map(crate::state::ObjectReference::Live)
                .ok_or(Error)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if expected_objects != objects {
        return Err(Error);
    }
    request.historical_objects = choice
        .historical_objects
        .iter()
        .map(|reference| match reference {
            SemanticObjectReference::Present(handle) => bindings
                .get(handle)
                .copied()
                .map(ObjectReference::Live)
                .ok_or(Error),
            SemanticObjectReference::Snapshot(handle) => snapshots
                .get(handle)
                .copied()
                .map(ObjectReference::LastKnown)
                .ok_or(Error),
        })
        .collect::<Result<_, _>>()?;
    restore_ballots(engine, &request, choice)?.install(&mut request);
    let values = if request.domain.over_objects() {
        Vec::new()
    } else {
        crate::game::resolution_evaluation::voting::values(engine, &request).map_err(|_| Error)?
    };
    if choice.values != values {
        return Err(Error);
    }
    let stage = if request.domain.over_objects() {
        let (_, group) =
            crate::game::resolution_evaluation::voting::group(engine, object, &request)
                .ok_or(Error)?;
        InFlightStage::ObjectGroupChoice {
            source: group.source,
            kind: group.kind,
            minimum: group.minimum,
            maximum: group.maximum,
            ordered: group.ordered,
            candidates: group.candidates,
        }
    } else {
        InFlightStage::ValueChoice {
            candidates: crate::game::resolution_evaluation::voting::values(engine, &request)
                .map_err(|_| Error)?,
        }
    };
    evaluation
        .requests
        .push_front(EvaluationRequest::Vote(request));
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::after_boundary(
        &engine.state,
        meta,
        InFlightSubject::ResolutionAbility(object),
        choice.decision_player,
        stage,
    )
    .map_err(|_| Error)?;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| Error)?;
    let outcome = crate::game::resolution_evaluation::pending_outcome(
        engine,
        engine.in_flight.as_ref().ok_or(Error)?,
    );
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(())
}

fn rebuild_subject(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: &BTreeMap<SemanticSnapshotHandle, LastKnownId>,
    subject: SemanticVotingSubject,
) -> Result<ObjectId, SimulationError> {
    use SimulationError::InvalidObservation as Error;
    let subject = match subject {
        SemanticVotingSubject::Spell(handle) => SemanticPendingSubject::ResolutionSpell(handle),
        SemanticVotingSubject::Ability(handle) => SemanticPendingSubject::ResolutionAbility(handle),
        SemanticVotingSubject::RetainedAbility(handle) => {
            SemanticPendingSubject::RetainedResolutionAbility(handle)
        }
        SemanticVotingSubject::RetainedSpell(handle) => {
            let reference = SemanticObjectReference::Snapshot(handle);
            let snapshot = *snapshots.get(&handle).ok_or(Error)?;
            if graph.resolving != Some(SemanticResolvingReference::Object(reference))
                || engine.active_flow().stack.resolving
                    != Some(ObjectReference::LastKnown(snapshot))
            {
                return Err(Error);
            }
            let query = engine.rules_query();
            let row = query.last_known(snapshot).ok_or(Error)?;
            if !matches!(row.object.role, ObjectRole::Spell(_))
                || !query.is_resolving_object(row.object.id)
            {
                return Err(Error);
            }
            return Ok(row.object.id);
        }
    };
    Ok(restore_subject(engine, graph, bindings, subject)?.object())
}

fn restore_ballots(
    engine: &MagicEngine,
    request: &VotingInstruction,
    choice: &SemanticPendingVoting,
) -> Result<crate::game::resolution_evaluation::voting::Schedule, SimulationError> {
    use SimulationError::InvalidObservation as Error;
    if choice.voters.len() != choice.answers.len() {
        return Err(Error);
    }
    let alternatives = request.alternatives().ok_or(Error)?;
    let boundary = choice
        .answers
        .iter()
        .position(Option::is_none)
        .ok_or(Error)?;
    if choice.answers[boundary..].iter().any(Option::is_some) {
        return Err(Error);
    }
    // In a secret ballot the asked player knows its own answers and no
    // other one. A public ballot hides none.
    let secret = request.domain.is_secret();
    let history = choice
        .voters
        .iter()
        .zip(&choice.answers[..boundary])
        .map(|(voter, answer)| {
            let other = secret && *voter != choice.decision_player;
            let answer = match (*answer).ok_or(Error)? {
                SemanticVoteAnswer::Hidden if other => VoteChoice::Hidden,
                SemanticVoteAnswer::Alternative(index) if !other => {
                    let index = usize::from(index);
                    // The empty ballot follows the printed alternatives.
                    if index == alternatives.len() {
                        VoteChoice::Abstain
                    } else {
                        alternatives
                            .get(index)
                            .filter(|choice| **choice != VoteChoice::Hidden)
                            .ok_or(Error)?
                            .clone()
                    }
                }
                SemanticVoteAnswer::Hidden | SemanticVoteAnswer::Alternative(_) => {
                    return Err(Error);
                }
            };
            Ok((*voter, answer))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let schedule =
        crate::game::resolution_evaluation::voting::rebind_ballots(engine, request, &history)
            .map_err(|_| Error)?;
    let ballots = &schedule.ballots;
    if ballots.next_voter() != Some(&choice.decision_player)
        || ballots
            .ballots()
            .map(|(voter, _)| *voter)
            .ne(choice.voters.iter().copied())
    {
        return Err(Error);
    }
    Ok(schedule)
}
