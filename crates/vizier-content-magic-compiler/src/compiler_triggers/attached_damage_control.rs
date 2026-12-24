#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn attached_damage_control_compiles_and_renders() {
        let text = "Enchant creature\nWhenever enchanted creature deals damage to a creature, gain control of the other creature for as long as this Aura remains on the battlefield.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f715",
            "name": "Generic Damage Control Aura",
            "layout": "normal",
            "mana_cost": "{U}{U}{U}",
            "type_line": "Enchantment — Aura",
            "oracle_text": text,
            "keywords": ["Enchant"]
        })
        .to_string();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compile Aura");
        let node = compiled.abilities.last().unwrap();
        assert!(node.display.is_some());
        assert_eq!(
            node.spec.trigger.as_ref().unwrap().subject,
            crate::TriggerSubject::AttachedDamageRecipientObject
        );
        assert!(node.program.operations.iter().any(|op|matches!(op,vizier_rules::Operation::If{then_operations,..} if then_operations.iter().any(|op|matches!(op,vizier_rules::Operation::ConstDuration{value:vizier_rules::DurationKind::WhileSource,..})))));
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let artifact =
            crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("decode");
        assert_eq!(crate::encode_cardpack(&pack).expect("reencode"), artifact);
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&pack.catalog).expect("rules text"),
            text
        );
    }
}
