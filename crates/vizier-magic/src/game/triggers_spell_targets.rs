//! Observe announced targets once per cast, independently of target legality at resolution.
use crate::game::query::{RulesQuery, TargetingContext, target_matches_with_context};
use crate::state::{ObjectReference, ObjectRole};
use vizier_content_magic::{CardTypeId, TargetPredicate};
use vizier_core::PlayerId;

pub(super) fn matches(
    query: RulesQuery<'_>,
    spell: &ObjectReference,
    controller: PlayerId,
    source: &ObjectReference,
    types: &[CardTypeId],
) -> bool {
    let Some(object) = query.reference_object(spell) else {
        return false;
    };
    let ObjectRole::Spell(spell) = &object.role else {
        return false;
    };
    let predicate = TargetPredicate::PermanentTypes(types.to_vec());
    spell.choices.targets().any(|target| {
        target_matches_with_context(
            query,
            &predicate,
            controller,
            source,
            None,
            target,
            TargetingContext::default(),
        )
    })
}

#[cfg(test)]
#[path = "triggers_spell_targets_tests.rs"]
pub(in crate::game::triggers) mod tests;
