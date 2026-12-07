use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer};
fn source(text: &str) -> String {
    serde_json::json!({"oracle_id": "00000000-0000-4000-8000-00000000fa32",
        "name": "Generic Fading Permanent", "layout": "normal", "type_line": "Artifact",
        "mana_cost": "{0}", "oracle_text": text, "keywords": ["Fading"]})
    .to_string()
}

pub(crate) fn numbered_fading_roundtrips_and_rejects_mutant_contracts() {
    let ruleset = crate::default_ruleset().unwrap();
    for text in [
        "Fading 0",
        "Fading 1",
        "Fading 42",
        "Fading 2\nFading 3",
        "Fading 1, fading 2",
        "Fading 3 (This artifact enters with three fade counters on it. At the beginning of your upkeep, remove a fade counter from it. If you can't, sacrifice it.)",
    ] {
        let source = source(text);
        let card = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        assert_eq!(card.coverage.status, CoverageStatus::Parsed);
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let mut catalog = pack.catalog;
        let render = |catalog: &crate::DefinitionCatalog| {
            RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id)
        };
        let report = render(&catalog);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        let expected = if text == "Fading 1, fading 2" {
            "Fading 1\nFading 2"
        } else {
            text
        };
        assert_eq!(
            crate::normalize_oracle_for_comparison(
                &report.plain_text(&catalog).unwrap(),
                &["Fading".into()]
            )
            .unwrap(),
            crate::normalize_oracle_for_comparison(expected, &["Fading".into()]).unwrap()
        );
        let index = catalog
            .abilities
            .iter()
            .position(|a| a.kind == crate::AbilityKind::Triggered)
            .unwrap();
        let original = catalog.abilities[index].clone();
        catalog.abilities[index]
            .trigger
            .as_mut()
            .unwrap()
            .controller_scope = crate::TriggerControllerScope::Any;
        assert!(!render(&catalog).is_complete());
        catalog.abilities[index] = original;
        catalog.abilities[index].trigger.as_mut().unwrap().step = Some(crate::TriggerStep::Draw);
        assert!(!render(&catalog).is_complete());
    }
}

pub(crate) fn malformed_and_metadata_only_fading_are_refused() {
    let ruleset = crate::default_ruleset().unwrap();
    for text in [
        "Fading",
        "Fading -1",
        "Fading X",
        "Fading 2 extra",
        "Fading 4294967296",
        "",
    ] {
        assert!(
            crate::compile_oracle_fixture(&source(text), &ruleset).is_err(),
            "{text}"
        );
    }
}
