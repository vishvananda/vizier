use crate::{CaseCategory, CasePackCompiler, ExecutionPath};

#[test]
fn announced_x_pump_and_next_upkeep_draw_agree_through_recipient_roots() {
    let source = include_str!("../../../compliance/cases/sets/CSP/balduvian-rage.mtg");
    let short = format!(
        "{}\n}}\n",
        source.split("\n  A pass priority;").next().unwrap()
    );
    let compiler =
        CasePackCompiler::for_named_cards(&["Ageless Guardian", "Balduvian Rage", "Mountain"])
            .unwrap();
    for source in [short.as_str(), source] {
        let mut observations = Vec::new();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let parsed = crate::parse_input(source, "scheduled-x.mtg").unwrap();
            let pack = compiler.compile_fixture(&parsed).unwrap();
            let input = crate::elaborate_input(parsed, &pack).unwrap();
            let executed = crate::execute_fixture_with_path(
                crate::build_fixture(&input, pack).unwrap(),
                &input,
                path,
            )
            .unwrap();
            assert_eq!(
                executed.report.category,
                CaseCategory::Legal,
                "{path:?}: {:?}",
                executed.report
            );
            assert!(executed.report.replay_checked);
            let observation =
                crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap();
            let expected = if source == short {
                "$attacker.power = 4;"
            } else {
                "$draw.zone = A.hand;"
            };
            assert!(
                observation.lines().any(|line| line == expected),
                "{observation}"
            );
            observations.push(observation);
        }
        assert_eq!(observations[0], observations[1]);
    }
}

#[test]
fn chosen_x_uses_the_printed_filter_and_spend_as_on_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/04-mana/chosen-x-filter-payment-plan", 0),
        (
            "foundation/04-mana/chosen-x-filter-payment-plan-missing-filter",
            1,
        ),
        (
            "foundation/04-mana/chosen-x-filter-payment-plan-missing-permission",
            1,
        ),
    ]);
}

#[test]
fn exact_synthetic_chosen_x_filter_plan_agrees_through_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "original red-input green-output filter and spend-as payment for X",
        include_bytes!("testdata/chosen-x-filter-payment-plan-original.mtg"),
        include_str!("testdata/chosen-x-filter-payment-plan-original.check"),
    )]);
}
