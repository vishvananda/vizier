pub(crate) mod tests {
    use crate::{EffectRecipient, EffectSpec, NumberExpr, TargetSpecPredicate};

    pub(crate) fn aura_activation_deals_damage_from_the_attached_creature() {
        let compiled = crate::compiler_activated_tests::compile_activation_fixture(
            "Enchant creature you control\n{R}, Discard a card: Enchanted creature deals 1 damage to target creature with flying.",
            "Enchantment — Aura",
        );
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .expect("Aura activation");
        assert!(matches!(
            &ability.spec.targets[0].predicate,
            TargetSpecPredicate::PermanentCharacteristics {
                required_keywords,
                ..
            } if required_keywords == &[crate::GrantedKeyword::Flying]
        ));
        assert_eq!(
            ability.spec.effects,
            [EffectSpec::Primitive(
                crate::EffectPrimitive::AttachedObjectDamage {
                    amount: NumberExpr::Constant(1),
                    recipient: EffectRecipient::Target,
                }
            )]
        );
        assert_eq!(
            ability.spec.additional_costs,
            [crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::DiscardChosenCard,
            )]
        );
    }
}
