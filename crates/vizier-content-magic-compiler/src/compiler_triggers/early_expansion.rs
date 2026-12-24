#[cfg(test)]
mod tests {
    #[test]
    fn optional_sacrifice_compiles_as_typed_resolution_axes() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000249","name":"Any Artifact Demon","layout":"normal","mana_cost":"{4}{B}{B}","type_line":"Creature — Phyrexian Demon","oracle_text":"Flying\nFirst strike\nAt the beginning of your upkeep, you may sacrifice an artifact. If you don't, tap this creature and it deals 2 damage to you.","power":"6","toughness":"6","keywords":["Flying","First strike"]}"#;
        let rules = crate::default_ruleset().unwrap();
        let active =
            crate::compile_oracle_fixture(source, &rules).expect("optional upkeep sacrifice");
        let trigger = active
            .abilities
            .iter()
            .find(|a| a.spec.trigger.is_some())
            .unwrap();
        assert!(crate::catalog_builder::display::is_node_lowered(trigger));
        assert!(trigger.spec.resolution_payment.is_none());
        let sacrifice = trigger
            .spec
            .resolution_sacrifice
            .as_ref()
            .expect("sacrifice metadata");
        assert_eq!(sacrifice.minimum, 0);
        assert_eq!(
            sacrifice.predicate,
            crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Artifact])
        );
        assert_eq!(
            sacrifice.effect_on,
            crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable
        );
    }
}
