//! Public Cipher choices remain visible facts for a recipient who cannot answer.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::{CardSubstrate, VirtualObjectKind, ZoneKind};
use crate::{
    CardPack, PlayerViewError, SemanticObjectChoiceOrigin, SemanticObjectReference,
    SemanticPendingSubject, SemanticReferenceGraph, SemanticReferenceTarget,
    SemanticResolvingReference, SemanticTriggerCapture,
};

pub(super) fn permitted(graph: &SemanticReferenceGraph) -> bool {
    let Some(choice) = &graph.pending_object_choice else {
        return false;
    };
    let Some(control) = graph.decision_control else {
        return false;
    };
    let SemanticPendingSubject::ResolutionAbility(handle) = choice.subject else {
        return false;
    };
    if control.subject != choice.decision_player
        || control.authority == graph.viewer
        || graph.resolving
            != Some(SemanticResolvingReference::Object(
                SemanticObjectReference::Present(handle),
            ))
        || choice.origin != SemanticObjectChoiceOrigin::Direct
        || !choice.chosen.is_empty()
        || !choice.inspected.is_empty()
        || !choice.ordered_inspection.is_empty()
        || choice.candidates.is_empty()
    {
        return false;
    }
    let Some(entry) = graph.stack.iter().find(|entry| entry.object == handle) else {
        return false;
    };
    if let Some(spell) = &entry.spell {
        return spell.characteristics.controller == Some(choice.decision_player)
            && entry.references.ordered.is_empty()
            && choice.candidates.iter().all(|handle| {
                graph.battlefield.iter().any(|row| {
                    row.handle == *handle
                        && row.characteristics.controller == Some(choice.decision_player)
                })
            });
    }
    let Some(trigger) = &entry.references.triggered else {
        return false;
    };
    let [SemanticTriggerCapture::Object(encoded)] = trigger.captures.as_slice() else {
        return false;
    };
    let [SemanticReferenceTarget::Object(SemanticObjectReference::Present(copy))] =
        entry.references.ordered.as_slice()
    else {
        return false;
    };
    trigger.controller == choice.decision_player && choice.candidates == [*copy]
        && graph.zones.iter().any(|zone| graph.locations.regions.iter().any(|region|
            region.handle == zone.location.region && region.configuration.kind == ZoneKind::Exile)
            && zone.cards.iter().any(|row| row.handle == *copy && row.representation.known().is_some_and(|card|
                matches!(card.substrate, CardSubstrate::Virtual { kind: VirtualObjectKind::SpellCopy, owner, .. } if owner == trigger.controller)
                    && card.copy.as_ref().is_some_and(|copy| &copy.copied_from == encoded))))
}

pub(super) fn validate_pinned(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
) -> Result<(), PlayerViewError> {
    let choice = graph
        .pending_object_choice
        .as_ref()
        .expect("permitted cipher choice");
    let entry = graph
        .stack
        .iter()
        .find(|entry| choice.subject == SemanticPendingSubject::ResolutionAbility(entry.object))
        .expect("permitted cipher subject");
    let catalog = pack.catalog();
    let valid = if let Some(trigger) = &entry.references.triggered {
        trigger.cardpack_hash == pack.canonical_hash()
            && catalog
                .ability(trigger.definition)
                .is_some_and(|ability| crate::game::cipher::is_trigger(catalog, ability))
    } else {
        entry
            .spell
            .as_ref()
            .and_then(|row| row.representation.card_definition())
            .and_then(|card| pack.spell_ability_definition(card))
            .and_then(|ability| ability.programs.resolution)
            .and_then(|program| catalog.program(program))
            .is_some_and(|program| {
                vizier_content_magic::cipher_program::decode_encoding_prefix(program).is_some()
            })
    };
    if valid {
        Ok(())
    } else {
        Err(PlayerViewError::InconsistentFact("decision.cipher.program"))
    }
}
