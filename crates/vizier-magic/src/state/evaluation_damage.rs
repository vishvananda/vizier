//! Applied prevention facts, retained before the proposed damage is committed.

use std::collections::{BTreeMap, BTreeSet};

use vizier_core::{CanonicalEncode, CanonicalHasher, CheckedI64, ObjectId, PlayerId};

use super::{CounterKindId, DamageEvent, EffectId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DamageInterception {
    Effect(EffectId),
    /// Apply the effect with one predicate-defined object operand. The predicate
    /// distinguishes a recipient selection from a damage-source incarnation.
    EffectForObject {
        effect: EffectId,
        object: ObjectId,
    },
    DeclineForObject {
        effect: EffectId,
        object: ObjectId,
    },
    StaticAbility {
        source: ObjectId,
        program: vizier_content_magic::ProgramId,
    },
    /// One static replacement acting on one stable damage occurrence.
    StaticAbilityForOccurrence {
        source: ObjectId,
        program: vizier_content_magic::ProgramId,
        occurrence: u32,
    },
    CounterBacked {
        object: ObjectId,
        ability: vizier_content_magic::AbilityDefId,
        counter: CounterKindId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamagePreventionProgress {
    pub damage: DamageEvent,
    pub consumed: BTreeSet<DamageInterception>,
    pub effects: Vec<(EffectId, DamageEffectRemainder)>,
    pub counter_changes: BTreeMap<(ObjectId, CounterKindId), (CheckedI64, CheckedI64)>,
    pub life_gains: BTreeMap<PlayerId, CheckedI64>,
    pub choices_applied: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageEffectRemainder {
    Removed,
    PreventionShield(CheckedI64),
    ReplacementAmount(CheckedI64),
}

impl DamagePreventionProgress {
    #[must_use]
    pub fn new(damage: DamageEvent) -> Self {
        Self {
            damage,
            consumed: BTreeSet::new(),
            effects: Vec::new(),
            counter_changes: BTreeMap::new(),
            life_gains: BTreeMap::new(),
            choices_applied: 0,
        }
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        let bounded = [
            self.consumed.len(),
            self.effects.len(),
            self.counter_changes.len(),
            self.life_gains.len(),
            self.damage.assignments.len(),
            self.damage.prevention.len(),
        ]
        .into_iter()
        .all(|count| u16::try_from(count).is_ok());
        let counters = if self.counter_changes.is_empty() {
            BTreeSet::new()
        } else {
            self.consumed
                .iter()
                .filter_map(|interception| match interception {
                    DamageInterception::CounterBacked {
                        object, counter, ..
                    } => Some((*object, *counter)),
                    _ => None,
                })
                .collect()
        };
        let mut effects = BTreeSet::new();
        bounded
            && self.damage.results.is_empty()
            && self.consumed.iter().all(|interception| match interception {
                DamageInterception::StaticAbilityForOccurrence { occurrence, .. } => {
                    *occurrence > 0
                        && usize::try_from(*occurrence).is_ok_and(|id| {
                            id <= self
                                .damage
                                .assignments
                                .iter()
                                .map(|a| a.recipients.len())
                                .sum::<usize>()
                        })
                }
                DamageInterception::Effect(_)
                | DamageInterception::EffectForObject { .. }
                | DamageInterception::DeclineForObject { .. }
                | DamageInterception::StaticAbility { .. }
                | DamageInterception::CounterBacked { .. } => true,
            })
            && usize::try_from(self.choices_applied).is_ok_and(|count| count <= self.consumed.len())
            && self.effects.iter().all(|(effect, remainder)| {
                effects.insert(*effect)
                    && self.consumed.contains(&DamageInterception::Effect(*effect))
                    && match remainder {
                        DamageEffectRemainder::Removed => true,
                        DamageEffectRemainder::PreventionShield(amount)
                        | DamageEffectRemainder::ReplacementAmount(amount) => {
                            *amount > CheckedI64::ZERO
                        }
                    }
            })
            && self
                .counter_changes
                .iter()
                .all(|((object, counter), (before, after))| {
                    *after >= CheckedI64::ZERO
                        && after < before
                        && counters.contains(&(*object, *counter))
                })
            && self
                .life_gains
                .values()
                .all(|amount| *amount > CheckedI64::ZERO)
    }
}

impl CanonicalEncode for DamagePreventionProgress {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        super::event_hash::hash_damage_event(hash, &self.damage);
        super::hash::hash_len(hash, self.consumed.len());
        for interception in &self.consumed {
            hash.value(interception);
        }
        super::hash::hash_len(hash, self.effects.len());
        for (effect, remainder) in &self.effects {
            hash.u32(effect.slot);
            hash.u32(effect.generation);
            match remainder {
                DamageEffectRemainder::Removed => hash.tag(0),
                DamageEffectRemainder::PreventionShield(amount) => {
                    hash.tag(1);
                    hash.i64(amount.get());
                }
                DamageEffectRemainder::ReplacementAmount(amount) => {
                    hash.tag(2);
                    hash.i64(amount.get());
                }
            }
        }
        super::hash::hash_len(hash, self.counter_changes.len());
        for ((object, counter), (before, after)) in &self.counter_changes {
            hash.value(object);
            hash.u32(counter.0);
            hash.i64(before.get());
            hash.i64(after.get());
        }
        super::hash::hash_len(hash, self.life_gains.len());
        for (player, amount) in &self.life_gains {
            hash.u32(player.0);
            hash.i64(amount.get());
        }
        hash.u32(self.choices_applied);
    }
}

impl CanonicalEncode for DamageInterception {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        match self {
            Self::Effect(effect) => {
                hash.tag(1);
                hash.u32(effect.slot);
                hash.u32(effect.generation);
            }
            Self::EffectForObject { effect, object } => {
                hash.tag(4);
                hash.u32(effect.slot);
                hash.u32(effect.generation);
                hash.value(object);
            }
            Self::DeclineForObject { effect, object } => {
                hash.tag(5);
                hash.u32(effect.slot);
                hash.u32(effect.generation);
                hash.value(object);
            }
            Self::CounterBacked {
                object,
                ability,
                counter,
            } => {
                hash.tag(2);
                hash.u32(object.slot);
                hash.u32(object.generation);
                hash.u32(ability.index());
                hash.u32(counter.0);
            }
            Self::StaticAbility { source, program } => {
                hash.tag(3);
                hash.u32(source.slot);
                hash.u32(source.generation);
                hash.u32(program.index());
            }
            Self::StaticAbilityForOccurrence {
                source,
                program,
                occurrence,
            } => {
                hash.tag(6);
                hash.value(source);
                hash.u32(program.index());
                hash.u32(*occurrence);
            }
        }
    }
}
