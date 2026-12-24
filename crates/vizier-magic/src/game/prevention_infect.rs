//! Capture infect or wither on a damage source and its final creature recipients.

use super::EngineFault;
use super::query::RulesQuery;
use crate::state::{DamageEvent, DamageRecipient, InfectDamage, ObjectReference};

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

pub(super) fn capture_creatures(
    query: &RulesQuery<'_>,
    damage: &mut DamageEvent,
) -> Result<(), EngineFault> {
    let creature = query
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature");
    for assignment in &mut damage.assignments {
        let Some(infect) = &mut assignment.infect else {
            continue;
        };
        infect.creatures.clear();
        for recipient in &assignment.recipients {
            if let DamageRecipient::Object { object, .. } = recipient {
                let current = query
                    .current_characteristics(*object)
                    .map_err(|_| EngineFault::Characteristics)?;
                if creature.is_some_and(|id| current.type_line.card_types.contains(&id)) {
                    infect.creatures.push(*object);
                }
            }
        }
        infect.creatures.sort_unstable();
        infect.creatures.dedup();
    }
    Ok(())
}
