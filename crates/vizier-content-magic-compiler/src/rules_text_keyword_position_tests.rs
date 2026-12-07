use crate::{ReminderPolicy, RulesTextRenderer, default_ruleset};

pub(crate) fn catalogs_without_keyword_positions_preserve_pinned_artifact_bytes() {
    let bytes = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/unlimited-playtest.vzc"
    ));
    let mut loaded = crate::load_cardpack(bytes).expect("current fixture remains readable");
    // Exercise a catalog without printed positions explicitly rather than pinning
    // the current publication fixture's choice of supported representation.
    for face in &mut loaded.catalog.faces {
        face.keyword_ordinals.clear();
    }
    loaded.manifest.catalog_hash = loaded.catalog.canonical_hash();
    let without_positions = crate::encode_cardpack(&loaded).unwrap();
    let decoded = crate::load_cardpack(&without_positions).unwrap();
    assert!(
        decoded
            .catalog
            .faces
            .iter()
            .all(|face| face.keyword_ordinals.is_empty())
    );
    assert_eq!(crate::encode_cardpack(&decoded).unwrap(), without_positions);
}

pub(crate) fn mixed_keyword_and_typed_clause_render_in_oracle_order() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000e71","name":"Generic Flash Reach Insect","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Insect","oracle_text":"Flash\nThis spell can't be countered.\nReach, protection from blue","power":"2","toughness":"2","keywords":["Reach","Protection","Flash"]}"#;
    let ruleset = default_ruleset().expect("default ruleset");
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("typed source compiles");
    let evidence = crate::draft_evidence(&[compiled]).expect("draft evidence");
    let bytes =
        crate::compile_oracle_fixture_artifact(source, &evidence).expect("cardpack artifact");
    let loaded = crate::load_cardpack(&bytes).expect("cardpack decode");
    assert_eq!(
        crate::encode_cardpack(&loaded).expect("cardpack re-encode"),
        bytes
    );
    let catalog = &loaded.catalog;
    assert_eq!(catalog.faces[0].keyword_ordinals, [0, 2, 2]);
    let rendered =
        RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);

    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(catalog).expect("rendered rules text"),
        "Flash\nThis spell can't be countered.\nReach, protection from blue"
    );
    let face = &catalog.faces[0];
    let current = RulesTextRenderer::new(catalog, ReminderPolicy::None).render_current(
        face.name,
        &face.abilities,
        &face.keywords,
        &[],
    );
    assert!(current.is_complete());
    assert_eq!(current.blocks, rendered.blocks);
    assert!(
        matches!(&current.blocks[2].source, crate::RulesTextBlockSource::MixedClause { keywords, abilities } if keywords.len() == 1 && abilities.len() == 1)
    );

    let mut malformed = loaded.clone();
    malformed.catalog.faces[0].keyword_ordinals[0] = 1;
    assert_ne!(
        malformed.catalog.canonical_hash(),
        loaded.catalog.canonical_hash(),
        "source order is part of the content identity"
    );
    malformed.catalog.faces[0].keyword_ordinals.pop();
    assert!(
        crate::encode_cardpack(&malformed).is_err(),
        "codec rejects misaligned ordinal vectors"
    );
}

#[test]
fn printed_keyword_header_coexists_with_splice_escape_and_sneak() {
    for extras in [
        "",
        "\nSplice onto Arcane {U}",
        "\nSneak {U}",
        "\nEscape—{2}{U}, Exile three other cards from your graveyard.\nSplice onto Arcane {U}\nSneak {U}",
    ] {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000000e72",
            "name":"Generic Header Subject", "layout":"normal", "mana_cost":"{3}{U}",
            "type_line":"Creature — Bird", "power":"2", "toughness":"3",
            "oracle_text":format!("Flying\nWhen this creature enters, draw a card.{extras}"),
            "keywords":["Flying"]
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &default_ruleset().unwrap()).unwrap();
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(loaded.catalog.faces[0].keyword_ordinals, [0]);
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        assert_eq!(
            !loaded.catalog.faces[0].splice.is_empty(),
            extras.contains("Splice")
        );
        assert_eq!(
            loaded.catalog.faces[0].sneak_cost.is_some(),
            extras.contains("Sneak")
        );
        assert_eq!(
            loaded.catalog.faces[0].escape.is_some(),
            extras.contains("Escape")
        );
    }
}
