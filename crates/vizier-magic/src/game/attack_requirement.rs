use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};

use super::MagicEngine;
use crate::state::RuleTag;

#[path = "attack_requirements.rs"]
mod requirements;

pub(super) const ATTACK_IF_ABLE: RuleTag = RuleTag(44);

pub(super) fn satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    defender: PlayerId,
    attackers: &BTreeSet<ObjectId>,
) -> bool {
    let defenders = attackers
        .iter()
        .map(|object| (*object, crate::state::DefenderRef::Player(defender)))
        .collect();
    satisfied_declarations(engine, player, &defenders)
}

pub(super) fn satisfied_declarations(
    engine: &MagicEngine,
    player: PlayerId,
    defenders: &std::collections::BTreeMap<ObjectId, crate::state::DefenderRef>,
) -> bool {
    requirements::satisfied(engine, player, defenders)
}

#[cfg(test)]
#[path = "attack_player_tests.rs"]
pub(crate) mod tests;
