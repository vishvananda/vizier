use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer};

fn source(text: &str) -> String {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f043", "name": "Generic Modular Subject",
        "layout": "normal", "type_line": "Artifact Creature — Construct", "mana_cost": "{2}",
        "power": "0", "toughness": "0", "oracle_text": text, "keywords": ["Modular"],
    });
    source.to_string()
}

fn compile(text: &str) -> Result<crate::CompiledCard, Box<crate::CardCoverage>> {
    crate::compile_json_line(&source(text), &crate::default_ruleset().unwrap())
}

fn modular_numbers_instances_and_reminders_compile_and_render() {
    for text in [
        "Modular 0",
        "Modular 1",
        "Modular 3",
        "Modular 42",
        "Modular 2 (This creature enters with two +1/+1 counters on it. When it dies, you may put its +1/+1 counters on target artifact creature.)",
        "Modular 1\nModular 2",
    ] {
        let card = compile(text).unwrap();
        assert_eq!(card.coverage.status, CoverageStatus::Parsed);
        let base = crate::default_ruleset().unwrap();
        let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        let rendered = report.plain_text(&catalog).unwrap();
        assert_eq!(
            crate::normalize_oracle_for_comparison(&rendered, &["Modular".into()]).unwrap(),
            crate::normalize_oracle_for_comparison(text, &["Modular".into()]).unwrap()
        );
    }
}

fn modular_rejects_malformed_and_metadata_only() {
    for text in [
        "Modular",
        "Modular -1",
        "Modular X",
        "Modular 2 extra",
        "Modular 4294967296",
        "",
    ] {
        assert!(compile(text).is_err(), "{text}");
    }
}

fn modular_artifact_roundtrip_renders() {
    let source = source("Modular 3");
    let card = compile("Modular 3").unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let catalog = loaded.catalog;
    let card = catalog.cards[0].id;
    let render = |catalog: &crate::DefinitionCatalog| {
        RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(card)
    };
    assert_eq!(render(&catalog).plain_text(&catalog).unwrap(), "Modular 3");
}

pub(crate) fn assert_modular_support() {
    modular_numbers_instances_and_reminders_compile_and_render();
    modular_rejects_malformed_and_metadata_only();
    modular_artifact_roundtrip_renders();
}
