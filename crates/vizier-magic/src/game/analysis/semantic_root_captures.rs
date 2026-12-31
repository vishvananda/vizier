//! Rebuild recipient-explicit captures without changing their incarnation.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::borrow::Cow;

use super::{
    RootBinder, SemanticSetup, histories, reconstruct_object_placement, root_designations,
    set_row_face, setup_error,
};
use crate::state::{
    CopyState, Duration, LAST_AVAILABLE_INFORMATION_DESIGNATION, LastKnownId, MagicEventKind,
    ObjectReference, ObjectRole, RelationState, RuleTag, RulesSource, TypedValue,
};
use crate::{
    AnalysisHandle, SemanticEffectBinder, SemanticIncarnation, SemanticLocationBindings,
    SemanticObjectState, SemanticReferenceGraph, SemanticSnapshotIdentity, SimulationError,
};
use vizier_core::ObjectId;

/// Install current identities before fields that refer to other occurrences.
/// Capture links and damage sources are restored after all rows and snapshots
/// have exact bindings, independent of their public row order.
pub(super) fn initial_row<'a>(
    row: &'a SemanticObjectState<AnalysisHandle>,
    graph: &SemanticReferenceGraph,
) -> Cow<'a, SemanticObjectState<AnalysisHandle>> {
    if !needs_restoration(row, graph) {
        return Cow::Borrowed(row);
    }
    let mut initial = row.clone();
    initial
        .designations
        .retain(|value| value.kind != LAST_AVAILABLE_INFORMATION_DESIGNATION);
    if let Some(permanent) = &mut initial.permanent {
        permanent.phased_out = false;
        permanent.damage.deathtouch_sources.clear();
    }
    Cow::Owned(initial)
}

fn needs_restoration(
    row: &SemanticObjectState<AnalysisHandle>,
    graph: &SemanticReferenceGraph,
) -> bool {
    graph
        .snapshots
        .iter()
        .any(|capture| capture.incarnation == SemanticIncarnation::Present(row.handle))
        || row
            .permanent
            .as_ref()
            .is_some_and(|permanent| !permanent.damage.deathtouch_sources.is_empty())
}

pub(super) fn pending(graph: &SemanticReferenceGraph) -> Vec<&SemanticSnapshotIdentity> {
    let mut departed = std::collections::BTreeSet::new();
    graph
        .snapshots
        .iter()
        .filter(|snapshot| match snapshot.incarnation {
            SemanticIncarnation::Present(_) => true,
            SemanticIncarnation::Departed(incarnation) => !departed.insert(incarnation),
        })
        .collect()
}

pub(super) fn ready(
    setup: &mut SemanticSetup,
    pending: &mut Vec<&SemanticSnapshotIdentity>,
    standing: &histories::Standing<'_>,
    locations: &SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    let mut index = 0;
    while index < pending.len() {
        let row = pending[index];
        let object = match row.incarnation {
            SemanticIncarnation::Present(handle) => binder.objects.get(&handle).copied(),
            SemanticIncarnation::Departed(incarnation) => binder
                .graph
                .snapshots
                .iter()
                .filter(|other| other.incarnation == SemanticIncarnation::Departed(incarnation))
                .find_map(|other| standing.object(other.handle)),
        };
        let Some(object) = object else {
            index += 1;
            continue;
        };
        let relations = match histories::relations(setup.engine(), row, object, standing, binder) {
            Err(SimulationError::IncompleteKnowledge) => {
                index += 1;
                continue;
            }
            result => result?,
        };
        match apply_recorded(
            setup,
            row,
            object,
            locations,
            binder,
            Some((row.handle, object)),
        ) {
            Err(SimulationError::IncompleteKnowledge) => {
                index += 1;
                continue;
            }
            result => result?,
        }
        let engine = setup.engine();
        let ids = engine
            .state
            .relations()
            .next_ids_with_limit(relations.len(), crate::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| SimulationError::WorkBudget)?;
        let relations = relations
            .into_iter()
            .zip(ids)
            .map(|(relation, id)| RelationState {
                id,
                game: engine.state.active_game_id(),
                kind: relation.kind,
                from: relation.from,
                to: relation.to,
                source: RulesSource::Rule(RuleTag(104)),
                created_at: engine.state.next_timestamp,
                duration: Duration::Permanent,
            })
            .collect::<Vec<_>>();
        setup
            .stage(
                relations
                    .iter()
                    .cloned()
                    .map(MagicEventKind::RelationCreated)
                    .collect(),
            )
            .map_err(setup_error)?;
        let engine = setup.engine();
        let id = LastKnownId::from_index(
            u32::try_from(engine.state.last_known.len())
                .map_err(|_| SimulationError::WorkBudget)?,
        );
        let mut snapshot = crate::state::capture_object_information(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            engine
                .rules_query()
                .object(object)
                .ok_or(SimulationError::Construction)?,
            engine.state.next_event,
            id,
        )
        .map_err(|_| SimulationError::Construction)?;
        // As with departed captures, effective historical characteristics are
        // recorded facts; construction does not replay their old effect causes.
        snapshot.characteristics = vizier_core::Shared::new(row.characteristics.clone());
        let mut events = vec![MagicEventKind::ObjectInformationCaptured(Box::new(
            snapshot,
        ))];
        events.extend(
            relations
                .into_iter()
                .map(|before| MagicEventKind::RelationRemoved {
                    relation: before.id,
                    before,
                }),
        );
        setup.stage(events).map_err(setup_error)?;
        if binder.snapshots.insert(row.handle, id).is_some() {
            return Err(SimulationError::InvalidObservation);
        }
        pending.remove(index);
    }
    Ok(())
}

