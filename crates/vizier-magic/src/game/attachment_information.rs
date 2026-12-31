//! Freeze attachment information through explicit, recipient-visible snapshot references.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::EngineFault;
use crate::state::{
    CharacteristicRules, DesignationKindId, DesignationOccurrenceId, DesignationState, Duration,
    LastKnownId, MagicEventKind, MagicState, ObjectReference, ObjectRole, RelationEndpoint,
    RelationKind, RuleTag, RulesSource, TypedValue,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::DefinitionCatalog;

pub(in crate::game) const INFORMATION: DesignationKindId = DesignationKindId(270_248);
pub(in crate::game) const RULE: RuleTag = RuleTag(701_006_248);

pub(super) fn captures(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    requests: &[crate::state::ZoneChangeRequest],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if !pack.has_attachment_information() {
        return Ok(Vec::new());
    }
    let catalog = pack.catalog();
    let mut hosts = BTreeMap::new();
    let mut related = BTreeSet::new();
    for request in requests {
        let current_needs_information =
            crate::state::derive_characteristics_shared(state, catalog, rules, request.object)
                .is_ok_and(|current| current.abilities.iter().any(|id| owns(catalog, *id)));
        let pending_needs_information = state.instances.iter().any(|(_, game)| {
            game.flows.iter().any(|(_, flow)| {
                game.regions.get(flow.stack.region).is_some_and(|region| {
                    region.loose_objects.iter().any(|id| {
                        state.objects().get(*id).is_some_and(|object| {
                            matches!(&object.role, ObjectRole::StackAbility(ability)
                                if ability.source == ObjectReference::Live(request.object) && owns(catalog, ability.definition))
                        })
                    })
                }) || flow.pending_triggers.iter().any(|trigger| {
                    matches!(&trigger.origin, crate::state::PendingTriggerOrigin::Card { source, ability, .. }
                        if *source == ObjectReference::Live(request.object) && owns(catalog, *ability))
                })
            })
        });
        if !current_needs_information && !pending_needs_information {
            continue;
        }
        let attachments = crate::state::relation_snapshots(state, request.object)
            .into_iter()
            .filter_map(|relation| {
                if relation.kind == RelationKind::Attachment
                    && relation.to == RelationEndpoint::Object(request.object)
                    && let RelationEndpoint::Object(attachment) = relation.from
                {
                    Some(attachment)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        related.extend(attachments.iter().copied());
        hosts.insert(request.object, attachments);
    }
    let mut events = Vec::new();
    let mut snapshots = BTreeMap::new();
    for (offset, object) in related.into_iter().enumerate() {
        let information = state
            .objects()
            .get(object)
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        let id = state
            .last_known
            .len()
            .checked_add(offset)
            .and_then(|id| u32::try_from(id).ok())
            .ok_or(EngineFault::EffectIdentity)?;
        let snapshot = crate::state::capture_object_information(
            state,
            catalog,
            rules,
            information,
            state.next_event,
            LastKnownId::from_index(id),
        )
        .map_err(|_| EngineFault::InvalidResolutionEffect)?;
        snapshots.insert(object, snapshot.id);
        events.push(MagicEventKind::ObjectInformationCaptured(Box::new(
            snapshot,
        )));
    }
    for (host, attachments) in hosts {
        let object = state
            .objects()
            .get(host)
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        let mut after = object
            .designations
            .iter()
            .filter(|record| record.kind != INFORMATION)
            .cloned()
            .collect::<Vec<_>>();
        let values = std::iter::once(TypedValue::Bool(true)).chain(
            attachments
                .iter()
                .map(|id| TypedValue::Object(ObjectReference::LastKnown(snapshots[id]))),
        );
        let first_id = object
            .designations
            .iter()
            .map(|value| value.id.0)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(EngineFault::EffectIdentity)?
            .max(state.next_transaction.0);
        for (slot, value) in values.enumerate() {
            after.push(DesignationState {
                id: DesignationOccurrenceId(
                    first_id
                        .checked_add(u64::try_from(slot).map_err(|_| EngineFault::EffectIdentity)?)
                        .ok_or(EngineFault::EffectIdentity)?,
                ),
                kind: INFORMATION,
                slot: u16::try_from(slot).map_err(|_| EngineFault::InvalidResolutionEffect)?,
                value,
                source: RulesSource::Rule(RULE),
                created_at: state.next_timestamp,
                duration: Duration::Permanent,
            });
        }
        events.push(MagicEventKind::ObjectDesignationsChanged {
            object: host,
            before: object.designations.clone(),
            after: after.into(),
        });
    }
    Ok(events)
}

pub(super) fn for_snapshot(
    engine: &super::MagicEngine,
    last: &crate::state::LastKnownState,
) -> Result<Vec<LastKnownId>, EngineFault> {
    if last
        .object
        .designations
        .iter()
        .any(|value| value.kind == INFORMATION)
    {
        return snapshots(&last.object.designations);
    }
    // Phasing already records each member of the attachment closure separately.
    // Its live objects retain explicit links to those last-available snapshots.
    let query = engine.rules_query();
    if !query.object(last.object.id).is_some_and(
        |object| matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out),
    ) || query.information_reference(&ObjectReference::Live(last.object.id))
        != Some(ObjectReference::LastKnown(last.id))
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    last.relations
        .iter()
        .filter_map(|relation| {
            if relation.kind != RelationKind::Attachment
                || relation.to != RelationEndpoint::Object(last.object.id)
            {
                return None;
            }
            let RelationEndpoint::Object(attachment) = relation.from else {
                return None;
            };
            Some(
                match query.information_reference(&ObjectReference::Live(attachment)) {
                    Some(ObjectReference::LastKnown(id)) => Ok(id),
                    Some(ObjectReference::Live(_)) | None => {
                        Err(EngineFault::InvalidResolutionEffect)
                    }
                },
            )
        })
        .collect()
}

pub(super) fn snapshots(values: &[DesignationState]) -> Result<Vec<LastKnownId>, EngineFault> {
    let mut records = values.iter().filter(|value| value.kind == INFORMATION);
    let Some(marker) = records.next() else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    if marker.slot != 0 || marker.value != TypedValue::Bool(true) || !valid_record(marker) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let mut seen = BTreeSet::new();
    records
        .enumerate()
        .map(|(index, value)| {
            if usize::from(value.slot) != index + 1 || !valid_record(value) {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            match value.value {
                TypedValue::Object(ObjectReference::LastKnown(id)) => {
                    if seen.insert(id) {
                        Ok(id)
                    } else {
                        Err(EngineFault::InvalidResolutionEffect)
                    }
                }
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
                | TypedValue::Rule(_) => Err(EngineFault::InvalidResolutionEffect),
            }
        })
        .collect()
}

pub(in crate::game) fn valid_record(value: &DesignationState) -> bool {
    value.kind == INFORMATION
        && value.duration == Duration::Permanent
        && value.source == RulesSource::Rule(RULE)
        && match &value.value {
            TypedValue::Bool(true) => value.slot == 0,
            TypedValue::Object(ObjectReference::LastKnown(_)) => value.slot != 0,
            TypedValue::Bool(false)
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
            | TypedValue::Rule(_) => false,
        }
}

fn owns(catalog: &DefinitionCatalog, ability: vizier_content_magic::AbilityDefId) -> bool {
    catalog
        .ability(ability)
        .and_then(|ability| ability.programs.resolution)
        .and_then(|id| catalog.program(id))
        .and_then(vizier_content_magic::attachment_counter_token::parameters)
        .is_some()
}
