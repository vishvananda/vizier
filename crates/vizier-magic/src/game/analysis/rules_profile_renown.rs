//! Supported core profile measured by the pinned combined normalization preview.
use vizier_core::Hash256;

pub(super) const RENOWN_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    163, 153, 205, 241, 251, 85, 10, 1, 54, 215, 155, 18, 73, 242, 233, 241, 210, 222, 238, 133,
    193, 145, 34, 159, 56, 162, 156, 38, 86, 7, 197, 154,
]);

#[cfg(test)]
mod tests {
    #[test]
    fn renown_supported_profile_preserves_declared_megamorph_admission() {
        let pack = crate::game::test_support::supported_playtest_pack();
        assert_eq!(
            super::super::core_hash(&pack).unwrap(),
            super::super::ORACLE_GRAMMAR_PUBLISHED_CORE_RULESET
        );
        let exemplar_definitions = [
            "Knight of the Pilgrim's Road",
            "Firefiend Elemental",
            "Stalwart Aven",
            "Rhox Maulers",
            "Blinding Flare",
        ]
        .into_iter()
        .map(|name| {
            pack.id_for_name(name)
                .expect("published renown or strive exemplar")
        });
        let definitions = [
            "979a581b-22a0-4461-8638-d219587323d7",
            "aa7a9689-e79a-4562-a621-eadc45966ce8",
            "05221ba6-53fd-4f45-b8b4-493724f75963",
            "43ace4d5-9006-4bad-bd17-3d368c20564d",
        ]
        .into_iter()
        .map(|oracle| pack.id_for_oracle(oracle).unwrap())
        .chain(exemplar_definitions)
        .collect();
        super::super::validate_declared(&pack, &definitions).unwrap();
    }
}
