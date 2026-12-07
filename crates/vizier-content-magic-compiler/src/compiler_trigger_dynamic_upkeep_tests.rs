#[test]
fn each_player_upkeep_basic_land_damage_compiles_with_current_count() {
    let ruleset = default_ruleset().expect("ruleset");
    let assert_typed = |ability: &crate::compiler::CompiledAbility| {
        assert!(
            !ability
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );
    };
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000009a","name":"Any Karma","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Enchantment","oracle_text":"At the beginning of each player's upkeep, this enchantment deals damage to that player equal to the number of Swamps they control."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("dynamic upkeep damage");

    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [crate::EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::DealDamageEqualToControlledBasicLands {
                player: crate::TriggerPlayer::ActivePlayer,
                land_type: crate::BasicLandType::Swamp,
            }}])
    ));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::Query {
                    kind: vizier_rules::QueryKind::ControlledBasicLandCount,
                    ..
                }
            ))
    );
    assert_typed(&compiled.abilities[0]);

    let cold_snap = r#"{"oracle_id":"00000000-0000-4000-8000-000000000907","name":"Cold Snap","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment","oracle_text":"Cumulative upkeep {2}\nAt the beginning of each player's upkeep, this enchantment deals damage to that player equal to the number of snow lands they control."}"#;
    let compiled = crate::compile_oracle_fixture(cold_snap, &ruleset).expect("Cold Snap");
    let damage = compiled
        .abilities
        .iter()
        .find(|ability| ability.mechanic_id == "trigger.upkeep_active_player_snow_land_damage")
        .expect("Cold Snap damage trigger");
    assert!(matches!(
        damage.spec.effects.as_slice(),
        [crate::EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::DealDamageEqualToControlledSnowLands {
                player: crate::TriggerPlayer::ActivePlayer,
            }
        }]
    ));
    assert!(damage.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::Query {
            kind: vizier_rules::QueryKind::ControlledSnowLandCount,
            ..
        }
    )));
    assert_typed(damage);

    let snow_mana = r#"{"oracle_id":"00000000-0000-4000-8000-000000000908","name":"Any Snow Mana","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment","oracle_text":"Whenever an Island is tapped for mana, its controller may add an additional {U}. If that Island is snow, its controller may add an additional {U}{U} instead. Spend this mana only to pay cumulative upkeep costs."}"#;
    let compiled = crate::compile_oracle_fixture(snow_mana, &ruleset).expect("snow mana trigger");
    let mana = compiled
        .abilities
        .iter()
        .find(|ability| ability.mechanic_id == "trigger.mana_conditional_snow_bonus")
        .expect("conditional snow mana trigger");
    assert!(matches!(
        mana.spec.effects.as_slice(),
        [crate::EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::MayAddManaForSnowLand {
                color: crate::ManaColor::Blue,
                normal_amount: 1,
                snow_amount: 2,
            },
        }]
    ));
    assert_eq!(
        mana.spec.resolution_mana_spend_restrictions,
        vec![crate::ManaSpendRestrictionSpec::PayCumulativeUpkeep]
    );
    assert_eq!(
        mana.program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .collect::<Vec<_>>(),
        vec![
            vizier_rules::ValueType::Player,
            vizier_rules::ValueType::Object,
            vizier_rules::ValueType::Int,
        ]
    );
    assert!(mana.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::Query {
            kind: vizier_rules::QueryKind::ObjectIsSnow,
            ..
        }
    )));
    assert!(
        mana.program
            .operations
            .iter()
            .any(|operation| matches!(operation, vizier_rules::Operation::If { .. }))
    );
    assert_typed(mana);

    let black_vise = r#"{"oracle_id":"00000000-0000-0000-0000-00000000009c","name":"Any Vise","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"As this artifact enters, choose an opponent.\nAt the beginning of the chosen player's upkeep, this artifact deals X damage to that player, where X is the number of cards in their hand minus 4."}"#;
    let compiled = crate::compile_oracle_fixture(black_vise, &ruleset).expect("hand-size damage");
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::Query {
                    kind: vizier_rules::QueryKind::PlayerHandSize,
                    ..
                }
            ))
    );
    assert_typed(&compiled.abilities[1]);
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::CheckedSubtractFloorZero { .. }
            ))
    );

    let ivory_tower = r#"{"oracle_id":"00000000-0000-0000-0000-00000000009e","name":"Any Hand Tower","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"At the beginning of your upkeep, you gain X life, where X is the number of cards in your hand minus 4."}"#;
    let compiled = crate::compile_oracle_fixture(ivory_tower, &ruleset).expect("hand-size life gain");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [crate::EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::PlayerChangeByHandSize {
                proposal: vizier_rules::ProposalKind::LifeChange,
                difference: crate::HandSizeDifference::HandSizeMinus(4),
                ..
            }}])
    ));
    assert_typed(&compiled.abilities[0]);

    let creature_bond = r#"{"oracle_id":"00000000-0000-0000-0000-00000000009d","name":"Any Creature Bond","layout":"normal","mana_cost":"{1}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen enchanted creature dies, this Aura deals damage equal to that creature's toughness to the creature's controller.","keywords":["Enchant"]}"#;
    let compiled = crate::compile_oracle_fixture(creature_bond, &ruleset).expect("LKI toughness damage");
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::Query {
                    kind: vizier_rules::QueryKind::ObjectToughness,
                    ..
                }
            ))
    );
    assert_typed(&compiled.abilities[1]);
}

#[test]
fn each_player_upkeep_turn_start_land_damage_captures_the_locked_count() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000009b","name":"Any Surge","layout":"normal","mana_cost":"{R}{R}","type_line":"Enchantment","oracle_text":"At the beginning of each player's upkeep, this enchantment deals X damage to that player, where X is the number of untapped lands they controlled at the beginning of this turn."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("turn-start land damage");

    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [crate::EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::DealDamageEqualToUntappedLandsAtTurnStart {
                player: crate::TriggerPlayer::ActivePlayer,
            }}])
    ));
    assert_eq!(
        compiled.abilities[0]
            .program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .collect::<Vec<_>>(),
        vec![
            vizier_rules::ValueType::Player,
            vizier_rules::ValueType::Int,
        ]
    );
}
