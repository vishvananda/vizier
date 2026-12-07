use crate::{
    ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset,
    normalize_oracle_for_comparison,
};

pub(crate) fn assert_split_second_and_intrinsic_keywords_keep_source_clause_order() {
    let restriction = "Split second (As long as this spell is on the stack, players can't cast spells or activate abilities that aren't mana abilities.)";
    for text in [
        format!("Flash\n{restriction}\nFlying\nOther white creatures get +1/+1."),
        format!("Flash, flying\n{restriction}\nOther white creatures get +1/+1."),
        format!("{restriction}\nFlash, flying\nOther white creatures get +1/+1."),
    ] {
        assert_roundtrip(&text);
    }
}

fn assert_roundtrip(text: &str) {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000912",
        "name": "Generic Split Second Flyer",
        "layout": "normal",
        "mana_cost": "{2}{W}{W}",
        "type_line": "Creature — Spirit",
        "oracle_text": text,
        "keywords": ["Flying", "Flash", "Split second"],
        "power": "2",
        "toughness": "2"
    });
    let keywords = vec![
        "Flying".to_owned(),
        "Flash".to_owned(),
        "Split second".to_owned(),
    ];
    let rules = default_ruleset().expect("ruleset");
    let compiled = compile_json_line(&source.to_string(), &rules).expect("compiled card");
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence).expect("artifact");
    let loaded = crate::load_cardpack(&bytes).expect("loaded");
    assert_eq!(crate::encode_cardpack(&loaded).expect("encoded"), bytes);
    let catalog = &loaded.catalog;
    let card = &catalog.cards[0];
    let face = catalog.face(card.default_face).expect("face");
    for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
        let renderer = RulesTextRenderer::new(catalog, policy);
        let report = renderer.render_card(card.id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let printed = report.plain_text(catalog).expect("printed");
        assert_eq!(
            printed.contains("As long as this spell is on the stack"),
            policy == ReminderPolicy::Standard
        );
        let current = renderer.render_current(face.name, &face.abilities, &face.keywords, &[]);
        assert!(current.is_complete(), "{:?}", current.errors);
        assert_eq!(current.plain_text(catalog).expect("current"), printed);
        let mut effective_keywords = face.keywords.clone();
        effective_keywords.sort_unstable();
        effective_keywords.dedup();
        let live = renderer.render_current(face.name, &face.abilities, &effective_keywords, &[]);
        assert!(live.is_complete(), "{:?}", live.errors);
        assert_eq!(live.plain_text(catalog).expect("live"), printed);
        assert_eq!(
            normalize_oracle_for_comparison(&printed, &keywords).expect("printed"),
            normalize_oracle_for_comparison(text, &keywords).expect("source"),
            "{printed}"
        );
    }
}
