//! Devour exposes only public incoming objects and controlled battlefield choices.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::each_player_put_permanent::STAGED_ENTRY;
use crate::{
    AnalysisHandle, CardPack, ObjectGroupChoiceKind, PlayerViewError, SemanticObjectReference,
    SemanticObjectState, SemanticPendingSubject, SemanticReferenceGraph, SemanticReferenceTarget,
};
use vizier_content_magic::{AbilityDefId, CardDefId};

fn entrant(graph: &SemanticReferenceGraph) -> Option<&SemanticObjectState<AnalysisHandle>> {
    let source = graph.pending_object_group.as_ref()?.source?;
    graph
        .stack
        .iter()
        .filter_map(|entry| entry.spell.as_ref())
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        .find(|row| row.handle == source)
}

fn hand_entrant(graph: &SemanticReferenceGraph) -> Option<CardDefId> {
    let choice = graph.pending_object_group.as_ref()?;
    let SemanticPendingSubject::ResolutionSpell(resolver) = choice.subject else {
        return None;
    };
    let source = choice.source?;
    let stack = graph.stack.iter().find(|row| row.object == resolver)?;
    let choices = stack.references.choices.as_ref()?;
    let receipt = (STAGED_ENTRY, 1.into());
    if !choices.variables.contains(&receipt)
        || stack.references.ordered.last()
            != Some(&SemanticReferenceTarget::Object(
                SemanticObjectReference::Present(source),
            ))
    {
        return None;
    }
    if choice.decision_player == graph.viewer {
        graph
            .recipient_hand
            .iter()
            .find(|row| row.handle == source)
            .map(|row| row.definition)
    } else {
        graph
            .visible_other_hands
            .iter()
            .find(|row| row.handle == source && row.owner == choice.decision_player)
            .map(|row| row.definition)
    }
}

pub(super) fn permitted(graph: &SemanticReferenceGraph) -> bool {
    let Some(choice) = &graph.pending_object_group else {
        return false;
    };
    let Some(control) = graph.decision_control else {
        return false;
    };
    let visible_entrant = || entrant(graph).is_some() || hand_entrant(graph).is_some();
    let resolving = match choice.subject {
        SemanticPendingSubject::ResolutionSpell(_)
        | SemanticPendingSubject::ResolutionAbility(_) => true,
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::ActivatedAbility { .. }
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::TurnBoundary
        | SemanticPendingSubject::CombatDeclaration => false,
    };
    if choice.kind == ObjectGroupChoiceKind::RevealHandCards {
        return resolving
            && control.authority != graph.viewer
            && control.subject == choice.decision_player
            && choice.minimum == 0
            && choice.maximum == 0
            && !choice.ordered
            && choice.candidates.is_empty()
            && choice.resource_payment.is_none()
            && choice.inspected.is_empty()
            && choice.prior_placements.is_empty()
            && choice.combat_declaration.is_none()
            && visible_entrant()
            && choice.prior.iter().all(|p| {
                p.kind == ObjectGroupChoiceKind::RevealHandCards
                    && p.decision_player == choice.decision_player
                    && p.source == choice.source
                    && p.minimum == 0
                    && p.maximum == 0
                    && !p.ordered
                    && p.candidates.is_empty()
                    && p.selected.is_empty()
            });
    }
    resolving
        && control.authority != graph.viewer
        && control.subject == choice.decision_player
        && choice.kind == ObjectGroupChoiceKind::SacrificePermanents
        && choice.minimum == 0
        && !choice.ordered
        && choice.resource_payment.is_none()
        && choice.inspected.is_empty()
        && choice.prior_placements.is_empty()
        && choice.combat_declaration.is_none()
        && visible_entrant()
        && choice.candidates.iter().all(|handle| {
            graph.battlefield.iter().any(|row| {
                row.handle == *handle
                    && row.characteristics.controller == Some(choice.decision_player)
            })
        })
}

pub(super) fn validate_pinned(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
) -> Result<(), PlayerViewError> {
    if !permitted(graph) {
        return Ok(());
    }
    let supports_entry = |abilities: &[AbilityDefId]| {
        if graph
            .pending_object_group
            .as_ref()
            .is_some_and(|p| p.kind == ObjectGroupChoiceKind::RevealHandCards)
        {
            !pack.amplify_multipliers(abilities).is_empty()
        } else {
            pack.entry_takes(abilities).iter().any(|take| {
                matches!(
                    take,
                    crate::cardpack::EntryTake::Devour { .. }
                        | crate::cardpack::EntryTake::Read {
                            producer: vizier_content_magic::EntryProducer::Sacrificed(_),
                            ..
                        }
                )
            })
        }
    };
    if entrant(graph).is_some_and(|row| supports_entry(&row.characteristics.abilities))
        || hand_entrant(graph).is_some_and(|definition| {
            let abilities = pack
                .abilities(definition)
                .into_iter()
                .map(|ability| ability.id)
                .collect::<Vec<_>>();
            supports_entry(&abilities)
        })
    {
        Ok(())
    } else {
        Err(PlayerViewError::InconsistentFact("decision.devour.program"))
    }
}
