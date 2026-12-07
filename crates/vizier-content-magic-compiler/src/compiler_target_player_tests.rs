#[test]
fn targeted_draw_compiles_to_a_player_typed_proposal() {
    super::numeric_effect::damage_life::tests::fixed_damage_and_life_compile_round_trip_and_render(
    );
    super::numeric_effect::chosen_x::tests::chosen_x_damage_compiles_round_trips_and_renders();
    super::numeric_effect::creature_or_planeswalker_tests::assert_fixed_damage_targets_creature_or_planeswalker_and_renders();
    super::numeric_effect::creature_or_planeswalker_tests::assert_damage_then_scry_compiles_and_renders();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000026","name":"Any Recall","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Target player draws three cards."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("targeted draw");

    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if matches!(spell.effects.as_slice(), [crate::EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: crate::NumberExpr::Constant(3),
                recipient: crate::EffectRecipient::Target,
            })])
    ));
    assert!(matches!(
        compiled.abilities[0].program.parameters.as_slice(),
        [parameter] if parameter.value_type == vizier_rules::ValueType::Player
    ));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::Draw,
                        ..
                    }
                )
            })
    );

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000026a","name":"Any Mana Short","layout":"normal","mana_cost":"{2}{U}","type_line":"Instant","oracle_text":"Tap all lands target player controls and that player loses all unspent mana."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("mass land tap and mana emptying");
    let ability = &compiled.abilities[0];

    assert!(matches!(
        ability.ast,
        AbilityAst::SpellEffects(ref spell)
            if matches!(
                spell.effects.as_slice(),
                [
                    crate::EffectSpec::TapLandsControlledByTargetPlayer {
                        mana_ability_only: false,
                    },
                    crate::EffectSpec::EmptyTargetPlayerManaPool,
                ]
            )
    ));
    assert!(matches!(
        ability.spec.targets.as_slice(),
        [target]
            if target.minimum == 1
                && target.maximum == 1
                && matches!(target.predicate, crate::TargetSpecPredicate::Player)
    ));
    assert!(matches!(
        ability.program.parameters.as_slice(),
        [parameter] if parameter.value_type == vizier_rules::ValueType::Target
    ));
    assert!(matches!(
        ability.program.operations.as_slice(),
        [
            vizier_rules::Operation::ValidateTarget { .. },
            vizier_rules::Operation::ConstBool { value: false, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::TapLandsControlledByTargetPlayer,
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                ..
            },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::EmptyTargetPlayerManaPool,
                continuation_slot: None,
                item_bound: 1,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));
    for action in [
        vizier_rules::ActionKind::TapLandsControlledByTargetPlayer,
        vizier_rules::ActionKind::EmptyTargetPlayerManaPool,
    ] {
        assert!(
            ability
                .program
                .required_capabilities
                .contains(&vizier_rules::Capability::CoreAction(action))
        );
    }
    crate::compiler_player_life_loss::tests::assertions();
}
