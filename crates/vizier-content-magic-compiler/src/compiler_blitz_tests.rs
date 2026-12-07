pub(crate) fn costs_permission_hidden_death_and_catalog_roundtrip() {
    let rules = crate::default_ruleset().unwrap();
    for cost in [
        "{0}",
        "{3}",
        "{2}{G}",
        "{G/U}",
        "{X}{R}",
        "—{2}{B}{B}, Pay 2 life.",
        "—{2}{R}{R}, Discard a card.",
    ] {
        for graveyard in [false, true] {
            let keyword = if cost.starts_with('—') {
                format!("Blitz{cost}")
            } else {
                format!("Blitz {cost}")
            };
            let oracle = if graveyard {
                format!("{keyword}\n{}", super::GRAVEYARD)
            } else {
                keyword
            };
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007152", "name":"Generic Blitz Subject", "layout":"normal", "mana_cost":"{9}", "type_line":"Creature — Robot", "oracle_text":oracle, "power":"3", "toughness":"3", "keywords":["Blitz"]}).to_string();
            let card = crate::compile_json_line(&source, &rules).expect("blitz compiles");
            let death = card
                .abilities
                .iter()
                .find(|a| a.mechanic_id == "internal.blitz_death")
                .unwrap();
            assert!(!death.intrinsic);
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&bytes).unwrap();
            let rendered =
                crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                    .render_card(pack.catalog.cards[0].id)
                    .plain_text(&pack.catalog)
                    .unwrap();
            assert_eq!(rendered, oracle);
        }
    }
}

pub(crate) fn unpaired_graveyard_permission_is_refused() {
    let rules = crate::default_ruleset().unwrap();
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007152", "name":"Generic Blitz Subject", "layout":"normal", "mana_cost":"{9}", "type_line":"Creature", "oracle_text":super::GRAVEYARD, "power":"3", "toughness":"3", "keywords":[]}).to_string();
    assert!(crate::compile_json_line(&source, &rules).is_err());
}
