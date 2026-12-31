//! The prepared designation and its linked, castable spell copy.

use std::collections::BTreeMap;

use vizier_content_magic::Layout;
use vizier_core::ObjectId;

use super::query::RulesQuery;
use super::{EngineFault, MagicEngine};
use crate::state::{
    CardLikeRepresentation, CardSubstrate, DesignationState, Duration, FaceOrientation, FaceState,
    LastKnownId, MagicEventKind, ObjectProvenance, ObjectReference, ObjectRole, ObjectState,
    PREPARED_DESIGNATION, PREPARED_SOURCE_DESIGNATION, RegionPlacement, Representation, RuleTag,
    RulesSource, TargetRef, TypedValue, VirtualObjectKind, ZoneChangeRequest, ZoneKind,
    capture_object_information,
};

pub(super) const PREPARED_COPY: RuleTag = RuleTag(722_001);
pub(super) const PREPARATION_RULE: RuleTag = RuleTag(722);

pub(super) fn plan(
    state: &crate::state::MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    target: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    plan_with_restore(state, pack, rules, target, mutations, false)
}

pub(super) fn restore_copy(
    state: &crate::state::MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    target: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    plan_with_restore(state, pack, rules, target, mutations, true)
}

fn plan_with_restore(
    state: &crate::state::MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    target: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
    restore: bool,
) -> Result<(), EngineFault> {
    let query = RulesQuery::new(state, pack, rules);
    let object = super::object_target(target)?;
    let Some(permanent) = query.object(object) else {
        return Ok(());
    };
    if !matches!(&permanent.role, ObjectRole::Permanent(status) if !status.phased_out)
        || permanent.location != query.location(ZoneKind::Battlefield, None)
    {
        return Ok(());
    }
    let Some(card) = permanent.representation.card_like() else {
        return Ok(());
    };
    if card.face.face_down.is_some() {
        return Ok(());
    }
    let Some(definition) = prepare_definition(query, permanent) else {
        return Ok(());
    };
    let (Layout::Prepare, [_, spell_face]) = (definition.layout, definition.faces.as_slice())
    else {
        return Ok(());
    };
    if mutations.iter().any(|change| matches!(change, MagicEventKind::ObjectDesignationsChanged { object: planned, after, .. } if *planned == object && after.iter().any(|d| d.kind == PREPARED_DESIGNATION)))
        || permanent
        .designations
        .iter()
        .any(|value| value.kind == PREPARED_DESIGNATION) && !restore
    {
        return Ok(());
    }
    let Some(controller) = query.controller(object) else {
        return Ok(());
    };
    let pending = mutations
        .iter()
        .filter(|change| matches!(change, MagicEventKind::ObjectCreated { .. }))
        .count();
    let copy = state
        .objects()
        .next_ids_with_limit(pending + 1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?[pending];
    let timestamp = state.next_timestamp;
    let event = state.next_event;
    let designation_id = state.free_designation(&permanent.designations);
    // Frozen source information gives the link an exact incarnation without
    // requiring a live reference to survive retirement of either object.
    let pending_snapshots = mutations
        .iter()
        .filter(|change| matches!(change, MagicEventKind::ObjectInformationCaptured(_)))
        .count();
    let snapshot_index = state
        .last_known
        .len()
        .checked_add(pending_snapshots)
        .and_then(|index| u32::try_from(index).ok())
        .ok_or(EngineFault::EffectIdentity)?;
    let snapshot = capture_object_information(
        state,
        pack.catalog(),
        rules,
        permanent,
        event,
        LastKnownId::from_index(snapshot_index),
    )
    .map_err(|_| EngineFault::InvalidResolutionEffect)?;
    let source_reference = ObjectReference::LastKnown(snapshot.id);
    let copied_spell = ObjectState {
        id: copy,
        game: state.active_game_id(),
        location: query.location(ZoneKind::Exile, None),
        representation: Representation::CardLike(CardLikeRepresentation {
            substrate: CardSubstrate::Virtual {
                definition: definition.id,
                owner: controller,
                kind: VirtualObjectKind::SpellCopy,
                created_by: event,
            },
            face: FaceState {
                face: *spell_face,
                face_down: None,
                orientation: FaceOrientation::Normal,
                cast_method: Some(PREPARED_COPY),
                mask_payment: None,
            },
            copy: None,
        }),
        role: ObjectRole::ZoneCard,
        keyword_counter_stamps: None,
        counters: BTreeMap::new(),
        designations: vec![DesignationState {
            id: designation_id,
            kind: PREPARED_SOURCE_DESIGNATION,
            slot: 0,
            value: TypedValue::Object(source_reference),
            source: RulesSource::Rule(PREPARATION_RULE),
            created_at: timestamp,
            duration: Duration::Permanent,
        }]
        .into(),
        provenance: ObjectProvenance::created(copy, event),
        created_at: timestamp,
        entered_location_at: timestamp,
    };
    let mut after = permanent.designations.clone();
    after.retain(|value| value.kind != PREPARED_DESIGNATION);
    after.push(DesignationState {
        id: designation_id,
        kind: PREPARED_DESIGNATION,
        slot: 0,
        value: TypedValue::Bool(true),
        source: RulesSource::Rule(PREPARATION_RULE),
        created_at: timestamp,
        duration: Duration::Permanent,
    });
    mutations.push(MagicEventKind::ObjectInformationCaptured(Box::new(
        snapshot,
    )));
    mutations.push(MagicEventKind::ObjectCreated {
        object: Box::new(copied_spell),
        placement: RegionPlacement::Top,
    });
    mutations.push(MagicEventKind::ObjectDesignationsChanged {
        object,
        before: permanent.designations.clone(),
        after,
    });
    Ok(())
}

// The copied-from reference preserves the original profile even after its
// source changes zones. Copy exceptions affect the main characteristics only.
pub(super) fn prepare_definition<'a>(
    query: RulesQuery<'a>,
    object: &'a ObjectState,
) -> Option<&'a vizier_content_magic::CardDefinition> {
    let mut object = object;
    for _ in 0..64 {
        let card = object.representation.card_like()?;
        if let Some(copy) = &card.copy
            && let Some(copied) = query.reference_object(&copy.copied_from)
        {
            object = copied;
        } else if card.copy.is_none()
            || matches!(
                card.substrate,
                CardSubstrate::Virtual {
                    kind: VirtualObjectKind::SpellCopy,
                    ..
                }
            )
        {
            // A copy of a permanent spell has the definition of that spell.
            // A recipient root keeps no record of the spell that has resolved
            // (rules 707.10f and 608.3f).
            return card
                .card_definition()
                .and_then(|id| query.pack.catalog().card(id));
        } else {
            return None;
        }
    }
    None
}

