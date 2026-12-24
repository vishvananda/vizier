#[test]
pub(crate) fn morbid_compiles_renders_and_roundtrips_shared_typed_history() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (index, text) in [
        "Morbid — When this creature enters, if a creature died this turn, you gain 5 life.",
        "Reach\nMorbid — When this creature enters, if a creature died this turn, investigate.",
        "Morbid — At the beginning of each end step, if a creature died this turn, you may draw a card.",
        "Reach\nMorbid — This creature enters with two +1/+1 counters on it if a creature died this turn.",
        "This creature enters with three +1/+1 counters on it if a creature died this turn.",
        "When this creature enters, if a creature died this turn, draw a card.",
        "Morbid — When this artifact enters, if a creature died this turn, draw a card.",
        "Morbid — This creature enters with a -1/-1 counter on it if a creature died this turn.",
        "Morbid — When this creature enters, if a creature died this turn, create a 2/2 black Zombie creature token.",
        "When this creature enters, if a creature died this turn, create a 2/2 blue and black Zombie Rogue creature token.",
        "Morbid — When this creature enters, if a creature died this turn, create two 2/2 black Zombie creature tokens.",
        "When this creature enters, if a creature died this turn, create two 1/1 colorless Thopter artifact creature tokens with flying.",
        "When this creature enters, if a creature died this turn, create a 1/1 white Spirit creature token with flying.",
        "When this creature enters, if a creature died this turn, create a 1/1 colorless Robot artifact creature token.",
        "When this creature enters, if a creature died this turn, investigate.",
        "At the beginning of each end step, if a creature died this turn, put a carrion counter on this creature.",
    ].iter().enumerate() {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012x}", 4200 + index),
            "name": format!("Generic Death History Subject {index}"), "layout":"normal",
            "mana_cost":"{1}{G}", "type_line": if index == 2 { "Enchantment" } else if index == 6 { "Artifact" } else { "Creature — Bear" },
            "oracle_text":text, "power":"2", "toughness":"3",
            "keywords": if text.contains("Reach") { vec!["Reach", "Morbid"] } else { vec!["Morbid"] }
        }).to_string();
        let card = crate::compile_json_line(&source, &ruleset).expect("morbid compiles");
        let node_lowered = card
            .abilities
            .iter()
            .any(crate::catalog_builder::display::is_node_lowered);
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked");
        let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
        crate::catalog_ability_shapes(&catalog).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        let rendered = report.plain_text(&catalog).expect("text");
        // Node lowering prints the Oracle text without reminder text.
        let expected = if text.contains("investigate.") && !node_lowered { text.to_string() + " (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")" } else { text.to_string() };
        assert_eq!(rendered, expected);
        let card = crate::compile_json_line(&source, &ruleset).expect("source");
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("encode");
        let decoded = crate::load_cardpack(&bytes).expect("decode");
        let mut encoded_catalog = catalog.clone();
        // The existing artifact omits redundant single-color token order
        // unless a multicolor or transforming token needs that section.
        if encoded_catalog.tokens.iter().all(|token| {
            token.printed_colors.len() <= 1 && token.transform_into.is_none()
        }) {
            for token in &mut encoded_catalog.tokens {
                token.printed_colors.clear();
            }
        }
        assert_eq!(decoded.catalog, encoded_catalog);
        let decoded_report = crate::RulesTextRenderer::new(
            &decoded.catalog,
            crate::ReminderPolicy::None,
        ).render_card(decoded.catalog.cards[0].id);
        assert!(decoded_report.is_complete(), "{text}: {:?}", decoded_report.errors);
        assert_eq!(decoded_report.plain_text(&decoded.catalog).expect("decoded text"), expected);
        assert_eq!(crate::encode_cardpack(&decoded).expect("reencode"), bytes);
    }
}
