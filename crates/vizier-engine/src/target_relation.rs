//! Relations that the chosen targets of one group must hold together.
//!
//! The game states what each candidate contributes. This module only decides
//! whether a proposed answer holds, in one pass over the answer, so no pair of
//! candidates is ever enumerated.

use std::collections::{BTreeMap, BTreeSet};

/// How the values of the chosen targets are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TargetGroupRule {
    /// No value belongs to two chosen targets.
    Distinct,
    /// One value belongs to every chosen target.
    Shared,
    /// Each chosen target takes a different one of its values.
    OnePerKey,
    /// The first values of the chosen targets sum to at most this.
    TotalAtMost(i64),
    /// No chosen target is chosen for the group of this id ("another
    /// target"). It reads that group's answer, not values.
    OtherThanGroup(u32),
    /// Each chosen target has the value of what the group of this id chose.
    /// The members also give a value to each target that the group can
    /// choose.
    ControlledByChosenOf(u32),
    /// The value of each chosen target is no greater than that of what the
    /// group of this id chose. The members also give a value to each target
    /// that the group can choose.
    AtMostChosenOf(u32),
}

impl TargetGroupRule {
    /// The other group whose answer the rule reads.
    #[must_use]
    pub const fn named_group(self) -> Option<u32> {
        match self {
            Self::OtherThanGroup(group)
            | Self::ControlledByChosenOf(group)
            | Self::AtMostChosenOf(group) => Some(group),
            Self::Distinct | Self::Shared | Self::OnePerKey | Self::TotalAtMost(_) => None,
        }
    }
}

/// One relation of a target group, with the values of each candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetGroupRelation<T> {
    pub rule: TargetGroupRule,
    /// A target that is not a member cannot be chosen.
    pub members: Vec<(T, Vec<i64>)>,
}

impl<T: Ord> TargetGroupRelation<T> {
    /// Whether the chosen targets hold the relation.
    #[must_use]
    pub fn holds(&self, chosen: &[T]) -> bool {
        // Each reads another group's answer: the caller checks it.
        if self.rule.named_group().is_some() {
            return true;
        }
        let members: BTreeMap<&T, &[i64]> = self
            .members
            .iter()
            .map(|(member, values)| (member, values.as_slice()))
            .collect();
        chosen
            .iter()
            .map(|target| members.get(target).copied())
            .collect::<Option<Vec<_>>>()
            .is_some_and(|values| satisfies(self.rule, &values))
    }
}

/// Whether the values of one proposed answer satisfy `rule`. The rule over
/// another group reads no value; the caller checks it over both answers.
#[must_use]
pub fn satisfies(rule: TargetGroupRule, chosen: &[&[i64]]) -> bool {
    match rule {
        TargetGroupRule::Distinct => {
            let mut seen = BTreeSet::new();
            chosen.iter().all(|values| {
                values
                    .iter()
                    .copied()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .all(|value| seen.insert(value))
            })
        }
        TargetGroupRule::Shared => {
            let Some((first, rest)) = chosen.split_first() else {
                return true;
            };
            if rest.is_empty() {
                return true;
            }
            let mut common: BTreeSet<i64> = first.iter().copied().collect();
            for values in rest {
                common.retain(|value| values.contains(value));
            }
            !common.is_empty()
        }
        TargetGroupRule::OtherThanGroup(_)
        | TargetGroupRule::ControlledByChosenOf(_)
        | TargetGroupRule::AtMostChosenOf(_) => true,
        TargetGroupRule::OnePerKey => matching(chosen) == chosen.len(),
        TargetGroupRule::TotalAtMost(limit) => {
            chosen
                .iter()
                .map(|values| i128::from(values.first().copied().unwrap_or(0)))
                .sum::<i128>()
                <= i128::from(limit)
        }
    }
}

/// Whether some answer of `minimum` targets can satisfy `rule`.
#[must_use]
pub fn can_satisfy(rule: TargetGroupRule, candidates: &[&[i64]], minimum: usize) -> bool {
    if minimum == 0 {
        return true;
    }
    match rule {
        TargetGroupRule::Distinct => {
            let mut seen = BTreeSet::new();
            let mut taken = 0_usize;
            for values in candidates {
                if values.iter().all(|value| !seen.contains(value)) {
                    seen.extend(values.iter().copied());
                    taken += 1;
                }
            }
            taken >= minimum
        }
        TargetGroupRule::Shared => {
            if minimum == 1 {
                return !candidates.is_empty();
            }
            let mut counts = BTreeMap::new();
            for values in candidates {
                for value in values.iter().copied().collect::<BTreeSet<_>>() {
                    *counts.entry(value).or_insert(0_usize) += 1;
                }
            }
            counts.values().any(|count| *count >= minimum)
        }
        TargetGroupRule::OtherThanGroup(_)
        | TargetGroupRule::ControlledByChosenOf(_)
        | TargetGroupRule::AtMostChosenOf(_) => true,
        TargetGroupRule::OnePerKey => matching(candidates) >= minimum,
        TargetGroupRule::TotalAtMost(limit) => {
            let mut values = candidates
                .iter()
                .map(|values| i128::from(values.first().copied().unwrap_or(0)))
                .collect::<Vec<_>>();
            values.sort_unstable();
            values.len() >= minimum
                && values.iter().take(minimum).sum::<i128>() <= i128::from(limit)
        }
    }
}

