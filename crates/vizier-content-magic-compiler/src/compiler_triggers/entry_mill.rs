//! Source-entry milling uses the canonical controller-mill effect.

#[cfg(test)]
pub(super) mod tests {
    pub(crate) fn entry_mill_recovery_composes_a_staged_card_choice() {
        let oracle = "When this creature enters, mill three cards. You may put a land card from your graveyard on top of your library.";
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000001", "name":"Generic Recovery", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"2", "oracle_text":oracle});
        let base = crate::default_ruleset().unwrap();
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &base).expect("recovery");
        let program = &compiled.abilities[0].program;
        // The mill, the offer and the card choice are separate instructions.
        assert!(vizier_content_magic::decode_entry_mill(program).is_err());
        assert!(vizier_rules::choice_prefix::staged_sequence(program));
        let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled.clone()], &linked).unwrap();
        let text = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(text.is_complete(), "{:?}", text.errors);
        assert_eq!(text.plain_text(&catalog).unwrap(), oracle);
    }

    pub(crate) fn entry_mill_lowers_and_renders_without_card_identity() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (count, text) in [(1, "a card"), (3, "three cards"), (5, "five cards")] {
            let oracle = format!("When this creature enters, mill {text}.");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000001",
                "name": "Generic Entry Miller", "layout": "normal",
                "type_line": "Creature", "power": "2", "toughness": "2",
                "oracle_text": oracle,
            });
            let compiled =
                crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compile");
            let ability = &compiled.abilities[0];
            assert!(crate::catalog_builder::display::is_node_lowered(ability));
            assert!(
                crate::compiler_drk_capability_tests::steps(ability)
                    .contains(&crate::compiler_drk_capability_tests::Step::Int(count))
            );
            let linked =
                crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("link");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).expect("text"), oracle);
        }
    }
}
