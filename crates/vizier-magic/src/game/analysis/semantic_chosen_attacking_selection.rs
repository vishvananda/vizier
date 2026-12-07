//! A revealed hand entrant remains a public choice while its defender is chosen.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::MagicEngine;
use crate::state::{ObjectReference, ObjectRole, StackAbilityState};

pub(super) fn public_selection(engine: &MagicEngine, ability: &StackAbilityState) -> bool {
    let Some(object) = engine.active_flow().stack.live_resolving() else {
        return false;
    };
    let query = engine.rules_query();
    let exact = query
        .resolution_object(object)
        .is_some_and(|state| match &state.role {
            ObjectRole::StackAbility(actual) => actual.as_ref() == ability,
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::Spell(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => false,
        });
    let Some(definition) = engine.pack.catalog().ability(ability.definition) else {
        return false;
    };
    let Some(program) = engine.pack.catalog().program(ability.program) else {
        return false;
    };
    exact
        && vizier_content_magic::chosen_attacking_program::supports(definition, program)
        && matches!(
            ability.choices.ordered_objects.as_slice(),
            [ObjectReference::Live(_)]
        )
}
