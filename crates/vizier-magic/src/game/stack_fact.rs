//! A fact about a spell or ability on the stack (rules 113.1 and 115.1).
//!
//! Work: one object record, and the targets or the definition of one
//! ability.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::ObjectId;
use vizier_rules::StackFact;

use super::query::RulesQuery;
use crate::state::{ObjectRole, StackAbilityKind, ZoneKind};

pub(in crate::game) fn holds(query: RulesQuery<'_>, object: ObjectId, fact: StackFact) -> bool {
    let Some(state) = query.object(object) else {
        return false;
    };
    // An activated ability has a kind. Every other ability on the stack is
    // triggered; an inherent ability has no source (rule 724.2).
    let (spell, activated, choices, definition) = match &state.role {
        ObjectRole::Spell(spell) => (true, false, Some(&spell.choices), None),
        ObjectRole::StackAbility(ability) => match ability.kind {
            StackAbilityKind::Activated => (
                false,
                true,
                Some(&ability.choices),
                Some(ability.definition),
            ),
            StackAbilityKind::Triggered { .. } | StackAbilityKind::ReflexiveTriggered { .. } => {
                (false, false, Some(&ability.choices), None)
            }
        },
        ObjectRole::InherentAbility(_) => {
            if state.location != query.location(ZoneKind::Stack, None) {
                return false;
            }
            (false, false, None, None)
        }
        ObjectRole::Permanent(_) | ObjectRole::ZoneCard | ObjectRole::Emblem { .. } => {
            return false;
        }
    };
    match fact {
        StackFact::Spell => spell,
        StackFact::Activated => activated,
        StackFact::Triggered => !spell && !activated,
        StackFact::Ability => !spell,
        StackFact::SingleTarget => choices.is_some_and(|choices| choices.targets().count() == 1),
        StackFact::Loyalty => definition
            .and_then(|definition| query.pack.catalog().ability(definition))
            .and_then(|definition| definition.activation.as_ref())
            .is_some_and(|activation| activation.loyalty_cost.is_some()),
        // A mana ability resolves as it is activated or triggered and never
        // uses the stack (rules 605.3b and 605.4a).
        StackFact::Mana => false,
        StackFact::ManaSpentAtLeast(amount) => {
            super::mana_spent::CastingMana::from_stack(&state.role).total()
                >= i64::from(amount.get())
        }
    }
}
