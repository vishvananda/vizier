//! Capture infect or wither on a damage source and its final creature recipients.

use super::EngineFault;
use super::query::RulesQuery;
use crate::state::{
    DEFENSE_COUNTER, DamageEvent, DamageExceptions, DamageRecipient, InfectDamage, LOYALTY_COUNTER,
    ObjectReference,
};
use vizier_content_magic::CardTypeId;

pub(super) fn mark(query: &RulesQuery<'_>, mut damage: DamageEvent) -> DamageEvent {
    let infect = query.pack.catalog().registries.keywords.id_for("Infect");
    let wither = query.pack.catalog().registries.keywords.id_for("Wither");
    if infect.is_none() && wither.is_none() {
        return damage;
    }
    for assignment in &mut damage.assignments {
        if assignment.infect.is_some() {
            continue;
        }
        let keywords = match assignment.source {
            ObjectReference::Live(object) => query
                .current_characteristics(object)
                .ok()
                .map(|current| current.keywords),
            ObjectReference::LastKnown(known) => query
                .last_known(known)
                .map(|known| known.characteristics.keywords.clone()),
        };
        let Some(keywords) = keywords else {
            continue;
        };
        let poisons = infect.is_some_and(|keyword| keywords.contains(&keyword));
        let withers = wither.is_some_and(|keyword| keywords.contains(&keyword));
        if poisons || withers {
            assignment.infect = Some(InfectDamage {
                creatures_only: !poisons,
                ..InfectDamage::default()
            });
        }
    }
    damage
}

/// Record what the final object recipients are as the damage is dealt: the
/// creatures that infect and wither give counters, and the permanents that
/// lack the type that one result of damage needs. One pass over recipients.
pub(super) fn capture_recipients(
    query: &RulesQuery<'_>,
    damage: &mut DamageEvent,
) -> Result<(), EngineFault> {
    let creature = query
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature");
    let planeswalker = query.pack.planeswalker_type();
    for assignment in &mut damage.assignments {
        if let Some(infect) = &mut assignment.infect {
            infect.creatures.clear();
        }
        let mut exceptions = DamageExceptions::default();
        for recipient in &assignment.recipients {
            let DamageRecipient::Object { object, .. } = recipient else {
                continue;
            };
            let current = query
                .current_characteristics_shared(*object)
                .map_err(|_| EngineFault::Characteristics)?;
            let is = |card_type: Option<CardTypeId>| {
                card_type.is_some_and(|id| current.type_line.card_types.contains(&id))
            };
            let holds = |kind| {
                query
                    .object(*object)
                    .is_some_and(|state| state.counters.contains_key(&kind))
            };
            if is(creature) {
                if let Some(infect) = &mut assignment.infect {
                    infect.creatures.push(*object);
                }
            } else {
                exceptions.unmarked.push(*object);
            }
            if holds(LOYALTY_COUNTER) && !is(planeswalker) {
                exceptions.keeps_loyalty.push(*object);
            }
            if holds(DEFENSE_COUNTER) && !super::battle::is_battle(query.pack, &current.type_line) {
                exceptions.keeps_defense.push(*object);
            }
        }
        if let Some(infect) = &mut assignment.infect {
            infect.creatures.sort_unstable();
            infect.creatures.dedup();
        }
        for list in [
            &mut exceptions.keeps_loyalty,
            &mut exceptions.keeps_defense,
            &mut exceptions.unmarked,
        ] {
            list.sort_unstable();
            list.dedup();
        }
        assignment.exceptions = exceptions;
    }
    Ok(())
}
