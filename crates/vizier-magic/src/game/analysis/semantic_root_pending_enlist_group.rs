//! Re-execute public enlist answers; never trust a transplanted native cursor.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    AnalysisHandle, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingObjectGroupDecision, SemanticPendingObjectGroup, SemanticReferenceGraph,
    SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

pub(super) fn replay(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectGroup,
    meta: MagicCommandMeta,
    mut pending: PendingObjectGroupDecision,
) -> Result<PendingObjectGroupDecision, SimulationError> {
    let invalid = SimulationError::InvalidObservation;
    let bind = |handle| super::super::bound_battlefield(graph, bindings, handle);
    if choice.prior.len() > 64 {
        return Err(invalid);
    }
    for prior in &choice.prior {
        let cursor = engine.in_flight.as_ref().ok_or(invalid)?;
        if !crate::game::enlist_attack::is_pending(engine, cursor)
            && !crate::game::exert_attack::is_pending(engine, cursor)
        {
            return Err(invalid);
        }
        let candidates = prior
            .candidates
            .iter()
            .copied()
            .map(bind)
            .collect::<Result<Vec<_>, _>>()?;
        let source = prior.source.map(bind).transpose()?;
        if prior.decision_player != pending.player
            || prior.source.is_some() != source.is_some()
            || pending.source != source
            || pending.kind != prior.kind
            || pending.minimum != prior.minimum
            || pending.maximum != prior.maximum
            || pending.ordered != prior.ordered
            || pending.candidates != candidates
        {
            return Err(invalid);
        }
        let objects = prior
            .selected
            .iter()
            .copied()
            .map(bind)
            .collect::<Result<Vec<_>, _>>()?;
        let command = MagicCommand::ChooseObjectGroup {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            objects,
        };
        pending = match engine.submit(meta, command) {
            MagicOutcome::SuspendedObjectGroup(value) => value,
            MagicOutcome::SuspendedValueChoice(_)
            | MagicOutcome::Rejected(_)
            | MagicOutcome::SuspendedVariables(_)
            | MagicOutcome::SuspendedModes(_)
            | MagicOutcome::Suspended(_)
            | MagicOutcome::SuspendedObjectChoice(_)
            | MagicOutcome::SuspendedTapState(_)
            | MagicOutcome::SuspendedBasicLandType(_)
            | MagicOutcome::SuspendedTextWord(_)
            | MagicOutcome::SuspendedManaAbility(_)
            | MagicOutcome::SuspendedDamageOrder(_)
            | MagicOutcome::SuspendedReplacement(_)
            | MagicOutcome::SuspendedProliferate(_)
            | MagicOutcome::SuspendedVenture(_)
            | MagicOutcome::SuspendedComponent(_)
            | MagicOutcome::SuspendedDiscardPlacement(_)
            | MagicOutcome::SuspendedPayment(_)
            | MagicOutcome::DecisionAborted
            | MagicOutcome::WorkYield(_)
            | MagicOutcome::Committed(_)
            | MagicOutcome::Faulted(_) => return Err(invalid),
        };
    }
    Ok(pending)
}
