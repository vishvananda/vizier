//! Fresh core fingerprints after adding the shared flip action.
use vizier_core::Hash256;

pub(super) const FLIP_ANALYSIS_CORE_RULESET: Hash256 = Hash256([
    166, 166, 180, 151, 249, 157, 170, 62, 239, 241, 123, 108, 127, 187, 56, 237, 117, 10, 87, 158,
    156, 137, 141, 110, 128, 185, 60, 236, 233, 43, 119, 61,
]);

pub(super) const FLIP_DEFAULT_CORE_RULESET: Hash256 = Hash256([
    19, 225, 162, 133, 164, 21, 241, 193, 247, 169, 134, 106, 53, 166, 85, 187, 175, 113, 108, 91,
    247, 185, 48, 161, 134, 143, 253, 221, 189, 20, 168, 3,
]);

// The normalized supported pack includes the flip capability alongside main's actions.
pub(super) const FLIP_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    3, 69, 65, 115, 181, 165, 221, 33, 246, 11, 248, 173, 216, 204, 178, 99, 26, 202, 143, 43, 73,
    165, 100, 228, 225, 133, 95, 230, 15, 54, 114, 44,
]);
