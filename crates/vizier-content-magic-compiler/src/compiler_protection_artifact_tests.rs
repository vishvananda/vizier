use crate::{ReminderPolicy, RulesTextRenderer, StaticRestriction};

pub(crate) fn artifact_protection_compiles_decodes_and_renders_in_keyword_lists() {
    let ruleset = crate::default_ruleset().unwrap();
    for text in [
        "Protection from artifacts",
        "Flying, protection from artifacts",
        "Protection from artifacts, flying",
        "Protection from artifacts and from red",
        "Protection from red and from artifacts",
        "Protection from artifacts\n{0}: This creature gets +1/+1 until end of turn.",
    ] {
        let mut keywords = vec!["Protection"];
        if text.to_lowercase().contains("flying") {
            keywords.push("Flying");
        }
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000a108",
            "name": "Generic Protected Subject", "layout": "normal",
            "type_line": "Creature", "oracle_text": text,
            "power": "3", "toughness": "4", "keywords": keywords,
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        assert!(
            compiled.abilities.iter().any(|ability| {
                crate::decode_static_restriction(&ability.program)
                    == Ok(StaticRestriction::ProtectionFromArtifacts)
            }),
            "{text}"
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = loaded.catalog;
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{text}: {:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

pub(crate) fn artifact_protection_keeps_its_wire_tag_and_zero_input_contract() {
    assert_eq!(
        vizier_rules::RestrictionKind::ProtectionFromArtifacts.tag(),
        114
    );
    assert!(
        vizier_rules::RestrictionKind::ProtectionFromArtifacts
            .inputs()
            .is_empty()
    );
}
