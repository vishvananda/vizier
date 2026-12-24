//! Independently recover an as-copy offer from its resolving production effect
//! or from the recorded cards of its entry.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    AnalysisHandle, BTreeMap, InFlightAction, InFlightSubject, MagicEngine, MagicOutcome, ObjectId,
    PlayerId, SemanticPendingObjectChoice, SemanticReferenceGraph, SimulationError, pending_meta,
    record_pending, restore_subject,
};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingObjectChoice,
) -> Result<(), SimulationError> {
    use SimulationError::InvalidObservation as Invalid;
    if graph.effect_copy_entry.is_none()
        || !players.contains(&choice.command_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || !choice.chosen.is_empty()
        || !choice.retained_candidates.is_empty()
        || !choice.inspected.is_empty()
        || !choice.ordered_inspection.is_empty()
        || choice.explicit_look
    {
        return Err(Invalid);
    }
    let subject = restore_subject(engine, graph, bindings, choice.subject)?;
    let object = match subject {
        InFlightSubject::ResolutionAbility(object)
        | InFlightSubject::ResolutionSpell(object)
        | InFlightSubject::ReturnEntry(object) => object,
        InFlightSubject::Cast(_)
        | InFlightSubject::CastBack(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return Err(Invalid),
    };
    let returning = matches!(subject, InFlightSubject::ReturnEntry(_));
    if !returning && !engine.rules_query().is_resolving_object(object) {
        return Err(Invalid);
    }
    let seed = graph.recorded_entry_seed(engine, bindings)?;
    let (evaluation, player, candidates) = crate::game::resolution_evaluation::entry_copy::rebuild(
        engine,
        subject,
        &graph.entry_copy_answers(bindings)?,
        seed,
    )
    .map_err(|_| Invalid)?;
    let mut observed = choice
        .candidates
        .iter()
        .map(|handle| bindings.get(handle).copied().ok_or(Invalid))
        .collect::<Result<Vec<_>, _>>()?;
    observed.sort_unstable();
    if player != choice.decision_player || observed != candidates {
        return Err(Invalid);
    }
    let meta = pending_meta(engine, choice.command_player);
    // The public subject names the actual stack role. Both roles use the
    // evaluated resolution cursor, including a later entry choice.
    let mut cursor = InFlightAction::for_resolution_object_choice(
        &engine.state,
        meta,
        object,
        player,
        candidates,
    )
    .map_err(|_| Invalid)?;
    if returning {
        cursor.subject = subject;
    } else if crate::game::each_player_put_permanent::is_spell(engine, object) {
        cursor.subject = InFlightSubject::ResolutionSpell(object);
    }
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| Invalid)?;
    let pending = engine.pending_object_choice_decision().ok_or(Invalid)?;
    record_pending(engine, meta, MagicOutcome::SuspendedObjectChoice(pending));
    Ok(())
}
