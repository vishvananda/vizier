//! Jump-start is an intrinsic ability of the face that prints it (CR 702.133).
#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn oracle_jump_start_compiles_and_round_trips_without_source_keywords() {
        let rules = crate::default_ruleset().unwrap();
        for kind in ["Instant", "Sorcery"] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000013300",
                "name": "Generic Jump-start", "layout": "normal", "mana_cost": "{U}",
                "type_line": kind, "oracle_text": "Draw a card.\nJump-start (You may cast this card from your graveyard by discarding a card in addition to paying its other costs. Then exile this card.)"
            }).to_string();
            let compiled = crate::compile_json_line(&source, &rules).unwrap();
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&bytes).unwrap();
            let card = &pack.catalog.cards[0];
            let keyword = pack
                .catalog
                .registries
                .keywords
                .id_for("Jump-start")
                .unwrap();
            assert!(
                pack.catalog
                    .face(card.default_face)
                    .unwrap()
                    .keywords
                    .contains(&keyword)
            );
            for (policy, expected) in [
                (crate::ReminderPolicy::None, "Draw a card.\nJump-start"),
                (
                    crate::ReminderPolicy::Standard,
                    "Draw a card.\nJump-start (You may cast this card from your graveyard by discarding a card in addition to paying its other costs. Then exile this card.)",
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

    pub(crate) fn near_misses_and_unprinted_metadata_do_not_grant_jump_start() {
        let rules = crate::default_ruleset().unwrap();
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000013301","name":"Generic Plain Spell","layout":"normal","type_line":"Instant","oracle_text":"Draw a card.","keywords":["Jump-start"]}"#;
        let compiled = crate::compile_json_line(source, &rules).unwrap();
        assert!(
            !compiled
                .card
                .keywords
                .iter()
                .any(|keyword| keyword == "Jump-start")
        );
    }
    pub(crate) fn jump_start_is_local_to_the_face_that_prints_it() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000013302","name":"Generic Front // Generic Back","layout":"split","card_faces":[{"name":"Generic Front","type_line":"Instant","mana_cost":"{U}","oracle_text":"Draw a card."},{"name":"Generic Back","type_line":"Sorcery","mana_cost":"{R}","oracle_text":"You gain 1 life.\nJump-start"}]}"#;
        let rules = crate::default_ruleset().unwrap();
        let compiled = crate::compile_json_line(source, &rules).unwrap();
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_cardpack_artifact(source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let keyword = pack
            .catalog
            .registries
            .keywords
            .id_for("Jump-start")
            .unwrap();
        let card = &pack.catalog.cards[0];
        assert!(
            !pack
                .catalog
                .face(card.faces[0])
                .unwrap()
                .keywords
                .contains(&keyword)
        );
        assert!(
            pack.catalog
                .face(card.faces[1])
                .unwrap()
                .keywords
                .contains(&keyword)
        );
    }
}
