//! A typed current inspection is a checkpoint fact, not committed memory.
use std::collections::BTreeSet;

use crate::{
    AnalysisHandle, ObjectGroupChoiceKind, SemanticPendingSubject, SemanticReferenceGraph,
};
use vizier_core::PlayerId;

/// Current static look, announcement and instruction windows expire with
/// their producer; they never grant durable library-position knowledge.
pub(super) fn permitted_positions(
    graph: &SemanticReferenceGraph,
) -> BTreeSet<(AnalysisHandle, PlayerId, u32)> {
    let mut positions = current_positions(graph);
    positions.extend(graph.visible_library.iter().filter_map(|card| {
        (card.depth == 0 && graph.library_top_look.contains(&card.owner)).then_some((
            card.handle,
            card.owner,
            card.depth,
        ))
    }));
    // A search found these cards, and a question waits before they move. Only
    // the deciding player's graph names them.
    if graph.pending
        && graph
            .decision_control
            .is_some_and(|control| control.authority == graph.viewer)
    {
        let found = graph.entry_selection.as_deref().unwrap_or_default();
        // The owner is asked about a commander that leaves their library.
        let asked = graph
            .pending_object_group
            .as_ref()
            .filter(|choice| choice.kind == ObjectGroupChoiceKind::CommanderReturn)
            .map_or(&[][..], |choice| &choice.candidates);
        positions.extend(
            graph
                .visible_library
                .iter()
                .filter(|card| found.contains(&card.handle) || asked.contains(&card.handle))
                .map(|card| (card.handle, card.owner, card.depth)),
        );
    }
    positions.extend(
        graph
            .announced_library_casts()
            .into_iter()
            .filter_map(|(handle, _, _)| {
                // The caster can differ from the owner of the library.
                graph
                    .visible_library
                    .iter()
                    .find(|card| card.handle == handle)
                    .map(|card| (handle, card.owner, card.depth))
            }),
    );
    positions
}

/// Validate the graph's window structure here. Root import additionally proves
/// its exact pinned producer and production cursor against the concrete world.
pub(super) fn current_positions(
    graph: &SemanticReferenceGraph,
) -> BTreeSet<(AnalysisHandle, PlayerId, u32)> {
    let Some(window) = window(graph) else {
        return BTreeSet::new();
    };
    let owner = graph
        .pending_object_group
        .as_ref()
        .expect("window choice")
        .decision_player;
    window
        .iter()
        .enumerate()
        .filter_map(|(depth, handle)| {
            let depth = u32::try_from(depth).ok()?;
            graph
                .visible_library
                .iter()
                .any(|row| row.handle == *handle && row.owner == owner && row.depth == depth)
                .then_some((*handle, owner, depth))
        })
        .collect()
}

fn window(graph: &SemanticReferenceGraph) -> Option<&[AnalysisHandle]> {
    let choice = graph.pending_object_group.as_ref()?;
    let control = graph.decision_control?;
    if !graph.pending
        || control.authority != graph.viewer
        || control.subject != choice.decision_player
        || choice.kind != ObjectGroupChoiceKind::LibrarySelection
        || !choice.inspected.is_empty()
    {
        return None;
    }
    let draw = choice.source.is_none()
        && !choice.ordered
        && choice.minimum == 1
        && choice.maximum == 1
        && choice.prior.is_empty()
        && choice.candidates.len() > 1
        && matches!(
            choice.subject,
            SemanticPendingSubject::ResolutionSpell(_)
                | SemanticPendingSubject::ResolutionAbility(_)
                | SemanticPendingSubject::SpecialAction(_)
        );
    let scry = matches!(
        choice.subject,
        SemanticPendingSubject::ResolutionSpell(subject)
            | SemanticPendingSubject::ResolutionAbility(subject)
            if choice.source == Some(subject) && choice.ordered
    );
    let window = if draw {
        choice.candidates.as_slice()
    } else if !scry {
        return None;
    } else if let [prior] = choice.prior.as_slice() {
        let selected = prior.selected.iter().copied().collect::<BTreeSet<_>>();
        let remaining = prior
            .candidates
            .iter()
            .copied()
            .filter(|handle| !selected.contains(handle))
            .collect::<Vec<_>>();
        if prior.decision_player != choice.decision_player
            || prior.source != choice.source
            || prior.kind != choice.kind
            || !prior.ordered
            || prior.minimum != 0
            || usize::try_from(prior.maximum).ok()? != prior.candidates.len()
            || selected.len() != prior.selected.len()
            || selected
                .iter()
                .any(|handle| !prior.candidates.contains(handle))
            || remaining.len() <= 1
            || remaining != choice.candidates
            || usize::try_from(choice.minimum).ok()? != remaining.len()
            || choice.maximum != choice.minimum
        {
            return None;
        }
        prior.candidates.as_slice()
    } else if choice.prior.is_empty()
        && choice.minimum == 0
        && usize::try_from(choice.maximum).ok()? == choice.candidates.len()
    {
        choice.candidates.as_slice()
    } else {
        return None;
    };
    (!window.is_empty()
        && window.len() <= crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        && window.iter().collect::<BTreeSet<_>>().len() == window.len())
    .then_some(window)
}
