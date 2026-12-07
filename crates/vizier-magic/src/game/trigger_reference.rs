//! Keeps observed-but-not-yet-materialized triggers aligned with zone changes.

use super::query::RulesQuery;
use vizier_content_magic::{CardDefId, TriggerPlayer};
use vizier_core::PlayerId;

use crate::state::{
    ObjectReference, ObjectRole, ObjectState, StackAbilityState, TypedValue, ZoneChangeBatch,
};

pub(super) fn card_definition(object: &ObjectState) -> Option<CardDefId> {
    object.representation.card_like()?.card_definition()
}

pub(super) fn object_controller(object: &ObjectState) -> Option<PlayerId> {
    match &object.role {
        ObjectRole::Permanent(value) => Some(value.base_controller),
        ObjectRole::Spell(value) => Some(value.controller),
        ObjectRole::StackAbility(value) => Some(value.controller),
        ObjectRole::InherentAbility(ability) => Some(ability.controller),
        ObjectRole::Emblem { controller } => Some(*controller),
        ObjectRole::ZoneCard => None,
    }
}

pub(super) fn resolution_trigger_player<'a>(
    engine: impl Into<RulesQuery<'a>>,
    ability: &StackAbilityState,
    payer_relation: TriggerPlayer,
) -> Option<PlayerId> {
    let engine = engine.into();
    match payer_relation {
        TriggerPlayer::AbilityController => Some(ability.controller),
        TriggerPlayer::OpponentOfAbilityController => engine
            .participating_players()
            .into_iter()
            .find(|player| engine.players_are_opponents(ability.controller, *player)),
        TriggerPlayer::FirstWillingOpponent => {
            super::resolution_payment_stage::opponent_payers(engine, ability.controller).next()
        }
        TriggerPlayer::ActivePlayer | TriggerPlayer::AnyPlayer => ability
            .captured
            .iter()
            .find_map(|value| match value {
                TypedValue::Player(captured_player) => Some(*captured_player),
                _ => None,
            })
            .or_else(|| engine.active_player()),
        TriggerPlayer::DefendingPlayer => ability.captured.iter().find_map(|value| match value {
            TypedValue::Player(captured_player) => Some(*captured_player),
            _ => None,
        }),
        TriggerPlayer::EventActor => {
            let definition = engine.pack.catalog().ability(ability.definition)?;
            let [TypedValue::Player(player)] = ability.captured.as_slice() else {
                return None;
            };
            vizier_content_magic::land_entry_counter_choice::ability_amount(
                engine.pack.catalog(),
                definition,
            )?;
            engine.player(*player).map(|_| *player)
        }
        TriggerPlayer::SubjectController
            if engine
                .pack
                .catalog()
                .ability(ability.definition)
                .and_then(|definition| definition.trigger.as_ref())
                .is_some_and(|trigger| {
                    trigger.captures == [vizier_content_magic::TriggerCapture::SpellCaster]
                }) =>
        {
            let [TypedValue::Player(player)] = ability.captured.as_slice() else {
                return None;
            };
            engine.player(*player).map(|_| *player)
        }
        TriggerPlayer::SubjectController => ability
            .captured
            .iter()
            .find_map(|value| match value {
                TypedValue::Object(reference) => reference_controller(engine, reference),
                _ => None,
            })
            .or_else(|| match ability.source {
                ObjectReference::Live(source) => engine
                    .attached_object(source)
                    .and_then(|object| engine.controller(object)),
                ObjectReference::LastKnown(_) => None,
            }),
        TriggerPlayer::TargetOwner { target_group } => engine
            .pack
            .catalog()
            .ability(ability.definition)
            .and_then(|definition| {
                definition.resolution_objects.iter().position(|object| {
                    *object
                        == vizier_content_magic::ResolutionObjectDefinition::TargetGroup(
                            target_group,
                        )
                })
            })
            .and_then(|index| ability.captured.get(index))
            .and_then(|value| match value {
                TypedValue::Object(reference) => engine.reference_owner(reference),
                _ => None,
            }),
        TriggerPlayer::TargetPlayer { target_group } => {
            let player = selected_target_player(&ability.choices, target_group)?;
            engine.player(player).map(|_| player)
        }
    }
}

