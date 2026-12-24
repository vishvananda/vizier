use crate::{ManaColor, default_ruleset};

pub(crate) fn tap_for_fixed_color_mana_compiles_as_a_mana_ability() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000351","name":"Generic White Basilica","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {W}.","produced_mana":["W"]}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &ruleset).expect("fixed-color mana ability");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability
                .spec
                .activation
                .as_ref()
                .is_some_and(|activation| activation.mana_ability)
        })
        .expect("mana ability");

    assert!(ability.spec.activation.as_ref().is_some_and(|activation| {
        activation.taps_source && activation.mana_ability && activation.mana_cost.is_none()
    }));
    // Node lowering: the program adds one white mana.
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(ability),
        [
            crate::compiler_drk_capability_tests::Step::Int(ManaColor::White as i64),
            crate::compiler_drk_capability_tests::Step::Int(1),
            crate::compiler_drk_capability_tests::Step::Action(
                vizier_rules::ActionKind::AddResource
            ),
        ]
    );
}

pub(crate) fn modal_dfc_back_land_compiles_its_tap_mana_ability() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000352","name":"Generic Cleric // Generic Basilica","layout":"modal_dfc","mana_cost":null,"type_line":"Creature — Human Cleric // Land","oracle_text":null,"produced_mana":["W"],"card_faces":[{"name":"Generic Cleric","mana_cost":"{1}{W}","type_line":"Creature — Human Cleric","oracle_text":"When this creature enters, you gain 2 life.","power":"1","toughness":"3","colors":["W"]},{"name":"Generic Basilica","mana_cost":"","type_line":"Land","oracle_text":"This land enters tapped.\n{T}: Add {W}.","colors":[],"produced_mana":null}]}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("modal DFC compiles");
    let back_mana_ability = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability.face_index == 1
                && ability
                    .spec
                    .activation
                    .as_ref()
                    .is_some_and(|activation| activation.mana_ability)
        })
        .expect("back-face mana ability");

    assert!(
        back_mana_ability
            .spec
            .activation
            .as_ref()
            .is_some_and(|activation| activation.taps_source && activation.mana_cost.is_none())
    );
    assert_eq!(
        crate::compiler_drk_capability_tests::steps(back_mana_ability),
        [
            crate::compiler_drk_capability_tests::Step::Int(ManaColor::White as i64),
            crate::compiler_drk_capability_tests::Step::Int(1),
            crate::compiler_drk_capability_tests::Step::Action(
                vizier_rules::ActionKind::AddResource
            ),
        ]
    );
}
