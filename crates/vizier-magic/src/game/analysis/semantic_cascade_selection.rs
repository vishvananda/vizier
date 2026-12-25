//! Cascade's recorded exile prefix is a public resolving selection.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::MagicEngine;
use crate::state::{ObjectReference, ObjectRole, StackAbilityKind, StackAbilityState, ZoneKind};
use vizier_content_magic::{AbilityZone, TriggerEventKind, TriggerSubject};
use vizier_rules::{ActionKind, Operation};

pub(in crate::game::analysis) fn public_object_selection(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
) -> bool {
    engine
        .rules_query()
        .resolution_object(object)
        .is_some_and(|state| match &state.role {
            ObjectRole::StackAbility(ability) => {
                public_trigger_selection(engine, ability)
                    || public_activation_selection(engine, ability)
            }
            ObjectRole::Spell(spell) => {
                // Ordinary spells have no recorded exile prefix. Refuse those
                // before searching the catalog for a discover producer.
                public_exile_prefix(engine, object, &spell.choices)
                    && engine.pack.catalog().abilities.iter().any(|definition| {
                        definition.programs.resolution == Some(spell.program)
                            && vizier_content_magic::is_discover_procedure(
                                engine.pack.catalog(),
                                definition,
                            )
                    })
            }
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => false,
        })
}

pub(in crate::game::analysis) fn public_activation_selection(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> bool {
    let Some(object) = engine.active_flow().stack.live_resolving() else {
        return false;
    };
    ability.kind == StackAbilityKind::Activated
        && engine.rules_query().resolution_object(object).is_some_and(
            |state| matches!(&state.role, ObjectRole::StackAbility(actual) if actual.as_ref() == ability),
        )
        && engine
            .pack
            .catalog()
            .ability(ability.definition)
            .is_some_and(|definition| {
                definition.programs.resolution == Some(ability.program)
                    && vizier_content_magic::is_discover_procedure(engine.pack.catalog(), definition)
            })
        && public_exile_prefix(engine, object, &ability.choices)
}

pub(in crate::game::analysis) fn public_trigger_selection(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> bool {
    let Some(object) = engine.active_flow().stack.live_resolving() else {
        return false;
    };
    let query = engine.rules_query();
    let exact_ability = query
        .resolution_object(object)
        .is_some_and(|state| match &state.role {
            ObjectRole::StackAbility(actual) => actual.as_ref() == ability,
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::Spell(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => false,
        });
    let triggered = match ability.kind {
        StackAbilityKind::Triggered { .. } => true,
        StackAbilityKind::Activated | StackAbilityKind::ReflexiveTriggered { .. } => false,
    };
    if !exact_ability
        || !triggered
        || ability.choices.ordered_objects.is_empty()
        || ability.choices.ordered_objects.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS
        || crate::game::cascade::current_candidates(engine, object).is_none()
    {
        return false;
    }
    let catalog = engine.card_pack().catalog();
    let Some(definition) = catalog.ability(ability.definition) else {
        return false;
    };
    if definition.programs.resolution == Some(ability.program)
        && catalog.program(ability.program).is_some_and(|program| {
            vizier_content_magic::is_computed_discover_program(program)
                || vizier_content_magic::is_staged_discover_program(program)
        })
    {
        return public_exile_prefix(engine, object, &ability.choices);
    }
    let mut source = ability.source.clone();
    if query.resume_information_reference(&mut source).is_none() {
        return false;
    }
    match ability.captured.as_slice() {
        [crate::state::TypedValue::Object(captured), extra @ ..]
            if extra.is_empty()
                || (matches!(extra, [crate::state::TypedValue::Player(caster), crate::state::TypedValue::Integer(value)] if value.get() == 1 && *caster == ability.controller)
                    && definition.trigger.as_ref().is_some_and(|trigger| {
                        trigger.captures
                            == [vizier_content_magic::TriggerCapture::SourceCastFromHand]
                    })
                    && catalog
                        .program(ability.program)
                        .is_some_and(vizier_content_magic::energy_cast::is_procedure)) =>
        {
            let mut captured = captured.clone();
            if query.resume_information_reference(&mut captured).is_none() || captured != source {
                return false;
            }
        }
        _ => return false,
    }
    let producer = definition.programs.resolution == Some(ability.program)
        && definition
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.subject == TriggerSubject::Source)
        && catalog.program(ability.program).is_some_and(|program| {
            (definition.active_zones.zones == [AbilityZone::Stack]
                && definition
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.event == TriggerEventKind::SpellCast)
                && matches!(program.operations.as_slice(), [Operation::ApplyAction {
                    kind: ActionKind::Cascade, inputs, continuation_slot: Some(0),
                    item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                }, Operation::Return] if inputs.is_empty()))
                || (definition
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.event == TriggerEventKind::ZoneChange)
                    && (vizier_content_magic::discover_limit(program).is_some()
                        || vizier_content_magic::energy_cast::is_procedure(program)))
        });
    producer && public_exile_prefix(engine, object, &ability.choices)
}

fn public_exile_prefix(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    choices: &crate::state::StackChoices,
) -> bool {
    if choices.ordered_objects.is_empty()
        || choices.ordered_objects.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS
        || crate::game::cascade::current_candidates(engine, object).is_none()
    {
        return false;
    }
    let query = engine.rules_query();
    let exile = engine.location(ZoneKind::Exile, None);
    choices
        .ordered_objects
        .iter()
        .enumerate()
        .all(|(index, reference)| {
            if choices.ordered_objects[..index].contains(reference) {
                return false;
            }
            match reference {
                ObjectReference::Live(object) => query.object(*object).is_some_and(|state| {
                    state.location == exile
                        && state
                            .representation
                            .card_like()
                            .is_some_and(|card| card.face.face_down.is_none())
                }),
                ObjectReference::LastKnown(_) => false,
            }
        })
}
