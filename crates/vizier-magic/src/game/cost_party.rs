//! Magic's maximum party (CR 700.8) for casting costs and effects.
use super::query::RulesQuery;
use crate::state::ZoneKind;
use vizier_core::PlayerId;

const ROLES: [&str; 4] = ["Cleric", "Rogue", "Warrior", "Wizard"];

pub(super) fn count(query: RulesQuery<'_>, player: PlayerId) -> Option<u32> {
    query.player(player)?;
    let creature = query.pack.creature_type()?;
    let subtypes = &query.pack.catalog().registries.subtypes;
    let roles = ROLES.map(|name| subtypes.id_for(name));
    let battlefield = query.location(ZoneKind::Battlefield, None);
    maximum(query.rules_objects_in(battlefield).map(|id| {
        let current = query.current_characteristics_shared(id).ok()?;
        if current.controller != Some(player) || !current.type_line.card_types.contains(&creature) {
            return Some(0);
        }
        let mut mask = 0;
        for (index, role) in roles.iter().enumerate() {
            if role.is_some_and(|subtype| current.type_line.subtypes.contains(&subtype)) {
                mask |= 1 << index;
            }
        }
        Some(mask)
    }))
}

/// Each mask is one creature's eligible roles. An iteration uses only the
/// previous reachable masks, so that creature can fill at most one role.
fn maximum(members: impl Iterator<Item = Option<u8>>) -> Option<u32> {
    let mut reachable = [false; 16];
    reachable[0] = true;
    for roles in members {
        let roles = roles?;
        if roles == 0 {
            continue;
        }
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
            return Some(4);
        }
    }
    reachable
        .into_iter()
        .enumerate()
        .filter_map(|(mask, possible)| possible.then_some(mask.count_ones()))
        .max()
}

#[cfg(test)]
#[path = "cost_party_tests.rs"]
pub(super) mod tests;
