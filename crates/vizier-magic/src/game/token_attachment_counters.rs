//! Resolution of tokens whose +1/+1 counter count follows attached objects.

use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::{EngineFault, MagicEngine};
use crate::state::{GameInt, MagicEventKind, ObjectReference};
use vizier_content_magic::TokenDefId;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn plan(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    sink: &mut CoreActionSink<'_>,
    definition: TokenDefId,
    controller: PlayerId,
    references: (&ObjectReference, &ObjectReference),
) -> Result<(), EngineFault> {
    if source.controller != controller {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let (attached_to, excluded) = references;
    let query = engine.rules_query();
    let host = query
        .reference_object(attached_to)
        .ok_or(EngineFault::InvalidResolutionEffect)?
        .id;
    let excluded = query.reference_object(excluded).map(|object| object.id);
    let [aura, equipment] = engine.pack.aura_equipment_subtypes();
    let count = match attached_to {
        ObjectReference::Live(_) => {
            let mut count = 0;
            for object in query.attachments(host) {
                if Some(object) == excluded || !query.object(object).is_some_and(|object| matches!(&object.role, crate::state::ObjectRole::Permanent(permanent) if !permanent.phased_out)) { continue; }
                let current = query
                    .current_characteristics_shared(object)
                    .map_err(|_| EngineFault::Characteristics)?;
                count += usize::from(
                    aura.is_some_and(|id| current.type_line.subtypes.contains(&id))
                        || equipment.is_some_and(|id| current.type_line.subtypes.contains(&id)),
                );
            }
            count
        }
        ObjectReference::LastKnown(id) => {
            let last = query
                .last_known(*id)
                .ok_or(EngineFault::InvalidResolutionEffect)?;
            let mut count = 0;
            for id in super::attachment_information::for_snapshot(engine, last)? {
                let information = query
                    .last_known(id)
                    .ok_or(EngineFault::InvalidResolutionEffect)?;
                if Some(information.object.id) == excluded {
                    continue;
                }
                if !information.relations.iter().any(|relation| {
                    relation.kind == crate::state::RelationKind::Attachment
                        && relation.from
                            == crate::state::RelationEndpoint::Object(information.object.id)
                        && relation.to == crate::state::RelationEndpoint::Object(host)
                }) {
                    return Err(EngineFault::InvalidResolutionEffect);
                }
                if !matches!(&information.object.role, crate::state::ObjectRole::Permanent(permanent) if !permanent.phased_out)
                {
                    continue;
                }
                let subtypes = &information.characteristics.type_line.subtypes;
                count += usize::from(
                    aura.is_some_and(|id| subtypes.contains(&id))
                        || equipment.is_some_and(|id| subtypes.contains(&id)),
                );
            }
            count
        }
    };

    let mut created = super::token_creation::plan_after(
        engine,
        &source.source,
        controller,
        definition,
        1,
        sink.mutations,
    )?;
    let Some(MagicEventKind::ObjectCreated { object, .. }) = created.first() else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let token = object.id;
    sink.mutations.append(&mut created);
    if count != 0 {
        let amount = i64::try_from(count).map_err(|_| EngineFault::InvalidResolutionEffect)?;
        sink.mutations.push(MagicEventKind::ObjectCounterChanged {
            object: token,
            kind: super::PLUS_ONE_PLUS_ONE_COUNTER,
            before: GameInt::ZERO,
            after: GameInt::from(amount),
            by: None,
        });
    }
    Ok(())
}

/// Capture each static granting incarnation separately from the attacking source.
pub(super) fn owns(
    engine: &MagicEngine,
    ability: &vizier_content_magic::AbilityDefinition,
) -> bool {
    ability
        .programs
        .resolution
        .and_then(|id| engine.pack.catalog().program(id))
        .and_then(vizier_content_magic::attachment_counter_token::parameters)
        .is_some()
}

pub(super) fn observe(
    engine: &MagicEngine,
    ability: &vizier_content_magic::AbilityDefinition,
    source: ObjectId,
    controller: PlayerId,
    caused_by: vizier_core::EventSeq,
) -> Result<Vec<super::triggers::ObservedTrigger>, EngineFault> {
    let mut origins = crate::state::characteristics::static_grant_sources(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        source,
        ability.id,
    )
    .map_err(|_| EngineFault::Characteristics)?;
    if origins.is_empty() {
        origins.push(source);
    }
    Ok(origins
        .into_iter()
        .map(|origin| super::triggers::ObservedTrigger {
            address: engine.state.active_flow_address(),
            ability: ability.clone(),
            source: ObjectReference::Live(source),
            controller,
            caused_by,
            captured: vec![crate::state::TypedValue::Object(ObjectReference::Live(
                origin,
            ))],
        })
        .collect())
}

#[cfg(test)]
#[path = "token_attachment_counters_tests.rs"]
pub(in crate::game) mod runtime_tests;
