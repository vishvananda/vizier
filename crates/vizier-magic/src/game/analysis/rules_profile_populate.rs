//! Default capability fingerprint after admitting the shared populate action.
use vizier_core::Hash256;

pub(super) const POPULATE_CORE_RULESET: Hash256 = Hash256([
    99, 87, 30, 198, 119, 46, 95, 7, 14, 13, 201, 33, 49, 184, 133, 60, 61, 51, 40, 59, 107, 216,
    213, 139, 208, 225, 101, 33, 81, 101, 140, 220,
]);

/// Supported-pack capability closure with both foundation families.
pub(super) const POPULATE_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    91, 251, 127, 82, 7, 191, 244, 89, 111, 128, 35, 100, 170, 24, 246, 197, 210, 70, 16, 78, 219,
    0, 82, 218, 12, 194, 86, 5, 254, 194, 42, 167,
]);
