//! Aftermath is an intrinsic ability of the face that prints it (CR 702.127).
#[cfg(test)]
pub(crate) mod tests {
    #[cfg(feature = "oracle-grammar")]
    #[test]
    fn oracle_grammar_binds_aftermath_to_the_printed_split_face() {
        let rules = crate::default_ruleset().unwrap();
        let grammar = crate::OracleGrammarCompiler::load().unwrap();
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000a127",
            "name": "Generic Beginning // Generic Aftermath",
            "layout": "split",
            "card_faces": [
                {"name": "Generic Beginning", "mana_cost": "{G}", "type_line": "Sorcery", "oracle_text": "You gain 1 life."},
                {"name": "Generic Aftermath", "mana_cost": "{U}", "type_line": "Instant", "oracle_text": "Aftermath (Cast this spell only from your graveyard. Then exile it.)\nDraw two cards."}
            ]
        });
        let (path, compiled) =
            grammar.compile_with_path(&serde_json::from_value(source.clone()).unwrap(), &rules);
        assert_eq!(path, crate::oracle_node::CompilePath::Node);
        let compiled = compiled.unwrap();
        assert!(compiled.has_intrinsic_keyword(1, "Aftermath"));
        assert!(!compiled.has_intrinsic_keyword(0, "Aftermath"));
        let catalog = crate::compile_catalog(
            &rules,
            vec![compiled],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap()
        .catalog;
        let keyword = catalog.registries.keywords.id_for("Aftermath").unwrap();
        let faces = &catalog.cards[0].faces;
        assert!(!catalog.face(faces[0]).unwrap().keywords.contains(&keyword));
        assert!(catalog.face(faces[1]).unwrap().keywords.contains(&keyword));

        let mut standalone = source["card_faces"][1].clone();
        standalone["oracle_id"] = source["oracle_id"].clone();
        standalone["layout"] = "normal".into();
        let refusal = grammar
            .compile_json_line(&standalone.to_string(), &rules)
            .unwrap_err();
        assert_eq!(
            refusal.diagnostics[0].detail,
            "Aftermath requires a split spell face"
        );
    }

    pub(crate) fn oracle_keyword_is_face_local_and_round_trips() {
        let rules = crate::default_ruleset().unwrap();
        for kind in ["Instant", "Sorcery"] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000a127",
                "name": "Generic Beginning // Generic Aftermath", "layout": "split",
                "card_faces": [
                    {"name":"Generic Beginning", "mana_cost":"{G}", "type_line":"Sorcery", "oracle_text":"You gain 1 life."},
                    {"name":"Generic Aftermath", "mana_cost":"{U}", "type_line":kind, "oracle_text":"Aftermath (Cast this spell only from your graveyard. Then exile it.)\nDraw two cards."}
                ]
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
                .id_for("Aftermath")
                .unwrap();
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
            for (policy, expected) in [
                (
                    crate::ReminderPolicy::None,
                    "You gain 1 life.\n//\nAftermath\nDraw two cards.",
                ),
                (
                    crate::ReminderPolicy::Standard,
                    "You gain 1 life.\n//\nAftermath (Cast this spell only from your graveyard. Then exile it.)\nDraw two cards.",
                ),
            ] {
                let rendered = crate::RulesTextRenderer::new(&pack.catalog, policy)
                    .render_card(card.id)
                    .plain_text(&pack.catalog)
                    .unwrap();
                assert_eq!(rendered, expected);
            }
        }
    }

    pub(crate) fn stack_return_uses_the_existing_typed_move_contract() {
        let rules = crate::default_ruleset().unwrap();
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a131","name":"Generic Stack Return","layout":"normal","type_line":"Instant","oracle_text":"Return target spell to its owner's hand."}"#;
        let compiled = crate::compile_json_line(source, &rules).unwrap();
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_cardpack_artifact(source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(
            crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id)
                .plain_text(&pack.catalog)
                .unwrap(),
            "Return target spell to its owner's hand."
        );
    }
}
