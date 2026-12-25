//! Binds a chooser's temporary library inspection to sampled physical cards.
//! Membership preserves hidden positions; explicit top-order facts bind positions.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{
    AnalysisHandle, MagicEngine, SemanticReferenceGraph, SemanticRootHypothesis, SimulationError,
};
use vizier_content_magic::CardDefId;
use vizier_core::ObjectId;

pub(super) fn bind(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
    bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
    completion: super::cost_root::RootCompletion<'_>,
) -> Result<(), SimulationError> {
    if graph
        .pending_object_choice
        .as_ref()
        .is_some_and(|choice| !choice.ordered_inspection.is_empty())
    {
        return match completion {
            super::cost_root::RootCompletion::Complete => {
                bind_ordered(engine, graph, hypothesis, bindings)
            }
            super::cost_root::RootCompletion::Cost(_) => Err(SimulationError::IncompleteKnowledge),
        };
    }
    let (offered, inspected) = if let Some(choice) = &graph.pending_object_choice {
        (
            choice
                .candidates
                .iter()
                .chain(&choice.chosen)
                .copied()
                .collect::<Vec<_>>(),
            choice.inspected.as_slice(),
        )
    } else if let Some(choice) = &graph.pending_object_group {
        (choice.candidates.clone(), choice.inspected.as_slice())
    } else {
        return Ok(());
    };
    if inspected.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(SimulationError::WorkBudget);
    }
    let offered_set = offered.iter().copied().collect::<BTreeSet<_>>();
    if offered_set.len() != offered.len() {
        return Err(SimulationError::InvalidObservation);
    }
    let mut reserved = bindings.values().copied().collect::<BTreeSet<_>>();
    for row in inspected {
        let Some(depth) = row.depth else {
            continue;
        };
        let object = completion.library_object(engine, hypothesis, row.owner, depth)?;
        if engine.card_definition(object) != Some(row.definition)
            || !engine
                .rules_query()
                .object_knowledge(graph.viewer, object)
                .contains(crate::state::KnowledgeMask::POSITION)
        {
            return Err(SimulationError::InvalidObservation);
        }
        if let Some(previous) = bindings.insert(row.handle, object) {
            if previous != object {
                return Err(SimulationError::InvalidObservation);
            }
        } else if !reserved.insert(object) {
            return Err(SimulationError::InvalidObservation);
        }
    }
    let mut cards = BTreeMap::new();
    for player in &graph.players {
        let library = engine.location(crate::state::ZoneKind::Library, Some(player.id));
        let hidden = hypothesis
            .libraries
            .get(&player.id)
            .ok_or(SimulationError::InvalidObservation)?
            .len();
        let objects = engine
            .objects_in(library)
            .get(..hidden)
            .ok_or(SimulationError::InvalidObservation)?;
        let mut by_definition = BTreeMap::<CardDefId, Vec<ObjectId>>::new();
        for object in objects {
            if reserved.contains(object) {
                continue;
            }
            let definition = engine
                .card_definition(*object)
                .ok_or(SimulationError::InvalidObservation)?;
            by_definition.entry(definition).or_default().push(*object);
        }
        cards.insert(
            player.id,
            by_definition
                .into_iter()
                .map(|(definition, mut objects)| {
                    objects.sort_unstable();
                    (definition, VecDeque::from(objects))
                })
                .collect::<BTreeMap<_, _>>(),
        );
    }
    // A card that an earlier answer of this resolution chose is inspected
    // and not offered again.
    let chosen = graph
        .resolution_progress
        .iter()
        .flat_map(super::super::value_choice::SemanticResolutionProgress::chosen_present)
        // The graph holds no record that names a card which the viewer's
        // graph has no row for, such as a looked-at card not offered again.
        // The hypothesis then holds the whole record.
        .chain(
            hypothesis
                .concealed_progress
                .iter()
                .flat_map(crate::SemanticConcealedProgress::chosen_seen),
        )
        // The same holds for a card that a waiting offer leaves out.
        .chain(
            graph
                .draw_cast_source
                .iter()
                .flat_map(|source| source.drawn.iter().copied()),
        )
        .collect::<BTreeSet<_>>();
    let mut previous = None;
    for row in inspected {
        if !(offered_set.contains(&row.handle) || chosen.contains(&row.handle))
            || previous.is_some_and(|handle| handle >= row.handle)
        {
            return Err(SimulationError::InvalidObservation);
        }
        previous = Some(row.handle);
        if let Some(object) = bindings.get(&row.handle) {
            if engine.card_definition(*object) != Some(row.definition)
                || engine.owner(*object) != Some(row.owner)
                || !engine
                    .objects_in(engine.location(crate::state::ZoneKind::Library, Some(row.owner)))
                    .contains(object)
            {
                return Err(SimulationError::InvalidObservation);
            }
            continue;
        }
        let object = cards
            .get_mut(&row.owner)
            .and_then(|owner| owner.get_mut(&row.definition))
            .and_then(VecDeque::pop_front)
            .ok_or(SimulationError::InvalidObservation)?;
        if bindings.insert(row.handle, object).is_some() {
            return Err(SimulationError::InvalidObservation);
        }
    }
    Ok(())
}

