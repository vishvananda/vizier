//! Bind the cards that a resolution chose to put onto the battlefield while an
//! entry question waits. Only the decision authority receives them.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use super::simulation_actions::Context;
use crate::state::ProgramEvaluation;
use crate::{
    AnalysisHandle, MagicEngine, SemanticObjectChoiceOrigin, SemanticPendingSubject,
    SemanticReferenceGraph, SimulationError,
};
use vizier_core::ObjectId;

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
    graph: &SemanticReferenceGraph,
) -> Result<Option<Vec<AnalysisHandle>>, SimulationError> {
    if graph.entry_question_subject().is_none() {
        return Ok(None);
    }
    crate::game::resolution_evaluation::recorded_entry_cards(engine, context.view.viewer)
        .map(|cards| {
            cards
                .iter()
                .map(|card| context.bound_object(*card))
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()
}

impl SemanticReferenceGraph {
    /// The resolving object of a waiting entry question.
    fn entry_question_subject(&self) -> Option<AnalysisHandle> {
        if let Some(choice) = &self.pending_entry_values
            && choice.effect_entry
        {
            return Some(choice.spell);
        }
        let subject = if let Some(choice) = &self.pending_variables
            && choice.effect_entry
        {
            choice.subject
        } else if let Some(choice) = &self.pending_targets
            && choice.purpose.asks_entry_question()
        {
            choice.subject
        } else if let Some(choice) = &self.pending_object_choice
            && choice.origin == SemanticObjectChoiceOrigin::EvaluatedEntryCopy
        {
            choice.subject
        } else {
            return None;
        };
        match subject {
            SemanticPendingSubject::ResolutionSpell(handle)
            | SemanticPendingSubject::ResolutionAbility(handle) => Some(handle),
            SemanticPendingSubject::Cast(_)
            | SemanticPendingSubject::CastBack(_)
            | SemanticPendingSubject::CastFace { .. }
            | SemanticPendingSubject::RetainedResolutionAbility(_)
            | SemanticPendingSubject::SpecialAction(_)
            | SemanticPendingSubject::ActivatedAbility { .. }
            | SemanticPendingSubject::CombatDeclaration
            | SemanticPendingSubject::ReturnEntry(_)
            | SemanticPendingSubject::TurnBoundary => None,
        }
    }

    /// Check that recorded entrants belong to a waiting entry question.
    ///
    /// # Errors
    /// Returns an error for an orphaned, repeated or unbounded selection.
    pub fn validate_entry_selection(&self) -> Result<(), SimulationError> {
        let Some(cards) = &self.entry_selection else {
            return Ok(());
        };
        if self.entry_question_subject().is_none()
            || cards.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS
            || cards.iter().collect::<BTreeSet<_>>().len() != cards.len()
        {
            return Err(SimulationError::InvalidObservation);
        }
        Ok(())
    }

    /// Rebuild the evaluation of a question that the program replay does not
    /// reach.
    pub(super) fn recorded_entry_seed(
        &self,
        engine: &MagicEngine,
        bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    ) -> Result<Option<ProgramEvaluation>, SimulationError> {
        let Some(cards) = &self.entry_selection else {
            return Ok(None);
        };
        let bound = |handle: &AnalysisHandle| {
            bindings
                .get(handle)
                .copied()
                .ok_or(SimulationError::InvalidObservation)
        };
        let subject = self
            .entry_question_subject()
            .ok_or(SimulationError::InvalidObservation)?;
        let cards = cards.iter().map(bound).collect::<Result<Vec<_>, _>>()?;
        crate::game::resolution_evaluation::rebuild_recorded_entry(engine, bound(&subject)?, &cards)
            .map(Some)
            .map_err(|_| SimulationError::InvalidObservation)
    }
}
