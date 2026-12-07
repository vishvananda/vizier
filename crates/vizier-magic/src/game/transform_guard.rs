//! CR 701.27/701.28: a source ability cannot turn its source twice after stacking.
use super::{EngineFault, query::RulesQuery};
use crate::state::{
    DesignationOccurrenceId, DesignationState, Duration, MagicEventKind, ObjectReference,
    ObjectRole, RuleTag, RulesSource, TRANSFORMED_AT_DESIGNATION, TargetRef, TypedValue,
};
use vizier_core::ObjectId;

pub(super) const RULE: RuleTag = RuleTag(701_028);

pub(super) fn can_transform(
    query: RulesQuery<'_>,
    target: &TargetRef,
) -> Result<bool, EngineFault> {
    let TargetRef::Object(object) = target else {
        return Ok(false);
    };
    let Some(state) = query.object(*object) else {
        return Ok(false);
    };
    // Planning the first effect precedes the resolving-marker mutation. In
    // that phase the top stack object is the selected resolution; later chunks
    // use its explicit reference, including a retained last-known incarnation.
    let resolving = query.active_flow().stack.resolving.as_ref();
    let stack = resolving
        .and_then(|reference| query.reference_object(reference))
        .or_else(|| {
            resolving
                .is_none()
                .then(|| query.stack_objects().last().copied())
                .flatten()
                .and_then(|id| query.resolution_object(id))
        });
    if let Some(stack) = stack
        && let ObjectRole::StackAbility(ability) = &stack.role
        && ability.source == ObjectReference::Live(*object)
        && state.designations.iter().any(|value| {
            value.kind == TRANSFORMED_AT_DESIGNATION && value.created_at > stack.created_at
        })
    {
        return Ok(false);
    }
    let mut planned = Vec::new();
    super::transform::push_mutation(query, target, &mut planned)?;
    Ok(planned
        .iter()
        .any(|event| matches!(event, MagicEventKind::FaceStateChanged { .. })))
}

pub(super) fn stamp(
    query: RulesQuery<'_>,
    object: ObjectId,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let state = query.object(object).ok_or(EngineFault::StackObject)?;
    let before = mutations
        .iter()
        .rev()
        .find_map(|event| match event {
            MagicEventKind::ObjectDesignationsChanged {
                object: changed,
                after,
                ..
            } if *changed == object => Some(after.clone()),
            _ => None,
        })
        .unwrap_or_else(|| state.designations.clone());
    let mut after = before.clone();
    after.retain(|value| value.kind != TRANSFORMED_AT_DESIGNATION);
    let mut id = DesignationOccurrenceId(query.next_transaction().0);
    while after.iter().any(|value| value.id == id) {
        id.0 = id.0.wrapping_add(1);
    }
    after.push(DesignationState {
        id,
        kind: TRANSFORMED_AT_DESIGNATION,
        slot: 0,
        value: TypedValue::Bool(true),
        source: RulesSource::Rule(RULE),
        created_at: query.next_timestamp(),
        duration: Duration::Permanent,
    });
    mutations.push(MagicEventKind::ObjectDesignationsChanged {
        object,
        before,
        after,
    });
    Ok(())
}
