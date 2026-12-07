use crate::{ManaColor, default_ruleset};

pub(super) fn nonblank_land_mana_and_nonland_subtypes() {
    let ruleset = default_ruleset().expect("ruleset");
    let triome_source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000e31","name":"Generic Three-Type Cycling Land","layout":"normal","mana_cost":"","type_line":"Land — Forest Island Mountain","oracle_text":"({T}: Add {G}, {U}, or {R}.)\nThis land enters tapped.\nCycling {3} ({3}, Discard this card: Draw a card.)","keywords":["Cycling"],"produced_mana":["G","U","R"]}"#;
    let triome =
        crate::compile_oracle_fixture(triome_source, &ruleset).expect("nonblank three-type land");
    assert_eq!(triome.abilities.len(), 5);
    assert_eq!(
        triome
            .abilities
            .iter()
            .map(|ability| ability.ordinal)
            .collect::<Vec<_>>(),
        [0, 1, 2, 3, 4]
    );
    for ability in triome
        .abilities
        .iter()
        .filter(|ability| ability.mechanic_id == "mana.add_one")
    {
        let activation = ability
            .spec
            .activation
            .as_ref()
            .expect("intrinsic mana activation");
        assert!(activation.taps_source);
        assert!(activation.mana_ability);
        assert!(activation.mana_cost.is_none());
        assert_eq!(ability.spec.active_zones, [crate::AbilityZone::Battlefield]);
    }
    let triome_colors = triome
        .abilities
        .iter()
        .filter_map(|ability| match ability.spec.effects.as_slice() {
            [
                crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
                    choices,
                    ..
                }),
            ] if choices.len() == 1 && choices[0].len() == 1 => Some(choices[0][0]),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(triome_colors.len(), 3);
    assert_eq!(
        triome_colors
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>(),
        std::collections::BTreeSet::from([ManaColor::Green, ManaColor::Blue, ManaColor::Red])
    );

    let forest_creature = r#"{"oracle_id":"00000000-0000-4000-8000-000000000e32","name":"Generic Forest Creature","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Forest Beast","oracle_text":"This creature enters tapped.","keywords":[],"power":"2","toughness":"2"}"#;
    let creature =
        crate::compile_oracle_fixture(forest_creature, &ruleset).expect("forest subtype creature");
    assert!(!creature.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::ProduceResources { .. }
        )]
    )));
}

pub(super) fn dual_land_contract() {
    crate::compiler::basic_land_mana::tests::basic_land_subtypes_add_mana_abilities_alongside_oracle_abilities();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000006","name":"Dual","layout":"normal","type_line":"Land — Swamp Mountain","color_identity":["B","R"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("dual land");
    assert_eq!(compiled.abilities.len(), 2);
    let colors = compiled
        .abilities
        .iter()
        .map(|ability| match ability.spec.effects.as_slice() {
            [
                crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
                    choices,
                    recipient: crate::ResourceRecipient::ActivatingPlayer,
                    stored_kind: None,
                    dynamic_count: None,
                    validation: false,
                }),
            ] if choices.len() == 1 && choices[0].len() == 1 => choices[0][0],
            _ => panic!("intrinsic mana ability"),
        })
        .collect::<Vec<_>>();
    assert_eq!(colors, [ManaColor::Black, ManaColor::Red]);
    crate::compiler::blank_text::assert_cycling_dual_intrinsic_mana(&ruleset);
    #[cfg(feature = "oracle-grammar")]
    crate::compiler::blank_text::assert_retained_land_evidence(&ruleset);

    nonblank_land_mana_and_nonland_subtypes();
    crate::compiler_ice_tests::adarkar_wastes_activation_compiles_with_controller_damage();
}
