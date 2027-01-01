//! Publicly revealed library candidates remain available to waiting recipients.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    CardPack, ObjectGroupChoiceKind, PlayerViewError, SemanticObjectReference,
    SemanticPendingSubject, SemanticReferenceGraph, SemanticResolvingReference,
};

/// The order in which an owner puts revealed cards into the graveyard is
/// public (rule 404.3), so another player waits on it. The order of cards in a
/// library is concealed, and that choice is not in the graph of another player.
pub(super) fn graveyard_order(graph: &SemanticReferenceGraph) -> bool {
    let Some(choice) = &graph.pending_object_group else {
        return false;
    };
    let source = match choice.subject {
        SemanticPendingSubject::ResolutionAbility(source)
        | SemanticPendingSubject::ResolutionSpell(source) => source,
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::ActivatedAbility { .. }
        | SemanticPendingSubject::CombatDeclaration
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::TurnBoundary => return false,
    };
    let count = u32::try_from(choice.candidates.len()).ok();
    graph.decision_control.is_some_and(|control| {
        control.authority != graph.viewer && control.subject == choice.decision_player
    }) && choice.kind == ObjectGroupChoiceKind::LibrarySelection
        && choice.ordered
        && choice.source == Some(source)
        && choice.candidates.len() >= 2
        && count == Some(choice.minimum)
        && count == Some(choice.maximum)
        && choice.resource_payment.is_none()
        && choice.combat_declaration.is_none()
        && choice.inspected.is_empty()
        && choice.candidates.iter().all(|handle| {
            graph
                .visible_library
                .iter()
                .any(|card| card.handle == *handle && card.owner == choice.decision_player)
        })
}

pub(super) fn permitted(graph: &SemanticReferenceGraph) -> bool {
    let Some(choice) = &graph.pending_object_group else {
        return false;
    };
    let source = match choice.subject {
        SemanticPendingSubject::ResolutionAbility(source) => source,
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::ResolutionSpell(_)
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::ActivatedAbility { .. }
        | SemanticPendingSubject::CombatDeclaration
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::TurnBoundary => return false,
    };
    let reveal = match choice.kind {
        ObjectGroupChoiceKind::LibrarySelection => choice.minimum == 1,
        ObjectGroupChoiceKind::CleanupDiscard => {
            choice.minimum == 0
                && choice.mode_position.is_none()
                && !choice.mandatory_payment
                && !choice.optional_sacrifice_or_damage
                && choice.completed_sacrifice_slots.is_empty()
                && graph.resolution_progress.is_some()
                && matches!(choice.candidates.as_slice(), [handle] if graph.visible_library.iter()
                    .any(|card| card.handle == *handle && card.depth == 0))
        }
        ObjectGroupChoiceKind::MiracleReveal
        | ObjectGroupChoiceKind::PlayerOrPlaneswalker
        | ObjectGroupChoiceKind::SacrificePermanents
        | ObjectGroupChoiceKind::CostPayment
        | ObjectGroupChoiceKind::OpeningHandBottom
        | ObjectGroupChoiceKind::CoordinatedLandSelection
        | ObjectGroupChoiceKind::PutPermanentFromHand
        | ObjectGroupChoiceKind::PhaseOutSubset
        | ObjectGroupChoiceKind::RevealHandCards
        | ObjectGroupChoiceKind::CommanderReturn
        | ObjectGroupChoiceKind::FaceUpHost => false,
    };
    graph.decision_control.is_some_and(|control| {
        control.authority != graph.viewer && control.subject == choice.decision_player
    }) && graph.resolving
        == Some(SemanticResolvingReference::Object(
            SemanticObjectReference::Present(source),
        ))
        && choice.source == Some(source)
        && reveal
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
        // The explorer's current or last controller makes the choice. The
        // root re-derives that player from the object, even after it left.
        .filter(|trigger| {
            choice.kind == ObjectGroupChoiceKind::CleanupDiscard
                || trigger.controller == choice.decision_player
        })
        .and_then(|trigger| pack.catalog().ability(trigger.definition))
        .and_then(|ability| ability.programs.resolution)
        .and_then(|id| pack.catalog().program(id))
        .is_some_and(|program| {
            if choice.kind == ObjectGroupChoiceKind::CleanupDiscard {
                return graph.visible_library.iter().any(|card| {
                    choice.candidates.as_slice() == [card.handle] && !pack.is_land(card.definition)
                }) && graph
                    .resolution_progress
                    .as_ref()
                    .is_some_and(|progress| counted_explore(program, progress.wait));
            }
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

/// Never infer a public reveal from the cleanup-discard carrier or from
/// another instruction in the same program. Pin the wait itself (701.44a).
fn counted_explore(program: &vizier_rules::Program, wait: u32) -> bool {
    use vizier_rules::{ActionKind, Operation, choice_prefix};

    let Some(positions) = choice_prefix::waiting_positions(program) else {
        return false;
    };
    let Some(position) = usize::try_from(wait)
        .ok()
        .and_then(|index| positions.get(index))
    else {
        return false;
    };
    let Some(blocks) = position.blocks(program) else {
        return false;
    };
    matches!(
        blocks.last().and_then(|block| block.get(position.at..)),
        Some([
            Operation::ApplyAction {
                kind: ActionKind::Explore,
                ..
            },
            Operation::ApplyAction {
                kind: ActionKind::RepeatProcessCapped,
                ..
            },
            ..
        ])
    )
}
