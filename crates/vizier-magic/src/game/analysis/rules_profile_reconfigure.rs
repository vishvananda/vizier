//! Production compiler fingerprint after registering source detachment.
use vizier_core::Hash256;
pub(super) const RECONFIGURE_CORE_RULESET: Hash256 = Hash256([
    253, 85, 33, 209, 234, 18, 49, 205, 184, 93, 194, 56, 133, 133, 159, 95, 12, 223, 35, 3, 135,
    187, 115, 68, 208, 217, 167, 153, 165, 55, 137, 147,
]);

/// Core capabilities measured on the normalized supported catalog. Admission
/// remains scoped to the caller's declared, validated card inventory.
pub(super) const RECONFIGURE_SUPPORTED_RULESET: Hash256 = Hash256([
    136, 153, 183, 181, 130, 65, 27, 242, 42, 237, 77, 6, 39, 223, 128, 214, 237, 142, 7, 149, 160,
    145, 71, 56, 165, 234, 116, 204, 73, 16, 250, 45,
]);
