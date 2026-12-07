use super::*;

const BODY: &str = "Each player reveals the top card of their library. For each nonland card revealed this way, you create a 3/3 green Elephant creature token. Then each player draws a card.";

fn counted_reveal_compiles_and_renders_without_card_identity() {
    let ruleset = crate::default_ruleset().unwrap();
    for labelled in [false, true] {
        let oracle = format!("{}{BODY}", if labelled { "Parley — " } else { "" });
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ca01", "name": "Generic Council",
            "layout": "normal", "mana_cost": "{2}", "type_line": "Sorcery", "oracle_text": oracle,
            "keywords": if labelled { vec!["Parley"] } else { vec![] },
        })
        .to_string();
        let card = crate::compile_json_line(&source, &ruleset).unwrap();
        assert_eq!(card.abilities.len(), 1);
        assert!(matches!(
            card.abilities[0].spec.effects[0],
            EffectSpec::Primitive(EffectPrimitive::CountedTopReveal { .. })
        ));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle);
    }
}

fn activated_attack_and_predefined_map_roundtrip() {
    for (type_line, text, keywords) in [
        (
            "Legendary Creature — Scout",
            "Parley — {T}: Each player reveals the top card of their library. For each nonland card revealed this way, add {G} and you gain 1 life. Then each player draws a card.",
            vec!["Parley"],
        ),
        (
            "Creature — Siren",
            "Flying\nParley — Whenever this creature attacks, each player reveals the top card of their library. For each nonland card revealed this way, you create a Map token. Then each player draws a card.",
            vec!["Flying", "Parley", "Explore"],
        ),
        (
            "Artifact — Map",
            "{1}, {T}, Sacrifice this artifact: Target creature you control explores. Activate only as a sorcery.",
            vec!["Explore"],
        ),
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000ca02", "name":"Generic Council Host", "layout":"normal", "mana_cost":"{2}", "type_line":type_line, "power":"2", "toughness":"4", "oracle_text":text, "keywords":keywords}).to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
    }
}

fn selected_library_top_tag_roundtrips_and_unknown_tags_are_refused() {
    let selector = vizier_rules::SelectorKind::TopLibraryCardsOfPlayers;
    assert_eq!(selector.tag(), 40);
    assert_eq!(vizier_rules::SelectorKind::from_tag(40), Some(selector));
    assert_eq!(vizier_rules::SelectorKind::from_tag(255), None);
}

pub(crate) fn assert_counted_reveal_contract() {
    counted_reveal_compiles_and_renders_without_card_identity();
    activated_attack_and_predefined_map_roundtrip();
    selected_library_top_tag_roundtrips_and_unknown_tags_are_refused();
}
