fn drk_assigned_activated_abilities_compile_to_typed_effects() {
    let ruleset = default_ruleset().expect("ruleset");
    let eater = crate::compile_oracle_fixture(
        r#"{"oracle_id":"3c414ace-fd04-4fac-9379-24f5910f20e4","name":"Eater of the Dead","layout":"normal","mana_cost":"{4}{B}","type_line":"Creature — Horror","oracle_text":"{0}: If this creature is tapped, exile target creature card from a graveyard and untap this creature.","power":"3","toughness":"4"}"#,
        &ruleset,
    )
    .expect("Eater of the Dead");
    let city_source = r#"{"oracle_id":"043192d8-6077-46c3-b43f-b7caf6762869","name":"City of Shadows","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}, Exile a creature you control: Put a storage counter on this land.\n{T}: Add {C} for each storage counter on this land."}"#;
    let city = crate::compile_oracle_fixture(city_source, &ruleset).expect("City of Shadows");
    let necropolis = crate::compile_oracle_fixture(
        r#"{"oracle_id":"c84adca4-19dd-432d-a363-e98d3b699af8","name":"Necropolis","layout":"normal","mana_cost":"{5}","type_line":"Artifact Creature — Wall","oracle_text":"Defender (This creature can't attack.)\nExile a creature card from your graveyard: Put X +0/+1 counters on this creature, where X is the exiled card's mana value.","power":"0","toughness":"1","keywords":["Defender"]}"#,
        &ruleset,
    )
    .expect("Necropolis");
    let grave_robbers = crate::compile_oracle_fixture(
        r#"{"oracle_id":"6698b059-f1ed-4023-9d44-fbdf39fb159a","name":"Grave Robbers","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Creature — Human Rogue","oracle_text":"{B}, {T}: Exile target artifact card from a graveyard. You gain 2 life.","power":"1","toughness":"1"}"#,
        &ruleset,
    )
    .expect("Grave Robbers");

    let eater_ability = eater
        .abilities
        .iter()
        .find(|ability| ability.syntax_form == "activated.if_tapped_exile_graveyard_card_untap")
        .expect("Eater typed activation");
    assert!(matches!(
        eater_ability.spec.effects.as_slice(),
        [
            EffectSpec::Conditional {
                condition: EffectCondition::ObjectIsTapped,
                effect: first,
                otherwise: None,
            },
            EffectSpec::Conditional {
                condition: EffectCondition::ObjectIsTapped,
                effect: second,
                otherwise: None,
            },
        ] if matches!(first.as_ref(), EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(_)))
            && matches!(second.as_ref(), EffectSpec::SetTapped { tapped: false, recipient: EffectRecipient::Source })
    ));

    let storage = city
        .abilities
        .iter()
        .find(|ability| ability.syntax_form == "activated.exile_creature_put_storage_counter")
        .expect("City storage activation");
    assert!(
        !storage
            .spec
            .activation
            .as_ref()
            .expect("storage activation cost")
            .mana_ability
    );
    assert!(matches!(
        storage.spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Exile(TargetSpecPredicate::SourceControllerPermanentTypes(types))]
            if types == &[PermanentType::Creature]
    ));
    assert!(matches!(
        storage.spec.effects.as_slice(),
        [EffectSpec::ChangeSourceCounters {
            counter: crate::CounterKind::Storage,
            amount: crate::ResolutionNumberExpression::Constant(1),
            maximum: None,
        }]
    ));

    let mana = city
        .abilities
        .iter()
        .find(|ability| ability.syntax_form == "activated.add_mana_for_source_counter")
        .expect("City mana activation");
    assert!(
        mana.spec
            .activation
            .as_ref()
            .expect("mana activation cost")
            .mana_ability
    );
    assert!(
        mana.spec
            .activation
            .as_ref()
            .expect("mana activation cost")
            .mana_kind_choices
            .is_empty()
    );
    assert!(matches!(
        mana.spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
            choices,
            recipient: crate::ResourceRecipient::ActivatingPlayer,
            stored_kind: None,
            dynamic_count: Some(crate::ResolutionNumberExpression::SourceCounterCount {
                counter: crate::CounterKind::Storage,
            }),
            validation: false,
        })] if choices == &[vec![crate::ManaColor::Colorless]]
    ));
    let city_evidence = crate::draft_evidence(std::slice::from_ref(&city)).expect("City evidence");
    crate::compile_oracle_fixture_artifact(city_source, &city_evidence).expect("City cardpack");

    let necropolis_ability = necropolis
        .abilities
        .iter()
        .find(|ability| {
            ability.syntax_form == "activated.exile_graveyard_creature_put_mana_value_counters"
        })
        .expect("Necropolis typed activation");
    assert!(matches!(
        necropolis_ability.spec.additional_costs.as_slice(),
        [AdditionalCostSpec::Exile(TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types,
        })] if card_types == &[PermanentType::Creature]
    ));
    assert!(matches!(
        necropolis_ability.spec.effects.as_slice(),
        [EffectSpec::ChangeSourceCounters {
            counter: crate::CounterKind::PlusZeroPlusOne,
            amount: crate::ResolutionNumberExpression::ObjectManaValue { object_index: 0 },
            maximum: None,
        }]
    ));

    let grave_robbers_ability = grave_robbers
        .abilities
        .iter()
        .find(|ability| ability.syntax_form == "activated.exile_target_gain_life")
        .expect("Grave Robbers typed activation");
    assert!(matches!(
        grave_robbers_ability.spec.targets.as_slice(),
        [TargetSpec {
            predicate: TargetSpecPredicate::ZoneCards {
                zone: crate::AbilityZone::Graveyard,
                card_types,
                ..
            },
            ..
        }] if card_types == &[PermanentType::Artifact]
    ));
    assert!(matches!(
        grave_robbers_ability.spec.effects.as_slice(),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(_)),
            EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount: NumberExpr::Constant(2),
                recipient: EffectRecipient::AbilityController,
            }),
        ]
    ));
}
