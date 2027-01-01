//! Restore an initial selection with candidates rederived from permitted state.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{pending_meta, record_pending_command};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, SemanticPendingObjectGroup, SemanticReferenceGraph,
    SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectGroup,
    subject: InFlightSubject,
) -> Result<bool, SimulationError> {
    let Ok(evaluation) = crate::game::resolution_evaluation::selection_prefix::rebuild_in_mode(
        engine,
        subject.object(),
        choice.decision_player,
        choice.mode_position,
    ) else {
        return Ok(false);
    };
    let error = SimulationError::InvalidObservation;
    if !choice.prior.is_empty()
        || !choice.prior_placements.is_empty()
        || choice.mode_position != evaluation.mode_ordinal
        || choice.resource_payment.is_some()
        || choice.combat_declaration.is_some()
    {
        return Err(error);
    }
    let request =
        crate::game::resolution_evaluation::object_selection::current(evaluation.requests.front())
            .map_err(|_| error)?;
    let expected = crate::game::resolution_evaluation::object_selection::choice(
        engine,
        subject.object(),
        request,
    )
    .map_err(|_| error)?;
    if expected.kind == crate::ObjectGroupChoiceKind::PlayerOrPlaneswalker {
        use vizier_content_magic::public_object_selection::RECIPIENT_PLAYER;
        let player = graph.damage_recipient_player().ok_or(error)?;
        let program = engine
            .pack
            .catalog()
            .program(evaluation.program)
            .ok_or(error)?;
        let register = program
            .operations
            .iter()
            .find_map(|operation| {
                if let vizier_rules::Operation::Capture { capture_tag, value } = operation
                    && *capture_tag == RECIPIENT_PLAYER.tag
                {
                    return Some(value.index);
                }
                None
            })
            .ok_or(error)?;
        if evaluation
            .continuation
            .registers
            .values
            .get(usize::from(register))
            != Some(&Some(crate::state::EvaluationValue::Player(player)))
        {
            return Err(error);
        }
    }
    let mut candidates = choice
        .candidates
        .iter()
        .map(|handle| bindings.get(handle).copied().ok_or(error))
        .collect::<Result<Vec<_>, _>>()?;
    let mut expected_candidates = expected.candidates.clone();
    if request.library_owner.is_some() || !expected.ordered {
        candidates.sort_unstable();
        expected_candidates.sort_unstable();
    }
    if candidates != expected_candidates
        || choice.source.and_then(|h| bindings.get(&h)).copied() != expected.source
        || choice.kind != expected.kind
        || choice.minimum != expected.minimum
        || choice.maximum != expected.maximum
        || choice.ordered != expected.ordered
    {
        return Err(error);
    }
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        choice.decision_player,
        InFlightSubject::ResolutionAbility(subject.object()),
        expected,
    )
    .map_err(|_| error)?;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| error)?;
    // Only a choice in a library has inspected cards.
    if !choice.inspected.is_empty()
        && crate::game::resolution_evaluation::object_selection::current_library_choice(
            engine,
            subject.object(),
        )
        .is_none()
    {
        return Err(error);
    }
    let outcome = crate::game::resolution_evaluation::pending_outcome(
        engine,
        engine.in_flight.as_ref().ok_or(error)?,
    );
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(true)
}
