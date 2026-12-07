//! Measured capability profiles after adding the typed Awaken casting action.
//! Historical profiles stay admitted with their original fingerprints.
use vizier_core::Hash256;

pub(super) const AWAKEN_DEFAULT_CORE_RULESET: Hash256 = Hash256([
    232, 120, 79, 77, 65, 22, 165, 32, 113, 61, 21, 65, 26, 148, 176, 222, 191, 12, 3, 193, 32,
    182, 218, 4, 38, 188, 39, 110, 243, 7, 101, 52,
]);

// Current main plus the appended Awaken action, preserving historical profiles.
pub(super) const INTEGRATED_DEFAULT: Hash256 = Hash256([
    113, 31, 227, 181, 56, 38, 56, 184, 10, 155, 37, 60, 225, 35, 56, 169, 161, 44, 163, 240, 227,
    80, 49, 223, 173, 112, 3, 216, 148, 248, 137, 115,
]);

pub(super) const INTEGRATED_SUPPORTED: Hash256 = Hash256([
    122, 118, 51, 227, 119, 72, 44, 17, 112, 72, 143, 88, 164, 83, 203, 7, 205, 134, 131, 128, 146,
    131, 105, 222, 29, 191, 115, 206, 117, 198, 65, 253,
]);

// The supported pack adds the entry-energy casting procedure to the Awaken base.
pub(super) const ENERGY_SUPPORTED: Hash256 = Hash256([
    109, 54, 87, 143, 223, 226, 112, 241, 36, 56, 6, 71, 200, 58, 229, 7, 161, 10, 218, 211, 200,
    150, 187, 58, 224, 159, 240, 130, 208, 200, 122, 95,
]);
