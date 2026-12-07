#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

use crate::game::in_flight::{InFlightAction, OptionalUntapProgress};
use crate::{
    AnalysisHandle, MagicEngine, MagicOutcome, SemanticPendingConstrainedUntap,
    SemanticPendingOptionalUntap, SemanticReferenceGraph, SimulationError,
};

use super::{
    bound_battlefield, cleanup_discard, pending_meta, record_pending, restore_turn_replacements,
};

pub(super) fn restore_optional_untap(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingOptionalUntap,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.turn_replacements.len() > 64
        || choice.prior_cleanup.len() > 64
        || choice.constrained_choices.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.remaining.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.kept_tapped.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(Error::InvalidObservation);
    }
    let bind = |handle| bound_battlefield(graph, bindings, handle);
    let target = bind(choice.target)?;
    let mut progress = OptionalUntapProgress {
        constrained_choices: choice
            .constrained_choices
            .iter()
            .copied()
            .map(bind)
            .collect::<Result<_, _>>()?,
        remaining: choice
            .remaining
            .iter()
            .copied()
            .map(bind)
            .collect::<Result<_, _>>()?,
        kept_tapped: choice
            .kept_tapped
            .iter()
            .copied()
            .map(bind)
            .collect::<Result<_, _>>()?,
    };
    progress.constrained_choices.sort_unstable();
    progress.kept_tapped.sort_unstable();
    let cleanup = cleanup_discard::restore_prior(
        engine,
        graph,
        bindings,
        &choice.prior_cleanup,
        choice.hidden_cleanup_discard_count,
    )?;
    let replacements =
        restore_turn_replacements(engine, &choice.turn_replacements, &cleanup, &bind)?;
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_optional_untap_choice(
        &engine.state,
        meta,
        choice.decision_player,
        target,
        progress,
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.rule_replacement_selections = replacements;
    cursor.object_group_selections = cleanup;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    record_pending(
        engine,
        meta,
        MagicOutcome::SuspendedTapState(crate::PendingTapStateDecision {
            id: engine
                .in_flight
                .as_ref()
                .expect("validated cursor")
                .decision,
            player: choice.decision_player,
            authority: graph.viewer,
            source: target,
            target,
            expected_revision: engine
                .in_flight
                .as_ref()
                .expect("validated cursor")
                .decision_revision,
        }),
    );
    Ok(())
}

pub(super) fn restore_constrained_untap(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingConstrainedUntap,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.turn_replacements.len() > 64
        || choice.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.chosen.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(Error::InvalidObservation);
    }
    let bind = |handle| bound_battlefield(graph, bindings, handle);
    let source = bind(choice.source)?;
    let candidates = choice
        .candidates
        .iter()
        .copied()
        .map(bind)
        .collect::<Result<Vec<_>, _>>()?;
    let chosen = choice
        .chosen
        .iter()
        .copied()
        .map(bind)
        .collect::<Result<Vec<_>, _>>()?;
    let cleanup = cleanup_discard::restore_prior(
        engine,
        graph,
        bindings,
        &choice.prior_cleanup,
        choice.hidden_cleanup_discard_count,
    )?;
    let replacements =
        restore_turn_replacements(engine, &choice.turn_replacements, &cleanup, &bind)?;
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_untap_object_choice(
        &engine.state,
        meta,
        source,
        choice.decision_player,
        candidates.clone(),
        chosen,
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.rule_replacement_selections = replacements;
    cursor.object_group_selections = cleanup;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let cursor = engine.in_flight.as_ref().expect("validated cursor");
    let pending = crate::PendingObjectChoiceDecision {
        id: cursor.decision,
        player: choice.decision_player,
        authority: graph.viewer,
        source,
        expected_revision: cursor.decision_revision,
        candidates,
    };
    record_pending(engine, meta, MagicOutcome::SuspendedObjectChoice(pending));
    Ok(())
}
