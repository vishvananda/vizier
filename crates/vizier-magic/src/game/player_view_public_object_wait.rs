//! A waiting recipient retains Cascade's public exile prefix, without an answer.
#![forbid(clippy::wildcard_enum_match_arm)]

#[path = "player_view_cloak_wait.rs"]
mod cloak;

#[path = "player_view_cipher_wait.rs"]
mod cipher;

#[path = "player_view_optional_resolution_wait.rs"]
mod optional_resolution;

#[path = "player_view_aura_reattachment_wait.rs"]
mod aura_reattachment;

use crate::state::ZoneKind;
use crate::{
    CardPack, PlayerViewError, SemanticObjectChoiceOrigin, SemanticObjectReference,
    SemanticPendingSubject, SemanticReferenceGraph, SemanticReferenceTarget,
    SemanticResolvingReference, SemanticTriggerCapture,
};
use vizier_content_magic::{AbilityZone, TriggerEventKind, TriggerSubject};
use vizier_rules::{ActionKind, Operation};

#[path = "player_view_soulbond_wait.rs"]
mod soulbond;

#[path = "player_view_miracle_wait.rs"]
mod miracle;

pub(super) fn permitted(graph: &SemanticReferenceGraph) -> bool {
    if optional_resolution::permitted(graph)
        || cloak::permitted(graph)
        || miracle::permitted(graph)
        || cipher::permitted(graph)
        || aura_reattachment::permitted(graph)
        || soulbond::permitted(graph)
    {
        return true;
    }
    let Some(choice) = &graph.pending_object_choice else {
        return false;
    };
    let Some(control) = graph.decision_control else {
        return false;
    };
    let handle = match choice.subject {
        SemanticPendingSubject::ResolutionAbility(handle) => handle,
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::ResolutionSpell(_)
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::ActivatedAbility { .. }
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::TurnBoundary
        | SemanticPendingSubject::CombatDeclaration => return false,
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
    let references = &entry.references;
    if references.ordered.is_empty() {
        return false;
    }
    if let Some(trigger) = &references.triggered {
        if trigger.controller != choice.decision_player {
            return false;
        }
        match trigger.captures.as_slice() {
            [SemanticTriggerCapture::Object(_), extra @ ..]
                // A group of observed objects, such as the attackers of a
                // discover that reads the greatest power among them.
                if extra
                    .iter()
                    .all(|capture| matches!(capture, SemanticTriggerCapture::Object(_)))
                    || matches!(extra, [SemanticTriggerCapture::Player(caster), SemanticTriggerCapture::Integer(value)] if value.get() == 1 && *caster == trigger.controller) =>
                {}
            // The number of a player's act, which a computed discover reads, or
            // the player of the step or attack that a discover follows.
            [
                SemanticTriggerCapture::UnusedObject
                | SemanticTriggerCapture::Integer(_)
                | SemanticTriggerCapture::Player(_),
            ]
            | [] => {}
            _ => return false,
        }
    } else if let Some(activation) = &references.activated {
        if activation.controller != choice.decision_player || references.source.is_none() {
            return false;
        }
    } else if references.source.is_some() {
        return false;
    }
    let mut selected = std::collections::BTreeSet::new();
    let mut last = None;
    for target in &references.ordered {
        let handle = match target {
            SemanticReferenceTarget::Object(SemanticObjectReference::Present(handle)) => *handle,
            SemanticReferenceTarget::Object(SemanticObjectReference::Snapshot(_))
            | SemanticReferenceTarget::Player(_)
            | SemanticReferenceTarget::Team(_)
            | SemanticReferenceTarget::DepartedAbility => return false,
        };
        last = Some(handle);
        if !selected.insert(handle)
            || !graph.zones.iter().any(|zone| {
                zone.location.container.is_none()
                    && graph.locations.regions.iter().any(|region| {
                        region.handle == zone.location.region
                            && region.configuration.kind == ZoneKind::Exile
                    })
                    && zone.cards.iter().any(|row| {
                        row.handle == handle
                            && !row.representation.is_face_down()
                            && row.representation.card_definition().is_some()
                    })
            })
        {
            return false;
        }
    }
    choice.candidates.len() == 1 && choice.candidates.first().copied() == last
}

pub(in crate::game) fn validate_pinned(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
) -> Result<(), PlayerViewError> {
    if optional_resolution::permitted(graph) {
        return optional_resolution::validate_pinned(graph, pack);
    }
    if cloak::permitted(graph) {
        return cloak::validate_pinned(graph, pack);
    }
    if miracle::permitted(graph) {
        return miracle::validate_pinned(graph, pack);
    }
    if cipher::permitted(graph) {
        return cipher::validate_pinned(graph, pack);
    }
    if aura_reattachment::permitted(graph) {
        return aura_reattachment::validate_pinned(graph, pack);
    }
    soulbond::validate_pinned(graph, pack)?;
    if soulbond::permitted(graph) {
        return Ok(());
    }
    if !permitted(graph) {
        return Ok(());
    }
    let choice = graph
        .pending_object_choice
        .as_ref()
        .expect("permitted choice");
    let entry = graph
        .stack
        .iter()
        .find(|entry| choice.subject == SemanticPendingSubject::ResolutionAbility(entry.object))
        .expect("permitted subject");
    let catalog = pack.catalog();
    let valid = if let Some(trigger) = &entry.references.triggered {
        catalog.ability(trigger.definition).is_some_and(|definition| {
            definition.programs.resolution.and_then(|program| catalog.program(program))
                .is_some_and(|program| {
                    let source_matches = match trigger.captures.as_slice() {
                        [SemanticTriggerCapture::Object(source), ..] => {
                            entry.references.source.as_ref() == Some(source)
                        }
                        [SemanticTriggerCapture::UnusedObject] | [] => true,
                        _ => false,
                    };
                    // A discover shows its exiled cards whatever made the
                    // ability trigger (rule 701.57a).
                    vizier_content_magic::discover_limit(program).is_some()
                        || vizier_content_magic::is_computed_discover_program(program)
                        || vizier_content_magic::is_staged_discover_program(program)
                        || (source_matches
                            && definition.trigger.as_ref().is_some_and(|trigger| trigger.subject == TriggerSubject::Source)
                            && ((definition.active_zones.zones == [AbilityZone::Stack]
                                && definition.trigger.as_ref().is_some_and(|trigger| trigger.event == TriggerEventKind::SpellCast)
                                && matches!(trigger.captures.as_slice(), [SemanticTriggerCapture::Object(_)])
                                && matches!(program.operations.as_slice(), [
                                    Operation::ApplyAction { kind: ActionKind::Cascade, inputs,
                                        continuation_slot: Some(0), item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS },
                                    Operation::Return,
                                ] if inputs.is_empty()))
                            || (definition.trigger.as_ref().is_some_and(|trigger| trigger.event == TriggerEventKind::ZoneChange)
                                && vizier_content_magic::energy_cast::is_procedure(program)
                                && matches!(trigger.captures.as_slice(), [SemanticTriggerCapture::Object(_), SemanticTriggerCapture::Player(caster), SemanticTriggerCapture::Integer(value)] if value.get() == 1 && *caster == trigger.controller))))
                })
        })
    } else if let Some(activation) = &entry.references.activated {
        activation.cardpack_hash == pack.canonical_hash()
            && catalog
                .ability(activation.definition)
                .is_some_and(|definition| {
                    definition.kind == vizier_content_magic::AbilityKind::Activated
                        && vizier_content_magic::is_discover_procedure(catalog, definition)
                })
    } else {
        entry
            .spell
            .as_ref()
            .and_then(|row| row.representation.card_definition())
            .and_then(|card| pack.spell_ability_definition(card))
            .is_some_and(|definition| {
                vizier_content_magic::is_discover_procedure(catalog, definition)
            })
    };
    if valid {
        Ok(())
    } else {
        Err(PlayerViewError::InconsistentFact(
            "decision.object_choice.public_wait",
        ))
    }
}
