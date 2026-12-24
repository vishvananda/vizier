#[cfg(test)]
mod tests {
    #[test]
    fn related_combat_control_requires_the_current_source_controller() {
        let text = "At end of combat, gain control of all creatures blocking this creature for as long as you control this creature.";
        let expected = vec![vizier_rules::DurationCondition::ObjectControlledBy {
            object: vizier_rules::DurationObject::Source,
            player: vizier_rules::DurationPlayer::EffectController,
        }];
        let base = crate::default_ruleset().unwrap();
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ba74",
            "name": "Generic Combat Controller", "layout": "normal",
            "type_line": "Creature", "power": "2", "toughness": "5",
            "oracle_text": text,
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &base).unwrap();
        assert!(compiled.abilities[0].program.operations.iter().any(|op|matches!(op,
            vizier_rules::Operation::ForEach {operations,..} if operations.iter().any(|inner|
                matches!(inner,vizier_rules::Operation::ConstDuration {value:vizier_rules::DurationKind::WhileConditions(conditions),..} if *conditions==expected)))));

        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = loaded.catalog;
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete());
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}
