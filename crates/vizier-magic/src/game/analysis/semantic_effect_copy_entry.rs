//! Bind the staged token's as-copy answers to public battlefield incarnations.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use super::simulation_actions::Context;
use crate::{
    AnalysisHandle, MagicEngine, SemanticObjectChoiceOrigin, SemanticReferenceGraph,
    SimulationError,
};
use vizier_core::ObjectId;

pub(super) fn complete_graph(
    engine: &MagicEngine,
    context: &Context,
    graph: &mut SemanticReferenceGraph,
) -> Result<(), SimulationError> {
    graph.named_conjured_cards = super::semantic_named_conjure::export(engine, context, graph)?;
    graph.effect_copy_entry = export(engine, context, graph)?;
    graph.entry_selection = super::semantic_entry_selection::export(engine, context, graph)?;
    graph.validate_topology()
}

fn export(
    engine: &MagicEngine,
    context: &Context,
    graph: &SemanticReferenceGraph,
) -> Result<Option<Vec<Option<AnalysisHandle>>>, SimulationError> {
    let Some(evaluation) = engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
    else {
        return Ok(None);
    };
    if !graph.choosing_effect_copy()
        && (evaluation.entry_copy_answers.is_empty() || !graph.later_copy_entry_stage())
    {
        return Ok(None);
    }
    evaluation
        .entry_copy_answers
        .iter()
        .map(|answer| {
            answer
                .map(|object| context.bound_object(object))
                .transpose()
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

impl SemanticReferenceGraph {
    fn choosing_effect_copy(&self) -> bool {
        self.pending_object_choice
            .as_ref()
            .is_some_and(|choice| choice.origin == SemanticObjectChoiceOrigin::EvaluatedEntryCopy)
    }

    fn later_copy_entry_stage(&self) -> bool {
        self.pending_entry_values
            .as_ref()
            .is_some_and(|choice| choice.effect_entry)
            || self
                .pending_variables
                .as_ref()
                .is_some_and(|choice| choice.effect_entry)
            || self
                .pending_targets
                .as_ref()
                .is_some_and(|choice| choice.purpose.asks_entry_question())
            || self.pending_object_group.as_ref().is_some_and(|choice| {
                matches!(
                    choice.kind,
                    crate::ObjectGroupChoiceKind::SacrificePermanents
                        | crate::ObjectGroupChoiceKind::RevealHandCards
                        | crate::ObjectGroupChoiceKind::CostPayment
                )
            })
    }

    /// Check that an as-copy prefix belongs to a retained entry decision.
    ///
    /// # Errors
    /// Returns an error for a missing, orphaned or unavailable prefix.
    pub fn validate_effect_copy_entry(&self) -> Result<(), SimulationError> {
        let choosing_copy = self.choosing_effect_copy();
        let Some(prefix) = &self.effect_copy_entry else {
            return if choosing_copy {
                Err(SimulationError::InvalidObservation)
            } else {
                Ok(())
            };
        };
        if (!choosing_copy && (!self.later_copy_entry_stage() || prefix.is_empty()))
            || prefix.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS
            || prefix.iter().flatten().any(|id| {
                // An entry copy reads the battlefield or a graveyard.
                !self.battlefield.iter().any(|row| row.handle == *id)
                    && !self
                        .zones
                        .iter()
                        .any(|zone| zone.cards.iter().any(|card| card.handle == *id))
            })
        {
            return Err(SimulationError::InvalidObservation);
        }
        Ok(())
    }

    pub(super) fn entry_copy_answers(
        &self,
        bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    ) -> Result<Vec<Option<ObjectId>>, SimulationError> {
        self.effect_copy_entry
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|answer| {
                answer
                    .map(|handle| {
                        bindings
                            .get(&handle)
                            .copied()
                            .ok_or(SimulationError::InvalidObservation)
                    })
                    .transpose()
            })
            .collect()
    }
}
