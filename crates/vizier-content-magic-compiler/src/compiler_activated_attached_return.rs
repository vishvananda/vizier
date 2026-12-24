#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn phantom_wings_compiles_its_sacrifice_return_ability() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000001049","name":"Generic Phantom Wings","layout":"normal","mana_cost":"{1}{U}","type_line":"Enchantment — Aura","keywords":["Enchant"],"oracle_text":"Enchant creature\nEnchanted creature has flying.\nSacrifice this Aura: Return enchanted creature to its owner's hand."}"#;
        let compiled = crate::compiler::compile_oracle_fixture(
            source,
            &crate::default_ruleset().expect("ruleset"),
        )
        .expect("attached return ability");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .expect("activated Aura ability");
        assert_eq!(
            ability
                .spec
                .activation
                .as_ref()
                .expect("activation data")
                .source_disposition,
            crate::ActivationSourceDisposition::Sacrifice,
        );
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::AttachedObject,
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::Owner,
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::ZoneMove,
                ..
            }
        )));
        let ruleset = crate::default_ruleset().expect("ruleset");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).unwrap(),
            "Enchant creature\nEnchanted creature has flying.\nSacrifice this Aura: Return enchanted creature to its owner's hand."
        );
    }
}
