//! Bind a counter rider to the exact shield created by its linked activation.

use vizier_content_magic::{AbilityDefinition, regeneration_shield_rider};
use vizier_core::{EventSeq, ObjectId};

use super::query::RulesQuery;
use super::triggers::ObservedTrigger;
use crate::EngineFault;
use crate::state::{
    EffectKind, EffectState, ObjectReference, ObjectRole, REGENERATION_DESTROY_PREDICATE,
    REGENERATION_REPLACEMENT_CLASS, RulesSource, StackAbilityKind, TypedValue,
    regeneration_receipt::rider,
};

pub(super) fn attach_rider(query: RulesQuery<'_>, effect: &mut EffectState) {
    let [TypedValue::Object(target)] = effect.captured.as_slice() else {
        return;
    };
    if let Some(ability) = linked_rider(query, effect, target) {
        effect
            .captured
            .push(TypedValue::AbilityDefinition(ability.id));
    }
}

pub(in crate::game) fn validate(query: RulesQuery<'_>, effect: &EffectState) -> bool {
    if !matches!(&effect.kind, EffectKind::Replacement(replacement)
        if replacement.predicate == Some(REGENERATION_DESTROY_PREDICATE)
            && replacement.priority == REGENERATION_REPLACEMENT_CLASS)
    {
        return true;
    }
    let Some(TypedValue::Object(target)) = effect.captured.first() else {
        return false;
    };
    let declared = rider(&effect.kind, &effect.captured).map(|(_, ability)| ability);
    linked_rider(query, effect, target).map(|linked| linked.id) == declared
}

pub(super) fn observe(
    query: RulesQuery<'_>,
    before: &EffectState,
    caused_by: EventSeq,
    observed: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let (target, ability) =
        rider(&before.kind, &before.captured).ok_or(EngineFault::InvalidResolutionEffect)?;
    let definition = linked_rider(query, before, target)
        .filter(|linked| linked.id == ability)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    observed.push(ObservedTrigger {
        address: query.address(),
        ability: definition.clone(),
        source: target.clone(),
        controller: before
            .controller
            .ok_or(EngineFault::InvalidResolutionEffect)?,
        caused_by,
        captured: Vec::new(),
    });
    Ok(())
}

fn linked_rider<'a>(
    query: RulesQuery<'a>,
    effect: &EffectState,
    target: &ObjectReference,
) -> Option<&'a AbilityDefinition> {
    let RulesSource::Object(activation) = &effect.source else {
        return None;
    };
    let ObjectRole::StackAbility(stack) = &query.reference_object(activation)?.role else {
        return None;
    };
    if !same_source_occurrence(query, &stack.source, target)
        || effect.controller != Some(stack.controller)
        || effect.program != stack.program
        || stack.kind != StackAbilityKind::Activated
    {
        return None;
    }
    let catalog = query.pack.catalog();
    let definition = catalog.ability(stack.definition)?;
    if definition.programs.resolution != Some(effect.program) {
        return None;
    }
    regeneration_shield_rider::linked(catalog, definition).map(|(child, _)| child)
}

fn same_source_occurrence(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    target: &ObjectReference,
) -> bool {
    let object_id = |reference: &ObjectReference| -> Option<ObjectId> {
        match reference {
            ObjectReference::Live(object) => Some(*object),
            ObjectReference::LastKnown(known) => query.last_known(*known).map(|row| row.object.id),
        }
    };
    // The saved activation is immutable. Its source can still name the old
    // object's live ID when the shield's capture now references that snapshot.
    source == target
        || object_id(source)
            .zip(object_id(target))
            .is_some_and(|(source, target)| source == target)
}
