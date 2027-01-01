//! Preserve public ballots when a departure changes the electorate or candidates.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    EvaluationRequest, ObjectReference, ObjectRole, ProgramEvaluation, TargetRef, VoteChoice,
    VotingInstruction,
};
use std::collections::BTreeMap;
use vizier_content_magic::StaticRestriction;
use vizier_core::{ObjectId, PlayerId};
use vizier_engine::voting::{Voting, starting_with};
use vizier_rules::{SecretVoters, VoteDomain};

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

/// Choosing a number or an object through the same decision protocol is not voting.
pub(super) const fn is_vote(domain: &VoteDomain) -> bool {
    match domain {
        VoteDomain::Number { .. } | VoteDomain::Chosen { .. } => false,
        VoteDomain::Objects
        | VoteDomain::Colors(_)
        | VoteDomain::Named(_)
        | VoteDomain::Secret { .. }
        | VoteDomain::SecretObjects { .. }
        | VoteDomain::Players { .. } => true,
    }
}

/// The voters in turn order, one entry for each ballot. A player who casts
/// several votes casts them one after the other. A cast ballot stays when its
/// voter leaves or loses the rule that gave it, and no ballot appears before
/// one that is already cast. Linear in the seats and ballots.
fn schedule(
    engine: &MagicEngine,
    request: &VotingInstruction,
    seats: Vec<PlayerId>,
    history: &[(PlayerId, VoteChoice)],
    choices_remain: bool,
) -> Result<(Vec<PlayerId>, Vec<u32>), EngineFault> {
    let domain = &request.domain;
    let query = engine.rules_query();
    let extra = if is_vote(domain) {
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
            let own = own_ballots(engine, request, player);
            (own + must + may).max(answered.len())
        } else {
            answered.len()
        };
        for ballot in 0..ballots {
            if matches!(domain, VoteDomain::SecretObjects { up_to_one: true })
                || ballot > must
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
    let active = engine.active_player().unwrap_or(request.controller);
    let (first, voters) = match &request.domain {
        VoteDomain::Secret { opponents_only, .. } => (
            active,
            if *opponents_only {
                SecretVoters::Opponents
            } else {
                SecretVoters::Everyone
            },
        ),
        VoteDomain::Number { voters, .. } | VoteDomain::Chosen { voters, .. } => (active, *voters),
        VoteDomain::Players { .. } | VoteDomain::SecretObjects { .. } => {
            (active, SecretVoters::Everyone)
        }
        VoteDomain::Objects | VoteDomain::Colors(_) | VoteDomain::Named(_) => {
            (request.controller, SecretVoters::Everyone)
        }
    };
    let mut seats = starting_with(&query.active_game().player_ring, &first)
        .map_err(|_| EngineFault::InvalidInFlightChoices)?;
    match voters {
        SecretVoters::Everyone => {}
        SecretVoters::Opponents => seats.retain(|seat| *seat != request.controller),
        SecretVoters::ControllerAndTarget => {
            seats.retain(|seat| *seat == request.controller || Some(*seat) == request.partner);
        }
    }
    Ok(seats)
}

/// The targeted player who chooses beside the controller. The ability has one
/// target, and it is that player.
pub(in crate::game) fn partner(
    engine: &MagicEngine,
    object: ObjectId,
    domain: &VoteDomain,
) -> Result<Option<PlayerId>, EngineFault> {
    if !matches!(
        domain,
        VoteDomain::Number {
            voters: SecretVoters::ControllerAndTarget,
            ..
        } | VoteDomain::Chosen {
            voters: SecretVoters::ControllerAndTarget,
            ..
        }
    ) {
        return Ok(None);
    }
    let query = engine.rules_query();
    let role = &query
        .resolution_object(object)
        .ok_or(EngineFault::StackObject)?
        .role;
    let choices = if let ObjectRole::Spell(spell) = role {
        &spell.choices
    } else if let ObjectRole::StackAbility(_) = role {
        &query
            .resolution_ability(object)
            .ok_or(EngineFault::StackObject)?
            .into_owned()
            .choices
    } else {
        return Err(EngineFault::StackObject);
    };
    let target = choices.targets().find_map(|target| {
        if let TargetRef::Player(player) = target {
            Some(*player)
        } else {
            None
        }
    });
    target.map(Some).ok_or(EngineFault::StackObject)
}

/// The candidates of the next choice of `voter`. A player who chooses one
/// object of their own and one other object chooses their own first.
pub(super) fn candidates(
    engine: &MagicEngine,
    request: &VotingInstruction,
    voter: PlayerId,
) -> Vec<ObjectId> {
    let query = engine.rules_query();
    let live = request.objects.iter().filter_map(|object| match object {
        ObjectReference::Live(object) => Some(*object),
        ObjectReference::LastKnown(_) => None,
    });
    if !matches!(
        request.domain,
        VoteDomain::Chosen {
            own_and_other: true,
            ..
        }
    ) {
        return live.collect();
    }
    let answered = request.ballots.as_ref().is_some_and(|ballots| {
        ballots
            .ballots()
            .any(|(player, answer)| *player == voter && answer.is_some())
    });
    let (own, other): (Vec<_>, Vec<_>) =
        live.partition(|object| query.controller(*object) == Some(voter));
    if answered || own.is_empty() {
        other
    } else {
        own
    }
}

/// The ballots that a voter has by their own right: one, or one for each set
/// of candidates from which they choose.
fn own_ballots(engine: &MagicEngine, request: &VotingInstruction, voter: PlayerId) -> usize {
    if !matches!(
        request.domain,
        VoteDomain::Chosen {
            own_and_other: true,
            ..
        }
    ) {
        return 1;
    }
    let query = engine.rules_query();
    let (mut own, mut other) = (false, false);
    for object in &request.objects {
        if let ObjectReference::Live(object) = object {
            if query.controller(*object) == Some(voter) {
                own = true;
            } else {
                other = true;
            }
        }
    }
    usize::from(own) + usize::from(other)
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
    let (voters, optional_ballots) = schedule(engine, request, seats, history, choices_remain)?;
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
    for (index, (voter, answer)) in history.iter().enumerate() {
        if *answer == VoteChoice::Abstain
            && !u32::try_from(index).is_ok_and(|slot| optional_ballots.binary_search(&slot).is_ok())
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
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
    // A choice that was not revealed is not made when its player leaves (rule
    // 800.4a). A vote stays (rule 800.4i).
    if matches!(request.domain, VoteDomain::Chosen { .. }) {
        history.retain(|(voter, _)| query.player_is_playing(*voter));
    }
    for (_, answer) in &mut history {
        if let VoteChoice::Object(reference) = answer {
            query
                .resume_information_reference(reference)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
        }
    }
    request.historical_objects = historical_objects(request, &history);
    request.partner = retained.partner;
    rebind_ballots(engine, request, &history)?.install(request);
    Ok(evaluation)
}
