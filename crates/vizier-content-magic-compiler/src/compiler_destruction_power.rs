//! Power-bounded destruction uses the shared numeric target predicate.

#[cfg(test)]
#[path = "compiler_destruction_power_tests.rs"]
mod tests;

#[cfg(test)]
pub(super) use tests::power_bounds_compile_render_and_round_trip;
