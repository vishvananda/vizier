//! Public ballot prefix, bound to the resolving subject's pinned program.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    AnalysisHandle, Closure, Context, SemanticAbilityHandle, SemanticObjectReference,
    SemanticSnapshotHandle, SimulationError,
};
use crate::{
    MagicEngine,
    state::{EvaluationRequest, ObjectReference, ObjectRole},
};
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingVoting {
    pub subject: SemanticVotingSubject,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    /// Turn-ring order starting with the ability controller, including votes already cast.
    pub voters: Vec<PlayerId>,
    /// `None` is a ballot that is not cast yet.
    pub answers: Vec<Option<SemanticVoteAnswer>>,
    pub objects: Vec<super::AnalysisHandle>,
    pub historical_objects: Vec<SemanticObjectReference>,
    pub values: Vec<crate::state::DecisionValue>,
}

/// One cast ballot, as the player who is asked may know it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticVoteAnswer {
    /// Index into the alternatives independently derived from the pinned code.
    Alternative(u16),
    /// Another player's answer to a secret ballot.
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticVotingSubject {
    Spell(AnalysisHandle),
    Ability(AnalysisHandle),
    RetainedSpell(SemanticSnapshotHandle),
    RetainedAbility(SemanticAbilityHandle),
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
    closure: &mut Closure<'_>,
) -> Result<Option<SemanticPendingVoting>, SimulationError> {
    let Some(cursor) = &engine.in_flight else {
        return Ok(None);
    };
    let Some(evaluation) = &cursor.evaluation else {
        return Ok(None);
    };
    let Some(EvaluationRequest::Vote(request)) = evaluation.requests.front() else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer) {
        return Ok(None);
    }
    engine
        .validate_in_flight()
        .map_err(|_| SimulationError::InvalidObservation)?;
    let subject = subject(closure, cursor.subject.object())?;
    let ballots = request
        .ballots
        .as_ref()
        .ok_or(SimulationError::InvalidObservation)?;
    let mut voters = Vec::new();
    let mut answers = Vec::new();
    // Another player's secret answer goes out as cast and not shown.
    let secret = request.domain.is_secret();
    for (voter, answer) in ballots.ballots() {
        voters.push(*voter);
        answers.push(match answer {
            None => None,
            Some(_) if secret && *voter != cursor.decision_player => {
                Some(SemanticVoteAnswer::Hidden)
            }
            Some(answer) => Some(SemanticVoteAnswer::Alternative(
                ballots
                    .alternatives()
                    .iter()
                    .position(|candidate| candidate == answer)
                    .and_then(|index| u16::try_from(index).ok())
                    .ok_or(SimulationError::InvalidObservation)?,
            )),
        });
    }
    Ok(Some(SemanticPendingVoting {
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        voters,
        answers,
        objects: if request.domain.over_objects() {
            request
                .objects
                .iter()
                .map(|object| match object {
                    crate::state::ObjectReference::Live(object) => context.bound_object(*object),
                    crate::state::ObjectReference::LastKnown(_) => {
                        Err(SimulationError::InvalidObservation)
                    }
                })
                .collect::<Result<_, _>>()?
        } else {
            Vec::new()
        },
        historical_objects: request
            .historical_objects
            .iter()
            .filter(|reference| {
                !secret
                    || ballots.ballots().any(|(voter, answer)| {
                        *voter == cursor.decision_player
                            && matches!(answer, Some(crate::state::VoteChoice::Object(named)) if named == *reference)
                    })
            })
            .map(|reference| closure.reference(reference))
            .collect::<Result<_, _>>()?,
        values: if request.domain.over_objects() {
            Vec::new()
        } else {
            crate::game::resolution_evaluation::voting::values(engine, request)
                .map_err(|_| SimulationError::InvalidObservation)?
        },
    }))
}

fn subject(
    closure: &mut Closure<'_>,
    object: vizier_core::ObjectId,
) -> Result<SemanticVotingSubject, SimulationError> {
    use SimulationError::InvalidObservation as Error;
    let query = closure.engine.rules_query();
    let reference = query.resolution_reference(object).ok_or(Error)?;
    let row = query.reference_object(&reference).ok_or(Error)?;
    let spell = matches!(row.role, ObjectRole::Spell(_));
    if !spell && !matches!(row.role, ObjectRole::StackAbility(_)) {
        return Err(Error);
    }
    Ok(match reference {
        ObjectReference::Live(object) => {
            let handle = closure.context.bound_object(object)?;
            if spell {
                SemanticVotingSubject::Spell(handle)
            } else {
                SemanticVotingSubject::Ability(handle)
            }
        }
        ObjectReference::LastKnown(_) if spell => {
            let SemanticObjectReference::Snapshot(handle) = closure.reference(&reference)? else {
                return Err(Error);
            };
            SemanticVotingSubject::RetainedSpell(handle)
        }
        ObjectReference::LastKnown(_) => {
            SemanticVotingSubject::RetainedAbility(closure.ability(&reference)?.ok_or(Error)?)
        }
    })
}
