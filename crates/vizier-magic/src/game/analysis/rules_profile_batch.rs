//! Measured core fingerprints after integrating storm and modal search contracts.
use vizier_core::Hash256;
pub(super) const BATCH_DEFAULT_CORE_RULESET: Hash256 = Hash256([
    234, 69, 108, 94, 237, 171, 241, 232, 22, 215, 145, 230, 209, 214, 122, 208, 178, 168, 233, 79,
    51, 60, 50, 96, 14, 151, 182, 174, 233, 167, 22, 125,
]);
pub(super) const BATCH_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    3, 154, 147, 185, 162, 62, 253, 216, 5, 89, 32, 220, 212, 60, 82, 218, 181, 117, 21, 222, 193,
    118, 129, 160, 191, 212, 115, 135, 182, 136, 157, 174,
]);
pub(super) const BATCH_ANALYSIS_CORE_RULESET: Hash256 = Hash256([
    40, 52, 65, 83, 228, 219, 157, 219, 235, 71, 139, 201, 64, 205, 189, 251, 72, 45, 155, 74, 144,
    106, 151, 8, 10, 188, 240, 178, 84, 49, 109, 165,
]);

// The supported corpus now declares the typed Ascend action alongside the existing contracts.
pub(super) const ASCEND_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    232, 208, 173, 219, 61, 216, 80, 9, 215, 198, 86, 122, 200, 131, 24, 17, 237, 202, 103, 187,
    201, 63, 23, 134, 222, 100, 104, 21, 177, 199, 209, 92,
]);
