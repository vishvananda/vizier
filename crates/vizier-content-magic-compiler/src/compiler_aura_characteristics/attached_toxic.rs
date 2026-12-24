#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };

    pub(crate) fn assert_enchanted_creature_toxic_is_a_granted_typed_ability() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000a92",
            "name": "Generic Toxic Aura",
            "layout": "normal",
            "mana_cost": "{1}{B}",
            "type_line": "Enchantment — Aura",
            "keywords": ["Enchant"],
            "oracle_text": "Enchant creature you control\nEnchanted creature has toxic 2.",
        })
        .to_string();
        let rules = default_ruleset().expect("ruleset");
        let compiled = compile_json_line(&source, &rules).expect("Toxic Aura compiles");
        let companion = compiled
            .abilities
            .iter()
            .find(|ability| !ability.intrinsic)
            .expect("a granted ability has its own program");
        assert!(crate::catalog_builder::display::is_node_lowered(companion));
        assert_eq!(
            crate::decode_static_operation(&companion.program),
            Ok(crate::StaticOperation::Toxic { amount: 2 })
        );
        let linked = ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).unwrap(),
            "Enchant creature you control\nEnchanted creature has toxic 2."
        );
    }
}
