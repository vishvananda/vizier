//! Measured full-profile fingerprint after the shared typed blight action.
use vizier_core::Hash256;
pub(super) const BLIGHT_DEFAULT_CORE_RULESET: Hash256 = Hash256([
    18, 234, 219, 225, 127, 171, 74, 118, 244, 27, 94, 55, 216, 42, 8, 98, 249, 109, 149, 151, 19,
    119, 233, 174, 23, 157, 109, 133, 131, 174, 16, 18,
]);

pub(super) const BLIGHT_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    247, 108, 97, 94, 243, 13, 63, 250, 137, 37, 206, 192, 76, 85, 40, 92, 120, 98, 10, 59, 82, 64,
    223, 122, 243, 137, 176, 58, 155, 231, 73, 56,
]);
