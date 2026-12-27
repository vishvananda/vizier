//! Preserve public ballots when a departure changes the electorate or candidates.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    EvaluationRequest, ObjectReference, ObjectRole, ProgramEvaluation, VoteChoice,
    VotingInstruction,
};
use std::collections::BTreeMap;
use vizier_content_magic::StaticRestriction;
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

/// The ballots of one vote and those that their voter may leave empty.
pub(in crate::game) struct Schedule {
    pub(in crate::game) ballots: Voting<PlayerId, VoteChoice>,
    pub(in crate::game) optional_ballots: Vec<u32>,
}

impl Schedule {
    pub(in crate::game) fn install(self, request: &mut VotingInstruction) {
        request.ballots = Some(self.ballots);
        request.optional_ballots = self.optional_ballots;
    }
}

/// The ballots each player gets beyond the first (rule 701.38): those that
/// must be cast and those that may be left empty. One pass over the live
/// restrictions.
fn additional(engine: &MagicEngine) -> Result<BTreeMap<PlayerId, (usize, usize)>, EngineFault> {
    let query = engine.rules_query();
    let mut votes = BTreeMap::<PlayerId, (usize, usize)>::new();
    for live in engine.live_static_restrictions()?.iter() {
        if let StaticRestriction::AdditionalVote { optional } = live.restriction
            && let Some(player) = live.you(query)
        {
            let (must, may) = votes.entry(player).or_default();
            if optional {
                *may += 1;
            } else {
                *must += 1;
            }
        }
    }
    Ok(votes)
}

/// The voters in turn order, one entry for each ballot. A player who casts
/// several votes casts them one after the other. A cast ballot stays when its
/// voter leaves or loses the rule that gave it, and no ballot appears before
/// one that is already cast. Linear in the seats and ballots.
fn schedule(
    engine: &MagicEngine,
    seats: Vec<PlayerId>,
    history: &[(PlayerId, VoteChoice)],
    domain: &VoteDomain,
    choices_remain: bool,
) -> Result<(Vec<PlayerId>, Vec<u32>), EngineFault> {
    let is_vote = !matches!(domain, VoteDomain::Number { .. });
    let query = engine.rules_query();
    // A chosen number is no vote, so no rule gives a player a second one.
    let extra = if is_vote {
        additional(engine)?
    } else {
        BTreeMap::new()
    };
    let mut cast = BTreeMap::<PlayerId, Vec<&VoteChoice>>::new();
    for (voter, choice) in history {
        cast.entry(*voter).or_default().push(choice);
    }
    let reached = history
        .last()
        .and_then(|(voter, _)| seats.iter().position(|seat| seat == voter))
        .unwrap_or(0);
    let mut voters = Vec::new();
    let mut optional = Vec::new();
    for (seat, player) in seats.into_iter().enumerate() {
        let answered = cast.get(&player).map_or(&[][..], Vec::as_slice);
        let playing = choices_remain && query.player_is_playing(player);
        let (must, may) = extra.get(&player).copied().unwrap_or_default();
        let ballots = if playing && seat >= reached {
            (1 + must + may).max(answered.len())
        } else {
            answered.len()
        };
        for ballot in 0..ballots {
            if matches!(domain, VoteDomain::SecretObjects { up_to_one: true })
                || ballot > must
                || ballot > 0 && answered.get(ballot) == Some(&&VoteChoice::Abstain)
            {
                optional.push(
                    u32::try_from(voters.len()).map_err(|_| EngineFault::InvalidInFlightChoices)?,
                );
            }
            voters.push(player);
        }
    }
    Ok((voters, optional))
}

/// The players who vote, in the order in which they are asked. A public vote
/// starts with its controller. A secret one follows turn order from the
/// active player (rule 101.4).
fn electorate(
    engine: &MagicEngine,
    request: &VotingInstruction,
) -> Result<Vec<PlayerId>, EngineFault> {
    let query = engine.rules_query();
    let (first, opponents_only) = match &request.domain {
        VoteDomain::Secret { opponents_only, .. } | VoteDomain::Number { opponents_only, .. } => (
            engine.active_player().unwrap_or(request.controller),
            *opponents_only,
        ),
        VoteDomain::Players { .. } | VoteDomain::SecretObjects { .. } => {
            (engine.active_player().unwrap_or(request.controller), false)
        }
        VoteDomain::Objects | VoteDomain::Colors(_) | VoteDomain::Named(_) => {
            (request.controller, false)
        }
    };
    let mut seats = starting_with(&query.active_game().player_ring, &first)
        .map_err(|_| EngineFault::InvalidInFlightChoices)?;
    if opponents_only {
        seats.retain(|seat| *seat != request.controller);
    }
    Ok(seats)
}

pub(in crate::game) fn rebind_ballots(
    engine: &MagicEngine,
    request: &VotingInstruction,
    history: &[(PlayerId, VoteChoice)],
) -> Result<Schedule, EngineFault> {
    let query = engine.rules_query();
    if request.historical_objects != historical_objects(request, history)
        || request
            .objects
            .iter()
            .any(|object| matches!(object, ObjectReference::LastKnown(_)))
        || (!request.historical_objects.is_empty() && !request.domain.over_objects())
        || request.historical_objects.iter().any(|reference| {
            query
                .reference_object(reference)
                .is_none_or(|object| !matches!(object.role, ObjectRole::Permanent(_)))
        })
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let choices_remain = !request.domain.over_objects() || !request.objects.is_empty();
    let seats = electorate(engine, request)?;
    let (voters, optional_ballots) =
        schedule(engine, seats, history, &request.domain, choices_remain)?;
    let mut alternatives = VotingInstruction {
        optional_ballots: Vec::new(),
        ballots: None,
        ..request.clone()
    }
    .alternatives()
    .ok_or(EngineFault::InvalidInFlightChoices)?;
    if !optional_ballots.is_empty() {
        alternatives.push(VoteChoice::Abstain);
    }
    let mut ballots =
        Voting::new(voters, alternatives).map_err(|_| EngineFault::InvalidInFlightChoices)?;
    for (voter, answer) in history {
        ballots
            .cast(voter, answer.clone())
            .map_err(|_| EngineFault::InvalidInFlightChoices)?;
    }
    Ok(Schedule {
        ballots,
        optional_ballots,
    })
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
    rebind_ballots(engine, request, &history)?.install(request);
    Ok(evaluation)
}
