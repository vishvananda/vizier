//! Optional resolutions that expose only a public stack occurrence.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    SemanticObjectChoiceOrigin, SemanticObjectReference, SemanticPendingObjectChoice,
    SemanticPendingSubject, SemanticReferenceGraph, SemanticReferenceTarget,
    SemanticTriggerCapture, SemanticTriggeredAnnouncement,
};
use vizier_core::PlayerId;

pub(super) fn permitted(graph: &SemanticReferenceGraph) -> bool {
    let Some((choice, trigger)) = pending(graph) else {
        return false;
    };
    trigger.controller == choice.decision_player
        || trigger.captures.as_slice() == [SemanticTriggerCapture::Player(choice.decision_player)]
        || observed_attacker_controller(graph, &trigger.captures) == Some(choice.decision_player)
        || announced_player(graph, choice) == Some(choice.decision_player)
}

/// The one player that the waiting ability announced as its only target.
fn announced_player(
    graph: &SemanticReferenceGraph,
    choice: &SemanticPendingObjectChoice,
) -> Option<PlayerId> {
    let handle = choice.candidates.first()?;
    let entry = graph.stack.iter().find(|entry| entry.object == *handle)?;
    let [group] = entry.references.target_groups.as_slice() else {
        return None;
    };
    let [SemanticReferenceTarget::Player(player)] = group.as_slice() else {
        return None;
    };
    Some(*player)
}

fn announced_permanent(
    graph: &SemanticReferenceGraph,
    choice: &SemanticPendingObjectChoice,
) -> bool {
    let Some(entry) = graph
        .stack
        .iter()
        .find(|row| choice.candidates == [row.object])
    else {
        return false;
    };
    let [group] = entry.references.target_groups.as_slice() else {
        return false;
    };
    let [target] = group.as_slice() else {
        return false;
    };
    match target {
        SemanticReferenceTarget::Object(SemanticObjectReference::Present(handle)) => {
            graph.battlefield.iter().any(|row| row.handle == *handle)
        }
        SemanticReferenceTarget::Object(SemanticObjectReference::Snapshot(_))
        | SemanticReferenceTarget::DepartedAbility
        | SemanticReferenceTarget::Player(_)
        | SemanticReferenceTarget::Team(_) => false,
    }
}

fn pending(
    graph: &SemanticReferenceGraph,
) -> Option<(&SemanticPendingObjectChoice, &SemanticTriggeredAnnouncement)> {
    let (Some(choice), Some(control)) = (&graph.pending_object_choice, graph.decision_control)
    else {
        return None;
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
        | SemanticPendingSubject::CombatDeclaration => return None,
    };
    if control.subject == choice.decision_player
        && control.authority != graph.viewer
        && graph.resolving.is_none()
        && choice.origin == SemanticObjectChoiceOrigin::Direct
        && choice.candidates == [handle]
        && choice.chosen.is_empty()
        && choice.inspected.is_empty()
        && choice.ordered_inspection.is_empty()
        && choice.retained_candidates.is_empty()
    {
        let trigger = graph
            .stack
            .iter()
            .find(|entry| entry.object == handle)?
            .references
            .triggered
            .as_ref()?;
        Some((choice, trigger))
    } else {
        None
    }
}

fn observed_attacker_controller(
    graph: &SemanticReferenceGraph,
    captures: &[SemanticTriggerCapture],
) -> Option<PlayerId> {
    let [
        SemanticTriggerCapture::Player(_),
        SemanticTriggerCapture::Object(attacker),
    ] = captures
    else {
        return None;
    };
    match attacker {
        SemanticObjectReference::Present(handle) => {
            graph
                .battlefield
                .iter()
                .find(|object| object.handle == *handle)?
                .characteristics
                .controller
        }
        SemanticObjectReference::Snapshot(handle) => {
            graph
                .snapshots
                .iter()
                .find(|object| object.handle == *handle)?
                .characteristics
                .controller
        }
    }
}

pub(super) fn validate_pinned(
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
) -> Result<(), crate::PlayerViewError> {
    let valid = pending(graph)
        .is_some_and(|(choice, trigger)| {
            if trigger.cardpack_hash != pack.canonical_hash() {
                return false;
            }
            let Some(ability) = pack.catalog().ability(trigger.definition) else {
                return false;
            };
            let Some(definition) = ability.trigger.as_ref() else {
                return false;
            };
            let Some(program) = ability
                .programs
                .resolution
                .and_then(|id| pack.catalog().program(id))
            else {
                return false;
            };
            if ability.kind != vizier_content_magic::AbilityKind::Triggered {
                return false;
            }
            if ability.traits.contains(&vizier_content_magic::AbilityTrait::OptionalResolution)
                && (vizier_content_magic::attached_combat_power_damage_program::decode(program).is_some()
            || vizier_content_magic::attached_combat_power_damage_program::decode_source_combat_prevention(program).is_some())
            {
                return if vizier_content_magic::attached_combat_power_damage_program::observes_attached_attacker(ability) {
                    observed_attacker_controller(graph, &trigger.captures) == Some(choice.decision_player)
                } else {
                    trigger.controller == choice.decision_player
                };
            }
            if vizier_content_magic::bound_library_search::supports_optional(pack.catalog(), ability, program) {
                return if ability.targets.is_empty() {
                    trigger.controller == choice.decision_player
                } else {
                    announced_player(graph, choice) == Some(choice.decision_player)
                };
            }
            if crate::game::optional_resolution::is_demonstrate(ability, program) {
                let [SemanticTriggerCapture::Object(spell)] = trigger.captures.as_slice() else {
                    return false;
                };
                return trigger.controller == choice.decision_player
                    && graph.stack.iter().any(|entry| {
                        choice.candidates == [entry.object]
                            && entry.references.source.as_ref() == Some(spell)
                    });
            }
            if crate::game::optional_resolution::exile::supports(ability, program) {
                return trigger.controller == choice.decision_player
                    && !choice.explicit_look
                    && announced_permanent(graph, choice);
            }
            if vizier_content_magic::optional_token_program::supports(ability, program)
                || vizier_content_magic::casualty::is_optional_observed_copy(ability, program)
            {
                return trigger.controller == choice.decision_player;
            }
            if vizier_content_magic::optional_draw_program::count(program).is_none() {
                return false;
            }
            if definition.captures == [vizier_content_magic::TriggerCapture::DefendingPlayer] {
                program.captures.is_empty()
                    && trigger.captures.as_slice()
                        == [SemanticTriggerCapture::Player(choice.decision_player)]
            } else {
                trigger.controller == choice.decision_player
            }
        });
    if valid {
        Ok(())
    } else {
        Err(crate::PlayerViewError::InconsistentFact(
            "decision.optional_resolution.program",
        ))
    }
}
