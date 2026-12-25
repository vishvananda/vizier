//! Recipient-local devour candidates recover the canonical public entry planner.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{pending_meta, record_pending_command, restore_prior_groups};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, ObjectGroupChoiceKind, ObjectGroupChoiceSpec,
    SemanticPendingObjectGroup, SemanticReferenceGraph, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectGroup,
    subject: InFlightSubject,
    mill_seed: Option<crate::state::ProgramEvaluation>,
) -> Result<bool, SimulationError> {
    use crate::game::resolution_evaluation::devour;
    use SimulationError as Error;
    if !matches!(
        choice.kind,
        ObjectGroupChoiceKind::SacrificePermanents
            | ObjectGroupChoiceKind::RevealHandCards
            | ObjectGroupChoiceKind::CostPayment
    ) {
        return Ok(false);
    }
    let entry_answers = graph.entry_copy_answers(bindings)?;
    let object = subject.object();
    let initial = if let Some(evaluation) = mill_seed {
        if evaluation.entry_copy_answers != entry_answers {
            return Err(Error::InvalidObservation);
        }
        evaluation
    } else if let Ok(evaluation) = devour::public::initial(engine, object, &entry_answers) {
        evaluation
    } else if graph.effect_copy_entry.is_some() {
        return Err(Error::InvalidObservation);
    } else {
        return Ok(false);
    };
    let concealed = choice.kind == ObjectGroupChoiceKind::RevealHandCards
        && engine.decision_authority(choice.decision_player) != Some(graph.viewer);
    let prior = if concealed {
        concealed_prior(engine, object, &initial, choice)?
    } else {
        restore_prior_groups(graph, bindings, &choice.prior)?
    };
    let Ok((evaluation, players)) =
        devour::public::rebuild_from(engine, object, initial, choice.decision_player, &prior)
    else {
        return Ok(false);
    };
    if !choice.inspected.is_empty()
        || !choice.prior_placements.is_empty()
        || choice.resource_payment.is_some()
    {
        return Err(Error::InvalidObservation);
    }
    if !players
        .into_iter()
        .eq(choice.prior.iter().map(|prior| prior.decision_player))
    {
        return Err(Error::InvalidObservation);
    }
    let bind = |handle: AnalysisHandle| {
        bindings
            .get(&handle)
            .copied()
            .ok_or(Error::InvalidObservation)
    };
    let candidates = choice
        .candidates
        .iter()
        .copied()
        .map(bind)
        .collect::<Result<Vec<_>, _>>()?;
    let offered = if concealed {
        if choice.minimum != 0 || choice.maximum != 0 || choice.ordered || !candidates.is_empty() {
            return Err(Error::InvalidObservation);
        }
        let Some(crate::state::EvaluationRequest::EntryDevour(request)) =
            evaluation.requests.front()
        else {
            return Err(Error::InvalidObservation);
        };
        let (_, expected) = devour::current(engine, subject.object(), request)
            .map_err(|_| Error::InvalidObservation)?
            .ok_or(Error::InvalidObservation)?;
        if choice.source.map(bind).transpose()? != expected.source {
            return Err(Error::InvalidObservation);
        }
        expected
    } else {
        ObjectGroupChoiceSpec {
            source: choice.source.map(bind).transpose()?,
            kind: choice.kind,
            minimum: choice.minimum,
            maximum: choice.maximum,
            ordered: choice.ordered,
            candidates,
        }
    };
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        choice.decision_player,
        subject,
        offered,
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.evaluation = Some(evaluation);
    cursor.object_group_selections = prior;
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
    Ok(true)
}

// The observer knows that earlier optional choices happened, but not the
// selected cards. Empty earlier reveals are a valid recipient-local hypothesis.
fn concealed_prior(
    engine: &MagicEngine,
    object: ObjectId,
    initial: &crate::state::ProgramEvaluation,
    choice: &SemanticPendingObjectGroup,
) -> Result<Vec<crate::game::in_flight::ObjectGroupSelection>, SimulationError> {
    use crate::game::resolution_evaluation::devour;
    let invalid = || SimulationError::InvalidObservation;
    let Some(crate::state::EvaluationRequest::EntryDevour(request)) = initial.requests.front()
    else {
        return Err(invalid());
    };
    let mut request = request.clone();
    let mut result = Vec::new();
    for prior in &choice.prior {
        let (player, expected) = devour::current(engine, object, &request)
            .map_err(|_| invalid())?
            .ok_or_else(invalid)?;
        if prior.decision_player != player
            || prior.kind != ObjectGroupChoiceKind::RevealHandCards
            || expected.kind != prior.kind
            || prior.source != choice.source
            || prior.minimum != 0
            || prior.maximum != 0
            || prior.ordered
            || !prior.candidates.is_empty()
            || !prior.selected.is_empty()
        {
            return Err(invalid());
        }
        result.push(crate::game::in_flight::ObjectGroupSelection {
            choice: expected,
            objects: Vec::new(),
        });
        request.answers.push(Vec::new());
    }
    Ok(result)
}
