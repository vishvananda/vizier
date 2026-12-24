//! Destruction when the object attached to an Aura is dealt damage.

#[cfg(test)]
pub(crate) mod tests {
    use crate::{ReminderPolicy, RulesTextRenderer};

    pub(crate) fn attached_damage_destroy_compiles_and_renders_without_card_identity() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000091",
            "name": "Generic Damage-Triggered Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nWhen enchanted creature is dealt damage, destroy it.",
            "keywords": ["Enchant"]
        })
        .to_string();
        let rules = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &rules).unwrap_or_else(|failure| {
            panic!("Oracle compilation failed: {:#?}", failure.diagnostics)
        });
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
            .expect("link card ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("build catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(
            report.is_complete(),
            "{:?}; programs: {:#?}",
            report.errors,
            catalog.programs
        );
    }
}
