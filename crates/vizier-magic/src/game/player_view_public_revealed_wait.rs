//! Publicly revealed library candidates remain available to waiting recipients.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    CardPack, ObjectGroupChoiceKind, PlayerViewError, SemanticObjectReference,
    SemanticPendingSubject, SemanticReferenceGraph, SemanticResolvingReference,
};

pub(super) fn permitted(graph: &SemanticReferenceGraph) -> bool {
    let Some(choice) = &graph.pending_object_group else {
        return false;
    };
    let SemanticPendingSubject::ResolutionAbility(source) = choice.subject else {
        return false;
    };
    graph.decision_control.is_some_and(|control| {
        control.authority != graph.viewer && control.subject == choice.decision_player
    }) && graph.resolving
        == Some(SemanticResolvingReference::Object(
            SemanticObjectReference::Present(source),
        ))
        && choice.source == Some(source)
        && choice.kind == ObjectGroupChoiceKind::LibrarySelection
        && choice.minimum == 1
        && choice.maximum == 1
        && !choice.ordered
        && choice.resource_payment.is_none()
        && choice.combat_declaration.is_none()
        && choice.prior.is_empty()
        && choice.prior_placements.is_empty()
        && choice.inspected.is_empty()
        && !choice.candidates.is_empty()
        && choice.candidates.iter().all(|handle| {
            graph
                .visible_library
                .iter()
                .any(|card| card.handle == *handle && card.owner == choice.decision_player)
        })
}

pub(super) fn validate_pinned(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
) -> Result<(), PlayerViewError> {
    if !permitted(graph) {
        return Ok(());
    }
    let choice = graph
        .pending_object_group
        .as_ref()
        .expect("permitted choice");
    let valid = graph
        .stack
        .iter()
        .find(|entry| choice.subject == SemanticPendingSubject::ResolutionAbility(entry.object))
        .and_then(|entry| entry.references.triggered.as_ref())
        .filter(|trigger| trigger.controller == choice.decision_player)
        .and_then(|trigger| pack.catalog().ability(trigger.definition))
        .and_then(|ability| ability.programs.resolution)
        .and_then(|id| pack.catalog().program(id))
        .is_some_and(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::RevealCreatureWithCountersAndHexproof,
                        ..
                    }
                )
            })
        });
    if valid {
        Ok(())
    } else {
        Err(PlayerViewError::InconsistentFact(
            "decision.revealed.program",
        ))
    }
}
