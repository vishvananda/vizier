//! Combined compiler profiles measured after embalm, chosen-color mana and emerge.
use vizier_core::Hash256;

pub(super) const EMBALM_DEFAULT_CORE_RULESET: Hash256 = Hash256([
    11, 38, 97, 110, 181, 111, 246, 99, 127, 130, 165, 6, 105, 75, 73, 182, 80, 183, 120, 144, 196,
    21, 155, 203, 222, 239, 171, 20, 40, 131, 225, 142,
]);

/// Combined supported source profile measured by the retained renown/strive admission test.
pub(super) const EMBALM_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    190, 21, 96, 133, 253, 212, 111, 17, 49, 170, 145, 219, 112, 179, 203, 141, 176, 63, 155, 116,
    221, 225, 154, 211, 165, 130, 31, 221, 117, 1, 249, 126,
]);

/// Combined supported profile after the Hideaway and spell-reduction foundations.
pub(super) const HIDEAWAY_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    232, 6, 229, 178, 141, 79, 167, 134, 243, 125, 23, 47, 72, 6, 139, 224, 141, 181, 212, 156,
    197, 45, 188, 114, 199, 99, 33, 121, 81, 253, 16, 158,
]);
