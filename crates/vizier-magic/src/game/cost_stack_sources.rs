//! The cost rules that a spell states about itself while it is on the stack:
//! "As long as this spell is on the stack, ..." (rules 113.6b and 601.2f).

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityZone, decode_static_cost_modifier,
};
use vizier_core::ObjectId;

use super::MagicEngine;
use super::evaluator::StackTargets;
use crate::state::{
    ObjectReference, StackChoices, TargetRef, ZoneKind, derive_characteristics_shared,
};

pub(super) fn is_on_stack(engine: &MagicEngine, source: ObjectId) -> bool {
    engine
        .state
        .objects()
        .get(source)
        .is_some_and(|object| object.location == engine.location(ZoneKind::Stack, None))
}

/// Whether the cost rule of an ability functions from where its source is. A
/// rule that names only the stack functions there and nowhere else, and a
/// spell states no other rule from the stack.
pub(super) fn functions(ability: &AbilityDefinition, on_stack: bool) -> bool {
    let zones = &ability.active_zones.zones;
    if on_stack {
        zones.contains(&AbilityZone::Stack)
    } else {
        *zones != [AbilityZone::Stack]
    }
}

/// "Spells that target it" of a rule that a spell states about itself. The
/// targets of a spell name permanents, so a targeted spell is added only for
/// its own rule.
pub(super) fn add_targeted_source(
    engine: &MagicEngine,
    source: ObjectId,
    choices: &StackChoices,
    targets: &mut StackTargets,
) {
    if is_on_stack(engine, source)
        && choices
            .targets()
            .any(|target| *target == TargetRef::Object(source))
    {
        targets.permanents.push(ObjectReference::Live(source));
    }
}

/// Whether an ability is a cost rule that functions from the stack.
fn states_stack_rule(engine: &MagicEngine, ability: AbilityDefId) -> bool {
    let catalog = engine.pack.catalog();
    catalog.ability(ability).is_some_and(|ability| {
        ability.active_zones.zones.contains(&AbilityZone::Stack)
            && ability
                .programs
                .continuous
                .iter()
                .filter_map(|program| catalog.program(*program))
                .any(|program| decode_static_cost_modifier(program).is_ok())
    })
}

/// Whether a face of the card of an object prints such a rule. The test reads
/// the catalog only, so an object without one costs no derivation.
fn prints_stack_rule(engine: &MagicEngine, source: ObjectId) -> bool {
    let catalog = engine.pack.catalog();
    engine
        .card_definition(source)
        .and_then(|definition| catalog.card(definition))
        .is_some_and(|card| {
            card.faces
                .iter()
                .filter_map(|face| catalog.face(*face))
                .flat_map(|face| &face.abilities)
                .any(|ability| states_stack_rule(engine, *ability))
        })
}

/// The spells on the stack that state a cost rule: those that print one and
/// have it now. No effect grants such a rule. Work is linear in the objects
/// of the stack, and only an object that prints a rule is derived.
pub(super) fn sources(engine: &MagicEngine) -> Vec<ObjectId> {
    let stack = engine.location(ZoneKind::Stack, None);
    engine
        .objects_in(stack)
        .iter()
        .copied()
        .filter(|source| prints_stack_rule(engine, *source))
        .filter(|source| {
            derive_characteristics_shared(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                *source,
            )
            .is_ok_and(|characteristics| {
                characteristics
                    .abilities
                    .iter()
                    .any(|ability| states_stack_rule(engine, *ability))
            })
        })
        .collect()
}
