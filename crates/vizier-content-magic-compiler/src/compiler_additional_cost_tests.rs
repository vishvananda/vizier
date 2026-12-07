use crate::{
    AdditionalCostSpec, CounterChangeAmount, CounterKind, EffectCondition, EffectRecipient,
    EffectSpec, PermanentType, ResolutionNumberExpression, TargetSpecPredicate,
    compile_oracle_fixture, default_ruleset,
};

fn assert_exiled_permanent_cost_composes_with_return_and_conditional_counter() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000001260","name":"Generic Spirit Exchange","layout":"normal","mana_cost":"{B}{B}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, exile a creature you control.\nReturn target creature card from your graveyard to the battlefield. Put a +1/+1 counter on that creature if the exiled creature was a Zombie."}"#;
    let compiled = compile_oracle_fixture(source, &ruleset).expect("generic exchange spell");
    let ability = &compiled.abilities[0];
    assert!(matches!(
        ability.spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Exile(
            TargetSpecPredicate::SourceControllerPermanentTypes(types)
        )] if types == &[PermanentType::Creature]
    ));
    assert!(matches!(
        ability.spec.targets.as_slice(),
        [target] if target.predicate == TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types: vec![PermanentType::Creature],
        }
    ));
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(_)),
            EffectSpec::Conditional {
                condition: EffectCondition::AdditionalCostObjectHasPermanentSubtype(subtype),
                effect,
                otherwise: None,
            },
        ] if subtype == "Zombie"
            && matches!(effect.as_ref(), EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters{ optional: false,
                counter: Some(CounterKind::PlusOnePlusOne),
                amount: CounterChangeAmount::Fixed(1),
                recipient: EffectRecipient::Target,
            }))
    ));
    let cards = vec![compiled];
    let linked = crate::ruleset_for_cards(&ruleset, &cards).expect("linked ruleset");
    let catalog = crate::build_catalog(cards, &linked).expect("catalog");
    crate::catalog_ability_shapes(&catalog).expect("artifact-valid additional-cost ability");
}

pub(crate) fn assert_night_soil_exiles_two_creature_cards_from_one_graveyard() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Generic Night Soil","layout":"normal","mana_cost":"{2}{G}","type_line":"Enchantment","oracle_text":"{1}, Exile two creature cards from a single graveyard: Create a 1/1 green Saproling creature token."}"#;
    let compiled = compile_oracle_fixture(source, &ruleset).expect("night soil activation");
    let ability = &compiled.abilities[0];
    assert!(matches!(
        ability.spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Extension(crate::AdditionalCostExtension::ExileCardsFromSingleGraveyard {
            count: 2,
            permanent_types,
        })] if permanent_types == &[crate::PermanentType::Creature]
    ));
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::CreateToken {
            count: ResolutionNumberExpression::Constant(1),
            token,
        }] if token.name == "Saproling Token"
    ));
}

pub(crate) fn assert_night_soil_and_orcish_spy_support() {
    assert_exiled_permanent_cost_composes_with_return_and_conditional_counter();
    assert_night_soil_exiles_two_creature_cards_from_one_graveyard();
    crate::compiler_library_top_tests::assert_orcish_spy_looks_at_target_library_without_reordering(
    );
}
