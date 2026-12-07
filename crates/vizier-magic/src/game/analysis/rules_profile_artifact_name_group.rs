//! The artifact name-group action extends a reviewed core without changing its pin.
use crate::CardPack;
use vizier_rules::{ActionKind, Capability};

pub(super) fn assert_extension_profile() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ad51",
        "name": "Generic Artifact Name Group Aura",
        "layout": "normal", "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant artifact you control\nAt the beginning of your upkeep, create a token that's a copy of enchanted artifact. Then if you control eight or more artifacts with the same name as one another, you win the game.",
    }).to_string();
    let pack = crate::game::test_support::oracle_fixture_pack(&source);
    assert!(
        pack.ruleset()
            .capabilities()
            .contains(&Capability::CoreAction(
                ActionKind::WinIfArtifactNameGroupAtLeast
            ))
    );
    assert_eq!(
        super::core_hash(&pack).unwrap(),
        super::ORACLE_GRAMMAR_CORE_RULESET
    );
    let definitions = pack.catalog().cards.iter().map(|card| card.id).collect();
    super::validate(&pack).unwrap();
    super::validate_declared(&pack, &definitions).unwrap();

    // An unrelated capability still changes the reviewed core fingerprint.
    let mut unknown = pack.ruleset().to_builder();
    unknown.provide_capability(Capability::CoreAction(ActionKind::WarpExileSource));
    let unknown = CardPack::from_compiled_catalog(
        pack.catalog().clone(),
        unknown.freeze().unwrap(),
        pack.canonical_hash(),
    )
    .unwrap();
    assert!(matches!(
        super::validate(&unknown),
        Err(super::CombatAnalysisError::UnsupportedProfile)
    ));
    assert!(matches!(
        super::validate_declared(&unknown, &definitions),
        Err(super::CombatAnalysisError::UnsupportedProfile)
    ));
}
