#[cfg(test)]
pub(crate) mod tests {
    use vizier_rules::{ContributionKind, Operation};

    pub(crate) fn opponent_counter_modifier_is_typed_and_not_a_source_counter_modifier() {
        let program = crate::compiler_static::static_power_toughness_by_counter_program(
            2,
            1,
            crate::CounterKind::Poison,
            crate::ability_spec::CounterCountSource::Opponents,
        );
        assert!(matches!(
            program.operations[3],
            Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughnessByOpponentCounters,
                ..
            }
        ));
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000267","name":"Generic Poison Counter Fiend","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Horror","oracle_text":"This creature gets +1/+1 for each poison counter your opponents have.","power":"2","toughness":"2"}"#;
        let ruleset = crate::default_ruleset().unwrap();
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("full static compilation");
        assert_eq!(compiled.abilities.len(), 1, "compiled static ability");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        assert_eq!(catalog.abilities.len(), 1);
        let ability = &catalog.abilities[0];
        assert_eq!(ability.static_contributions.len(), 1);
        let static_program = catalog
            .program(ability.static_contributions[0].program)
            .unwrap();
        assert!(
            vizier_content_magic::decode_static_operations(static_program).is_ok(),
            "{static_program:?}"
        );
        vizier_content_magic::validate_rules_text_coverage(&catalog).unwrap();
        let rendered = vizier_content_magic::RulesTextRenderer::new(
            &catalog,
            vizier_content_magic::ReminderPolicy::None,
        )
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .unwrap();
        assert_eq!(
            rendered,
            "This creature gets +1/+1 for each poison counter your opponents have."
        );
    }
}
