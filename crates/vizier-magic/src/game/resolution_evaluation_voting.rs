//! Public ballots suspend the shared instruction cursor until every voter acts.
use super::Step;
use crate::game::in_flight::{InFlightAction, InFlightStage, ObjectGroupChoiceSpec};
use crate::game::{EngineFault, MagicEngine, MagicOutcome, ObjectGroupChoiceKind};
use crate::state::{
    CauseRef, Color, DecisionValue, EvaluationRequest, EvaluationValue, ObjectReference,
    ProgramEvaluation, VoteChoice, VotingInstruction,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_engine::voting::Voting;
use vizier_rules::{VOTE_OBJECTS_CAPTURE, VOTE_OPTIONS_CAPTURE, VoteDomain};

#[path = "resolution_evaluation_voting_captures.rs"]
pub(super) mod captures;
#[path = "resolution_evaluation_voting_history.rs"]
mod history;
pub(in crate::game) use history::rebind_ballots;
pub(in crate::game) use history::refresh_after_departure;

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
        .filter(|object| {
            *domain == VoteDomain::Objects || !matches!(object, ObjectReference::LastKnown(_))
        })
        .cloned()
        .collect();
    Some(EvaluationRequest::Vote(Box::new(VotingInstruction {
        controller: *player,
        objects,
        historical_objects: Vec::new(),
        domain: domain.clone(),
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
) -> Result<Voting<PlayerId, VoteChoice>, EngineFault> {
    rebind_ballots(engine, request, &[])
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
    if request
        .ballots
        .as_ref()
        .is_some_and(|ballots| *ballots != expected)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}
pub(in crate::game) fn values(
    request: &VotingInstruction,
) -> Result<Vec<DecisionValue>, EngineFault> {
    alternatives(request)?
        .into_iter()
        .map(|choice| match choice {
            VoteChoice::Color(color) => Ok(DecisionValue::Color(color)),
            VoteChoice::Option(index) => Ok(DecisionValue::VoteOption(index)),
            VoteChoice::Object(_) => Err(EngineFault::InvalidInFlightChoices),
        })
        .collect()
}
pub(in crate::game) fn group(
    object: ObjectId,
    request: &VotingInstruction,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let voter = *request.ballots.as_ref()?.next_voter()?;
    if request.domain != VoteDomain::Objects {
        return None;
    }
    Some((
        voter,
        ObjectGroupChoiceSpec {
            source: Some(object),
            kind: ObjectGroupChoiceKind::LibrarySelection,
            minimum: 1,
            maximum: 1,
            ordered: false,
            candidates: request
                .objects
                .iter()
                .filter_map(|object| match object {
                    ObjectReference::Live(object) => Some(*object),
                    ObjectReference::LastKnown(_) => None,
                })
                .collect(),
        },
    ))
}
pub(in crate::game) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject.object() != object {
        return None;
    }
    group(object, request(cursor.evaluation.as_ref()?).ok()?)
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
        || evaluation.requests.len() != 1
        || evaluation.continuation != recovered.continuation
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
    if request.domain == VoteDomain::Objects {
        let (_, expected) =
            group(cursor.subject.object(), request).ok_or(EngineFault::InvalidInFlightChoices)?;
        if !super::object_group::matches_stage(&cursor.stage, &expected) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
    } else if !matches!(&cursor.stage, InFlightStage::ValueChoice { candidates } if *candidates == values(request)?)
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
    validate_instruction(view, &retained)?;
    if retained.ballots.is_none() {
        retained.ballots = Some(fresh(view, &retained)?);
    }
    let ballots = retained
        .ballots
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let decision = if let Some(voter) = ballots.next_voter() {
        Some((
            *voter,
            if retained.domain == VoteDomain::Objects {
                let (_, group) =
                    group(object, &retained).ok_or(EngineFault::InvalidInFlightChoices)?;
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
                    candidates: values(&retained)?,
                }
            },
        ))
    } else {
        let tally = ballots
            .tally()
            .map_err(|_| EngineFault::InvalidInFlightChoices)?;
        let mut objects = Vec::new();
        let mut mask = 0_i64;
        for choice in tally.leaders() {
            match choice {
                VoteChoice::Object(ObjectReference::Live(object)) => {
                    objects.push(ObjectReference::Live(*object));
                }
                VoteChoice::Object(ObjectReference::LastKnown(_)) => {}
                VoteChoice::Color(color) => {
                    mask |= 1
                        << Color::ALL
                            .iter()
                            .position(|c| c == color)
                            .ok_or(EngineFault::InvalidInFlightChoices)?;
                }
                VoteChoice::Option(index) => mask |= 1 << index,
            }
        }
        if retained.domain == VoteDomain::Objects {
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
        captures::per_option(view, ballots, evaluation)?;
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
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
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
fn cast(evaluation: &mut ProgramEvaluation, choice: VoteChoice) -> Result<(), EngineFault> {
    let Some(EvaluationRequest::Vote(request)) = evaluation.requests.front_mut() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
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
    let [object] = objects else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if request(evaluation)?.domain != VoteDomain::Objects {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    cast(
        evaluation,
        VoteChoice::Object(ObjectReference::Live(*object)),
    )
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
            DecisionValue::CardName(_)
            | DecisionValue::Bool(_)
            | DecisionValue::BasicLandType(_)
            | DecisionValue::CreatureType(_)
            | DecisionValue::CounterKind(_)
            | DecisionValue::LandType(_)
            | DecisionValue::Player(_) => return Err(EngineFault::InvalidInFlightChoices),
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
    let VoteDomain::Named(names) = &request.domain else {
        return None;
    };
    names.get(usize::from(index)).cloned()
}
