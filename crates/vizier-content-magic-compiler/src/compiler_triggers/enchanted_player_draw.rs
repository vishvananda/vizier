#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn psychic_possession_compiles_all_three_oracle_abilities() {
        let source = r#"{"oracle_id":"d2458d63-c627-4e75-8bda-23bca38cae93","name":"Psychic Possession","layout":"normal","mana_cost":"{2}{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant opponent\nSkip your draw step.\nWhenever enchanted opponent draws a card, you may draw a card.","keywords":["Enchant"]}"#;
        let rules = crate::default_ruleset().expect("ruleset");
        let card = serde_json::from_str(source).unwrap();
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&card, &rules);
        assert_eq!(path, crate::oracle_node::CompilePath::Node);
        let compiled = result.unwrap();
        assert_eq!(compiled.abilities.len(), 3);
        let observed = &compiled.abilities[2];
        let trigger = observed.spec.trigger.as_ref().expect("draw trigger");
        assert_eq!(trigger.event, crate::TriggerEventKind::DrawCard);
        assert_eq!(
            trigger.controller_scope,
            crate::TriggerControllerScope::AttachedController
        );
        assert_eq!(trigger.subject, crate::TriggerSubject::Any);
        assert!(observed.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::MayDrawCards,
                item_bound: 1,
                ..
            }
        )));
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let artifact = crate::compile_cardpack_artifact(source, &evidence).expect("cardpack");
        let pack = crate::load_cardpack(&artifact).expect("decode");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let input: serde_json::Value = serde_json::from_str(source).unwrap();
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            input["oracle_text"].as_str().unwrap()
        );
    }
}
