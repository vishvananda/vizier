use crate::*;

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000007039",
        "name": "Generic Provoker", "layout": "normal", "type_line": "Creature",
        "power": "2", "toughness": "3", "oracle_text": text, "keywords": []
    })
    .to_string()
}

pub(crate) fn printed_forms_roundtrip_and_reject_altered_contracts() {
    let ruleset = default_ruleset().unwrap();
    for (text, count) in [
        ("Provoke".to_owned(), 1),
        (
            format!("Provoke ({})", vizier_content_magic::provoke::REMINDER),
            1,
        ),
        ("Haste, provoke".to_owned(), 1),
        ("Provoke\nProvoke".to_owned(), 2),
    ] {
        let source = source(&text);
        let compiled = compile_json_line(&source, &ruleset).unwrap();
        assert_eq!(
            compiled
                .abilities
                .iter()
                .filter(|a| a.mechanic_id == "keyword.provoke")
                .count(),
            count
        );
        let evidence = draft_evidence(&[compiled]).unwrap();
        let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::Standard)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(
            report
                .plain_text(&loaded.catalog)
                .unwrap()
                .matches("Provoke")
                .count(),
            count
        );
        let mut altered = loaded.catalog.clone();
        let ability = altered
            .abilities
            .iter_mut()
            .find(|a| a.kind == AbilityKind::Triggered)
            .unwrap();
        ability.targets[0].minimum = 0;
        let report =
            RulesTextRenderer::new(&altered, ReminderPolicy::None).render_card(altered.cards[0].id);
        assert!(!report.is_complete());
    }
    for text in ["Provoke 2", "Provoked", "Provoke creatures."] {
        assert!(compile_json_line(&source(text), &ruleset).is_err());
    }
    let mut metadata_only: serde_json::Value = serde_json::from_str(&source("")).unwrap();
    metadata_only["keywords"] = serde_json::json!(["Provoke"]);
    assert!(compile_json_line(&metadata_only.to_string(), &ruleset).is_err());
    assert_eq!(vizier_rules::CapturedRuleKind::BlockSourceIfAble.tag(), 13);
    assert_eq!(
        vizier_rules::CapturedRuleKind::from_tag(13),
        Some(vizier_rules::CapturedRuleKind::BlockSourceIfAble)
    );
    assert!(vizier_rules::CapturedRuleKind::from_tag(255).is_none());
}
