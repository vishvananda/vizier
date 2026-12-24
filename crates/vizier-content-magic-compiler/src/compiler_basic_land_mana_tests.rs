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
    assert_intrinsic_colors(
        &triome.abilities[2..],
        &[ManaColor::Blue, ManaColor::Red, ManaColor::Green],
    );

    let forest_creature = r#"{"oracle_id":"00000000-0000-4000-8000-000000000e32","name":"Generic Forest Creature","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Forest Beast","oracle_text":"This creature enters tapped.","keywords":[],"power":"2","toughness":"2"}"#;
    let creature =
        crate::compile_oracle_fixture(forest_creature, &ruleset).expect("forest subtype creature");
    assert!(!creature.abilities.iter().any(|ability| {
        ability
            .spec
            .activation
            .as_ref()
            .is_some_and(|cost| cost.mana_ability)
    }));
}

pub(super) fn dual_land_contract() {
    crate::compiler::basic_land_mana::tests::basic_land_subtypes_add_mana_abilities_alongside_oracle_abilities();
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000006","name":"Dual","layout":"normal","type_line":"Land — Swamp Mountain","color_identity":["B","R"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("dual land");
    assert_eq!(compiled.abilities.len(), 2);
    assert_intrinsic_colors(&compiled.abilities, &[ManaColor::Black, ManaColor::Red]);
    crate::compiler::blank_text::assert_cycling_dual_intrinsic_mana(&ruleset);
    #[cfg(feature = "oracle-grammar")]
    crate::compiler::blank_text::assert_retained_land_evidence(&ruleset);

    nonblank_land_mana_and_nonland_subtypes();
    crate::compiler_ice_tests::adarkar_wastes_activation_compiles_with_controller_damage();
}

/// The permanent's controller gets exactly one mana of each type's
/// color, with no deferred selection or validation (rule 305.6).
fn assert_intrinsic_colors(abilities: &[crate::CompiledAbility], colors: &[ManaColor]) {
    use vizier_rules::{ActionKind, Operation, ValueType};
    assert_eq!(abilities.len(), colors.len());
    for (ability, color) in abilities.iter().zip(colors) {
        let [player] = ability.program.parameters.as_slice() else {
            panic!("one controller");
        };
        assert_eq!(player.value_type, ValueType::Player);
        let [
            Operation::ConstInt { out: kind, value },
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = ability.program.operations.as_slice()
        else {
            panic!("intrinsic mana program: {:?}", ability.program);
        };
        assert_eq!(
            *value,
            crate::compiler_mana::mana_kind_tag(crate::catalog_builder::mana_color_kind(*color))
        );
        assert_eq!(inputs.as_slice(), [*player, *kind, *count]);
    }
}
