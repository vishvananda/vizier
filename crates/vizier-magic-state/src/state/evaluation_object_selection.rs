//! Canonical encoding of the retained finite object-choice operands.
use super::ObjectSelectionInstruction;
use vizier_core::{CanonicalEncode, CanonicalHasher};
impl CanonicalEncode for ObjectSelectionInstruction {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.value(&self.player);
        hash.u32(u32::from(self.count));
        hash.bool(self.library_owner.is_some());
        hash.bool(self.policy.require_count);
        hash.bool(self.policy.ordered);
        hash.u64(self.candidates.len() as u64);
        for candidate in &self.candidates {
            hash.value(candidate);
        }
        if let Some(owner) = self.library_owner.filter(|owner| *owner != self.player) {
            hash.bytes(b"searched-library-owner-v1");
            hash.value(&owner);
        }
        // Written only for a random draw, so a choice keeps its hash.
        if self.by_chance {
            hash.bytes(b"objects-by-chance-v1");
        }
        // Written only with a test, so another choice keeps its hash.
        // Written only for a search, so another choice keeps its hash.
        if self.search {
            hash.bytes(b"objects-search-v1");
        }
        if let Some(test) = &self.test {
            hash.bytes(b"objects-set-test-v1");
            hash.value(test);
        }
    }
}

/// The condition that the whole answer of a selection meets (rule 608.2d).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionTest {
    DifferentNames,
    DifferentNumber(vizier_rules::ObjectNumber),
    TotalAtMost {
        number: vizier_rules::ObjectNumber,
        bound: i64,
    },
    /// Empty declines; otherwise the total must meet the bound.
    EmptyOrTotalAtLeast {
        number: vizier_rules::ObjectNumber,
        bound: i64,
    },
    /// The candidates of each group, in the printed order.
    OneForEach(Vec<Vec<vizier_core::ObjectId>>),
    DifferentControllers,
    DifferentOwners,
    AtLeast(i64),
}

impl CanonicalEncode for SelectionTest {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        match self {
            Self::DifferentNames => hash.u32(1),
            Self::DifferentControllers => hash.u32(5),
            Self::DifferentOwners => hash.u32(6),
            Self::AtLeast(bound) => {
                hash.u32(7);
                hash.u64(bound.cast_unsigned());
            }
            Self::DifferentNumber(number) => {
                hash.u32(2);
                hash.u32(u32::from(number.tag()));
            }
            Self::TotalAtMost { number, bound } => {
                hash.u32(3);
                hash.u32(u32::from(number.tag()));
                hash.u64(bound.cast_unsigned());
            }
            Self::EmptyOrTotalAtLeast { number, bound } => {
                hash.u32(8);
                hash.u32(u32::from(number.tag()));
                hash.u64(bound.cast_unsigned());
            }
            Self::OneForEach(groups) => {
                hash.u32(4);
                hash.u64(groups.len() as u64);
                for group in groups {
                    hash.u64(group.len() as u64);
                    for object in group {
                        hash.value(object);
                    }
                }
            }
        }
    }
}