/// Ordered inspection is a permitted top-window fact. Bind its labels to the
/// sampled library prefix before temporary stack witnesses leave the library;
/// the installed native continuation then proves that exact window again.
fn bind_ordered(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
    bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let choice = graph
        .pending_object_choice
        .as_ref()
        .ok_or(Error::InvalidObservation)?;
    match choice.origin {
        crate::SemanticObjectChoiceOrigin::Direct => {}
        crate::SemanticObjectChoiceOrigin::EvaluatedCloakSubset { .. }
        | crate::SemanticObjectChoiceOrigin::EvaluatedEntryCopy
        | crate::SemanticObjectChoiceOrigin::EvaluatedPopulate { .. }
        | crate::SemanticObjectChoiceOrigin::EvaluatedBlight
        | crate::SemanticObjectChoiceOrigin::EvaluatedDrawCast
        | crate::SemanticObjectChoiceOrigin::EvaluatedSource
        | crate::SemanticObjectChoiceOrigin::EvaluatedDiscard
        | crate::SemanticObjectChoiceOrigin::EvaluatedConnive { .. }
        | crate::SemanticObjectChoiceOrigin::EvaluatedRandomHandLife => {
            return Err(Error::IncompleteKnowledge);
        }
    }
    let count = choice.ordered_inspection.len();
    if count > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(Error::WorkBudget);
    }
    let rows = choice
        .inspected
        .iter()
        .map(|row| (row.handle, row))
        .collect::<BTreeMap<_, _>>();
    let ordered = choice
        .ordered_inspection
        .iter()
        .copied()
        .collect::<BTreeSet<_>>();
    let offered = choice
        .candidates
        .iter()
        .chain(&choice.chosen)
        .copied()
        .collect::<BTreeSet<_>>();
    // Some ordered procedures use the top stack object as a choice to finish
    // selecting cards. The choice can open before resolution is committed.
    // The native continuation verifies the menu after the stack is bound.
    let marker = match choice.subject {
        crate::SemanticPendingSubject::ResolutionSpell(handle)
        | crate::SemanticPendingSubject::ResolutionAbility(handle)
            if graph
                .stack
                .last()
                .is_some_and(|entry| entry.object == handle)
                && (graph.resolving.is_none()
                    || graph.resolving
                        == Some(crate::SemanticResolvingReference::Object(
                            crate::SemanticObjectReference::Present(handle),
                        ))) =>
        {
            Some(handle)
        }
        crate::SemanticPendingSubject::ResolutionSpell(_)
        | crate::SemanticPendingSubject::ResolutionAbility(_)
        | crate::SemanticPendingSubject::RetainedResolutionAbility(_)
        | crate::SemanticPendingSubject::Cast(_)
        | crate::SemanticPendingSubject::CastBack(_)
        | crate::SemanticPendingSubject::CastFace { .. }
        | crate::SemanticPendingSubject::ActivatedAbility { .. }
        | crate::SemanticPendingSubject::SpecialAction(_)
        | crate::SemanticPendingSubject::CombatDeclaration
        | crate::SemanticPendingSubject::ReturnEntry(_)
        | crate::SemanticPendingSubject::TurnBoundary => None,
    };
    if rows.len() != choice.inspected.len()
        || choice
            .inspected
            .windows(2)
            .any(|pair| pair[0].handle >= pair[1].handle)
        || ordered.len() != count
        || ordered != rows.keys().copied().collect()
        || offered
            .iter()
            .any(|handle| !ordered.contains(handle) && Some(*handle) != marker)
        || offered.len() != choice.candidates.len() + choice.chosen.len()
    {
        return Err(Error::InvalidObservation);
    }
    let owner = choice
        .inspected
        .first()
        .ok_or(Error::InvalidObservation)?
        .owner;
    if choice.inspected.iter().any(|row| row.owner != owner) {
        return Err(Error::InvalidObservation);
    }
    let hidden = hypothesis
        .libraries
        .get(&owner)
        .ok_or(Error::IncompleteKnowledge)?
        .len();
    if hidden < count {
        return Err(Error::IncompleteKnowledge);
    }
    let library = engine.objects_in(engine.location(crate::state::ZoneKind::Library, Some(owner)));
    let sampled = library.get(..hidden).ok_or(Error::InvalidObservation)?;
    let reserved = bindings.values().copied().collect::<BTreeSet<_>>();
    for (handle, object) in choice.ordered_inspection.iter().zip(sampled.iter().rev()) {
        let row = rows[handle];
        if engine.card_definition(*object) != Some(row.definition)
            || engine.owner(*object) != Some(owner)
            || bindings.get(handle).is_some_and(|bound| bound != object)
            || (!bindings.contains_key(handle) && reserved.contains(object))
        {
            return Err(Error::InvalidObservation);
        }
        bindings.insert(*handle, *object);
    }
    Ok(())
}
