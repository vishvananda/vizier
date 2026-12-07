//! Stable catalog encodings for costs that bind a companion trigger.
use vizier_core::CanonicalHasher;

pub(super) fn player(
    hash: &mut CanonicalHasher,
    counter: crate::CounterKind,
    minimum: u16,
    ordinal: u32,
) {
    hash.tag(23);
    hash.tag(counter.tag());
    hash.u32(u32::from(minimum));
    hash.u32(ordinal);
}