pub(super) fn linked_source(query: RulesQuery<'_>, copy: ObjectId) -> Option<ObjectId> {
    let card = query.object(copy)?;
    let Representation::CardLike(card_like) = &card.representation else {
        return None;
    };
    if card_like.face.cast_method != Some(PREPARED_COPY)
        || !matches!(
            card_like.substrate,
            CardSubstrate::Virtual {
                kind: VirtualObjectKind::SpellCopy,
                ..
            }
        )
    {
        return None;
    }
    card.designations.iter().find_map(|designation| {
        if designation.kind == PREPARED_SOURCE_DESIGNATION
            && let TypedValue::Object(reference) = &designation.value
        {
            return query.reference_object(reference).map(|object| object.id);
        }
        None
    })
}

pub(super) fn cast_face(
    query: RulesQuery<'_>,
    copy: ObjectId,
) -> Option<vizier_content_magic::FaceDefId> {
    linked_source(query, copy)?;
    Some(query.object(copy)?.representation.card_like()?.face.face)
}

pub(super) fn push_cast(
    query: RulesQuery<'_>,
    copy: ObjectId,
    request: ZoneChangeRequest,
    mutations: &mut Vec<MagicEventKind>,
    batches: &mut Vec<Vec<ZoneChangeRequest>>,
) {
    if let Some(change) = unprepare_on_cast(query, copy) {
        mutations.push(change);
    }
    batches.push(vec![request]);
}

fn unprepare_on_cast(query: RulesQuery<'_>, copy: ObjectId) -> Option<MagicEventKind> {
    unprepare_object(query, linked_source(query, copy)?)
}

/// Produce the ordinary designation change for a specific live object.
/// A target with no prepared designation is a no-op. This helper does not
/// select targets or grant an independent printed unprepare action.
pub(super) fn unprepare_object(query: RulesQuery<'_>, source: ObjectId) -> Option<MagicEventKind> {
    let permanent = query.object(source)?;
    let before = permanent.designations.clone();
    let mut after = before.clone();
    after.retain(|designation| designation.kind != PREPARED_DESIGNATION);
    (after != before).then_some(MagicEventKind::ObjectDesignationsChanged {
        object: source,
        before,
        after,
    })
}

pub(super) fn unlinked_copies(state: &crate::state::MagicState) -> Vec<ZoneChangeRequest> {
    let Some(exile) = state
        .active_flow_context()
        .ok()
        .and_then(|flow| flow.location(ZoneKind::Exile, None))
    else {
        return Vec::new();
    };
    state
        .objects_cast_with(PREPARED_COPY)
        .into_iter()
        .filter_map(|id| state.active_object(id).map(|copy| (id, copy)))
        .filter_map(|(id, copy)| {
            if copy.location != exile || !matches!(copy.role, ObjectRole::ZoneCard) {
                return None;
            }
            let card = copy.representation.card_like()?;
            if card.face.cast_method != Some(PREPARED_COPY) {
                return None;
            }
            let source = copy.designations.iter().find_map(|designation| {
                if designation.kind == PREPARED_SOURCE_DESIGNATION
                    && let TypedValue::Object(reference) = &designation.value
                {
                    return match reference {
                        ObjectReference::Live(source) => Some(*source),
                        ObjectReference::LastKnown(id) => {
                            state.last_known.get(*id).map(|snapshot| snapshot.object.id)
                        }
                    };
                }
                None
            });
            let still_prepared = source
                .and_then(|source| state.objects().get(source))
                .is_some_and(|permanent| {
                    matches!(&permanent.role, ObjectRole::Permanent(status) if !status.phased_out)
                        && permanent
                            .designations
                            .iter()
                            .any(|designation| designation.kind == PREPARED_DESIGNATION)
                });
            (!still_prepared).then_some(ZoneChangeRequest::retire(id))
        })
        .collect()
}

impl MagicEngine {
    /// The exact exile copy linked to a prepared permanent, if it still exists.
    #[must_use]
    pub fn prepared_spell_copy(&self, source: ObjectId) -> Option<ObjectId> {
        self.state.active_objects().find_map(|(copy, value)| {
            (value.location == self.location(ZoneKind::Exile, None)
                && linked_source(self.rules_query(), copy) == Some(source)
                && self.state.objects().get(source).is_some_and(|permanent| {
                    permanent
                        .designations
                        .iter()
                        .any(|designation| designation.kind == PREPARED_DESIGNATION)
                }))
            .then_some(copy)
        })
    }
}

#[cfg(test)]
#[path = "prepared_tests.rs"]
pub(in crate::game) mod tests;
