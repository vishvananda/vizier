//! Capability profiles after the typed reversible Aura action.
use vizier_core::Hash256;

pub(super) const DEFAULT: Hash256 = Hash256([
    97, 85, 174, 203, 45, 69, 89, 124, 142, 93, 242, 239, 251, 189, 150, 95, 169, 116, 179, 22,
    116, 231, 63, 162, 239, 36, 241, 72, 59, 107, 183, 152,
]);

// The supported catalog adds reviewed card-specific capabilities to the full base.
pub(super) const SUPPORTED: Hash256 = Hash256([
    83, 174, 63, 135, 190, 88, 220, 176, 159, 18, 68, 227, 139, 168, 235, 0, 236, 156, 168, 228,
    94, 96, 145, 170, 53, 236, 39, 253, 209, 220, 142, 121,
]);
