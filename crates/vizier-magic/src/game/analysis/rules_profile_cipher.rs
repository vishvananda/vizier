//! Measured full and combined supported profiles after adding typed Cipher actions.
use vizier_core::Hash256;

pub(super) const CIPHER_DEFAULT_CORE_RULESET: Hash256 = Hash256([
    185, 43, 30, 188, 218, 30, 188, 212, 59, 141, 173, 13, 163, 91, 8, 189, 105, 45, 253, 29, 218,
    165, 123, 19, 89, 189, 182, 144, 121, 136, 166, 65,
]);
pub(super) const CIPHER_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    1, 207, 126, 174, 143, 87, 119, 199, 209, 144, 185, 93, 207, 49, 220, 66, 219, 42, 55, 180,
    130, 35, 23, 47, 113, 49, 2, 21, 35, 239, 90, 120,
]);