pub(super) fn restore_current(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    locations: &SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    for row in &graph.battlefield {
        if needs_restoration(row, graph) {
            let object = *binder
                .objects
                .get(&row.handle)
                .ok_or(SimulationError::IncompleteKnowledge)?;
            apply_recorded(setup, row, object, locations, binder, None)?;
        }
    }
    Ok(())
}

/// Change fields through ordinary events while preserving the native object ID.
/// The final phase-out transition must observe its own recorded information.
pub(super) fn apply_recorded<H>(
    setup: &mut SemanticSetup,
    row: &SemanticObjectState<H>,
    object: ObjectId,
    locations: &SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
    own: Option<(crate::SemanticSnapshotHandle, ObjectId)>,
) -> Result<(), SimulationError> {
    let engine = setup.engine();
    let placement = reconstruct_object_placement(
        engine,
        row,
        object,
        locations,
        binder,
        own.map(|(handle, _)| crate::SemanticObjectReference::Snapshot(handle)),
    )?;
    let current = engine
        .rules_query()
        .object(object)
        .ok_or(SimulationError::Construction)?;
    if let Some(crate::state::CardSubstrate::Token {
        definition,
        owner,
        created_by,
        creation_colors,
        creation_x,
    }) = row.representation.known().map(|value| &value.substrate)
    {
        let source = crate::SemanticEffectBinder::object(binder, created_by)?;
        if !matches!(current.representation.card_like().map(|value| &value.substrate),
            Some(crate::state::CardSubstrate::Token {
                definition: actual, owner: actual_owner, created_by: actual_source,
                creation_colors: actual_colors, creation_x: actual_x,
            }) if actual == definition && actual_owner == owner && *actual_source == source
                && actual_colors == creation_colors && actual_x == creation_x)
        {
            return Err(SimulationError::InvalidObservation);
        }
    }
    let (ObjectRole::Permanent(before), ObjectRole::Permanent(after)) =
        (&current.role, placement.role)
    else {
        return Err(SimulationError::IncompleteKnowledge);
    };
    if placement.location != current.location {
        return Err(SimulationError::InvalidObservation);
    }
    let designations = root_designations(engine, &row.designations, binder, own)?;
    let mut before = before.clone();
    let mut old_designations = current.designations.clone();
    let mut events = Vec::new();
    if before.phased_out {
        let mut without_link = old_designations.clone();
        without_link.retain(|value| value.kind != LAST_AVAILABLE_INFORMATION_DESIGNATION);
        events.push(MagicEventKind::ObjectDesignationsChanged {
            object,
            before: old_designations,
            after: without_link.clone(),
        });
        old_designations = without_link;
        let mut unphased = before.clone();
        unphased.phased_out = false;
        events.push(MagicEventKind::PermanentChanged {
            object,
            before,
            after: unphased.clone(),
            tapped_by: None,
        });
        before = unphased;
    }
    if after.phased_out {
        let id = designations
            .iter()
            .find_map(|value| {
                if value.kind != LAST_AVAILABLE_INFORMATION_DESIGNATION {
                    return None;
                }
                match value.value {
                    TypedValue::Object(ObjectReference::LastKnown(id)) => Some(id),
                    TypedValue::Bool(_)
                    | TypedValue::Integer(_)
                    | TypedValue::Player(_)
                    | TypedValue::Object(ObjectReference::Live(_))
                    | TypedValue::Component(_)
                    | TypedValue::AbilityDefinition(_)
                    | TypedValue::BasicLandType(_)
                    | TypedValue::CardDefinition(_)
                    | TypedValue::CardName(_)
                    | TypedValue::CreatureType(_)
                    | TypedValue::CardType(_)
                    | TypedValue::Color(_)
                    | TypedValue::KeywordAbility(_)
                    | TypedValue::Rule(_) => None,
                }
            })
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let known = engine
            .rules_query()
            .last_known(id)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let ObjectRole::Permanent(at_capture) = &known.object.role else {
            return Err(SimulationError::InvalidObservation);
        };
        if known.object.id != object || at_capture.phased_out {
            return Err(SimulationError::InvalidObservation);
        }
        if before != *at_capture {
            events.push(MagicEventKind::PermanentChanged {
                object,
                before,
                after: at_capture.clone(),
                tapped_by: None,
            });
            before = at_capture.clone();
        }
    }
    if old_designations != designations {
        events.push(MagicEventKind::ObjectDesignationsChanged {
            object,
            before: old_designations,
            after: designations.into(),
        });
    }
    if before != after {
        events.push(MagicEventKind::PermanentChanged {
            object,
            before,
            after,
            tapped_by: None,
        });
    }
    for kind in current
        .counters
        .keys()
        .chain(placement.counters.keys())
        .copied()
        .collect::<std::collections::BTreeSet<_>>()
    {
        let before = current
            .counters
            .get(&kind)
            .copied()
            .unwrap_or_else(|| 0.into());
        let after = placement
            .counters
            .get(&kind)
            .copied()
            .unwrap_or_else(|| 0.into());
        if before != after {
            events.push(MagicEventKind::ObjectCounterChanged {
                object,
                kind,
                before,
                after,
                by: None,
            });
        }
    }
    copy_state(setup, row, object, binder)?;
    set_row_face(setup, row, object)?;
    setup.stage(events).map_err(setup_error)?;
    setup
        .rebind_keyword_counter_stamps(object, placement.keyword_counter_stamps)
        .map_err(setup_error)
}

