//! Magic's maximum party (CR 700.8) supplies a count to the shared cost pipeline.
use super::MagicEngine;
use crate::state::ObjectRole;
use vizier_content_magic::StaticGenericCostModification;
use vizier_core::PlayerId;

const ROLES: [&str; 4] = ["Cleric", "Rogue", "Warrior", "Wizard"];

pub(super) fn modification(
    engine: &MagicEngine,
    generic: u32,
    caster: PlayerId,
) -> Option<StaticGenericCostModification> {
    let mut members = Vec::new();
    let creature = engine.pack.creature_type()?;
    let catalog = engine.pack.catalog();
    for (id, object) in engine.state.objects().iter() {
        if object.game != engine.rules_query().active_game().id {
            continue;
        }
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = engine.current_characteristics_shared(id).ok()?;
        if current.controller != Some(caster) || !current.type_line.card_types.contains(&creature) {
            continue;
        }
        let mut roles = 0;
        for (index, name) in ROLES.iter().enumerate() {
            if catalog
                .registries
                .subtypes
                .id_for(name)
                .is_some_and(|subtype| current.type_line.subtypes.contains(&subtype))
            {
                roles |= 1 << index;
            }
        }
        members.push(roles);
    }
    Some(StaticGenericCostModification::Reduce {
        amount: generic.checked_mul(party_size(members))?,
        minimum_total_mana: 0,
    })
}

/// Each mask is one creature's eligible roles. An iteration uses only the
/// previous reachable masks, so that creature can fill at most one role.
fn party_size(members: impl IntoIterator<Item = u8>) -> u32 {
    let mut reachable = [false; 16];
    reachable[0] = true;
    for roles in members {
        let previous = reachable;
        for (assigned, possible) in previous.into_iter().enumerate() {
            if possible {
                for role in 0..4 {
                    let bit = 1 << role;
                    if usize::from(roles) & bit != 0 && assigned & bit == 0 {
                        reachable[assigned | bit] = true;
                    }
                }
            }
        }
        if reachable[15] {
            return 4;
        }
    }
    reachable
        .into_iter()
        .enumerate()
        .filter_map(|(mask, possible)| possible.then_some(mask.count_ones()))
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
#[path = "cost_party_tests.rs"]
pub(super) mod tests;
