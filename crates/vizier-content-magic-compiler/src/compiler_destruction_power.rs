//! Power-bounded destruction uses the shared numeric target predicate.
use crate::{TargetSpecNumericValue, TargetSpecPredicate};

pub(super) fn is_power_target(predicate: &TargetSpecPredicate) -> bool {
    matches!(predicate, TargetSpecPredicate::ObjectNumericComparison(comparison)
        if comparison.value == TargetSpecNumericValue::Power)
}

#[cfg(test)]
#[path = "compiler_destruction_power_tests.rs"]
mod tests;

#[cfg(test)]
pub(super) use tests::power_bounds_compile_render_and_round_trip;
