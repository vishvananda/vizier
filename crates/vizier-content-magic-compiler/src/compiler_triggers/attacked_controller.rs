//! Per-creature attack observations reuse the subject-controller life-change effect.

#[cfg(test)]
pub(crate) mod tests {

    pub(crate) fn attacked_controller_compiles_and_roundtrips() {
        let rules = crate::default_ruleset().unwrap();
        for amount in [1, 2, 7] {
            let text = format!(
                "When this enchantment enters, you become the monarch.\nWhenever a creature attacks you or a planeswalker you control, that creature's controller loses {amount} life."
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000001b93", "name": "Generic Attack Observer",
                "layout": "normal", "type_line": "Enchantment", "oracle_text": text,
            }).to_string();
            let card = crate::compile_oracle_fixture(&source, &rules).unwrap();
            assert_eq!(card.coverage.status, crate::CoverageStatus::Parsed);
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            crate::catalog_ability_shapes(&catalog).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        }
    }
}
