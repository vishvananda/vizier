//! Bind a counter rider to the exact shield created by its linked activation.

use vizier_content_magic::{AbilityDefinition, regeneration_shield_rider};
use vizier_core::{EventSeq, ObjectId};

use super::query::RulesQuery;
use super::triggers::ObservedTrigger;
use crate::EngineFault;
use crate::state::{
    EffectKind, EffectState, ObjectReference, ObjectRole, REGENERATION_DESTROY_PREDICATE,
    REGENERATION_REPLACEMENT_CLASS, RulesSource, StackAbilityKind, TargetRef, TypedValue,
    regeneration_receipt::rider,
};

pub(super) fn attach_rider(
    query: RulesQuery<'_>,
    effect: &mut EffectState,
) -> Result<(), EngineFault> {
    let [TypedValue::Object(target)] = effect.captured.as_slice() else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    if let Some(ability) = linked_rider(query, effect, target) {
        effect
            .captured
            .push(TypedValue::AbilityDefinition(ability.id));
    } else if expected_control_rider(query, effect) {
        // Never quietly downgrade a declared linked rider to an ordinary shield.
        return Err(EngineFault::InvalidResolutionEffect);
    }
    Ok(())
}

fn expected_control_rider(query: RulesQuery<'_>, effect: &EffectState) -> bool {
    // Program IDs are allocated per ability by the catalog builder. Read the
    // producer independently of the supplied source: otherwise a forged root
    // could erase both its child receipt and its source to look ordinary.
    let catalog = query.pack.catalog();
    catalog.abilities.iter().any(|ability| {
        ability.programs.resolution == Some(effect.program)
            && regeneration_shield_rider::linked_control(catalog, ability).is_some()
    })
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
    if declared.is_none() && expected_control_rider(query, effect) {
        return false;
    }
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
    let (source, captured) =
        if regeneration_shield_rider::is_control_child(query.pack.catalog(), definition) {
            let RulesSource::Object(source) = &before.source else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            (source.clone(), vec![TypedValue::Object(target.clone())])
        } else {
            (target.clone(), Vec::new())
        };
    observed.push(ObservedTrigger {
        address: query.address(),
        ability: definition.clone(),
        source,
        controller: before
            .controller
            .ok_or(EngineFault::InvalidResolutionEffect)?,
        caused_by,
        captured,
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
    let object = query.reference_object(activation)?;
    let catalog = query.pack.catalog();
    match &object.role {
        ObjectRole::StackAbility(stack) => {
            if !same_source_occurrence(query, &stack.source, target)
                || effect.controller != Some(stack.controller)
                || effect.program != stack.program
                || stack.kind != StackAbilityKind::Activated
            {
                return None;
            }
            let definition = catalog.ability(stack.definition)?;
            if definition.programs.resolution != Some(effect.program) {
                return None;
            }
            regeneration_shield_rider::linked(catalog, definition).map(|(child, _)| child)
        }
        ObjectRole::Spell(spell) => {
            if effect.controller != Some(spell.controller) || effect.program != spell.program {
                return None;
            }
            let [group] = spell.choices.target_groups.as_slice() else {
                return None;
            };
            let [TargetRef::Object(selected)] = group.targets.as_slice() else {
                return None;
            };
            if !same_source_occurrence(query, &ObjectReference::Live(*selected), target) {
                return None;
            }
            let definition = object.representation.card_like()?.card_definition()?;
            query.pack.abilities(definition).iter().find_map(|ability| {
                if ability.programs.resolution != Some(effect.program) {
                    return None;
                }
                regeneration_shield_rider::linked_control(catalog, ability)
            })
        }
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => None,
    }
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
