//! Exact capability fingerprints for revealed, controller-chosen discard.

use vizier_core::Hash256;

pub(super) const CORE: Hash256 = Hash256([
    192, 71, 54, 189, 128, 120, 114, 235, 201, 244, 62, 6, 157, 8, 72, 254, 248, 80, 242, 188, 191,
    90, 3, 159, 195, 114, 19, 168, 166, 87, 221, 12,
]);

/// The frozen stable core plus discard and its existing surveil or amass tail.
pub(super) fn supports_stable_extension(
    pack: &crate::CardPack,
) -> Result<bool, super::CombatAnalysisError> {
    use vizier_rules::ActionKind;
    super::supports_stable_extension(
        pack,
        ActionKind::RevealHandDiscardByChooser,
        &[ActionKind::Amass, ActionKind::InspectLibraryTop],
    )
}

#[cfg(test)]
pub(super) fn check_artifact_profiles() {
    check_optional_artifact_profile();
    let text = "Target opponent reveals their hand. You choose a nonland card from it. That player discards that card.";
    for suffix in ["", "\nSurveil 1.", "\nAmass Orcs 2."] {
        let source=serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009994","name":"Generic Discard Profile","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":format!("{text}{suffix}")}).to_string();
        let pack = crate::game::test_support::oracle_fixture_pack(&source);
        super::validate(&pack).unwrap();
        super::validate_declared(
            &pack,
            &pack.catalog().cards.iter().map(|card| card.id).collect(),
        )
        .unwrap();
        let mut unrelated = pack.ruleset().to_builder();
        unrelated.provide_capability(vizier_rules::Capability::CoreAction(
            vizier_rules::ActionKind::WarpExileSource,
        ));
        let unrelated = crate::CardPack::from_compiled_catalog(
            pack.catalog().clone(),
            unrelated.freeze().unwrap(),
            pack.canonical_hash(),
        )
        .unwrap();
        assert!(super::validate(&unrelated).is_err(), "tail {suffix:?}");
    }
}

#[cfg(test)]
fn check_optional_artifact_profile() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009995",
        "name": "Generic Optional Discard Profile", "layout": "normal",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant creature\nWhen this Aura enters, look at target player's hand. You may choose a nonland card from it. That player discards that card.",
        "keywords": ["Enchant"]
    }).to_string();
    let pack = crate::game::test_support::oracle_fixture_pack(&source);
    assert!(
        pack.ruleset()
            .capabilities()
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::TargetHandOptionalNonlandDiscardByChooser,
            ))
    );
    assert_eq!(
        super::core_hash(&pack).unwrap(),
        super::ORACLE_GRAMMAR_CORE_RULESET
    );
    super::validate(&pack).unwrap();
    super::validate_declared(
        &pack,
        &pack.catalog().cards.iter().map(|card| card.id).collect(),
    )
    .unwrap();
    let mut unrelated = pack.ruleset().to_builder();
    unrelated.provide_capability(vizier_rules::Capability::CoreAction(
        vizier_rules::ActionKind::WarpExileSource,
    ));
    let unrelated = crate::CardPack::from_compiled_catalog(
        pack.catalog().clone(),
        unrelated.freeze().unwrap(),
        pack.canonical_hash(),
    )
    .unwrap();
    assert!(super::validate(&unrelated).is_err());
}
