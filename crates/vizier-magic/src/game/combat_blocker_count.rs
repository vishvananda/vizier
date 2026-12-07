//! CR 509.1b: intrinsic limits on how many creatures block an attacker.
use super::MagicEngine;
use crate::state::CombatState;
use vizier_content_magic::StaticRestriction;
use vizier_core::ObjectId;

pub(super) fn maximum(engine: &MagicEngine, attacker: ObjectId) -> Option<usize> {
    engine
        .static_restrictions(attacker)
        .and_then(|restrictions| {
            restrictions
                .contains(&StaticRestriction::CantBeBlockedByMoreThanOne)
                .then_some(1)
        })
}

/// Zero blockers is always permitted; restrictions combine by the strongest minimum.
pub(super) fn minimum(engine: &MagicEngine, attacker: ObjectId) -> usize {
    if engine
        .static_restrictions(attacker)
        .is_some_and(|rules| rules.contains(&StaticRestriction::CantBeBlockedExceptByThreeOrMore))
    {
        3
    } else if engine.object_has_keyword(attacker, "Menace") {
        2
    } else {
        1
    }
}

pub(super) fn count_allowed(count: usize, minimum: usize) -> bool {
    count == 0 || count >= minimum
}

pub(super) fn declaration_allowed(engine: &MagicEngine, combat: &CombatState) -> bool {
    combat.attackers.iter().all(|attack| {
        let count = combat
            .blockers
            .iter()
            .filter(|blocker| blocker.attackers.contains(&attack.attacker))
            .count();
        count_allowed(count, minimum(engine, attack.attacker))
            && maximum(engine, attack.attacker).is_none_or(|maximum| count <= maximum)
    })
}
