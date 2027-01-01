//! Public ballots suspend the shared instruction cursor until every voter acts.
use super::Step;
use crate::game::in_flight::{InFlightAction, InFlightStage, ObjectGroupChoiceSpec};
use crate::game::{EngineFault, MagicEngine, MagicOutcome, ObjectGroupChoiceKind};
use crate::state::{
    CauseRef, Color, DecisionValue, EvaluationRequest, EvaluationValue, ObjectReference,
    ProgramEvaluation, VoteChoice, VotingInstruction,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_engine::voting::{Voting, starting_with};
use vizier_rules::{VOTE_OBJECTS_CAPTURE, VOTE_OPTIONS_CAPTURE, VoteDomain};

#[path = "resolution_evaluation_voting_captures.rs"]
pub(super) mod captures;
#[path = "resolution_evaluation_voting_history.rs"]
mod history;
pub(in crate::game) use history::{Schedule, rebind_ballots};
pub(in crate::game) use history::{partner, refresh_after_departure};

pub(super) fn evaluated_request(
    effects: &[crate::game::evaluator::ProgramEffect],
) -> Option<EvaluationRequest> {
    use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
    let [
        ProgramEffect::CoreAction(CoreActionEffect::ConductVote {
            player,
            objects,
            domain,
        }),
    ] = effects
    else {
        return None;
    };
    // Only an object ballot reads these. A source that left the battlefield
    // before its vote is no candidate of another ballot (rule 113.7a).
    let objects = objects
        .iter()
        .filter(|object| domain.over_objects() || !matches!(object, ObjectReference::LastKnown(_)))
        .cloned()
        .collect();
    Some(EvaluationRequest::Vote(Box::new(VotingInstruction {
        controller: *player,
        objects,
        historical_objects: Vec::new(),
        domain: domain.clone(),
        optional_ballots: Vec::new(),
        partner: None,
        ballots: None,
    })))
}
fn request(evaluation: &ProgramEvaluation) -> Result<&VotingInstruction, EngineFault> {
    match evaluation.requests.front() {
        Some(EvaluationRequest::Vote(request)) => Ok(request),
        _ => Err(EngineFault::InvalidInFlightCursor),
    }
}
pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .is_some_and(|evaluation| request(evaluation).is_ok())
}
fn alternatives(request: &VotingInstruction) -> Result<Vec<VoteChoice>, EngineFault> {
    request
        .alternatives()
        .ok_or(EngineFault::InvalidInFlightChoices)
}
pub(in crate::game) fn fresh(
    engine: &MagicEngine,
    request: &VotingInstruction,
) -> Result<history::Schedule, EngineFault> {
    rebind_ballots(engine, request, &[])
}
/// Whether the next answer completes a vote that holds an answer which this
/// state does not know, so that its tally cannot be computed.
pub(in crate::game) fn hidden_tally_due(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .and_then(|evaluation| request(evaluation).ok())
        .and_then(|request| request.ballots.as_ref())
        .is_some_and(|ballots| {
            ballots
                .ballots()
                .filter(|(_, answer)| answer.is_none())
                .count()
                == 1
                && ballots
                    .ballots()
                    .any(|(_, answer)| answer == Some(&VoteChoice::Hidden))
        })
}
pub(super) fn validate_instruction(
    engine: &MagicEngine,
    request: &VotingInstruction,
) -> Result<(), EngineFault> {
    if !request.domain.is_valid() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let answered = request
        .ballots
        .as_ref()
        .map_or_else(Vec::new, history::answers);
    let expected = rebind_ballots(engine, request, &answered)?;
    if request.ballots.as_ref().is_some_and(|ballots| {
        *ballots != expected.ballots || request.optional_ballots != expected.optional_ballots
    }) || request.ballots.is_none() && !request.optional_ballots.is_empty()
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}
/// The players whom the next voter of a player vote can name (rule 701.38).
fn nameable(
    engine: &MagicEngine,
    request: &VotingInstruction,
    others_only: bool,
) -> Result<Vec<DecisionValue>, EngineFault> {
    let query = engine.rules_query();
    let voter = request
        .ballots
        .as_ref()
        .and_then(Voting::next_voter)
        .copied()
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    Ok(starting_with(&query.active_game().player_ring, &voter)
        .map_err(|_| EngineFault::InvalidInFlightChoices)?
        .into_iter()
        .filter(|player| query.player_is_playing(*player) && !(others_only && *player == voter))
        .map(DecisionValue::Player)
        .collect())
}

