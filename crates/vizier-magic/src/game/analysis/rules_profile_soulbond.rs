//! Compiler core fingerprint including typed copy keyword exceptions.
use vizier_core::Hash256;

pub(super) const SOULBOND_CORE_RULESET: Hash256 = Hash256([
    147, 149, 25, 68, 243, 234, 21, 180, 208, 164, 162, 77, 1, 222, 191, 124, 204, 102, 91, 175,
    215, 74, 22, 251, 183, 55, 150, 167, 203, 195, 135, 23,
]);

/// Measured by pinned normalization for this combined foundation inventory.
pub(super) const SOULBOND_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    155, 61, 160, 204, 135, 161, 238, 87, 160, 195, 203, 237, 141, 194, 223, 179, 21, 11, 72, 223,
    135, 236, 91, 120, 4, 25, 243, 112, 13, 66, 191, 129,
]);
