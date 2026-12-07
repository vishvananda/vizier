//! Craft resolution returns the exact card exiled to pay this activation,
//! attaching public material links before the new incarnation enters.
use super::{EngineFault, core_action_plan::CoreActionSource, query::RulesQuery};
use crate::state::{
    DesignationOccurrenceId, DesignationState, Duration, ObjectReference, ObjectRole, RuleTag,
    RulesSource, TypedValue, ZoneChangeRequest, ZoneKind,
};
use vizier_core::ObjectId;

fn exiled_successor(query: RulesQuery<'_>, reference: &ObjectReference) -> Option<ObjectId> {
    let ObjectReference::LastKnown(known) = reference else {
        return None;
    };
    let snapshot = query.last_known(*known)?;
    let successor = vizier_engine::transition::successor_id(snapshot.object.id).ok()?;
    let object = query.object(successor)?;
    (object.location == query.location(ZoneKind::Exile, None) && !object.is_token())
        .then_some(successor)
}

pub(super) fn return_request(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    paid_source: &ObjectReference,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let Some(exiled) = exiled_successor(query, paid_source) else {
        return Ok(None);
    };
    let Some(owner) = query.owner(exiled) else {
        return Ok(None);
    };
    let Some(mut request) = super::exile_return_transformed::return_request(query, exiled, owner)?
    else {
        return Ok(None);
    };
    let Some(stack) = query.reference_object(&source.stack_object) else {
        return Err(EngineFault::AbilityDefinition);
    };
    let ObjectRole::StackAbility(ability) = &stack.role else {
        return Err(EngineFault::AbilityDefinition);
    };
    if &ability.source != paid_source {
        return Err(EngineFault::AbilityDefinition);
    }
    for (index, material) in ability.choices.ordered_objects.iter().enumerate() {
        if let Some(material) = exiled_successor(query, material) {
            request.entering_designations.push(DesignationState {
                id: DesignationOccurrenceId(
                    query
                        .next_transaction()
                        .0
                        .checked_add(
                            u64::try_from(index).map_err(|_| EngineFault::AbilityDefinition)?,
                        )
                        .ok_or(EngineFault::AbilityDefinition)?,
                ),
                kind: crate::state::craft::MATERIAL_DESIGNATION,
                slot: u16::try_from(index).map_err(|_| EngineFault::AbilityDefinition)?,
                value: TypedValue::Object(ObjectReference::Live(material)),
                source: RulesSource::Rule(RuleTag(702_167)),
                created_at: query.next_timestamp(),
                duration: Duration::Permanent,
            });
        }
    }
    Ok(Some(request))
}

#[cfg(test)]
#[path = "craft_tests.rs"]
pub(in crate::game) mod tests;
