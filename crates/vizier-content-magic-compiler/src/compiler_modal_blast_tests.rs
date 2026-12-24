#[test]
fn opposing_color_modal_blasts_keep_separate_spell_and_permanent_targets() {
    crate::compiler_library_search_basic_land_tests::run();
    crate::compiler_modal_choose_one_or_more_tests::run();
    crate::compiler_modal_choose_two_tests::run();
    crate::compiler_modal_commander_tests::commander_modes_lower_render_and_roundtrip_without_source_text();
    crate::compiler_modal_commander_tests::commander_modes_reject_modified_condition_and_invalid_cardinality();
    crate::compiler_modal_destruction_tests::run();
    crate::compiler_modal_draw_tests::run();
    crate::compiler_modal_repeat_tests::run();
    crate::compiler_modal_topdeck_tests::run();
    let ruleset = default_ruleset().expect("ruleset");
    for (color, name) in [("red", "Blue Blast"), ("blue", "Red Blast")] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-0000-0000-000000000238","name":"{name}","layout":"normal","mana_cost":"{{U}}","type_line":"Instant","oracle_text":"Choose one —\n• Counter target {color} spell.\n• Destroy target {color} permanent."}}"#
        );
        let node = crate::compile_oracle_fixture(&source, &ruleset).expect("modal blast");
        let modes = &node.abilities[0].modes;
        assert_eq!(modes.len(), 2);
        assert!(matches!(
            modes[0].targets[0].predicate,
            crate::TargetSpecPredicate::SpellColors(_)
        ));
        assert_ne!(modes[0].targets, modes[1].targets);
        assert_eq!(node.abilities.len(), 1);
        for (mode, action) in modes.iter().zip([
            vizier_rules::ActionKind::CounterStackObject,
            vizier_rules::ActionKind::DestroyObject,
        ]) {
            assert!(mode.program.operations.iter().any(|operation| matches!(operation,
                vizier_rules::Operation::ApplyAction { kind, .. } if *kind == action
            )));
        }
    }
    assert!(
        crate::compiler_modal::compile_test_modal(
            "Choose one or both —\n• Exile target artifact.\n• Nonsense.",
            &[],
        )
        .is_err()
    );

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000239","name":"Generic Double Exile","layout":"normal","mana_cost":"{3}{W}","type_line":"Instant","oracle_text":"Choose one or both —\n• Exile target artifact.\n• Exile target enchantment."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("compile one-or-both");
    let choice = compiled.abilities[0].spec.mode_choice.as_ref().unwrap();
    assert_eq!(
        (choice.minimum, choice.maximum, choice.modes.len()),
        (1, 2, 2)
    );
    assert_ne!(choice.modes[0].targets, choice.modes[1].targets);
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "rendering gaps: {:#?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "Choose one or both —\n• Exile target artifact.\n• Exile target enchantment."
    );
}
