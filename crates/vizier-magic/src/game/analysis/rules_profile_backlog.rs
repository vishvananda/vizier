//! Measured profiles after the 2026-10-21 backlog integration. The compiler
//! default is main's initiative profile plus exactly the ten core actions the
//! backlog packets append; each packet's own profile stays admitted.
use vizier_core::Hash256;

/// The full default's core as `core_hash` reads it, with Airbend set aside.
pub(super) const DEFAULT_CORE: Hash256 = Hash256([
    23, 208, 15, 88, 220, 185, 196, 120, 117, 161, 142, 90, 130, 41, 241, 164, 95, 21, 52, 169,
    182, 62, 31, 154, 186, 91, 132, 27, 203, 217, 155, 255,
]);

/// The regenerated supported inventory, which uses some of the backlog's actions.
pub(super) const SUPPORTED_CORE: Hash256 = Hash256([
    79, 30, 139, 104, 73, 166, 105, 173, 192, 133, 36, 25, 89, 160, 194, 13, 0, 33, 89, 148, 114,
    135, 188, 179, 206, 240, 146, 97, 163, 250, 52, 41,
]);
