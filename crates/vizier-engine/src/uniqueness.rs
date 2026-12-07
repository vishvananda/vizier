//! Canonical conflict groups and survivor removal for uniqueness rules.
//! Games supply eligibility and the complete grouping key (including controller
//! or other ownership scope). Decision timing and departures remain separate.
use std::collections::BTreeMap;

pub struct Groups<K, V> {
    values: BTreeMap<K, Vec<V>>,
}
impl<K, V> Default for Groups<K, V> {
    fn default() -> Self {
        Self {
            values: BTreeMap::new(),
        }
    }
}
impl<K: Ord, V: Ord> Groups<K, V> {
    /// Register one eligible occurrence. The caller enumerates each occurrence
    /// once; this procedure does not silently deduplicate supplied occurrences.
    pub fn insert(&mut self, key: K, value: V) {
        self.values.entry(key).or_default().push(value);
    }
    /// Retain only conflicts, ordered by key with members in identity order.
    pub fn conflicts(self) -> impl Iterator<Item = (K, Vec<V>)> {
        self.values.into_iter().filter_map(|(key, mut values)| {
            if values.len() < 2 {
                return None;
            }
            values.sort_unstable();
            Some((key, values))
        })
    }
}

/// Exclude the chosen survivor in the group's existing order. A choice outside
/// the group is refused rather than interpreted as removing every member.
pub fn excluded<'a, V: PartialEq>(
    members: &'a [V],
    survivor: &'a V,
) -> Option<impl Iterator<Item = &'a V>> {
    members
        .contains(survivor)
        .then(|| members.iter().filter(move |member| *member != survivor))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conflicts_are_canonical_and_scoped_by_the_complete_key() {
        let input = [
            ((2, 8), 5),
            ((1, 9), 7),
            ((1, 8), 4),
            ((2, 8), 2),
            ((1, 8), 1),
        ];
        for reverse in [false, true] {
            let mut groups = Groups::default();
            let mut input = input.to_vec();
            if reverse {
                input.reverse();
            }
            for (key, value) in input {
                groups.insert(key, value);
            }
            assert_eq!(
                groups.conflicts().collect::<Vec<_>>(),
                [((1, 8), vec![1, 4]), ((2, 8), vec![2, 5])]
            );
        }
        assert!(Groups::<u8, u8>::default().conflicts().next().is_none());
    }
    #[test]
    fn survivor_refusal_and_victim_order_do_not_mutate_a_group() {
        let members = [7, 2, 9];
        assert_eq!(
            excluded(&members, &2).unwrap().copied().collect::<Vec<_>>(),
            [7, 9]
        );
        assert!(excluded(&members, &1).is_none());
        assert!(excluded::<u8>(&[], &1).is_none());
        assert_eq!(members, [7, 2, 9]);
        assert_eq!(excluded(&[4, 4], &4).unwrap().count(), 0);
    }
}