/// Recorded copy state is part of both current objects and historical captures.
/// Bind only its explicit copied-from occurrence; never find a physical successor.
pub(super) fn copy_state<H>(
    setup: &mut SemanticSetup,
    row: &SemanticObjectState<H>,
    object: ObjectId,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    let Some(representation) = row.representation.known() else {
        return Ok(());
    };
    let after = representation
        .copy
        .as_ref()
        .map(|copy| {
            let beneath = copy
                .beneath
                .iter()
                .map(|layer| {
                    Ok::<_, SimulationError>(CopyState {
                        copiable: layer.copiable.clone(),
                        copied_from: binder.object(&layer.copied_from)?,
                        creator: layer
                            .creator
                            .as_ref()
                            .map(|creator| binder.object(creator))
                            .transpose()?,
                        established_at: SemanticEffectBinder::timestamp(
                            binder,
                            layer.established_at,
                        )?,
                        beneath: Vec::new(),
                        other_face: layer.other_face.clone(),
                        other_face_nonmodal: layer.other_face_nonmodal,
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok::<_, SimulationError>(CopyState {
                copiable: copy.copiable.clone(),
                copied_from: binder.object(&copy.copied_from)?,
                creator: copy
                    .creator
                    .as_ref()
                    .map(|creator| binder.object(creator))
                    .transpose()?,
                established_at: SemanticEffectBinder::timestamp(binder, copy.established_at)?,
                beneath,
                other_face: copy.other_face.clone(),
                other_face_nonmodal: copy.other_face_nonmodal,
            })
        })
        .transpose()?;
    let before = setup
        .engine()
        .state
        .objects()
        .get(object)
        .and_then(|state| state.representation.card_like())
        .ok_or(SimulationError::Construction)?
        .copy
        .as_deref()
        .cloned();
    if before != after {
        setup
            .stage(vec![MagicEventKind::CopyStateChanged {
                object,
                before: before.map(Box::new),
                after: after.map(Box::new),
            }])
            .map_err(setup_error)?;
    }
    Ok(())
}
