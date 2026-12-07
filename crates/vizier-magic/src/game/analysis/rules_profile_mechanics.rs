//! Core fingerprints of the normalized retrace, miracle, assist and teamwork integration.
use vizier_core::Hash256;
pub(super) const CORE: Hash256 = Hash256([
    251, 82, 37, 135, 21, 226, 72, 185, 226, 62, 113, 234, 102, 237, 180, 213, 92, 220, 21, 149,
    191, 98, 230, 204, 15, 105, 169, 216, 153, 237, 111, 28,
]);
pub(super) const PRIOR_SUPPORTED: Hash256 = Hash256([
    24, 235, 184, 247, 179, 254, 109, 35, 187, 107, 115, 150, 133, 42, 23, 37, 214, 22, 195, 147,
    172, 41, 175, 166, 107, 119, 152, 142, 212, 77, 243, 196,
]);
pub(super) const SUPPORTED: Hash256 = Hash256([
    90, 89, 243, 66, 139, 94, 116, 222, 184, 230, 79, 17, 255, 234, 151, 251, 82, 151, 100, 148,
    167, 35, 112, 214, 211, 216, 17, 155, 148, 141, 148, 157,
]);
