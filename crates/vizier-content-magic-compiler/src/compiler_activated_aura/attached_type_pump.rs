#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn compiles_a_sacrificed_aura_with_a_shared_type_bonus() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000902",
            "name": "Generic Shared Type Aura",
            "layout": "normal",
            "mana_cost": "{1}{G}",
            "type_line": "Enchantment — Aura",
            "keywords": ["Enchant"],
            "oracle_text": "Enchant creature\nEnchanted creature gets +1/+1.\nSacrifice this Aura: Enchanted creature and other creatures that share a creature type with it get +1/+1 until end of turn."
        })
        .to_string();
        let rules = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &rules).expect("Crown Aura compiles");
        let node = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .unwrap();
        assert!(node.display.is_some());
        assert!(node.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::Select {
                selector:
                    vizier_rules::SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject,
                ..
            }
        )));
        assert_eq!(node.continuous_programs.len(), 1);
        let linked =
            crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
    }
}
