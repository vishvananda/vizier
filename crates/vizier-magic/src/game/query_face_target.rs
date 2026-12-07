//! Public permanent properties used by typed targeting, independent of printed identity.
use super::RulesQuery;
use crate::state::{ObjectRole, TargetRef};
use vizier_content_magic::TargetPredicate;

pub(super) fn matches(
    query: RulesQuery<'_>,
    predicate: &TargetPredicate,
    target: &TargetRef,
) -> Option<bool> {
    if !matches!(
        predicate,
        TargetPredicate::FaceDownCreature
            | TargetPredicate::PermanentNotEnchanted
            | TargetPredicate::SpellWithSingleTarget
    ) {
        return None;
    }
    let TargetRef::Object(object) = target else {
        return Some(false);
    };
    if *predicate == TargetPredicate::SpellWithSingleTarget {
        return Some(query.object(*object).is_some_and(|value| {
            matches!(&value.role, ObjectRole::Spell(spell) if spell.choices.targets().count() == 1)
        }));
    }
    if *predicate == TargetPredicate::PermanentNotEnchanted {
        return Some(super::target_helpers::permanent_not_enchanted_match(
            query, *object,
        ));
    }
    let Some(creature) = query.pack.creature_type() else {
        return Some(false);
    };
    Some(
        query.object(*object).is_some_and(|state| {
            matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                && state
                    .representation
                    .card_like()
                    .is_some_and(|card| card.face.face_down.is_some())
        }) && super::target_helpers::permanent_type_matches(query, *object, &[creature]),
    )
}

pub(super) fn precheck(
    engine: RulesQuery<'_>,
    predicate: &TargetPredicate,
    source_controller: vizier_core::PlayerId,
    target: &TargetRef,
) -> Option<bool> {
    if !super::target_is_present(engine, target) {
        return Some(false);
    }
    matches(engine, predicate, target)
        .or_else(|| {
            super::zone_card_characteristics::predicate_matches(
                engine,
                predicate,
                source_controller,
                target,
            )
        })
        .or_else(|| super::combat_history_predicate_matches(engine, predicate, target))
}
