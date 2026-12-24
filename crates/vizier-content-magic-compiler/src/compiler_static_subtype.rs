#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn all_sliver_creatures_gain_trample() {
        let compiled = crate::compiler_activated_tests::compile_activation_fixture(
            "All Sliver creatures have trample.",
            "Creature — Sliver",
        );
        assert_eq!(compiled.coverage.status, crate::CoverageStatus::Parsed);
    }

    pub(crate) fn all_slivers_gain_shroud() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000009503","name":"Generic Sliver Shroud Lord","layout":"normal","mana_cost":"{W}{U}","type_line":"Creature — Sliver","oracle_text":"All Slivers have shroud. (They can't be the targets of spells or abilities.)","power":"2","toughness":"2","keywords":[],"collector_number":"127"}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
                .expect("Shroud grant compiles");
        let evidence =
            crate::draft_evidence(std::slice::from_ref(&compiled)).expect("draft evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence)
            .expect("Shroud grant artifact compiles");
        let loaded = crate::load_cardpack(&bytes).expect("Shroud grant artifact loads");
        let rendered =
            crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::Standard)
                .render_card(loaded.catalog.cards[0].id)
                .plain_text(&loaded.catalog)
                .expect("Shroud rules text renders");
        // A node-lowered ability prints its Oracle text without reminder text.
        assert_eq!(rendered, "All Slivers have shroud.");
    }

    pub(crate) fn compiles_frenzy_oracle_reminder_as_a_granted_trigger() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000009501","name":"Generic Sliver Lord","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Sliver","oracle_text":"All Sliver creatures have frenzy 1. (Whenever a Sliver attacks and isn't blocked, it gets +1/+0 until end of turn.)","power":"1","toughness":"1","keywords":[],"collector_number":"85"}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
                .expect("Frenzy reminder compiles");
        let evidence =
            crate::draft_evidence(std::slice::from_ref(&compiled)).expect("draft evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence)
            .expect("Frenzy cardpack artifact compiles");
        let loaded = crate::load_cardpack(&bytes).expect("Frenzy cardpack loads");
        let rendered =
            crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::Standard)
                .render_card(loaded.catalog.cards[0].id)
                .plain_text(&loaded.catalog)
                .expect("Frenzy rules text renders");
        assert_eq!(rendered, "All Sliver creatures have frenzy 1.");
        assert!(!rendered.contains("have \"Whenever"), "{rendered}");
    }
}
