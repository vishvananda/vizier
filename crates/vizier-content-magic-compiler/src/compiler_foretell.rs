//! Foretell's printed cost is a parameter of a typed special-action ability.

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn printed_foretell_costs_compile_and_render() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for cost in ["{0}", "{1}{U}", "{3}{W}"] {
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-000000007143","name":"Generic Foreteller","layout":"normal","mana_cost":"{{4}}","type_line":"Creature — Bird","oracle_text":"Foretell {cost} (During your turn, you may pay {{2}} and exile this card from your hand face down. Cast it on a later turn for its foretell cost.)","power":"2","toughness":"2","keywords":["Foretell"]}}"#
            );
            let matched = crate::compiler::compile_oracle_fixture(&source, &ruleset)
                .expect("foretell compiles");
            let ability = matched.abilities.first().expect("foretell ability");
            assert_eq!(ability.mechanic_id, "foretell");
            assert_eq!(ability.syntax_form, "keyword.foretell");
            let compiled = crate::compile_json_line(&source, &ruleset).expect("foretell compiles");
            let evidence =
                crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let pack = crate::compile_cardpack_artifact(&source, &evidence).expect("cardpack");
            let loaded = crate::load_cardpack(&pack).expect("load cardpack");
            let rendered =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id)
                    .plain_text(&loaded.catalog)
                    .expect("render rules text");
            assert_eq!(rendered, format!("Foretell {cost}"));
        }
    }
}
