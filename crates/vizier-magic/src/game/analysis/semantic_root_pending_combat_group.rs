//! Combat groups are reproduced by submitting their declaration and prior answers.
#![forbid(clippy::wildcard_enum_match_arm)]
#[path = "semantic_root_pending_enlist_group.rs"]
mod enlist;
use std::collections::BTreeMap;

use super::{bound_battlefield, payment, pending_meta};
use crate::{
    AnalysisHandle, MagicEngine, MagicOutcome, SemanticCombatDeclaration,
    SemanticPendingObjectGroup, SemanticReferenceGraph, SimulationError,
};
use vizier_core::ObjectId;

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectGroup,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let Some(declaration @ SemanticCombatDeclaration::Attack { .. }) =
        choice.combat_declaration.as_ref()
    else {
        return Err(Error::InvalidObservation);
    };
    if choice.command_player != choice.decision_player
        || !choice.inspected.is_empty()
        || engine.in_flight.is_some()
        || choice.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(Error::InvalidObservation);
    }
    let candidates = choice
        .candidates
        .iter()
        .map(|handle| bound_battlefield(graph, bindings, *handle))
        .collect::<Result<Vec<_>, _>>()?;
    let source = choice
        .source
        .map(|handle| bound_battlefield(graph, bindings, handle))
        .transpose()?;
    let command = payment::restore_declaration(graph, bindings, declaration)?;
    let meta = pending_meta(engine, choice.command_player);
    let MagicOutcome::SuspendedObjectGroup(mut pending) = engine.submit(meta, command) else {
        return Err(Error::InvalidObservation);
    };
    pending = enlist::replay(engine, graph, bindings, choice, meta, pending)?;
    if pending.player != choice.decision_player
        || pending.authority != graph.viewer
        || pending.source != source
        || pending.kind != choice.kind
        || pending.minimum != choice.minimum
        || pending.maximum != choice.maximum
        || pending.ordered != choice.ordered
        || pending.candidates != candidates
        || engine.validate_in_flight().is_err()
    {
        return Err(Error::InvalidObservation);
    }
    Ok(())
}
