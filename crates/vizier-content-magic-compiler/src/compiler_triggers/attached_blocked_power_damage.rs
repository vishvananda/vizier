#[cfg(test)]
pub(crate) mod tests {
    const CLAUSE: &str = "Whenever enchanted creature becomes blocked, you may have it deal damage equal to its power to target creature. If you do, the first creature assigns no combat damage this turn.";

    pub(crate) fn laccolith_rig_compiles_and_renders_the_complete_trigger() {
        let ruleset = crate::default_ruleset().expect("default ruleset");
        let source = r#"{"oracle_id":"0b583980-1508-4247-8a28-7127241d8ec0","name":"Laccolith Rig","layout":"normal","mana_cost":"{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhenever enchanted creature becomes blocked, you may have it deal damage equal to its power to target creature. If you do, the first creature assigns no combat damage this turn.","keywords":["Enchant"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset)
            .unwrap_or_else(|error| panic!("Laccolith Rig should compile: {error:?}"));
        assert_eq!(compiled.abilities.len(), 2);
        let ability = &compiled.abilities[1];
        assert!(ability.display.is_some());
        let trigger = ability.spec.trigger.as_ref().expect("blocked trigger");
        assert_eq!(trigger.event, crate::TriggerEventKind::BecomesBlocked);
        assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
        assert_eq!(trigger.controller_scope, crate::TriggerControllerScope::Any);
        assert_eq!(ability.spec.targets.len(), 1);
        assert_eq!(ability.spec.targets[0].minimum, 1);
        assert_eq!(ability.spec.targets[0].maximum, 1);
        let compiled = vec![compiled];
        let evidence = crate::draft_evidence(&compiled).expect("Laccolith Rig evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence)
            .expect("Laccolith Rig artifact");
        let pack = crate::load_cardpack(&artifact).expect("Laccolith Rig cardpack");
        let card = &pack.catalog.cards[0];
        for face in &card.faces {
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_face(card.id, *face);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert!(
                report
                    .plain_text(&pack.catalog)
                    .expect("plain rules text")
                    .contains(CLAUSE)
            );
        }
    }
}
