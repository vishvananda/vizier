//! The printed fixtures exercise the same target command through both recipients.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

const SOURCE: &str =
    include_str!("../../../compliance/cases/foundation/05-effects/return-up-to-two-triggered.mtg");

pub(crate) fn assert_bounded_target_list_contract() {
    let compiler = CasePackCompiler::new().expect("printed fixture compiler");
    let two = parse_input(SOURCE, "bounded-target-list.mtg").expect("parse");
    let pack = compiler.compile_fixture(&two).expect("compile");
    let duplicate = SOURCE.replace("[$first, $second]", "[$first, $first]");
    let duplicate = format!(
        "{}\n}}\n",
        duplicate
            .split_once("  A pass priority;")
            .expect("priority")
            .0
    );
    for (source, category, returned) in [
        (SOURCE.to_owned(), CaseCategory::Legal, true),
        (
            SOURCE.replace("[$first, $second]", "[]"),
            CaseCategory::Legal,
            false,
        ),
        (duplicate, CaseCategory::Illegal, false),
    ] {
        let parsed = parse_input(&source, "bounded-target-list.mtg").expect("parse");
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let mut observations = Vec::new();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let fixture = build_fixture(&input, pack.clone()).expect("fixture");
            let executed = execute_fixture_with_path(fixture, &input, path).expect("execute");
            assert_eq!(
                executed.report.category, category,
                "{path:?}: {:?}",
                executed.report
            );
            assert_eq!(executed.report.outcomes.len(), input.actions.len());
            if category == CaseCategory::Illegal {
                assert_eq!(
                    executed.report.outcomes.last().expect("choice").result(),
                    vizier_protocol::vizier::test::compliance::v1::ActionResult::Rejected
                );
                continue;
            }
            assert!(executed.report.replay_checked);
            let output =
                serialize_observation(&observe(&executed, &input).expect("observe")).expect("text");
            let zone = if returned { "hand" } else { "graveyard" };
            for alias in ["first", "second"] {
                let fact = format!("${alias}.zone = A.{zone};");
                assert!(
                    output.lines().any(|line| line == fact),
                    "{path:?}: {output}"
                );
            }
            observations.push(output);
        }
        if observations.len() == 2 {
            assert_eq!(observations[0], observations[1]);
        }
    }
}

#[test]
fn bounded_return_does_not_retarget_a_reentered_graveyard_card() {
    crate::annihilator_foundation_tests::temporary_grants_and_opponent_groups_execute();
    let source = include_str!(
        "../../../compliance/cases/foundation/05-effects/return-up-to-two-reentered.mtg"
    );
    let compiler = CasePackCompiler::new().expect("printed fixture compiler");
    let parsed = parse_input(source, "return-reentered.mtg").expect("parse");
    let pack = compiler.compile_fixture(&parsed).expect("compile");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let fixture = build_fixture(&input, pack.clone()).expect("fixture");
        let executed = execute_fixture_with_path(fixture, &input, path).expect("execute");
        assert_eq!(
            executed.report.category,
            CaseCategory::Legal,
            "{path:?}: {:?}",
            executed.report
        );
        assert_eq!(executed.report.outcomes.len(), input.actions.len());
        assert!(executed.report.replay_checked);
        let output =
            serialize_observation(&observe(&executed, &input).expect("observe")).expect("text");
        for fact in [
            "$first.zone = A.graveyard;",
            "$second.zone = A.hand;",
            "stack.objects = [];",
        ] {
            assert!(
                output.lines().any(|line| line == fact),
                "{path:?}: {output}"
            );
        }
    }
}
