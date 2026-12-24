#[cfg(test)]
use std::collections::BTreeSet;

#[cfg(test)]
use vizier_core::{ObjectId, PlayerId};

#[cfg(test)]
use super::MagicEngine;
use crate::state::RuleTag;

#[path = "attack_requirements.rs"]
mod requirements;

pub(super) use requirements::AttackConditions;

pub(super) const ATTACK_IF_ABLE: RuleTag = RuleTag(44);

#[cfg(test)]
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
    requirements::satisfied(engine, player, &defenders)
}

#[cfg(test)]
#[path = "attack_player_tests.rs"]
pub(crate) mod tests;
