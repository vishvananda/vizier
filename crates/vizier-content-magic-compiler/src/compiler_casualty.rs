//! CR 702.153: one optional power-bounded sacrifice and its cast-time copy trigger.
#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn independent_cost_instances_are_refused() {
        let rules = crate::default_ruleset().unwrap();
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000015300", "name":"Generic Repeated Casualty", "layout":"normal", "type_line":"Instant", "oracle_text":"Casualty 1\nCasualty 2\nYou gain 3 life.", "keywords":["Casualty"]}).to_string();
        assert!(crate::compile_json_line(&source, &rules).is_err());
        let source: crate::CardSource = serde_json::from_str(&source).unwrap();
        let audit = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .audit_nodes(&source)
            .unwrap();
        assert!(
            audit
                .iter()
                .flat_map(|ability| &ability.refusals)
                .any(|refusal| refusal.capability
                    == crate::oracle_node::NodeCapability::Slot("several casualty instances"))
        );
    }

    pub(crate) fn oracle_copy_program_and_artifact_roundtrip() {
        crate::compiler_casualty_variable::tests::variable_cost_copy_exceptions_roundtrip();
        let rules = crate::default_ruleset().unwrap();
        for text in [
            "Casualty 1\nDraw a card.",
            "Casualty 2\nCreate a 4/3 black Ogre Warrior creature token.",
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000015300", "name":"Generic Casualty Spell", "layout":"normal", "type_line":"Sorcery", "oracle_text":text, "keywords":["Casualty"]}).to_string();
            let compiled = crate::compile_json_line(&source, &rules).unwrap();
            assert!(
                compiled.coverage.diagnostics.is_empty(),
                "{:?}",
                compiled.coverage.diagnostics
            );
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
        }
    }
}
