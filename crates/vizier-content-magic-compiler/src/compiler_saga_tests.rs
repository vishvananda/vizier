use super::*;

pub(crate) fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000a714",
        "name": "Generic Chronicle // Generic Spirit", "layout": "transform",
        "keywords": ["Transform", "Flying"],
        "card_faces": [
            {"name":"Generic Chronicle", "mana_cost":"{1}{U}", "type_line":"Enchantment — Saga", "oracle_text":text},
            {"name":"Generic Spirit", "type_line":"Enchantment Creature — Spirit", "oracle_text":"Flying", "power":"2", "toughness":"3"}
        ]
    }).to_string()
}

pub(crate) fn chapter_symbols_lower_and_round_trip_without_source_text() {
    let text = "I, II — Draw a card, then discard a card.\nIII — Exile this Saga, then return it to the battlefield transformed under your control.";
    let input = source(text);
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&serde_json::from_str(&input).unwrap(), &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node);
    let card = card.unwrap();
    assert_eq!(card.abilities.len(), 2);
    let first = crate::AbilitySpec::from_ast(&card.abilities[0].ast);
    let trigger = first.trigger.unwrap();
    assert_eq!(trigger.event, TriggerEventKind::SagaChapter(1));
    assert_eq!(
        trigger.additional_events,
        [TriggerEventKind::SagaChapter(2)]
    );
    assert!(
        card.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ManageLinkedExile,
                    ..
                }
            ))
    );
    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
    let bytes = crate::compile_cardpack_artifact(&input, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
}

pub(crate) fn chapter_parser_refuses_near_misses() {
    let rules = crate::default_ruleset().unwrap();
    for clause in [
        "IIII — Draw a card.",
        "II, I — Draw a card.",
        "III — Exile this Saga, then return it to your hand transformed under your control.",
    ] {
        assert!(
            crate::compile_oracle_fixture(&source(clause), &rules).is_err(),
            "{clause}"
        );
    }

    let text = "I, II, III — Draw a card.\nIV — Exile this Saga, then return it to the battlefield transformed under your control.";
    let card = crate::compile_oracle_fixture(&source(text), &rules).expect("chapter IV transform");
    assert_eq!(
        card.abilities
            .last()
            .unwrap()
            .spec
            .trigger
            .as_ref()
            .unwrap()
            .event,
        TriggerEventKind::SagaChapter(4)
    );
}
