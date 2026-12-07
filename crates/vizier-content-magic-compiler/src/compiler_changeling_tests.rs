use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};

pub(crate) fn changeling_oracle_lowers_and_renders_without_source_text() {
    let base = default_ruleset().expect("ruleset");
    for oracle_text in [
        "Changeling",
        "Changeling (This card is every creature type.)",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000c731",
            "name": "Generic Changeling",
            "layout": "normal",
            "type_line": "Artifact Creature — Shapeshifter",
            "oracle_text": oracle_text,
            "power": "2",
            "toughness": "2",
            "keywords": ["Changeling"]
        });
        let compiled = compile_json_line(&source.to_string(), &base).expect("compile");
        assert_eq!(compiled.card.keywords, ["Changeling"]);
        assert!(compiled.abilities.is_empty());
        let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("link");
        let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
        let face = &catalog.faces[0];
        let mut types = face.type_line.clone();
        vizier_content_magic::apply_changeling(&catalog, &mut types, &face.keywords);
        assert_eq!(
            types.subtypes.len(),
            vizier_content_magic::CREATURE_SUBTYPES.lines().count()
        );
        for name in ["Shapeshifter", "Goblin", "Elf", "Warrior", "Zombie"] {
            let id = catalog
                .registries
                .subtypes
                .id_for(name)
                .expect("registered type");
            assert!(types.subtypes.contains(&id));
        }
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(report.errors.is_empty());
        assert_eq!(
            report.plain_text(&catalog).expect("render"),
            "Changeling (This card is every creature type.)"
        );
    }
}

pub(crate) fn keyword_metadata_cannot_make_a_near_miss_a_changeling() {
    let base = default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c732",
        "name": "Generic Near Miss",
        "layout": "normal",
        "type_line": "Creature — Shapeshifter",
        "oracle_text": "This creature is every creature type until end of turn.",
        "power": "2", "toughness": "2", "keywords": ["Changeling"]
    });
    assert!(compile_json_line(&source.to_string(), &base).is_err());
}
