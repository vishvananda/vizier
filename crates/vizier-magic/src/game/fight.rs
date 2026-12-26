//! Resolve a fight as one damage event with each creature as its own source.

use crate::state::{
    DamageSourceAssignment, MagicEventKind, PerformedKeywordAction, TargetRef, ZoneKind,
};

use super::query::RulesQuery;
use super::{EngineFault, MagicEngine, resolve::SpellResolutionPlan};

pub(super) fn target_matches(
    engine: super::query::RulesQuery<'_>,
    first: vizier_core::ObjectId,
    second: vizier_core::ObjectId,
) -> bool {
    if first == second {
        return false;
    }
    let Some(creature) = engine.pack.creature_type() else {
        return false;
    };
    let (Ok(first), Ok(second)) = (
        engine.current_characteristics(first),
        engine.current_characteristics(second),
    ) else {
        return false;
    };
    first.type_line.card_types.contains(&creature)
        && second.type_line.card_types.contains(&creature)
        && share_no_types(&first.type_line.subtypes, &second.type_line.subtypes)
}

fn share_no_types<T: PartialEq>(first: &[T], second: &[T]) -> bool {
    first.iter().all(|subtype| !second.contains(subtype))
}

pub(super) fn is_creature_target(
    engine: super::query::RulesQuery<'_>,
    object: vizier_core::ObjectId,
) -> bool {
    let Some(creature) = engine.pack.creature_type() else {
        return false;
    };
    engine
        .current_characteristics(object)
        .is_ok_and(|current| current.type_line.card_types.contains(&creature))
}

pub(super) fn plan(
    engine: &MagicEngine,
    first: TargetRef,
    second: TargetRef,
    plan: &mut SpellResolutionPlan,
) -> Result<(), EngineFault> {
    let fought = fought(engine, &first, &second);
    if matches!(
        plan.mutations.last(),
        Some(MagicEventKind::EffectCreated(_))
    ) {
        if plan.fight_after_modifier.is_some() {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        plan.fight_after_modifier = Some((first, second));
    } else {
        plan.source_assignments
            .extend(assignments(engine.rules_query(), &first, &second)?);
    }
    // After the split above, which reads the last mutation.
    plan.mutations.extend(fought);
    Ok(())
}

/// Each creature that fights did so, also with no power (CR 701.14a). No
/// creature fights unless both can (CR 701.14b). A creature that fights itself
/// fights once (CR 701.14c). The records are made only for a watcher.
pub(super) fn fought(
    engine: &MagicEngine,
    first: &TargetRef,
    second: &TargetRef,
) -> Vec<MagicEventKind> {
    if !engine.pack.watches_object_acts() {
        return Vec::new();
    }
    let (TargetRef::Object(first), TargetRef::Object(second)) = (first, second) else {
        return Vec::new();
    };
    let query = engine.rules_query();
    if battlefield_creature_power(query, *first).is_none()
        || battlefield_creature_power(query, *second).is_none()
    {
        return Vec::new();
    }
    let second = (first != second).then_some(*second);
    std::iter::once(*first)
        .chain(second)
        .filter_map(|fighter| {
            super::object_act_triggers::performed(engine, PerformedKeywordAction::Fight, fighter)
        })
        .collect()
}

pub(super) fn assignments(
    query: RulesQuery<'_>,
    first: &TargetRef,
    second: &TargetRef,
) -> Result<Vec<DamageSourceAssignment>, EngineFault> {
    let (TargetRef::Object(first_id), TargetRef::Object(second_id)) = (first, second) else {
        return Ok(Vec::new());
    };
    if first_id == second_id {
        return Ok(Vec::new());
    }
    let (Some(first_power), Some(second_power)) = (
        battlefield_creature_power(query, *first_id),
        battlefield_creature_power(query, *second_id),
    ) else {
        return Ok(Vec::new());
    };
    let mut assignments = Vec::new();
    for (source, recipient, power) in [
        (*first_id, *second_id, first_power),
        (*second_id, *first_id, second_power),
    ] {
        query.append_power_damage(
            source,
            &TargetRef::Object(recipient),
            power.max(0),
            &mut assignments,
        )?;
    }
    Ok(assignments)
}

fn battlefield_creature_power(query: RulesQuery<'_>, object: vizier_core::ObjectId) -> Option<i64> {
    let object_state = query.object(object)?;
    let region = query
        .active_game()
        .regions
        .get(object_state.location.region)?;
    if region.kind != ZoneKind::Battlefield {
        return None;
    }
    let creature = query.pack.creature_type()?;
    let characteristics = query.current_characteristics_shared(object).ok()?;
    if !characteristics.type_line.card_types.contains(&creature) {
        return None;
    }
    Some(characteristics.power?.get())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::share_no_types;

    pub(crate) fn fight_target_pair_accepts_disjoint_and_typeless_creatures() {
        assert!(share_no_types(&["Elf"], &["Goblin"]));
        assert!(share_no_types::<&str>(&[], &["Goblin"]));
        assert!(share_no_types::<&str>(&[], &[]));
        assert!(!share_no_types(&["Elf", "Warrior"], &["Goblin", "Warrior"]));
    }
}