/// The single player chosen for a one-based player target group.
pub(super) fn selected_target_player(
    choices: &crate::state::StackChoices,
    target_group: u16,
) -> Option<PlayerId> {
    let group = choices
        .target_groups
        .iter()
        .find(|selected| selected.restriction.0 == u32::from(target_group))?;
    let [crate::state::TargetRef::Player(player)] = group.targets.as_slice() else {
        return None;
    };
    Some(*player)
}

pub(super) fn reference_controller<'a>(
    engine: impl Into<RulesQuery<'a>>,
    reference: &ObjectReference,
) -> Option<PlayerId> {
    let engine = engine.into();
    match reference {
        ObjectReference::Live(object) => engine.controller(*object),
        ObjectReference::LastKnown(last_known) => engine
            .last_known(*last_known)
            .and_then(|state| state.characteristics.controller),
    }
}

pub(super) fn update_observed(
    observed: &mut [super::triggers::ObservedTrigger],
    batch: &ZoneChangeBatch,
) {
    for transition in &batch.transitions {
        for trigger in &mut *observed {
            // CR 400.7: this source-relative instruction follows one departure
            // during the triggering event/SBA batch, never a later incarnation.
            if trigger.ability.trigger.as_ref().is_some_and(|definition| {
                definition.captures
                    == [vizier_content_magic::TriggerCapture::SourceZoneChangeSuccessor]
            }) && trigger.source == ObjectReference::Live(transition.old_object)
                && let [TypedValue::Object(reference)] = trigger.captured.as_mut_slice()
                && *reference == ObjectReference::Live(transition.old_object)
                && let [successor] = transition.successors.as_slice()
            {
                *reference = ObjectReference::Live(successor.object.id);
            }
            update_reference(
                &mut trigger.source,
                transition.old_object,
                transition.last_known.id,
            );
            for value in &mut trigger.captured {
                if let TypedValue::Object(reference) = value {
                    update_reference(reference, transition.old_object, transition.last_known.id);
                }
            }
        }
    }
}

fn update_reference(
    reference: &mut ObjectReference,
    old_object: vizier_core::ObjectId,
    last_known: crate::state::LastKnownId,
) {
    if *reference == ObjectReference::Live(old_object) {
        *reference = ObjectReference::LastKnown(last_known);
    }
}

/// Bind the immediate successor when source and subject departed simultaneously.
pub(super) fn source_departure_capture(
    query: RulesQuery<'_>,
    source: &ObjectReference,
) -> ObjectReference {
    let Some(original) = query.reference_object(source) else {
        return source.clone();
    };
    let Some(current) = query.current_reference(source) else {
        return source.clone();
    };
    if query.reference_object(&current).is_some_and(|object| {
        object.id == original.id || object.provenance.prior_object == Some(original.id)
    }) {
        current
    } else {
        source.clone()
    }
}

/// A received-damage trigger's pronoun denotes the observed incarnation,
/// regardless of subsequent attachment movement or departure.
pub(super) fn damaged_attachment(
    query: RulesQuery<'_>,
    definition: &vizier_content_magic::AbilityDefinition,
    ability: &StackAbilityState,
) -> Option<vizier_core::ObjectId> {
    let trigger = definition.trigger.as_ref()?;
    if trigger.event != vizier_content_magic::TriggerEventKind::Damage
        || trigger.subject != vizier_content_magic::TriggerSubject::DamageRecipientAttachedObject
        || trigger.object_filter.is_some()
    {
        return None;
    }
    let [TypedValue::Object(reference), TypedValue::Integer(_)] = ability.captured.as_slice()
    else {
        return None;
    };
    Some(match reference {
        ObjectReference::Live(object) => *object,
        ObjectReference::LastKnown(last_known) => query.last_known(*last_known)?.object.id,
    })
}
