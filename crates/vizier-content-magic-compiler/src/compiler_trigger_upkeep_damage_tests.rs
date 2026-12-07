#[test]
fn attached_controller_upkeep_damage_compiles_as_a_step_trigger() {
    let ruleset = default_ruleset().expect("ruleset");
    for (index, attached_kind) in ["artifact", "creature", "enchantment", "land"]
        .into_iter()
        .enumerate()
    {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-0000-0000-0000000000{index:02}","name":"Any Upkeep Aura {index}","layout":"normal","mana_cost":"{{1}}{{B}}","type_line":"Enchantment — Aura","oracle_text":"Enchant {attached_kind}\nAt the beginning of the upkeep of enchanted {attached_kind}'s controller, this Aura deals 1 damage to that player."}}"#
        );
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("upkeep Aura");

        assert_eq!(compiled.abilities.len(), 2);
        assert!(matches!(
            &compiled.abilities[1].ast,
            AbilityAst::TriggeredEffects { effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::UpkeepAttachedControllerDamage {
                    amount: 1,
                }])
        ));
        let trigger = compiled.abilities[1]
            .spec
            .trigger
            .as_ref()
            .expect("trigger metadata");
        assert_eq!(trigger.event, crate::TriggerEventKind::StepOrPhase);
        assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
        assert!(compiled.abilities[1].spec.uses_attached_object());
        assert_eq!(
            compiled.abilities[1].program.parameters[0].value_type,
            vizier_rules::ValueType::Player
        );
    }
    attached_artifact_upkeep_sacrifice_binds_to_enchanted_object();
}

fn attached_artifact_upkeep_sacrifice_binds_to_enchanted_object() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000122","name":"Any Artifact Curse","layout":"normal","mana_cost":"{2}{B}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant artifact\nAt the beginning of the upkeep of enchanted artifact's controller, this Aura deals 2 damage to that player unless they sacrifice that artifact."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("attached artifact sacrifice Aura");
    let ability = &compiled.abilities[1];
    let trigger = ability.spec.trigger.as_ref().expect("trigger metadata");

    assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
    assert!(ability.spec.resolution_sacrifice.is_some());
    assert_eq!(
        ability
            .program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .collect::<Vec<_>>(),
        vec![
            vizier_rules::ValueType::Player,
            vizier_rules::ValueType::Object
        ]
    );
}

#[test]
fn each_player_upkeep_damage_compiles_with_active_player_operand() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000099","name":"Any Upkeep Artifact","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"At the beginning of each player's upkeep, this artifact deals 1 damage to that player."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("every-upkeep artifact");

    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [crate::EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::DealDamage {
                player: crate::TriggerPlayer::ActivePlayer,
                amount: 1,
            }}])
    ));
    let trigger = compiled.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("trigger metadata");
    assert_eq!(trigger.event, crate::TriggerEventKind::StepOrPhase);
    assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
    assert!(!compiled.abilities[0].spec.uses_attached_object());
    assert_eq!(
        compiled.abilities[0].program.parameters[0].value_type,
        vizier_rules::ValueType::Player
    );

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000120","name":"Any Upkeep Efreet","layout":"normal","mana_cost":"{2}{U}","type_line":"Creature — Efreet","oracle_text":"Flying\nAt the beginning of your upkeep, this creature deals 1 damage to you.","keywords":["Flying"],"power":"3","toughness":"4"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("controller-upkeep creature");
    let trigger = compiled.abilities[0]
        .spec
        .trigger
        .as_ref()
        .expect("controller upkeep trigger");
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [crate::EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::DealDamage {
                player: crate::TriggerPlayer::AbilityController,
                amount: 1,
            }}])
    ));
    assert!(crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000121","name":"Near Upkeep Efreet","layout":"normal","mana_cost":"{2}{U}","type_line":"Creature — Efreet","oracle_text":"At the beginning of your upkeep, this creature deals 1 damage to each opponent.","power":"3","toughness":"4"}"#,
        &ruleset,
    )
    .is_err());
}
