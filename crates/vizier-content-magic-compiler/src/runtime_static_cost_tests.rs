mod tests {
    use crate::*;
    use vizier_rules::{Operation, ProgramKind, RestrictionKind};

    #[test]
    fn decodes_only_canonical_static_cost_modifiers() {
        crate::compiler_cost_modifier_instant_sorcery::tests::assert_support();
        crate::compiler_affinity::tests::affinity_programs_decode_only_their_typed_quality();
        let spell =
            crate::runtime_test_support::static_spell_cost_increase_program(ManaColor::White, 3);
        assert_eq!(
            decode_static_cost_modifier(&spell),
            Ok(StaticCostModifier::Spell {
                color: ManaColor::White,
                generic: 3,
            })
        );
        assert!(matches!(
            spell.operations.as_slice(),
            [
                Operation::ConstInt { .. },
                Operation::ConstInt { .. },
                Operation::EmitRestriction {
                    kind: RestrictionKind::SpellCostIncrease,
                    ..
                },
                Operation::Return,
            ]
        ));

        let mut activation =
            crate::runtime_test_support::static_activated_ability_cost_increase_program(
                ManaColor::White,
                PermanentType::Enchantment,
                3,
            );
        assert_eq!(
            decode_static_cost_modifier(&activation),
            Ok(StaticCostModifier::ActivatedAbility {
                selector: StaticActivatedAbilitySelector {
                    color: Some(ManaColor::White),
                    permanent_type: PermanentType::Enchantment,
                    object_relation: StaticObjectRelation::Any,
                    target_relation: crate::StaticActivatedAbilityTargetRelation::Any,
                    ability_filter: crate::StaticActivatedAbilityFilter::Any,
                },
                modification: StaticGenericCostModification::Increase(3),
            })
        );
        assert!(matches!(
            activation.operations.as_slice(),
            [
                Operation::ConstInt { .. },
                Operation::ConstInt { .. },
                Operation::ConstInt { .. },
                Operation::ConstInt { .. },
                Operation::ConstInt { .. },
                Operation::ConstInt { .. },
                Operation::EmitRestriction {
                    kind: RestrictionKind::ActivatedAbilityCostModification,
                    ..
                },
                Operation::Return,
            ]
        ));
        activation.kind = ProgramKind::Resolution;
        assert_eq!(
            decode_static_cost_modifier(&activation),
            Err(StaticCostModifierError)
        );
    }
}
