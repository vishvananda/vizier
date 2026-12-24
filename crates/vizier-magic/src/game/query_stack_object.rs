//! Whether an object on the stack is a legal target of one predicate over
//! spells and abilities (rules 112.1, 113.7 and 115.1).
//!
//! Work: linear in the targets of the object, and one reading of the shared
//! predicate.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{SoleTarget, StackController, StackKinds, StackObjectTarget};
use vizier_core::{ObjectId, PlayerId};

use super::{RulesQuery, object_card_has_type, target_helpers};
use crate::state::{ObjectReference, ObjectRole, StackAbilityKind, TargetRef};

/// `source`, `source_controller` and the player of the event are those of the
/// ability that targets.
pub(super) fn matches(
    engine: RulesQuery<'_>,
    (source, source_controller, event_player): (&ObjectReference, PlayerId, Option<PlayerId>),
    object: ObjectId,
    filter: &StackObjectTarget,
) -> bool {
    let Some(value) = engine.object(object) else {
        return false;
    };
    let (kind, controller, choices, ability_source) = match &value.role {
        ObjectRole::Spell(spell) => (StackKinds::SPELL, spell.controller, &spell.choices, None),
        ObjectRole::StackAbility(ability) => {
            let kind = match ability.kind {
                StackAbilityKind::Activated => StackKinds::ACTIVATED,
                StackAbilityKind::Triggered { .. }
                | StackAbilityKind::ReflexiveTriggered { .. } => StackKinds::TRIGGERED,
            };
            (
                kind,
                ability.controller,
                &ability.choices,
                Some(&ability.source),
            )
        }
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return false,
    };
    let matches_controller = match filter.controller {
        None => true,
        Some(StackController::You) => controller == source_controller,
        Some(StackController::NotYou) => controller != source_controller,
        Some(StackController::Opponent) => {
            engine.players_are_opponents(source_controller, controller)
        }
    };
    let typed = match ability_source {
        None => {
            filter.spell_types.is_empty()
                || filter
                    .spell_types
                    .iter()
                    .any(|card_type| object_card_has_type(engine, object, Some(*card_type)))
        }
        Some(ability_source) => {
            filter.source_types.is_empty()
                || target_helpers::reference_characteristics(engine, ability_source).is_some_and(
                    |characteristics| {
                        filter.source_types.iter().any(|card_type| {
                            characteristics.type_line.card_types.contains(card_type)
                        })
                    },
                )
        }
    };
    filter.kinds.contains(kind)
        && matches_controller
        && typed
        && filter
            .sole
            .is_none_or(|sole| sole_matches(engine, source, choices, sole))
        && filter.matching.as_ref().is_none_or(|matching| {
            super::bound_predicate_holds_for_event(
                engine,
                source_controller,
                event_player,
                Some(source),
                &ObjectReference::Live(object),
                (&matching.predicate, &matching.inputs),
                &super::super::text_words::substitutions(engine, source),
            )
        })
}

fn sole_matches(
    engine: RulesQuery<'_>,
    source: &ObjectReference,
    choices: &crate::state::StackChoices,
    sole: SoleTarget,
) -> bool {
    let mut targets = choices.targets();
    let Some(first) = targets.next() else {
        return false;
    };
    // "With a single target" counts the targets.
    if sole == SoleTarget::Any {
        return targets.next().is_none();
    }
    // "Targets only" admits one object or player in several places.
    if !targets.all(|target| target == first) {
        return false;
    }
    let permanent = |object: ObjectId| {
        engine
            .object(object)
            .is_some_and(|state| matches!(state.role, ObjectRole::Permanent(_)))
    };
    match (sole, first) {
        (SoleTarget::Source, TargetRef::Object(object)) => engine
            .reference_object(source)
            .is_some_and(|source| source.id == *object),
        (SoleTarget::Any, _)
        | (SoleTarget::Player | SoleTarget::PermanentOrPlayer, TargetRef::Player(_)) => true,
        (SoleTarget::PermanentOrPlayer, TargetRef::Object(object)) => permanent(*object),
        (SoleTarget::Creature, TargetRef::Object(object)) => engine
            .pack
            .creature_type()
            .is_some_and(|kind| target_helpers::permanent_type_matches(engine, *object, &[kind])),
        (SoleTarget::Source | SoleTarget::Creature, TargetRef::Player(_))
        | (SoleTarget::Player, TargetRef::Object(_))
        | (
            SoleTarget::Source
            | SoleTarget::Player
            | SoleTarget::Creature
            | SoleTarget::PermanentOrPlayer,
            TargetRef::Team(_),
        ) => false,
    }
}
