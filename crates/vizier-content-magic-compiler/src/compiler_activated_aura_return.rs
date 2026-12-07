#[cfg(test)]
pub(super) mod tests {
    use crate::{compile_json_line, default_ruleset};

    const CLAUSE: &str = "Return enchanted creature and this Aura to their owners' hands.";

    pub(crate) fn compiles_and_renders_attached_creature_and_source_return() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000a32",
            "name": "Generic Returning Aura",
            "layout": "normal",
            "mana_cost": "{2}{U}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\n{U}: Return enchanted creature and this Aura to their owners' hands.",
            "keywords": ["Enchant"],
        })
        .to_string();
        let rules = default_ruleset().expect("ruleset");
        let compiled = compile_json_line(&source, &rules).expect("Aura return compiles");
        let catalog = crate::compile_catalog(
            &rules,
            vec![compiled],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .expect("catalog")
        .catalog;
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{rendered:?}");
        assert_eq!(
            rendered.plain_text(&catalog).unwrap(),
            format!("Enchant creature\n{{U}}: {CLAUSE}")
        );
    }
}
