//! Combined compiler core fingerprint with the shared typed clash action.
use vizier_core::Hash256;

pub(super) const CLASH_CORE_RULESET: Hash256 = Hash256([
    18, 251, 164, 41, 80, 184, 205, 209, 203, 216, 47, 196, 82, 107, 13, 192, 241, 176, 202, 188,
    162, 222, 54, 228, 211, 57, 183, 146, 24, 9, 125, 92,
]);

pub(super) const CLASH_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    150, 4, 23, 28, 167, 194, 77, 87, 40, 192, 251, 31, 20, 240, 53, 26, 171, 242, 8, 196, 212,
    119, 209, 60, 165, 156, 55, 177, 65, 108, 233, 112,
]);
