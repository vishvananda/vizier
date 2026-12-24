#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn compiles_entry_divided_damage_as_a_trigger() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000d11","name":"Generic Divided Dragon","layout":"normal","mana_cost":"{6}{R}{R}","type_line":"Creature — Dragon","oracle_text":"When Generic Divided Dragon enters the battlefield, it deals 5 damage divided as you choose among any number of targets.","power":"5","toughness":"5","colors":["R"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("entry damage trigger");
        assert_eq!(compiled.abilities.len(), 1);
        let ability = &compiled.abilities[0];
        assert_eq!(
            ability.program.kind,
            vizier_rules::ProgramKind::TriggerResolution
        );
        assert_eq!(ability.spec.targets.len(), 1);
        assert_eq!(
            ability.spec.targets[0].predicate,
            crate::TargetSpecPredicate::Any
        );
        assert_eq!(
            vizier_content_magic::chosen_damage_division(&ability.program),
            Some((1, crate::NumberExpr::Constant(5)))
        );
        assert_eq!(ability.spec.targets[0].minimum, 0);
        assert_eq!(
            ability.spec.targets[0].maximum,
            vizier_rules::MAXIMUM_BOUNDED_ITEMS
        );
        assert!(ability.spec.targets[0].distinct);
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("round trip");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
        let catalog = loaded.catalog;
        let expected = "When this creature enters, it deals 5 damage divided as you choose among any number of targets.";
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rules text"),
            expected.replace(
                "this creature enters,",
                "Generic Divided Dragon enters the battlefield,"
            )
        );
        let canonical_source = source.replace(
            "When Generic Divided Dragon enters the battlefield,",
            "When this creature enters,",
        );
        let canonical =
            crate::compile_oracle_fixture(&canonical_source, &ruleset).expect("canonical source");
        assert_eq!(
            canonical.abilities[0].program,
            compiled.abilities[0].program
        );
        assert_eq!(canonical.abilities[0].spec, compiled.abilities[0].spec);
    }
}
