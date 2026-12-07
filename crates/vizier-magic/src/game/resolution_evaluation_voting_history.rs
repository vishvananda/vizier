//! Preserve public ballots when a departure changes the electorate or candidates.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    EvaluationRequest, ObjectReference, ObjectRole, ProgramEvaluation, VoteChoice,
    VotingInstruction,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_engine::voting::{Voting, starting_with};
use vizier_rules::VoteDomain;

pub(super) fn answers(ballots: &Voting<PlayerId, VoteChoice>) -> Vec<(PlayerId, VoteChoice)> {
    ballots
        .ballots()
        .filter_map(|(player, choice)| choice.cloned().map(|choice| (*player, choice)))
        .collect()
}

fn historical_objects(
    request: &VotingInstruction,
    history: &[(PlayerId, VoteChoice)],
) -> Vec<ObjectReference> {
    let mut historical = Vec::new();
    for (_, choice) in history {
        if let VoteChoice::Object(reference) = choice
            && !request.objects.contains(reference)
            && !historical.contains(reference)
        {
            historical.push(reference.clone());
        }
    }
    historical
}

pub(in crate::game) fn rebind_ballots(
    engine: &MagicEngine,
    request: &VotingInstruction,
    history: &[(PlayerId, VoteChoice)],
) -> Result<Voting<PlayerId, VoteChoice>, EngineFault> {
    let query = engine.rules_query();
    if request.historical_objects != historical_objects(request, history)
        || request
            .objects
            .iter()
            .any(|object| matches!(object, ObjectReference::LastKnown(_)))
        || (!request.historical_objects.is_empty() && request.domain != VoteDomain::Objects)
        || request.historical_objects.iter().any(|reference| {
            query
                .reference_object(reference)
                .is_none_or(|object| !matches!(object.role, ObjectRole::Permanent(_)))
        })
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let choices_remain = request.domain != VoteDomain::Objects || !request.objects.is_empty();
    let seats = starting_with(&query.active_game().player_ring, &request.controller)
        .map_err(|_| EngineFault::InvalidInFlightChoices)?;
    let voters = seats
        .into_iter()
        .filter(|player| {
            choices_remain && query.player_is_playing(*player)
                || history.iter().any(|(voter, _)| voter == player)
        })
        .collect();
    let mut ballots = Voting::new(voters, super::alternatives(request)?)
        .map_err(|_| EngineFault::InvalidInFlightChoices)?;
    for (voter, answer) in history {
        ballots
            .cast(voter, answer.clone())
            .map_err(|_| EngineFault::InvalidInFlightChoices)?;
    }
    Ok(ballots)
}

pub(in crate::game) fn refresh_after_departure(
    engine: &MagicEngine,
    object: ObjectId,
    retained: &VotingInstruction,
) -> Result<ProgramEvaluation, EngineFault> {
    let mut evaluation = super::super::rebuild_voting_prefix(engine, object)?;
    let Some(EvaluationRequest::Vote(request)) = evaluation.requests.front_mut() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if request.controller != retained.controller || request.domain != retained.domain {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let ballots = retained
        .ballots
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let mut history = answers(ballots);
    let query = engine.rules_query();
    for (_, answer) in &mut history {
        if let VoteChoice::Object(reference) = answer {
            query
                .resume_information_reference(reference)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
        }
    }
    request.historical_objects = historical_objects(request, &history);
    request.ballots = Some(rebind_ballots(engine, request, &history)?);
    Ok(evaluation)
}
