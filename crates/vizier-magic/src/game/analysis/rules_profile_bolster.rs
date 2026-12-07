//! Measured default capability fingerprint after adding the typed Bolster action.
use vizier_core::Hash256;
pub(super) const BOLSTER_CORE_RULESET: Hash256 = Hash256([
    133, 22, 185, 66, 14, 61, 2, 90, 28, 50, 230, 81, 164, 189, 142, 254, 192, 182, 59, 64, 134,
    186, 209, 166, 168, 187, 71, 35, 53, 90, 238, 223,
]);

/// Measured from the pinned normalization preview after the combined foundation merge.
pub(super) const BOLSTER_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    107, 44, 210, 23, 241, 55, 109, 114, 108, 62, 132, 126, 145, 66, 94, 244, 43, 18, 62, 127, 5,
    7, 242, 170, 147, 209, 32, 117, 21, 3, 12, 151,
]);
