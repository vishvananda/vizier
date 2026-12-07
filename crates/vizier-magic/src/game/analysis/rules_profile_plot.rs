//! The exact core capability fingerprint after adding plot's typed actions.
use vizier_core::Hash256;

pub(super) const PLOT_CORE_RULESET: Hash256 = Hash256([
    144, 193, 146, 220, 142, 139, 25, 23, 45, 99, 48, 27, 173, 138, 72, 161, 243, 252, 111, 180,
    57, 255, 150, 68, 148, 234, 63, 68, 225, 141, 30, 21,
]);

// The supported catalog exposes only capabilities actually compiled into cards.
pub(super) const PLOT_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    66, 196, 28, 163, 182, 231, 111, 164, 166, 118, 178, 33, 55, 14, 81, 116, 155, 231, 142, 239,
    193, 234, 17, 132, 1, 39, 106, 188, 128, 229, 226, 61,
]);
