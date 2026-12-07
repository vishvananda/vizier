//! Public player predicates read one player value and return a boolean.
use crate::{Capability, ValueType};

pub(super) fn predicate_signature() -> (&'static [ValueType], ValueType, Option<Capability>) {
    (
        &[ValueType::Player],
        ValueType::Bool,
        Some(Capability::StateQuery),
    )
}

pub(super) fn integer_signature() -> (&'static [ValueType], ValueType, Option<Capability>) {
    (
        &[ValueType::Player],
        ValueType::Int,
        Some(Capability::StateQuery),
    )
}
