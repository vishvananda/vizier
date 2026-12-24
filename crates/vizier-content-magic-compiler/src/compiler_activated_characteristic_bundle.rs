//! One-shot characteristic selections reuse the static characteristic vocabulary.

#[path = "compiler_activated_characteristic_bundle_lower.rs"]
mod lowering;
pub(super) use lowering::{contributions, lower};
