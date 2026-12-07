//! Pinned capability profile after the typed discover action.
use vizier_core::Hash256;
pub(super) const DISCOVER_CORE_RULESET: Hash256 = Hash256([
    131, 95, 188, 236, 255, 7, 44, 141, 167, 185, 221, 15, 243, 30, 17, 182, 99, 85, 209, 231, 52,
    31, 217, 117, 198, 36, 30, 159, 127, 169, 226, 17,
]);

// Production normalization includes the assigned discover exemplars.
pub(super) const DISCOVER_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    26, 58, 220, 46, 244, 96, 235, 195, 107, 149, 223, 144, 106, 169, 125, 174, 46, 191, 83, 134,
    47, 100, 230, 56, 95, 88, 61, 84, 210, 176, 51, 212,
]);
