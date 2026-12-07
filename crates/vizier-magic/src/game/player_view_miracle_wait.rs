//! A revealed linked card is public while its owner decides whether to cast it.
use crate::{
    CardPack, PlayerViewError, SemanticObjectChoiceOrigin, SemanticObjectReference,
    SemanticPendingSubject, SemanticReferenceGraph, SemanticResolvingReference,
    SemanticTriggerCapture,
};

pub(super) fn permitted(graph: &SemanticReferenceGraph) -> bool {
    let Some(choice) = &graph.pending_object_choice else {
        return false;
    };
    let SemanticPendingSubject::ResolutionAbility(handle) = choice.subject else {
        return false;
    };
    let Some(control) = graph.decision_control else {
        return false;
    };
    let Some(entry) = graph.stack.iter().find(|entry| entry.object == handle) else {
        return false;
    };
    let Some(trigger) = entry.references.triggered.as_ref() else {
        return false;
    };
    let [SemanticTriggerCapture::Object(SemanticObjectReference::Present(card))] =
        trigger.captures.as_slice()
    else {
        return false;
    };
    control.subject == choice.decision_player
        && control.authority != graph.viewer
        && trigger.controller == choice.decision_player
        && entry.references.source == Some(SemanticObjectReference::Present(*card))
        && choice.origin == SemanticObjectChoiceOrigin::Direct
        && choice.candidates == [*card]
        && choice.chosen.is_empty()
        && choice.inspected.is_empty()
        && choice.ordered_inspection.is_empty()
        && (graph.resolving
            == Some(SemanticResolvingReference::Object(
                SemanticObjectReference::Present(handle),
            ))
            || (graph.resolving.is_none()
                && graph
                    .stack
                    .last()
                    .is_some_and(|entry| entry.object == handle)))
        && graph
            .visible_other_hands
            .iter()
            .any(|row| row.handle == *card && row.owner == choice.decision_player)
}

pub(super) fn validate_pinned(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
) -> Result<(), PlayerViewError> {
    let choice = graph
        .pending_object_choice
        .as_ref()
        .expect("permitted choice");
    let trigger = graph
        .stack
        .iter()
        .find(|entry| choice.subject == SemanticPendingSubject::ResolutionAbility(entry.object))
        .and_then(|entry| entry.references.triggered.as_ref())
        .expect("permitted trigger");
    let valid = pack.catalog().ability(trigger.definition).is_some_and(|definition|
        definition.active_zones.zones == [vizier_content_magic::AbilityZone::Hand]
            && definition.trigger.as_ref().is_some_and(|trigger|
                trigger.event == vizier_content_magic::TriggerEventKind::MiracleRevealed
                    && trigger.subject == vizier_content_magic::TriggerSubject::Source)
            && definition.programs.resolution.and_then(|id| pack.catalog().program(id))
                .is_some_and(|program| matches!(program.operations.as_slice(), [
                    vizier_rules::Operation::ApplyAction { kind: vizier_rules::ActionKind::MiracleChoice,
                        inputs, continuation_slot: Some(0), item_bound: 1 },
                    vizier_rules::Operation::Return] if inputs.is_empty())));
    if valid {
        Ok(())
    } else {
        Err(PlayerViewError::InconsistentFact(
            "decision.object_choice.miracle_wait",
        ))
    }
}
