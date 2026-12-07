use super::*;

pub(crate) fn permanent_card_types_exclude_instant_sorcery_and_kindred_only() {
    let pack = crate::CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .unwrap();
    let mut catalog = pack.catalog().clone();
    let mut builder = vizier_rules::RulesetBuilder::default();
    for name in [
        "Artifact",
        "Battle",
        "Creature",
        "Enchantment",
        "Land",
        "Planeswalker",
        "Instant",
        "Sorcery",
        "Kindred",
    ] {
        builder
            .register_semantic(vizier_rules::SemanticDescriptor {
                namespace: vizier_rules::SemanticNamespace::CardType,
                external_id: name.to_owned(),
                schema_version: 1,
                content_hash: vizier_core::Hash256::ZERO,
                required_capabilities: std::collections::BTreeSet::new(),
            })
            .unwrap();
    }
    catalog.registries.card_types = vizier_content_magic::SemanticRegistry::from_ruleset(
        &builder.freeze().unwrap(),
        vizier_rules::SemanticNamespace::CardType,
        &std::collections::BTreeSet::new(),
    )
    .unwrap();
    let ids = |names: &[&str]| {
        names
            .iter()
            .map(|name| catalog.registries.card_types.id_for(name).expect(name))
            .collect::<Vec<_>>()
    };
    for name in [
        "Artifact",
        "Battle",
        "Creature",
        "Enchantment",
        "Land",
        "Planeswalker",
    ] {
        assert!(is_permanent_card(&catalog, &ids(&[name])), "{name}");
    }
    assert!(!is_permanent_card(&catalog, &ids(&["Instant", "Sorcery"])));
    assert!(!is_permanent_card(&catalog, &ids(&["Kindred"])));
    assert!(!is_permanent_card(&catalog, &ids(&["Kindred", "Sorcery"])));
    assert!(!is_permanent_card(&catalog, &[]));
    assert!(is_permanent_card(&catalog, &ids(&["Artifact", "Creature"])));
}
