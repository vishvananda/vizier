#[cfg(test)]
pub(super) mod tests {
    use crate::{
        CatalogRulesTextPolicy, ReminderPolicy, RulesTextRenderer, compile_catalog, default_ruleset,
    };

    pub(crate) fn attached_creature_owner_hand_return_compiles_to_attached_move() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a342","name":"Generic Returning Aura","layout":"normal","mana_cost":"{2}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\n{W}: Return enchanted creature to its owner's hand.","keywords":["Enchant"]}"#;
        let rules = default_ruleset().expect("ruleset");
        let compiled =
            crate::compiler::compile_oracle_fixture(source, &rules).expect("Aura return compiles");
        let catalog = compile_catalog(
            &rules,
            vec![compiled],
            None,
            CatalogRulesTextPolicy::RequireComplete,
        )
        .expect("catalog")
        .catalog;
        let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("render");
        assert_eq!(
            rendered,
            "Enchant creature\n{W}: Return enchanted creature to its owner's hand."
        );
    }
}
