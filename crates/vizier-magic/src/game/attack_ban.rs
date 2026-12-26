//! Bans of a creature on attacking a player (rule 508.1c), and the record of
//! the players that it was declared to attack this turn. Attacking a
//! planeswalker or a battle is not attacking a player (rule 508.3e), and a
//! creature that entered attacking was never declared (rule 508.4).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, PlayerId};

use super::query::RulesQuery;
use crate::state::{
    AttackOrigin, CombatStage, DefenderRef, GameInstanceId, Happening, MagicEventKind,
};

/// Whether "can't attack its owner" lets the creature attack this target.
pub(super) fn allows_owner(
    query: RulesQuery<'_>,
    attacker: ObjectId,
    target: &DefenderRef,
) -> bool {
    match target {
        DefenderRef::Player(player) => query.owner(attacker) != Some(*player),
        DefenderRef::Planeswalker(_) | DefenderRef::Battle(_) => true,
    }
}

/// Whether "can't attack its owner or planeswalkers its owner controls" lets
/// the creature attack this target.
pub(super) fn allows_owner_or_planeswalkers(
    query: RulesQuery<'_>,
    attacker: ObjectId,
    target: &DefenderRef,
    defending_player: PlayerId,
) -> bool {
    match target {
        // The defending player of a planeswalker is its controller.
        DefenderRef::Planeswalker(_) => query.owner(attacker) != Some(defending_player),
        DefenderRef::Player(_) | DefenderRef::Battle(_) => allows_owner(query, attacker, target),
    }
}

/// Whether the creature was not declared to attack this player this turn.
pub(super) fn allows_again(
    query: RulesQuery<'_>,
    attacker: ObjectId,
    target: &DefenderRef,
) -> bool {
    match target {
        DefenderRef::Player(player) => !super::happenings::happened(query, attacker, |known| {
            known == Happening::AttackedPlayer(*player)
        }),
        DefenderRef::Planeswalker(_) | DefenderRef::Battle(_) => true,
    }
}

/// The players that the creatures of this attack declaration attack.
pub(super) fn declared_players(
    event: &MagicEventKind,
) -> Vec<(GameInstanceId, ObjectId, PlayerId)> {
    let MagicEventKind::CombatChanged {
        game,
        before: Some(before),
        after: Some(after),
        ..
    } = event
    else {
        return Vec::new();
    };
    if before.stage == CombatStage::AttackersDeclared
        || after.stage != CombatStage::AttackersDeclared
    {
        return Vec::new();
    }
    after
        .attackers
        .iter()
        .filter(|assignment| assignment.origin == AttackOrigin::Declared)
        .filter_map(|assignment| match assignment.declared_defender {
            DefenderRef::Player(player) => Some((*game, assignment.attacker, player)),
            DefenderRef::Planeswalker(_) | DefenderRef::Battle(_) => None,
        })
        .collect()
}
