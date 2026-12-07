use super::*;

#[test]
fn plotted_object_choice_retains_the_following_trigger_target() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/02-casting/plot-effect-damage-creature.mtg"
    ));
    let parsed = parse_input(source, "plot-effect-damage-creature.mtg").unwrap();
    let compiler = crate::CasePackCompiler::new().unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let executed = execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, CaseCategory::Legal);
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    assert!(executed.report.replay_checked);
    let facts = crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap();
    for expected in [
        "$target.damage = 2;",
        "$creature.zone = exile;",
        "stack.objects = [];",
    ] {
        assert!(facts.contains(expected), "{facts}");
    }
}

#[test]
fn hypothetical_plot_zero_from_hand_exiles_without_mana() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "plot-zero-hand",
        include_bytes!("testdata/plot-zero-hand.mtg"),
        include_str!("testdata/plot-zero-hand.check"),
    )]);
}
