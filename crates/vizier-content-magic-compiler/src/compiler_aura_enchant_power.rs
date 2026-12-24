#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };

    pub(crate) fn power_limited_enchant_compiles_to_a_target_filter_and_renders() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a901","name":"Generic Power Aura","layout":"normal","mana_cost":"{1}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature with power 3 or less\nWhen this Aura enters, tap enchanted creature.\nEnchanted creature doesn't untap during its controller's untap step.","keywords":["Enchant"]}"#;
        let compiled = compile_json_line(source, &default_ruleset().unwrap())
            .expect("power-limited Aura compiles");
        assert_eq!(
            compiled.abilities[0].spec.targets[0].predicate,
            crate::oracle_node::bindings_tests::creature_with_power_at_most(3)
        );
        let base = default_ruleset().unwrap();
        let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &ruleset).unwrap();
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).unwrap(),
            "Enchant creature with power 3 or less\nWhen this Aura enters, tap enchanted creature.\nEnchanted creature doesn't untap during its controller's untap step."
        );
    }
}
