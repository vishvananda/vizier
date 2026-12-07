//! Retrace is an intrinsic ability of the face that prints it (CR 702.81).
#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn oracle_retrace_compiles_and_round_trips_without_source_keywords() {
        let rules = crate::default_ruleset().unwrap();
        for kind in ["Instant", "Sorcery"] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000008100",
                "name": "Generic Retrace", "layout": "normal", "mana_cost": "{U}",
                "type_line": kind, "oracle_text": "Draw a card.\nRetrace (You may cast this card from your graveyard by discarding a land card in addition to paying its other costs.)"
            }).to_string();
            let compiled = crate::compile_json_line(&source, &rules).unwrap();
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&bytes).unwrap();
            let card = &pack.catalog.cards[0];
            let keyword = pack.catalog.registries.keywords.id_for("Retrace").unwrap();
            assert!(
                pack.catalog
                    .face(card.default_face)
                    .unwrap()
                    .keywords
                    .contains(&keyword)
            );
            for (policy, expected) in [
                (crate::ReminderPolicy::None, "Draw a card.\nRetrace"),
                (
                    crate::ReminderPolicy::Standard,
                    "Draw a card.\nRetrace (You may cast this card from your graveyard by discarding a land card in addition to paying its other costs.)",
                ),
            ] {
                assert_eq!(
                    crate::RulesTextRenderer::new(&pack.catalog, policy)
                        .render_card(card.id)
                        .plain_text(&pack.catalog)
                        .unwrap(),
                    expected
                );
            }
        }
    }

    pub(crate) fn near_misses_and_unprinted_metadata_do_not_grant_retrace() {
        let rules = crate::default_ruleset().unwrap();
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000008101","name":"Generic Plain Spell","layout":"normal","type_line":"Instant","oracle_text":"Draw a card.","keywords":["Retrace"]}"#;
        let compiled = crate::compile_json_line(source, &rules).unwrap();
        assert!(
            !compiled
                .card
                .keywords
                .iter()
                .any(|keyword| keyword == "Retrace")
        );
    }
}
