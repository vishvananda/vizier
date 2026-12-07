//! Prepared's public designation is backed by one exact frozen source and copy.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::prepared::{PREPARATION_RULE, PREPARED_COPY, prepare_definition};
use crate::state::{
    CardSubstrate, DesignationState, Duration, FaceOrientation, ObjectReference, ObjectRole,
    PREPARED_DESIGNATION, PREPARED_SOURCE_DESIGNATION, RulesSource, TypedValue, VirtualObjectKind,
    ZoneKind,
};
use crate::{MagicEngine, SimulationError};
use std::collections::BTreeMap;
use vizier_content_magic::Layout;

pub(super) fn validate(engine: &MagicEngine) -> Result<(), SimulationError> {
    let query = engine.rules_query();
    let mut linked = BTreeMap::new();
    for (_, copy) in engine.state.active_objects() {
        let source_records = copy
            .designations
            .iter()
            .filter(|value| value.kind == PREPARED_SOURCE_DESIGNATION)
            .collect::<Vec<_>>();
        let marker = copy
            .representation
            .card_like()
            .is_some_and(|card| card.face.cast_method == Some(PREPARED_COPY));
        if source_records.is_empty() && !marker {
            continue;
        }
        let [record] = source_records.as_slice() else {
            return invalid();
        };
        if !preparation_record(record) {
            return invalid();
        }
        let TypedValue::Object(ObjectReference::LastKnown(source)) = record.value else {
            return invalid();
        };
        let source = engine
            .state
            .last_known
            .get(source)
            .ok_or(SimulationError::InvalidObservation)?;
        let card = copy
            .representation
            .card_like()
            .ok_or(SimulationError::InvalidObservation)?;
        let CardSubstrate::Virtual {
            definition,
            owner,
            kind: VirtualObjectKind::SpellCopy,
            ..
        } = card.substrate
        else {
            return invalid();
        };
        let profile =
            prepare_definition(query, &source.object).ok_or(SimulationError::InvalidObservation)?;
        let (Layout::Prepare, [_, face]) = (profile.layout, profile.faces.as_slice()) else {
            return invalid();
        };
        if !marker
            || copy.location != engine.location(ZoneKind::Exile, None)
            || !matches!(copy.role, ObjectRole::ZoneCard)
            || definition != profile.id
            || card.face.face != *face
            || card.face.face_down.is_some()
            || card.face.orientation != FaceOrientation::Normal
            || card.copy.is_some()
            || source.characteristics.controller != Some(owner)
            || !matches!(source.object.role, ObjectRole::Permanent(_))
            || source.object.location != engine.location(ZoneKind::Battlefield, None)
        {
            return invalid();
        }
        let source = query
            .object(source.object.id)
            .ok_or(SimulationError::InvalidObservation)?;
        if !matches!(&source.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            || !source
                .designations
                .iter()
                .any(|value| value.kind == PREPARED_DESIGNATION)
        {
            return invalid();
        }
        if linked.insert(source.id, copy.id).is_some() {
            return invalid();
        }
    }
    for (_, source) in engine.state.active_objects() {
        let records = source
            .designations
            .iter()
            .filter(|value| value.kind == PREPARED_DESIGNATION)
            .collect::<Vec<_>>();
        if records.is_empty() {
            continue;
        }
        let [record] = records.as_slice() else {
            return invalid();
        };
        if !preparation_record(record)
            || record.value != TypedValue::Bool(true)
            || source.location != engine.location(ZoneKind::Battlefield, None)
        {
            return invalid();
        }
        let ObjectRole::Permanent(permanent) = &source.role else {
            return invalid();
        };
        if linked.contains_key(&source.id) == permanent.phased_out {
            return invalid();
        }
    }
    Ok(())
}

fn preparation_record(record: &DesignationState) -> bool {
    record.slot == 0
        && record.duration == Duration::Permanent
        && record.source == RulesSource::Rule(PREPARATION_RULE)
}

fn invalid() -> Result<(), SimulationError> {
    Err(SimulationError::InvalidObservation)
}
