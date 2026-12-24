//! Restore chooser-bound hand selections with the production discard evaluator.

#![forbid(clippy::wildcard_enum_match_arm)]

use super::{pending_meta, record_pending_command, restore_subject};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, SemanticPendingObjectChoice, SemanticReferenceGraph,
    SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingObjectChoice,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.candidates.is_empty()
        || choice.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.chosen.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.candidates.windows(2).any(|pair| pair[0] >= pair[1])
        || !choice.inspected.is_empty()
        || !choice.ordered_inspection.is_empty()
    {
        return Err(Error::InvalidObservation);
    }
    let subject = restore_subject(engine, graph, bindings, choice.subject)?;
    let bind = |handle| {
        if !graph.recipient_hand.iter().any(|row| row.handle == handle)
            && !graph
                .visible_other_hands
                .iter()
                .any(|row| row.handle == handle)
        {
            return Err(Error::InvalidObservation);
        }
        bindings
            .get(&handle)
            .copied()
            .ok_or(Error::InvalidObservation)
    };
    let mut candidates = choice
        .candidates
        .iter()
        .copied()
        .map(bind)
        .collect::<Result<Vec<_>, _>>()?;
    candidates.sort_unstable();
    let chosen = choice
        .chosen
        .iter()
        .copied()
        .map(bind)
        .collect::<Result<Vec<_>, _>>()?;
    let evaluation = if let Some(progress) = &graph.voting_payoff {
        if progress.stage != crate::VotingPayoffStage::Discard
            || choice.origin != crate::SemanticObjectChoiceOrigin::EvaluatedDiscard
        {
            return Err(Error::InvalidObservation);
        }
        crate::game::resolution_evaluation::voting_payoff::rebuild(
            engine,
            subject.object(),
            progress,
        )
    } else {
        match choice.origin {
            crate::SemanticObjectChoiceOrigin::EvaluatedDiscard => {
                crate::game::resolution_evaluation::rebuild_discard_prefix(
                    engine,
                    subject.object(),
                    choice.decision_player,
                )
            }
            crate::SemanticObjectChoiceOrigin::EvaluatedConnive { occurrence } => {
                crate::game::resolution_evaluation::rebuild_connive_prefix(
                    engine,
                    subject.object(),
                    occurrence,
                    choice.decision_player,
                )
            }
            crate::SemanticObjectChoiceOrigin::Direct
            | crate::SemanticObjectChoiceOrigin::EvaluatedEntryCopy
            | crate::SemanticObjectChoiceOrigin::EvaluatedDrawCast
            | crate::SemanticObjectChoiceOrigin::EvaluatedCloakSubset { .. }
            | crate::SemanticObjectChoiceOrigin::EvaluatedPopulate { .. }
            | crate::SemanticObjectChoiceOrigin::EvaluatedBlight
            | crate::SemanticObjectChoiceOrigin::EvaluatedSource
            | crate::SemanticObjectChoiceOrigin::EvaluatedRandomHandLife => {
                return Err(Error::InvalidObservation);
            }
        }
    }
    .map_err(|_| Error::InvalidObservation)?;
    let revealed_hand = matches!(
        evaluation.requests.front(),
        Some(crate::state::EvaluationRequest::Discard(request))
            if request.revealed_spell_types.is_some()
    );
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = match subject {
        InFlightSubject::ResolutionSpell(object) if revealed_hand => {
            InFlightAction::for_spell_resolution_object_choice(
                &engine.state,
                meta,
                object,
                choice.decision_player,
                candidates.clone(),
            )
        }
        InFlightSubject::ResolutionSpell(object) | InFlightSubject::ResolutionAbility(object) => {
            InFlightAction::for_resolution_object_choice(
                &engine.state,
                meta,
                object,
                choice.decision_player,
                candidates.clone(),
            )
        }
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return Err(Error::InvalidObservation),
    }
    .map_err(|_| Error::InvalidObservation)?;
    cursor.stage = InFlightStage::ObjectChoice { candidates, chosen };
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let outcome = crate::game::resolution_evaluation::pending_outcome(
        engine,
        engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?,
    );
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(())
}
