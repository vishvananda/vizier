//! Measured full-profile fingerprint after integrating devour and offspring on the current base.
use vizier_core::Hash256;

pub(super) const OFFSPRING_DEFAULT_CORE_RULESET: Hash256 = Hash256([
    171, 154, 234, 112, 51, 152, 23, 226, 155, 29, 20, 228, 92, 217, 208, 142, 1, 24, 83, 201, 29,
    138, 108, 104, 37, 164, 63, 139, 238, 72, 205, 8,
]);

/// Measured by the pinned normalization preview for the combined registry.
pub(super) const OFFSPRING_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    128, 167, 178, 241, 123, 249, 112, 251, 210, 189, 116, 255, 93, 172, 7, 149, 34, 205, 66, 237,
    210, 235, 124, 61, 78, 87, 21, 234, 187, 34, 63, 192,
]);
