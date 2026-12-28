//! The counter consequences recorded by infect damage, applied without queries.

use super::damage::add_damage_total;
use super::{
    CounterKindId, DamageRecipient, DamageSourceAssignment, EventApplyError, GameInstanceId,
    GameInt, MagicState, ObjectId, ObjectRole, PlayerId,
};
use crate::counter_kind::{MINUS_ONE_MINUS_ONE_COUNTER, POISON_COUNTER};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct InfectTotals {
    pub players: BTreeMap<(GameInstanceId, PlayerId), GameInt>,
    pub creatures: BTreeMap<ObjectId, GameInt>,
    /// What replacements add to, or take from, the counters of the damage.
    pub changes: BTreeMap<ObjectId, GameInt>,
}

impl DamageSourceAssignment {
    /// The canonical creature set is sorted, unique, and drawn from this assignment's recipients.
    #[must_use]
    pub fn infect_recipients_are_valid(&self) -> bool {
        let received = |objects: &[ObjectId]| {
            !objects.windows(2).any(|pair| pair[0] >= pair[1])
                && objects.iter().all(|object| self.recipients.iter().any(|recipient|
                    matches!(recipient, DamageRecipient::Object { object: target, .. } if target == object)))
        };
        self.infect.as_ref().is_none_or(|infect| {
            received(&infect.creatures)
                && !infect
                    .counted_creatures
                    .windows(2)
                    .any(|pair| pair[0].0 >= pair[1].0)
                && infect.counted_creatures.iter().all(|(object, counters)| {
                    *counters >= GameInt::ZERO && infect.creatures.binary_search(object).is_ok()
                })
        }) && self
            .exceptions
            .lists()
            .into_iter()
            .all(|list| received(list))
    }
}

impl InfectTotals {
    pub(super) fn validate(&self, state: &MagicState) -> Result<(), EventApplyError> {
        for ((game, player), amount) in &self.players {
            let player = state
                .instances
                .get(*game)
                .and_then(|game| game.players.get(player))
                .ok_or(EventApplyError::UnknownPlayer)?;
            counter_after(&player.counters, POISON_COUNTER, *amount)?;
        }
        for (object, amount) in &self.creatures {
            let object = state
                .objects()
                .get(*object)
                .ok_or(EventApplyError::UnknownObject)?;
            if !matches!(object.role, ObjectRole::Permanent(_)) {
                return Err(EventApplyError::WrongObjectRole);
            }
            let counters = counters(&self.changes, object.id, *amount)?;
            counter_after(&object.counters, MINUS_ONE_MINUS_ONE_COUNTER, counters)?;
        }
        Ok(())
    }

    pub(super) fn apply(
        self,
        state: &mut MagicState,
        kept: &BTreeSet<(ObjectId, CounterKindId)>,
    ) -> Result<(), EventApplyError> {
        let changes = self.changes;
        for ((game, player), amount) in self.players {
            let player = state
                .instances
                .get_mut(game)
                .and_then(|game| game.players.get_mut(&player))
                .ok_or(EventApplyError::UnknownPlayer)?;
            let after = counter_after(&player.counters, POISON_COUNTER, amount)?;
            player.counters.insert(POISON_COUNTER, after);
        }
        for (id, amount) in self.creatures {
            let counters = counters(&changes, id, amount)?;
            let object = state
                .objects_mut()
                .get_mut(id)
                .ok_or(EventApplyError::UnknownObject)?;
            let after = counter_after(&object.counters, MINUS_ONE_MINUS_ONE_COUNTER, counters)?;
            if after > GameInt::ZERO {
                object.counters.insert(MINUS_ONE_MINUS_ONE_COUNTER, after);
            }
            // A creature that's also a planeswalker or a battle suffers both
            // consequences.
            for kind in super::super::DAMAGE_COUNTERS {
                if kept.contains(&(id, kind)) {
                    continue;
                }
                let Some(before) = object.counters.get(&kind).copied() else {
                    continue;
                };
                if let Some(after) = super::super::reduce_loyalty(before, amount)? {
                    object.counters.insert(kind, after);
                } else {
                    object.counters.remove(&kind);
                }
            }
        }
        Ok(())
    }

    pub(super) fn counted(
        &mut self,
        object: ObjectId,
        counters: GameInt,
        damage: GameInt,
    ) -> Result<(), EventApplyError> {
        let change = counters
            .get()
            .checked_sub(damage.get())
            .ok_or(EventApplyError::DamageOverflow)?;
        // A change may take counters away, so it is no damage total.
        let total = self.changes.entry(object).or_insert(GameInt::ZERO);
        *total = total
            .checked_add(GameInt::new(change))
            .map_err(|_| EventApplyError::DamageOverflow)?;
        Ok(())
    }

    pub(super) fn player(
        &mut self,
        game: GameInstanceId,
        player: PlayerId,
        amount: GameInt,
    ) -> Result<(), EventApplyError> {
        add_damage_total(&mut self.players, (game, player), amount)
    }

    pub(super) fn creature(
        &mut self,
        object: ObjectId,
        amount: GameInt,
    ) -> Result<(), EventApplyError> {
        add_damage_total(&mut self.creatures, object, amount)
    }
}

/// The number of -1/-1 counters that this damage gives `object`.
fn counters(
    changes: &BTreeMap<ObjectId, GameInt>,
    object: ObjectId,
    damage: GameInt,
) -> Result<GameInt, EventApplyError> {
    changes.get(&object).map_or(Ok(damage), |change| {
        damage
            .checked_add(*change)
            .map_err(|_| EventApplyError::DamageOverflow)
    })
}

fn counter_after(
    counters: &super::super::CounterBag,
    kind: super::CounterKindId,
    amount: GameInt,
) -> Result<GameInt, EventApplyError> {
    counters
        .get(&kind)
        .copied()
        .unwrap_or(GameInt::ZERO)
        .checked_add(amount)
        .map_err(|_| EventApplyError::DamageOverflow)
}
