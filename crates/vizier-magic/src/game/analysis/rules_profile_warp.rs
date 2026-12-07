//! Measured combined full-profile fingerprint with the typed Warp action.
use vizier_core::Hash256;
pub(super) const WARP_DEFAULT_CORE_RULESET: Hash256 = Hash256([
    201, 23, 121, 154, 113, 180, 128, 133, 195, 233, 76, 20, 194, 161, 48, 202, 188, 106, 105, 78,
    84, 236, 251, 128, 227, 100, 182, 4, 238, 99, 37, 42,
]);
pub(super) const WARP_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    205, 90, 136, 144, 142, 223, 201, 76, 166, 9, 48, 107, 54, 205, 131, 131, 146, 167, 56, 217, 7,
    14, 230, 180, 174, 51, 130, 238, 237, 4, 17, 30,
]);