pub(in crate::game) fn values(
    engine: &MagicEngine,
    request: &VotingInstruction,
) -> Result<Vec<DecisionValue>, EngineFault> {
    if let VoteDomain::Players { others_only } = request.domain {
        return nameable(engine, request, others_only);
    }
    let optional = request.next_ballot_is_optional();
    alternatives(request)?
        .into_iter()
        .filter(|choice| *choice != VoteChoice::Hidden)
        .filter(|choice| optional || *choice != VoteChoice::Abstain)
        .map(|choice| match choice {
            VoteChoice::Color(color) => Ok(DecisionValue::Color(color)),
            VoteChoice::Option(index) => Ok(DecisionValue::VoteOption(index)),
            VoteChoice::Abstain => Ok(DecisionValue::Bool(false)),
            VoteChoice::Object(_) | VoteChoice::Hidden => Err(EngineFault::InvalidInFlightChoices),
        })
        .collect()
}
pub(in crate::game) fn group(
    engine: &MagicEngine,
    object: ObjectId,
    request: &VotingInstruction,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let voter = *request.ballots.as_ref()?.next_voter()?;
    if !request.domain.over_objects() {
        return None;
    }
    Some((
        voter,
        ObjectGroupChoiceSpec {
            source: Some(object),
            kind: ObjectGroupChoiceKind::LibrarySelection,
            minimum: u32::from(!request.next_ballot_is_optional()),
            maximum: 1,
            ordered: false,
            candidates: history::candidates(engine, request, voter),
        },
    ))
}
pub(in crate::game) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject.object_opt() != Some(object) {
        return None;
    }
    group(engine, object, request(cursor.evaluation.as_ref()?).ok()?)
}
pub(super) fn validate(engine: &MagicEngine, cursor: &InFlightAction) -> Result<(), EngineFault> {
    let evaluation = cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let request = request(evaluation)?;
    validate_instruction(engine, request)?;
    let recovered = super::rebuild_voting_prefix(engine, cursor.subject.object())?;
    let expected = self::request(&recovered)?;
    if request.controller != expected.controller
        || request.domain != expected.domain
        || request.objects != expected.objects
        || request.partner != history::partner(engine, cursor.subject.object(), &request.domain)?
        || evaluation.requests.len() != 1
        || !super::staged_prefix::agrees(
            engine
                .pack
                .verified_program(evaluation.program)
                .ok_or(EngineFault::AbilityProgram)?
                .0,
            &evaluation.continuation,
            &recovered.continuation,
        )
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let voter = request
        .ballots
        .as_ref()
        .and_then(Voting::next_voter)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    if cursor.decision_player != *voter {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if request.domain.over_objects() {
        let (_, expected) = group(engine, cursor.subject.object(), request)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        if !super::object_group::matches_stage(&cursor.stage, &expected) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
    } else if !matches!(&cursor.stage, InFlightStage::ValueChoice { candidates } if *candidates == values(engine, request)?)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}
pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
) -> Result<Step, EngineFault> {
    let mut retained = request(evaluation)?.clone();
    if retained.ballots.is_none() {
        retained.partner = history::partner(view, object, &retained.domain)?;
    }
    validate_instruction(view, &retained)?;
    if retained.ballots.is_none() {
        fresh(view, &retained)?.install(&mut retained);
    }
    let ballots = retained
        .ballots
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let mut plan = super::resolution_prefix(view, object);
    let decision = if let Some(voter) = ballots.next_voter() {
        Some((
            *voter,
            if retained.domain.over_objects() {
                let (_, group) =
                    group(view, object, &retained).ok_or(EngineFault::InvalidInFlightChoices)?;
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
                    candidates: values(view, &retained)?,
                }
            },
        ))
    } else {
        let present = &of_players(view, &retained, ballots)?;
        // The final answer precedes even a payoff that removes an observer.
        if view.pack.has_vote_observers() && history::is_vote(&retained.domain) {
            plan.before
                .extend(crate::game::finished_vote::collect(view, present)?);
        }
        // The highest and the lowest number are asked of players; a vote is an
        // action that is counted also when its voter has left (rule 800.4i).
        let ballots = if matches!(retained.domain, VoteDomain::Number { .. }) {
            present
        } else {
            ballots
        };
        let tally = ballots
            .tally()
            .map_err(|_| EngineFault::InvalidInFlightChoices)?;
        let mut objects = Vec::new();
        let mut mask = 0_i64;
        // An empty ballot is no vote (rule 701.38).
        let votes = tally
            .counts()
            .iter()
            .filter(|(choice, _)| **choice != VoteChoice::Abstain);
        // Each object that a secret choice names is chosen; of votes only
        // those of the most count.
        let most = if matches!(retained.domain, VoteDomain::Chosen { .. }) {
            None
        } else {
            votes.clone().map(|(_, count)| *count).max()
        };
        for (choice, _) in
            votes.filter(|(_, count)| *count > 0 && most.is_none_or(|most| *count == most))
        {
            match choice {
                VoteChoice::Object(ObjectReference::Live(object)) => {
                    objects.push(ObjectReference::Live(*object));
                }
                VoteChoice::Color(color) => {
                    mask |= 1
                        << Color::ALL
                            .iter()
                            .position(|c| c == color)
                            .ok_or(EngineFault::InvalidInFlightChoices)?;
                }
                VoteChoice::Option(index) => mask |= 1 << index,
                VoteChoice::Object(ObjectReference::LastKnown(_)) | VoteChoice::Abstain => {}
                // A state that does not know an answer has no tally.
                VoteChoice::Hidden => return Err(EngineFault::InvalidInFlightChoices),
            }
        }
        if retained.domain.over_objects() {
            evaluation
                .continuation
                .state
                .captures
                .insert(VOTE_OBJECTS_CAPTURE, EvaluationValue::ObjectSet(objects));
        }
        if view
            .pack
            .verified_program(evaluation.program)
            .is_some_and(|(program, _)| {
                program
                    .captures
                    .iter()
                    .any(|capture| capture.tag == VOTE_OPTIONS_CAPTURE)
            })
        {
            evaluation
                .continuation
                .state
                .captures
                .insert(VOTE_OPTIONS_CAPTURE, EvaluationValue::Int(mask));
        }
        if retained.domain.over_objects() {
            captures::cast_count(view, ballots, evaluation)?;
        } else if matches!(retained.domain, VoteDomain::Players { .. }) {
            captures::votes_received(view, ballots, evaluation)?;
        } else if matches!(retained.domain, VoteDomain::Number { .. }) {
            captures::extremes(view, ballots, evaluation)?;
        } else {
            captures::per_option(view, (ballots, present), evaluation)?;
        }
        if view
            .pack
            .verified_program(evaluation.program)
            .is_some_and(|(program, _)| {
                vizier_content_magic::voting_payoff_program::decode(program).is_some()
            })
        {
            evaluation.completed_vote = Some(Box::new(retained.clone()));
        }
        None
    };
    if decision.is_some() {
        evaluation.requests[0] = EvaluationRequest::Vote(Box::new(retained));
    } else {
        evaluation.requests.pop_front();
    }
    let (state, initial, events) = super::stage_prepared(view, object, cause, plan)?;
    Ok(Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

/// The ballots of the players who are asked what they chose. A secret choice
/// is made known when all of them are revealed, so a voter who left before
/// that reveals nothing and is no player of "each opponent" (rule 800.4a). A
/// public vote was made as it was cast and stays. Linear in the ballots.
fn of_players(
    engine: &MagicEngine,
    request: &VotingInstruction,
    ballots: &Voting<PlayerId, VoteChoice>,
) -> Result<Voting<PlayerId, VoteChoice>, EngineFault> {
    let query = engine.rules_query();
    if !request.domain.is_secret()
        || ballots
            .ballots()
            .all(|(voter, _)| query.player_is_playing(*voter))
    {
        return Ok(ballots.clone());
    }
    let cast = ballots
        .ballots()
        .filter(|(voter, _)| query.player_is_playing(**voter))
        .map(|(voter, answer)| answer.cloned().map(|answer| (*voter, answer)))
        .collect::<Option<Vec<_>>>()
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let mut alternatives = alternatives(request)?;
    if !request.optional_ballots.is_empty() {
        alternatives.push(VoteChoice::Abstain);
    }
    let voters = cast.iter().map(|(voter, _)| *voter).collect();
    let mut revealed =
        Voting::new(voters, alternatives).map_err(|_| EngineFault::InvalidInFlightChoices)?;
    for (voter, answer) in cast {
        revealed
            .cast(&voter, answer)
            .map_err(|_| EngineFault::InvalidInFlightChoices)?;
    }
    Ok(revealed)
}
fn cast(evaluation: &mut ProgramEvaluation, choice: VoteChoice) -> Result<(), EngineFault> {
    let Some(EvaluationRequest::Vote(request)) = evaluation.requests.front_mut() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if choice == VoteChoice::Abstain && !request.next_ballot_is_optional() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let ballots = request
        .ballots
        .as_mut()
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let voter = *ballots
        .next_voter()
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    ballots
        .cast(&voter, choice)
        .map_err(|_| EngineFault::InvalidInFlightChoices)
}
pub(super) fn apply_objects(
    evaluation: &mut ProgramEvaluation,
    objects: &[ObjectId],
) -> Result<(), EngineFault> {
    let choice = match objects {
        [] => VoteChoice::Abstain,
        [object] => VoteChoice::Object(ObjectReference::Live(*object)),
        [_, _, ..] => return Err(EngineFault::InvalidInFlightChoices),
    };
    if !request(evaluation)?.domain.over_objects() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    cast(evaluation, choice)
}
pub(super) fn resume_value(
    engine: &mut MagicEngine,
    cursor: &InFlightAction,
    selected: DecisionValue,
) -> MagicOutcome {
    let result = (|| {
        validate(engine, cursor)?;
        let mut evaluation = cursor
            .evaluation
            .clone()
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        let choice = match selected {
            DecisionValue::Color(color) => VoteChoice::Color(color),
            DecisionValue::VoteOption(index) => VoteChoice::Option(index),
            DecisionValue::Bool(false) => VoteChoice::Abstain,
            DecisionValue::CardName(_)
            | DecisionValue::Bool(true)
            | DecisionValue::BasicLandType(_)
            | DecisionValue::CreatureType(_)
            | DecisionValue::CounterKind(_)
            | DecisionValue::LandType(_)
            | DecisionValue::CardType(_) => return Err(EngineFault::InvalidInFlightChoices),
            DecisionValue::Player(player) => VoteChoice::Option(
                u16::try_from(player.0).map_err(|_| EngineFault::InvalidInFlightChoices)?,
            ),
        };
        cast(&mut evaluation, choice)?;
        Ok(evaluation)
    })();
    let evaluation = match result {
        Ok(value) => value,
        Err(error) => return crate::game::command::faulted(error),
    };
    let mut cursor = cursor.clone();
    cursor.evaluation = Some(evaluation.clone());
    cursor.refresh_hash();
    let subject = cursor.subject.object();
    let meta = cursor.meta;
    engine.in_flight = Some(cursor);
    let prefix = super::resolution_prefix(engine, subject);
    super::run(
        engine,
        meta,
        subject,
        evaluation,
        Some(super::Prefix::RefreshRequest(prefix)),
    )
}
pub(in crate::game) fn option_label(engine: &MagicEngine, index: u16) -> Option<String> {
    let cursor = engine.in_flight.as_ref()?;
    let request = request(cursor.evaluation.as_ref()?).ok()?;
    match &request.domain {
        VoteDomain::Named(names) | VoteDomain::Secret { names, .. } => {
            names.get(usize::from(index)).cloned()
        }
        VoteDomain::Number { .. } => Some(index.to_string()),
        VoteDomain::Objects
        | VoteDomain::SecretObjects { .. }
        | VoteDomain::Chosen { .. }
        | VoteDomain::Colors(_)
        | VoteDomain::Players { .. } => None,
    }
}
