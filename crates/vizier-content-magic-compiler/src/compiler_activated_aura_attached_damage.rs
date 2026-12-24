pub(crate) mod tests {
    pub(crate) fn aura_activation_deals_damage_from_the_attached_creature() {
        fn contains(
            predicate: &vizier_rules::ObjectPredicate,
            expected: &vizier_rules::ObjectPredicate,
        ) -> bool {
            predicate == expected
                || predicate
                    .children()
                    .iter()
                    .any(|child| contains(child, expected))
        }
        let compiled = crate::compiler_activated_tests::compile_activation_fixture(
            "Enchant creature you control\n{R}, Discard a card: Enchanted creature deals 1 damage to target creature with flying.",
            "Enchantment — Aura",
        );
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .expect("Aura activation");
        let crate::TargetSpecPredicate::ObjectMatching { predicate, .. } =
            &ability.spec.targets[0].predicate
        else {
            panic!("flying creature target");
        };
        assert!(contains(
            predicate,
            &vizier_rules::ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit())
        ));
        assert!(contains(
            predicate,
            &vizier_rules::ObjectPredicate::Keyword(crate::GrantedKeyword::Flying.runtime_tag())
        ));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::AttachedObject,
                ..
            }
        )));
        assert_eq!(
            ability.spec.additional_costs,
            [crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::DiscardChosenCard,
            )]
        );
    }
}
