#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };

    fn assert_aura_renders(oracle_text: &str, type_line: &str, keywords: &[&str]) {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000a91",
            "name": "Generic Animated Aura",
            "layout": "normal",
            "mana_cost": "{2}{G}",
            "type_line": type_line,
            "oracle_text": oracle_text,
            "keywords": keywords,
        })
        .to_string();
        let rules = default_ruleset().expect("ruleset");
        let compiled = compile_json_line(&source, &rules).expect("attached animation compiles");
        let linked = ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle_text);
    }

    pub(crate) fn assert_enchanted_land_animation_retains_land_and_grants_keywords() {
        let text = "Enchant land\nEnchanted land is a 4/4 Elemental creature with reach and haste. It's still a land.";
        assert_aura_renders(text, "Enchantment — Aura", &["Enchant"]);
    }

    pub(crate) fn assert_enchanted_artifact_animation_keeps_other_types_and_base_stats() {
        assert_aura_renders(
            "Enchant artifact\nEnchanted artifact is a creature with base power and toughness 5/5 in addition to its other types.",
            "Enchantment — Aura",
            &["Enchant"],
        );
    }

    pub(crate) fn assert_enchanted_land_animation_sets_color_and_stats() {
        assert_aura_renders(
            "Enchant land\nEnchanted land is a 6/4 green Elemental creature. It's still a land.",
            "Enchantment — Aura",
            &["Enchant"],
        );
    }
}
