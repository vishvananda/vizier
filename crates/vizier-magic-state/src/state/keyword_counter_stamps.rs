//! The latest positive placement of each live counter kind that grants a keyword.
use std::collections::BTreeMap;
use vizier_content_magic::GrantedKeyword;

use super::{CounterBag, CounterKindId, GameInt, ObjectRole, Timestamp};
use crate::counter_kind::kind_id;

/// Retain stamps only on objects that have keyword counters.
pub type KeywordCounterStamps<T = Timestamp> = Option<Box<BTreeMap<CounterKindId, T>>>;

pub fn keyword(kind: CounterKindId) -> Option<GrantedKeyword> {
    GrantedKeyword::COUNTERS
        .iter()
        .find_map(|&(counter, keyword)| (kind_id(counter) == kind).then_some(keyword))
}

/// Triggered keywords carry a catalog ability instead of a keyword bit.
pub const KIND_COUNT: usize = GrantedKeyword::COUNTERS.len() + 1;

fn grants_ability(kind: CounterKindId) -> bool {
    kind == crate::counter_kind::EXALTED_COUNTER || keyword(kind).is_some()
}

/// The stamp domain and counter bag must name the same live keyword kinds.
#[must_use]
pub fn matches_bag<T>(stamps: &KeywordCounterStamps<T>, counters: &CounterBag) -> bool {
    let mut expected = counters
        .iter()
        .filter(|(kind, amount)| **amount > GameInt::ZERO && grants_ability(**kind))
        .map(|(kind, _)| kind);
    match stamps {
        Some(stamps) => !stamps.is_empty() && stamps.keys().eq(expected),
        None => expected.next().is_none(),
    }
}

pub fn valid_at(
    stamps: &KeywordCounterStamps,
    counters: &CounterBag,
    role: &ObjectRole,
    latest: Timestamp,
) -> bool {
    let earliest = match role {
        ObjectRole::Permanent(permanent) => permanent.battlefield_timestamp.max(Timestamp(1)),
        ObjectRole::ZoneCard
        | ObjectRole::Spell(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => Timestamp(1),
    };
    matches_bag(stamps, counters)
        && stamps.as_deref().is_none_or(|stamps| {
            stamps
                .values()
                .all(|&timestamp| earliest <= timestamp && timestamp <= latest)
        })
}

/// Stamp the initial keyword counters on an object entering or being set up.
#[must_use]
pub fn initial(counters: &CounterBag, timestamp: Timestamp) -> KeywordCounterStamps {
    let stamps: BTreeMap<_, _> = counters
        .iter()
        .filter(|(kind, amount)| **amount > GameInt::ZERO && grants_ability(**kind))
        .map(|(&kind, _)| (kind, timestamp))
        .collect();
    (!stamps.is_empty()).then(|| Box::new(stamps))
}

pub(super) fn apply_change(
    stamps: &mut KeywordCounterStamps,
    kind: CounterKindId,
    before: GameInt,
    after: GameInt,
    timestamp: Timestamp,
) {
    if after > before && grants_ability(kind) {
        stamps
            .get_or_insert_with(Box::default)
            .insert(kind, timestamp);
    } else if after == GameInt::ZERO
        && let Some(values) = stamps.as_mut()
    {
        values.remove(&kind);
        if values.is_empty() {
            *stamps = None;
        }
    }
}

pub fn map<T, U, E>(
    stamps: Option<&BTreeMap<CounterKindId, T>>,
    mut bind: impl FnMut(&T) -> Result<U, E>,
) -> Result<KeywordCounterStamps<U>, E> {
    stamps
        .map(|stamps| {
            stamps
                .iter()
                .map(|(&kind, time)| Ok((kind, bind(time)?)))
                .collect::<Result<BTreeMap<_, _>, _>>()
                .map(Box::new)
        })
        .transpose()
}
