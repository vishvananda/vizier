fn assert_sacred_boon_compiles_a_prevention_rider_and_end_step_companion() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let input: crate::CardSource = serde_json::from_str(&source(
        "Sacred Boon",
        "Prevent the next 3 damage that would be dealt to target creature this turn. At the beginning of the next end step, put a +0/+1 counter on that creature for each 1 damage prevented this way.",
        "Instant",
    )).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&input, &ruleset);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{card:?}");
    let card = card.expect("Sacred Boon");
    assert_eq!(
        card.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
    );
    let shield_actions: Vec<_> = card.abilities[0]
        .program
        .operations
        .iter()
        .filter_map(|operation| {
            if let vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::PreventionShieldWithCounterRider,
                inputs,
                ..
            } = operation
            {
                Some(inputs.len())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(shield_actions, [5], "Sacred Boon must use its rider shield");
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("Sacred Boon rules");
    let catalog = crate::build_catalog(vec![card], &linked).expect("Sacred Boon catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("Sacred Boon rules text"),
        "Prevent the next 3 damage that would be dealt to target creature this turn. At the beginning of the next end step, put a +0/+1 counter on that creature for each 1 damage prevented this way."
    );
    crate::compiler_ice_cumulative_tests::assert_chosen_landwalk_and_basic_land_mana_replacements_compile_typed();
    crate::compiler_ice_cumulative_tests::assert_cumulative_upkeep_land_payment_and_creature_entry_compile_typed();
}
