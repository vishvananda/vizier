//! Waiting recipients retain a public cloak subset but cannot answer it.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{SemanticObjectChoiceOrigin, SemanticPendingSubject, SemanticReferenceGraph};
pub(super) fn permitted(graph: &SemanticReferenceGraph) -> bool {
    let Some(choice) = &graph.pending_object_choice else {
        return false;
    };
    let Some(control) = graph.decision_control else {
        return false;
    };
    let is_cloak = match choice.origin {
        SemanticObjectChoiceOrigin::EvaluatedCloakSubset { .. } => true,
        SemanticObjectChoiceOrigin::Direct
        | SemanticObjectChoiceOrigin::EvaluatedEntryCopy
        | SemanticObjectChoiceOrigin::EvaluatedSource
        | SemanticObjectChoiceOrigin::EvaluatedDiscard
        | SemanticObjectChoiceOrigin::EvaluatedRandomHandLife
        | SemanticObjectChoiceOrigin::EvaluatedConnive { .. }
        | SemanticObjectChoiceOrigin::EvaluatedPopulate { .. }
        | SemanticObjectChoiceOrigin::EvaluatedBlight
        | SemanticObjectChoiceOrigin::EvaluatedDrawCast => false,
    };
    is_cloak
        && control.subject == choice.decision_player
        && control.authority != graph.viewer
        && choice.inspected.is_empty()
        && choice.ordered_inspection.is_empty()
        && choice.retained_candidates.is_empty()
        && match choice.subject {
            SemanticPendingSubject::ResolutionSpell(handle)
            | SemanticPendingSubject::ResolutionAbility(handle) => {
                graph.stack.iter().any(|entry| entry.object == handle)
            }
            SemanticPendingSubject::Cast(_)
            | SemanticPendingSubject::CastBack(_)
            | SemanticPendingSubject::CastFace { .. }
            | SemanticPendingSubject::RetainedResolutionAbility(_)
            | SemanticPendingSubject::SpecialAction(_)
            | SemanticPendingSubject::ActivatedAbility { .. }
            | SemanticPendingSubject::ReturnEntry(_)
            | SemanticPendingSubject::TurnBoundary
            | SemanticPendingSubject::CombatDeclaration => false,
        }
}

pub(super) fn validate_pinned(
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
) -> Result<(), crate::PlayerViewError> {
    let choice = graph
        .pending_object_choice
        .as_ref()
        .expect("permitted cloak choice");
    let entry = graph.stack.iter().find(|entry| matches!(choice.subject,
        SemanticPendingSubject::ResolutionSpell(handle) | SemanticPendingSubject::ResolutionAbility(handle) if handle == entry.object));
    let ability = entry.and_then(|entry| {
        entry
            .spell
            .as_ref()
            .and_then(|row| row.representation.card_definition())
            .and_then(|card| pack.spell_ability_definition(card))
            .or_else(|| {
                entry
                    .references
                    .triggered
                    .as_ref()
                    .and_then(|trigger| pack.catalog().ability(trigger.definition))
            })
    });
    let valid = ability.is_some_and(|ability| {
        ability
            .programs
            .resolution
            .into_iter()
            .chain(
                ability
                    .mode_choice
                    .iter()
                    .flat_map(|choice| choice.modes.iter().map(|mode| mode.program)),
            )
            .filter_map(|program| pack.catalog().program(program))
            .filter_map(vizier_content_magic::cloak_program::decode)
            .any(|instruction| match instruction.procedure {
                vizier_rules::CloakProcedure::DisguiseSubset => true,
                vizier_rules::CloakProcedure::Cards
                | vizier_rules::CloakProcedure::Hand
                | vizier_rules::CloakProcedure::InspectedLibraryTop
                | vizier_rules::CloakProcedure::TargetAndLibrary
                | vizier_rules::CloakProcedure::ManifestPile => false,
            })
    });
    if valid {
        Ok(())
    } else {
        Err(crate::PlayerViewError::InconsistentFact(
            "decision.cloak.program",
        ))
    }
}
