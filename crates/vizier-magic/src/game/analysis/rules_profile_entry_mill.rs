//! Measured full compiler profile with optional post-mill graveyard selection.
use vizier_core::Hash256;

pub(super) const ENTRY_MILL_DEFAULT_CORE_RULESET: Hash256 = Hash256([
    182, 91, 39, 241, 235, 184, 231, 168, 132, 105, 115, 222, 61, 167, 75, 72, 73, 0, 72, 54, 135,
    211, 98, 91, 99, 162, 197, 207, 156, 9, 223, 150,
]);

/// Measured from the pinned publication preview's regenerated supported pack.
pub(super) const ENTRY_MILL_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    130, 199, 48, 193, 12, 200, 137, 20, 46, 39, 214, 110, 150, 96, 160, 211, 93, 133, 151, 56, 70,
    174, 22, 103, 18, 34, 12, 143, 101, 75, 105, 125,
]);
