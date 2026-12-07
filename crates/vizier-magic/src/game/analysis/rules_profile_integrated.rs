//! Core fingerprints after integrating speed, cascade and refreshed card catalogs.
use vizier_core::Hash256;

pub(super) const INTEGRATED_DEFAULT_CORE_RULESET: Hash256 = Hash256([
    121, 7, 38, 102, 203, 11, 86, 123, 180, 23, 2, 19, 64, 62, 114, 94, 140, 54, 253, 50, 151, 165,
    43, 201, 103, 52, 224, 27, 89, 71, 73, 202,
]);
pub(super) const INTEGRATED_ANALYSIS_CORE_RULESET: Hash256 = Hash256([
    244, 167, 215, 149, 174, 52, 105, 241, 250, 149, 160, 236, 105, 163, 96, 246, 147, 185, 67,
    211, 9, 194, 225, 174, 126, 40, 26, 190, 153, 240, 196, 182,
]);
pub(super) const INTEGRATED_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    8, 81, 158, 179, 97, 232, 68, 188, 242, 247, 105, 175, 128, 70, 66, 149, 229, 245, 83, 8, 178,
    148, 124, 147, 79, 53, 152, 141, 102, 19, 82, 7,
]);

// Class advancement and monstrosity are confined to the declared card inventory.
pub(super) const CLASS_MONSTROSITY_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    201, 229, 105, 113, 21, 202, 213, 197, 185, 90, 138, 229, 124, 122, 16, 64, 81, 95, 101, 29,
    198, 251, 41, 34, 136, 215, 60, 95, 103, 20, 126, 31,
]);

// Recruit adds an action to the catalog without widening declared combat cards.
pub(super) const RECRUIT_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    203, 228, 192, 130, 147, 101, 21, 173, 110, 49, 241, 221, 229, 24, 23, 227, 90, 100, 206, 186,
    160, 189, 33, 37, 107, 245, 162, 167, 143, 161, 155, 162,
]);

// Cloak adds a catalog action while declared combat admission stays closed.
pub(super) const CLOAK_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    72, 251, 33, 75, 144, 32, 189, 9, 126, 128, 173, 226, 236, 191, 145, 102, 139, 236, 224, 179,
    122, 86, 255, 242, 139, 126, 121, 254, 207, 118, 246, 161,
]);

#[cfg(test)]
pub(super) fn assert_published_combat_admission(pack: &crate::CardPack) {
    use vizier_rules::{ActionKind, Capability};
    for kind in [ActionKind::Recruit, ActionKind::Cloak] {
        assert!(
            pack.ruleset()
                .capabilities()
                .contains(&Capability::CoreAction(kind))
        );
    }
    for oracle in [
        "12956c07-e679-471b-8dcb-2a2d15b0be55",
        "57163ade-fe89-4ba0-98a9-daeeed5badb9",
        "a69265b2-0e37-4d86-866e-e4a923233b4d",
        "e9ed7322-53d4-419a-809f-78824aeaf99e",
        "cf765efe-884c-48e2-9edb-9d45cf2756dd",
        "a833fdf1-db0c-4846-8452-d3b2059c2355",
        "94b15f1d-827b-45e9-a684-5d0c52ea0a09",
        "64b41b54-ca22-41df-8bd3-dc4f7832fbb7",
    ] {
        let definition = pack.id_for_oracle(oracle).unwrap();
        assert!(
            super::super::profile::validate_declared(pack, &[definition].into()).is_err(),
            "the catalog's additive actions do not widen the combat profile"
        );
    }
}
