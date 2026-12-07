#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };

    pub(crate) fn attached_island_type_compiles_and_renders_with_oracle_article() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a931","name":"Generic Island Claim","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nEnchanted land is an Island.","keywords":["Enchant"]}"#;
        let base = default_ruleset().unwrap();
        let compiled = compile_json_line(source, &base).expect("attached Island type compiles");
        let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &ruleset).unwrap();
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).unwrap(),
            "Enchant land\nEnchanted land is an Island."
        );
    }
}
