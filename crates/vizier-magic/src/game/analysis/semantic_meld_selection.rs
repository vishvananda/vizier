//! Meld's partner is a public resolution choice, rather than an object cost.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::MagicEngine;
use crate::state::{ObjectReference, ObjectRole, StackAbilityState};

pub(super) fn public_selection(engine: &MagicEngine, ability: &StackAbilityState) -> bool {
    let Some(object) = engine.active_flow().stack.live_resolving() else {
        return false;
    };
    let [selected] = ability.choices.ordered_objects.as_slice() else {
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
    let Some(program) = engine.pack.catalog().program(ability.program) else {
        return false;
    };
    let Some(attacking) = crate::game::meld::attacking(program) else {
        return false;
    };
    exact
        && matches!(selected, ObjectReference::Live(_))
        && crate::game::meld::candidates(
            query,
            &ability.source,
            ability.controller,
            ability.definition,
            attacking,
        )
        .is_some_and(|candidates| candidates.contains(selected))
}
