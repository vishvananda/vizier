//! A soulbond offer is public. Only its controller's authority can answer.
//! Match both the entering incarnation and the creatures currently eligible.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::state::RelationKind;
use crate::{
    AnalysisHandle, CardPack, PlayerViewError, SemanticObjectChoiceOrigin, SemanticObjectReference,
    SemanticPendingSubject, SemanticReferenceGraph, SemanticTriggerCapture,
    SemanticTriggeredAnnouncement,
};
use std::collections::BTreeSet;
use vizier_content_magic::TriggerConditionDefinition;

fn offer(
    graph: &SemanticReferenceGraph,
) -> Option<(
    &SemanticTriggeredAnnouncement,
    AnalysisHandle,
    AnalysisHandle,
)> {
    let choice = graph.pending_object_choice.as_ref()?;
    let entry = graph
        .stack
        .iter()
        .find(|entry| choice.subject == SemanticPendingSubject::ResolutionAbility(entry.object))?;
    let trigger = entry.references.triggered.as_ref()?;
    let SemanticObjectReference::Present(source) = entry.references.source? else {
        return None;
    };
    let [SemanticTriggerCapture::Object(SemanticObjectReference::Present(entering))] =
        trigger.captures.as_slice()
    else {
        return None;
    };
    if choice.origin != SemanticObjectChoiceOrigin::Direct
        || choice.decision_player != trigger.controller
        || !choice.chosen.is_empty()
        || !choice.inspected.is_empty()
        || !choice.ordered_inspection.is_empty()
        || !choice.retained_candidates.is_empty()
        || choice.explicit_look
        || !entry.references.ordered.is_empty()
        || choice.candidates.is_empty()
        || !choice.candidates.iter().all(|handle| {
            *handle != source
                && (source == *entering || handle == entering)
                && graph.battlefield.iter().any(|row| row.handle == *handle)
        })
    {
        return None;
    }
    Some((trigger, source, *entering))
}

pub(super) fn permitted(graph: &SemanticReferenceGraph) -> bool {
    graph
        .decision_control
        .is_some_and(|control| control.authority != graph.viewer)
        && offer(graph).is_some()
}

pub(super) fn validate_pinned(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
) -> Result<(), PlayerViewError> {
    let Some(choice) = &graph.pending_object_choice else {
        return Ok(());
    };
    let definition = graph
        .stack
        .iter()
        .find(|entry| choice.subject == SemanticPendingSubject::ResolutionAbility(entry.object))
        .and_then(|entry| entry.references.triggered.as_ref())
        .and_then(|trigger| pack.catalog().ability(trigger.definition));
    let paired = definition.is_some_and(|ability| {
        ability.resolution_object_choice.is_some()
            && ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.intervening_condition == Some(TriggerConditionDefinition::SoulbondAvailable)
            })
    });
    let invalid = PlayerViewError::InconsistentFact("decision.object_choice.soulbond");
    if !paired {
        return if permitted(graph) {
            Err(invalid)
        } else {
            Ok(())
        };
    }
    let Some((trigger, source, entering)) = offer(graph) else {
        return Err(invalid);
    };
    let mut eligible = graph
        .battlefield
        .iter()
        .filter(|row| {
            row.characteristics.controller == Some(trigger.controller)
                && row.permanent.as_ref().is_some_and(|p| !p.phased_out)
                && pack
                    .creature_type()
                    .is_some_and(|kind| row.characteristics.type_line.card_types.contains(&kind))
                && !row
                    .relations
                    .iter()
                    .any(|relation| relation.kind == RelationKind::Paired)
        })
        .map(|row| row.handle)
        .collect::<BTreeSet<_>>();
    if trigger.cardpack_hash != pack.canonical_hash() || !eligible.remove(&source) {
        return Err(invalid);
    }
    if source != entering {
        eligible.retain(|handle| *handle == entering);
    }
    if eligible.len() != choice.candidates.len()
        || choice
            .candidates
            .iter()
            .any(|handle| !eligible.remove(handle))
    {
        return Err(invalid);
    }
    Ok(())
}
