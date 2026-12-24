#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn assert_morph_regressions() {
        morph_costs_lower_from_oracle_text();
        morph_near_misses_do_not_compile();
        morph_renders_its_typed_cost();
    }

    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_oracle_fixture, default_ruleset,
        ruleset_for_cards,
    };

    fn morph_costs_lower_from_oracle_text() {
        let ruleset = default_ruleset().expect("ruleset");
        for cost in ["{U}", "{5}", "{2}{B}", "{6}{G}"] {
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-00000000a137","name":"Generic Morph Creature","layout":"normal","mana_cost":"{{7}}","type_line":"Creature — Beast","oracle_text":"Morph {cost} (You may cast this card face down as a 2/2 creature for {{3}}. Turn it face up any time for its morph cost.)","power":"3","toughness":"1","keywords":["Morph"]}}"#,
            );
            let compiled = compile_oracle_fixture(&source, &ruleset).expect("morph compiles");
            let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let catalog = build_catalog(vec![compiled], &linked).unwrap();
            let cost_id = catalog.abilities[0]
                .activation
                .as_ref()
                .unwrap()
                .mana_cost
                .unwrap();
            let symbols = crate::source::parse_mana_cost(cost).unwrap();
            let expected = crate::catalog_builder::parse_mana_cost(&symbols).unwrap();
            assert_eq!(catalog.cost(cost_id), Some(&expected));
        }
    }

    fn morph_near_misses_do_not_compile() {
        let ruleset = default_ruleset().expect("ruleset");
        for oracle_text in [
            "Morph",
            "Morphy {U}",
            "Morph {U}: Draw a card.",
            "Morph {Q}",
        ] {
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-00000000a138","name":"Generic Near Miss","layout":"normal","mana_cost":"{{2}}","type_line":"Creature — Beast","oracle_text":"{oracle_text}","power":"2","toughness":"2","keywords":["Morph"]}}"#,
            );
            assert!(
                compile_oracle_fixture(&source, &ruleset).is_err(),
                "{oracle_text}"
            );
        }
    }

    fn morph_renders_its_typed_cost() {
        let base = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a139","name":"Generic Morph Creature","layout":"normal","mana_cost":"{7}","type_line":"Creature — Beast","oracle_text":"Morph {2}{B} (You may cast this card face down as a 2/2 creature for {3}. Turn it face up any time for its morph cost.)","power":"3","toughness":"1","keywords":["Morph"]}"#;
        let compiled = compile_oracle_fixture(source, &base).expect("morph compiles");
        let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("ruleset");
        let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rules text"),
            "Morph {2}{B}"
        );
    }
}
