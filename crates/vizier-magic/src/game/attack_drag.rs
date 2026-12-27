//! "If it attacks, all creatures you control attack if able" (rule 508.1d):
//! a requirement on other creatures that holds while a creature with the rule
//! is declared as an attacker.
//!
//! Work: nothing without such a rule. With one, the battlefield is read once
//! for each distinct rule, at most once for each attacker that has it.

#![forbid(clippy::wildcard_enum_match_arm)]

use super::MagicEngine;
use super::attack_cap::Caps;
use super::combat_companion::{self, Need};
use crate::state::{DefenderRef, ZoneKind};
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::BlockOperand;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ObjectPredicate;

/// The rule as one attacker states it: the description of the creatures that
/// it brings, and the operands of that description.
pub(super) type DragRule = (ObjectPredicate, Vec<BlockOperand>);

/// One creature that a declared attacker brings along.
struct Follower {
    /// The attackers that bring it.
    by: BTreeSet<ObjectId>,
    /// Where it can attack for free.
    ways: Vec<DefenderRef>,
}

#[derive(Default)]
pub(super) struct Drags(BTreeMap<ObjectId, Follower>);

impl Drags {
    /// `rules` are the rules of the creatures of `player`, each with the
    /// creature that has it.
    pub(super) fn read(
        engine: &MagicEngine,
        player: PlayerId,
        rules: &[(ObjectId, DragRule)],
    ) -> Self {
        let mut followers = BTreeMap::<ObjectId, Follower>::new();
        let mut read = Vec::<(&DragRule, Vec<ObjectId>)>::new();
        for (attacker, rule) in rules {
            let index = read
                .iter()
                .position(|(known, _)| *known == rule)
                .unwrap_or_else(|| {
                    read.push((rule, described(engine, player, rule)));
                    read.len() - 1
                });
            for &object in &read[index].1 {
                if object == *attacker {
                    continue;
                }
                followers
                    .entry(object)
                    .or_insert_with(|| Follower {
                        by: BTreeSet::new(),
                        ways: free_ways(engine, player, object),
                    })
                    .by
                    .insert(*attacker);
            }
        }
        Self(followers)
    }

    /// Whether no creature that a declared attacker brings stays out although
    /// the declaration could take it too. `alone` and `accompanied` are the
    /// restrictions of the declaration.
    pub(super) fn obeyed(
        &self,
        declarations: &BTreeMap<ObjectId, DefenderRef>,
        caps: &Caps,
        alone: &[ObjectId],
        accompanied: &[(ObjectId, Vec<Need>)],
    ) -> bool {
        self.0.iter().all(|(object, follower)| {
            declarations.contains_key(object)
                || !follower
                    .by
                    .iter()
                    .any(|attacker| declarations.contains_key(attacker))
                || alone.contains(object)
                || alone.iter().any(|other| declarations.contains_key(other))
                || accompanied.iter().any(|(other, needs)| {
                    other == object && !combat_companion::met(needs, declarations.keys())
                })
                || !follower
                    .ways
                    .iter()
                    .any(|way| caps.admit(declarations.values().chain([way])))
        })
    }
}

/// The permanents of the attacking player that the rule describes.
fn described(
    engine: &MagicEngine,
    player: PlayerId,
    (predicate, operands): &DragRule,
) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.controller(*object) == Some(player)
                && !super::unblockable::allows_other(
                    engine.rules_query(),
                    predicate,
                    operands,
                    *object,
                )
        })
        .collect()
}

/// A tapped creature, or one that would pay, is not able to attack.
fn free_ways(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> Vec<DefenderRef> {
    if !engine.can_attack(object, player)
        || super::combat_attack_payment::attacker_has_cost(engine, object)
            .is_ok_and(|has_cost| has_cost)
    {
        return Vec::new();
    }
    engine
        .legal_defenders(player)
        .into_iter()
        .flat_map(|defender| super::attack_defenders::choices(engine, player, defender))
        .filter(|target| {
            engine.can_attack_target(object, player, target)
                && super::combat_attack_payment::target_cost(engine, object, target)
                    .is_ok_and(vizier_rules::CombatCharge::is_nothing)
        })
        .collect()
}
