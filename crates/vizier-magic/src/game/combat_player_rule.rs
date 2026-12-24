//! "Can't attack unless defending player controls a blue permanent" and "can't
//! block unless you control more creatures than attacking player" (rules
//! 508.1c and 509.1b). Each rule is read for one pair as it is declared.
//! Work: one test of each permanent on the battlefield for each player and
//! description, once for each state: the pairs of a declaration read the
//! counts from a table.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use vizier_content_magic::BlockOperand;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ObjectPredicate, PlayerCombatRule, PlayerFact};

use super::MagicEngine;
use crate::state::ZoneKind;

/// The parts of a rule that its program states.
type Stated<'a> = (
    PlayerCombatRule,
    Option<&'a ObjectPredicate>,
    &'a [BlockOperand],
);

/// The counts of the latest state: its rule inputs' epoch, and the number
/// for each player and description.
type Counts = (u64, BTreeMap<(PlayerId, u64), usize>);

thread_local! {
    static COUNTS: RefCell<Counts> = RefCell::default();
}

#[cfg(test)]
thread_local! {
    /// The passes over the battlefield that this thread has made.
    pub(in crate::game) static PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The permanents that `player` controls and that the rule describes.
fn count(engine: &MagicEngine, player: PlayerId, stated: Stated<'_>) -> usize {
    let (_, Some(predicate), operands) = stated else {
        return 0;
    };
    let mut hasher = DefaultHasher::new();
    (predicate, operands).hash(&mut hasher);
    let key = (player, hasher.finish());
    let epoch = engine.state.memo_epoch.derived();
    let known = COUNTS.with_borrow(|(held, counts)| {
        (*held == epoch)
            .then(|| counts.get(&key).copied())
            .flatten()
    });
    if let Some(count) = known {
        return count;
    }
    #[cfg(test)]
    PASSES.set(PASSES.get() + 1);
    let count = engine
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
        .count();
    COUNTS.with_borrow_mut(|(held, counts)| {
        if *held != epoch {
            *held = epoch;
            counts.clear();
        }
        counts.insert(key, count);
    });
    count
}

/// Whether `player` controls more described permanents than `other`.
fn more(engine: &MagicEngine, player: PlayerId, other: PlayerId, stated: Stated<'_>) -> bool {
    count(engine, player, stated) > count(engine, other, stated)
}

fn has(engine: &MagicEngine, player: PlayerId, fact: PlayerFact) -> bool {
    super::player_facts::read(engine.rules_query(), player, fact).is_some_and(|value| value > 0)
}

/// Whether the rule forbids its attacker to attack `defender`, or a
/// planeswalker of that player. `you` controls the source of the rule.
pub(super) fn forbids_attack(
    engine: &MagicEngine,
    stated: Stated<'_>,
    you: PlayerId,
    defender: PlayerId,
) -> bool {
    match stated.0 {
        PlayerCombatRule::AttackIfControls => count(engine, defender, stated) != 0,
        PlayerCombatRule::AttackUnlessControls => count(engine, defender, stated) == 0,
        PlayerCombatRule::AttackUnlessMore => !more(engine, you, defender, stated),
        PlayerCombatRule::AttackUnlessMonarch => !has(engine, defender, PlayerFact::Monarch),
        PlayerCombatRule::AttackUnlessPoisoned => {
            !has(engine, defender, PlayerFact::PoisonCounters)
        }
        PlayerCombatRule::AttackUnlessGraveyard => {
            let cards = engine
                .objects_in(engine.location(ZoneKind::Graveyard, Some(defender)))
                .len();
            // A rule without its count forbids.
            !matches!(stated.2, [BlockOperand::Number(least)]
                if i64::try_from(cards).is_ok_and(|cards| cards >= *least))
        }
        PlayerCombatRule::BlockUnlessMore
        | PlayerCombatRule::BlockedIfControls
        | PlayerCombatRule::BlockedUnlessControls => false,
    }
}

/// Whether the rule forbids its creature to block `attacker`.
pub(super) fn forbids_block(
    engine: &MagicEngine,
    stated: Stated<'_>,
    you: PlayerId,
    attacker: ObjectId,
) -> bool {
    match stated.0 {
        PlayerCombatRule::BlockUnlessMore => engine
            .controller(attacker)
            .is_none_or(|other| !more(engine, you, other, stated)),
        PlayerCombatRule::AttackIfControls
        | PlayerCombatRule::AttackUnlessControls
        | PlayerCombatRule::AttackUnlessMore
        | PlayerCombatRule::AttackUnlessMonarch
        | PlayerCombatRule::AttackUnlessPoisoned
        | PlayerCombatRule::AttackUnlessGraveyard
        | PlayerCombatRule::BlockedIfControls
        | PlayerCombatRule::BlockedUnlessControls => false,
    }
}

/// Whether a rule of an attacker forbids `blocker` to block it, by what the
/// controller of the blocker controls.
pub(super) fn forbids_being_blocked(
    engine: &MagicEngine,
    stated: Stated<'_>,
    blocker: ObjectId,
) -> bool {
    let controls = || {
        engine
            .controller(blocker)
            .is_some_and(|defender| count(engine, defender, stated) != 0)
    };
    match stated.0 {
        PlayerCombatRule::BlockedIfControls => controls(),
        PlayerCombatRule::BlockedUnlessControls => !controls(),
        PlayerCombatRule::AttackIfControls
        | PlayerCombatRule::AttackUnlessControls
        | PlayerCombatRule::AttackUnlessMore
        | PlayerCombatRule::AttackUnlessMonarch
        | PlayerCombatRule::AttackUnlessPoisoned
        | PlayerCombatRule::AttackUnlessGraveyard
        | PlayerCombatRule::BlockUnlessMore => false,
    }
}
