//! Measured fingerprints after the shared creation-and-attachment action.
use vizier_core::Hash256;

pub(super) const LIVING_WEAPON_DEFAULT_RULESET: Hash256 = Hash256([
    151, 31, 204, 161, 115, 227, 211, 47, 10, 6, 254, 40, 161, 43, 156, 25, 126, 135, 162, 133,
    148, 193, 190, 60, 239, 182, 184, 38, 207, 101, 69, 182,
]);

pub(super) const LIVING_WEAPON_SUPPORTED_RULESET: Hash256 = Hash256([
    178, 152, 69, 168, 239, 213, 49, 116, 177, 19, 195, 155, 164, 93, 128, 241, 33, 70, 76, 252,
    215, 97, 86, 118, 169, 79, 1, 223, 204, 49, 109, 164,
]);
