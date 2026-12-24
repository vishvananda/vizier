//! Ordered counter whitelist used by a bounded random placement.

use crate::CounterKind;

const KIND_BITS: usize = 6;
const KIND_MASK: i64 = (1 << KIND_BITS) - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RandomMissingCounterKinds(i64);

impl RandomMissingCounterKinds {
    pub const MAXIMUM_LEN: u16 = 10;

    /// Pack the listed kinds in source order, with trailing zero slots.
    pub fn new(kinds: impl IntoIterator<Item = CounterKind>) -> Option<Self> {
        let mut operand = 0;
        for (index, kind) in kinds.into_iter().enumerate() {
            let tag = kind.runtime_tag();
            if index >= usize::from(Self::MAXIMUM_LEN) || !(1..=KIND_MASK).contains(&tag) {
                return None;
            }
            operand |= tag << (index * KIND_BITS);
        }
        Self::decode(operand)
    }

    #[must_use]
    pub fn decode(operand: i64) -> Option<Self> {
        if operand <= 0 || operand >> (usize::from(Self::MAXIMUM_LEN) * KIND_BITS) != 0 {
            return None;
        }
        let mut remaining = operand;
        let mut seen = 0_u64;
        while remaining != 0 {
            let tag = remaining & KIND_MASK;
            CounterKind::from_runtime_tag(tag)?;
            let bit = 1_u64 << tag;
            if seen & bit != 0 {
                return None;
            }
            seen |= bit;
            remaining >>= KIND_BITS;
        }
        Some(Self(operand))
    }

    #[must_use]
    pub const fn operand(self) -> i64 {
        self.0
    }

    pub fn kinds(self) -> impl Iterator<Item = CounterKind> {
        (0..usize::from(Self::MAXIMUM_LEN))
            .map(move |index| (self.0 >> (index * KIND_BITS)) & KIND_MASK)
            .map_while(CounterKind::from_runtime_tag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitelist_decodes_only_ordered_contiguous_unique_counter_tags() {
        let kinds = [
            CounterKind::Flying,
            CounterKind::FirstStrike,
            CounterKind::Deathtouch,
            CounterKind::Hexproof,
            CounterKind::Lifelink,
            CounterKind::Menace,
            CounterKind::Reach,
            CounterKind::Trample,
            CounterKind::Vigilance,
            CounterKind::PlusOnePlusOne,
        ];
        let encoded = RandomMissingCounterKinds::new(kinds).unwrap().operand();
        let decoded = RandomMissingCounterKinds::decode(encoded).unwrap();
        assert!(decoded.kinds().eq(kinds));
        assert!(
            RandomMissingCounterKinds::new(kinds.into_iter().chain([CounterKind::Indestructible]))
                .is_none()
        );
        assert!(RandomMissingCounterKinds::new([CounterKind::Flying; 2]).is_none());
        // The six-bit random choice format must never truncate a wider
        // ordinary counter tag into a different kind.
        assert!(RandomMissingCounterKinds::new([CounterKind::Quest]).is_none());
        let first = CounterKind::Flying.runtime_tag();
        let later = CounterKind::Trample.runtime_tag() << (2 * KIND_BITS);
        for malformed in [0, -1, first | later, encoded | (1 << 60)] {
            assert!(RandomMissingCounterKinds::decode(malformed).is_none());
        }
    }
}
