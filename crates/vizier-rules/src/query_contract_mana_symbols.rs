//! Contract for a bounded set of cards whose printed costs are inspected.
use crate::{Capability, ValueType};

pub(super) fn signature() -> (&'static [ValueType], ValueType, Option<Capability>) {
    (
        &[ValueType::ObjectSet, ValueType::Int],
        ValueType::Int,
        Some(Capability::StateQuery),
    )
}
