//! Source sacrifice observes targeting by either controller, unlike ward.

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn targeting_sacrifice_compiles_renders_and_roundtrips_without_identity() {
        let oracle = "When this creature becomes the target of a spell or ability, sacrifice it.";
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-000000000001","name":"Generic Fragile Creature","layout":"normal","type_line":"Creature — Illusion","oracle_text":"{oracle}","power":"2","toughness":"5"}}"#,
        );
        let base = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(&source, &base).expect("compile");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("decode");
        assert_eq!(crate::encode_cardpack(&loaded).expect("reencode"), bytes);
        let linked =
            crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("link");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        crate::catalog_ability_shapes(&catalog).expect("typed shape");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("text"), oracle);
    }
}