/// The largest number of entries that can each take a value of their own.
/// The values name printed classes, so there are few of them.
fn matching(entries: &[&[i64]]) -> usize {
    fn place(
        entry: usize,
        entries: &[&[i64]],
        visited: &mut BTreeSet<i64>,
        owner: &mut BTreeMap<i64, usize>,
    ) -> bool {
        for &value in entries[entry] {
            if !visited.insert(value) {
                continue;
            }
            let free = match owner.get(&value).copied() {
                None => true,
                Some(other) => place(other, entries, visited, owner),
            };
            if free {
                owner.insert(value, entry);
                return true;
            }
        }
        false
    }
    let mut owner = BTreeMap::new();
    let mut count = 0;
    for entry in 0..entries.len() {
        if place(entry, entries, &mut BTreeSet::new(), &mut owner) {
            count += 1;
        }
    }
    count
}

/// One group of a proposed answer: its id, its relations and what it chose.
pub type AnsweredGroup<'a, T> = (u32, &'a [TargetGroupRelation<T>], &'a [T]);

/// Whether a whole answer holds every relation: each group's own, and those
/// that read the answer of another group.
#[must_use]
pub fn answer_holds<T: Ord>(groups: &[AnsweredGroup<'_, T>]) -> bool {
    groups.iter().all(|(_, relations, chosen)| {
        relations.iter().all(|relation| match relation.rule {
            TargetGroupRule::OtherThanGroup(other) => {
                let chosen = chosen.iter().collect::<BTreeSet<_>>();
                !groups.iter().any(|(id, _, earlier)| {
                    *id == other && earlier.iter().any(|target| chosen.contains(target))
                })
            }
            TargetGroupRule::ControlledByChosenOf(other) => {
                let values: BTreeMap<&T, &[i64]> = relation
                    .members
                    .iter()
                    .map(|(member, values)| (member, values.as_slice()))
                    .collect();
                let named = groups
                    .iter()
                    .filter(|(id, _, _)| *id == other)
                    .flat_map(|(_, _, earlier)| earlier.iter())
                    .filter_map(|target| values.get(target).copied())
                    .flatten()
                    .copied()
                    .collect::<BTreeSet<_>>();
                chosen.iter().all(|target| {
                    values
                        .get(target)
                        .is_some_and(|held| held.iter().any(|value| named.contains(value)))
                })
            }
            TargetGroupRule::AtMostChosenOf(other) => {
                let values: BTreeMap<&T, &[i64]> = relation
                    .members
                    .iter()
                    .map(|(member, values)| (member, values.as_slice()))
                    .collect();
                let bound = groups
                    .iter()
                    .filter(|(id, _, _)| *id == other)
                    .flat_map(|(_, _, earlier)| earlier.iter())
                    .filter_map(|target| values.get(target).copied())
                    .flatten()
                    .copied()
                    .max();
                chosen.iter().all(|target| {
                    values
                        .get(target)
                        .and_then(|held| held.first().copied())
                        .is_some_and(|held| bound.is_some_and(|bound| held <= bound))
                })
            }
            TargetGroupRule::Distinct
            | TargetGroupRule::Shared
            | TargetGroupRule::OnePerKey
            | TargetGroupRule::TotalAtMost(_) => relation.holds(chosen),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relation(rule: TargetGroupRule, values: &[&[i64]]) -> TargetGroupRelation<usize> {
        TargetGroupRelation {
            rule,
            members: values
                .iter()
                .map(|values| values.to_vec())
                .enumerate()
                .collect(),
        }
    }

    #[test]
    fn distinct_and_shared_read_the_values_of_the_chosen_targets() {
        let distinct = relation(TargetGroupRule::Distinct, &[&[1], &[1], &[2, 2], &[]]);
        assert!(distinct.holds(&[0, 2, 3]));
        assert!(!distinct.holds(&[0, 1]));
        let shared = relation(TargetGroupRule::Shared, &[&[1, 2], &[2], &[3]]);
        assert!(shared.holds(&[0, 1]));
        assert!(!shared.holds(&[0, 2]));
        assert!(shared.holds(&[2]));
        assert!(!shared.holds(&[9]));
    }

    #[test]
    fn one_per_key_matches_each_target_to_its_own_class() {
        let classes = relation(TargetGroupRule::OnePerKey, &[&[1, 2], &[1], &[1]]);
        assert!(classes.holds(&[0, 1]));
        assert!(!classes.holds(&[1, 2]));
    }

    #[test]
    fn a_total_limit_is_read_over_a_thousand_candidates() {
        let values = vec![[1_i64]; 1_000];
        let views = values.iter().map(<[i64; 1]>::as_slice).collect::<Vec<_>>();
        let limit = TargetGroupRule::TotalAtMost(6);
        assert!(can_satisfy(limit, &views, 6));
        assert!(!can_satisfy(limit, &views, 7));
        let all = relation(limit, &views);
        assert!(all.holds(&[0, 1, 2, 3, 4, 999]));
        assert!(!all.holds(&[0, 1, 2, 3, 4, 5, 999]));
        let chosen = (0..1_000).collect::<Vec<_>>();
        assert!(relation(TargetGroupRule::TotalAtMost(1_000), &views).holds(&chosen));
    }

    #[test]
    fn another_target_reads_the_answer_of_the_other_group() {
        let other = [relation(TargetGroupRule::OtherThanGroup(1), &[])];
        assert!(answer_holds(&[
            (1, &[][..], &[4][..]),
            (2, &other[..], &[5][..])
        ]));
        assert!(!answer_holds(&[
            (1, &[][..], &[4][..]),
            (2, &other[..], &[4][..])
        ]));
    }
}
