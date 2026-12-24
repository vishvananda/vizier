//! A waiting recipient can retain a public battlefield-host selection.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::state::{RelationEndpoint, RelationKind};
use crate::{
    CardPack, PlayerViewError, SemanticObjectChoiceOrigin, SemanticObjectReference,
    SemanticPendingObjectChoice, SemanticPendingSubject, SemanticReferenceGraph,
    SemanticReferenceTarget, SemanticResolvingReference, SemanticStackReferences,
};

pub(super) fn permitted(graph: &SemanticReferenceGraph) -> bool {
    waiting(graph).is_some()
}

fn waiting(
    graph: &SemanticReferenceGraph,
) -> Option<(&SemanticPendingObjectChoice, &SemanticStackReferences)> {
    use SemanticPendingSubject::{ResolutionAbility, ResolutionSpell};
    let choice = graph.pending_object_choice.as_ref()?;
    let control = graph.decision_control?;
    let (handle, spell_resolution) = match choice.subject {
        ResolutionAbility(handle) => (handle, false),
        ResolutionSpell(handle) => (handle, true),
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::ActivatedAbility { .. }
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::TurnBoundary
        | SemanticPendingSubject::CombatDeclaration => return None,
    };
    let entry = graph.stack.last().filter(|entry| entry.object == handle)?;
    let controller = if spell_resolution && entry.references.activated.is_none() {
        entry.spell.as_ref()?.characteristics.controller?
    } else if !spell_resolution && entry.spell.is_none() {
        entry.references.activated.as_ref()?.controller
    } else {
        return None;
    };
    let [targets] = entry.references.target_groups.as_slice() else {
        return None;
    };
    let [SemanticReferenceTarget::Object(aura @ SemanticObjectReference::Present(_))] =
        targets.as_slice()
    else {
        return None;
    };
    let old = graph.relations.iter().find_map(|relation| {
        if relation.kind == RelationKind::Attachment
            && relation.from == RelationEndpoint::Object(*aura)
            && let RelationEndpoint::Object(SemanticObjectReference::Present(host)) = relation.to
        {
            Some(host)
        } else {
            None
        }
    })?;
    let resolving = Some(SemanticResolvingReference::Object(
        SemanticObjectReference::Present(handle),
    ));
    (control.subject == choice.decision_player
        && control.authority != graph.viewer
        && controller == choice.decision_player
        && (graph.resolving.is_none() || graph.resolving == resolving)
        && choice.origin == SemanticObjectChoiceOrigin::Direct
        && choice.chosen.is_empty()
        && choice.inspected.is_empty()
        && choice.ordered_inspection.is_empty()
        && choice.retained_candidates.is_empty()
        && !choice.candidates.is_empty()
        && choice.candidates.windows(2).all(|pair| pair[0] < pair[1])
        && choice.candidates.iter().all(|candidate| {
            *candidate != old && graph.battlefield.iter().any(|row| row.handle == *candidate)
        }))
    .then_some((choice, entry))
}

pub(super) fn validate_pinned(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
) -> Result<(), PlayerViewError> {
    let valid = waiting(graph).is_some_and(|(_, entry)| {
        let ability = if let Some(activation) = &entry.references.activated {
            if activation.cardpack_hash != pack.canonical_hash() {
                return false;
            }
            pack.catalog().ability(activation.definition)
        } else {
            entry
                .spell
                .as_ref()
                .and_then(|spell| spell.representation.known())
                .and_then(|card| pack.spell_ability_definition_for_face(card.face.face))
        };
        ability.is_some_and(|ability| {
            vizier_content_magic::aura_reattachment::host_policy(pack.catalog(), ability).is_some()
        })
    });
    valid.then_some(()).ok_or(PlayerViewError::InconsistentFact(
        "decision.object_choice.aura_host",
    ))
}
