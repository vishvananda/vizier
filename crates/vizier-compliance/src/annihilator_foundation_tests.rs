//! Paired native and recipient execution, including checkpoint, root and issued decisions.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

pub(crate) fn attack_sacrifice_foundations_execute() {
    assert_cases(&[
        (
            include_str!("../../../compliance/cases/foundation/annihilator/one.mtg"),
            include_str!("../../../compliance/cases/foundation/annihilator/one.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/annihilator/two.mtg"),
            include_str!("../../../compliance/cases/foundation/annihilator/two.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/annihilator/insufficient.mtg"),
            include_str!("../../../compliance/cases/foundation/annihilator/insufficient.check"),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/annihilator/nonattacker-near-miss.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/annihilator/nonattacker-near-miss.check"
            ),
        ),
        (
            include_str!("../../../compliance/cases/foundation/annihilator/without-keyword.mtg"),
            include_str!("../../../compliance/cases/foundation/annihilator/without-keyword.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/annihilator/multiple-instances.mtg"),
            include_str!(
                "../../../compliance/cases/foundation/annihilator/multiple-instances.check"
            ),
        ),
        (
            include_str!("../../../compliance/cases/foundation/annihilator/source-leaves.mtg"),
            include_str!("../../../compliance/cases/foundation/annihilator/source-leaves.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/annihilator/actual-defender.mtg"),
            include_str!("../../../compliance/cases/foundation/annihilator/actual-defender.check"),
        ),
        (
            include_str!("../../../compliance/cases/foundation/annihilator/must-attack.mtg"),
            include_str!("../../../compliance/cases/foundation/annihilator/must-attack.check"),
        ),
    ]);
}

pub(crate) fn temporary_grants_and_opponent_groups_execute() {
    assert_cases(&[
        (
            include_str!(
                "../../../compliance/cases/foundation/annihilator/grant-does-not-follow-reentry.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/annihilator/grant-does-not-follow-reentry.check"
            ),
        ),
        (
            include_str!("../../../compliance/cases/foundation/annihilator/temporary-grant.mtg"),
            include_str!("../../../compliance/cases/foundation/annihilator/temporary-grant.check"),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/annihilator/per-opponent-grants.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/annihilator/per-opponent-grants.check"
            ),
        ),
    ]);
}

pub(crate) fn opponent_groups_decline_reject_and_expire() {
    assert_cases(&[
        (
            include_str!(
                "../../../compliance/cases/foundation/annihilator/per-opponent-decline.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/annihilator/per-opponent-decline.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/annihilator/per-opponent-wrong-controller.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/annihilator/per-opponent-wrong-controller.check"
            ),
        ),
        (
            include_str!("../../../compliance/cases/foundation/annihilator/grants-expire.mtg"),
            include_str!("../../../compliance/cases/foundation/annihilator/grants-expire.check"),
        ),
    ]);
}

fn assert_cases(cases: &[(&str, &str)]) {
    let parsed = cases
        .iter()
        .map(|(source, expected)| (parse_input(source, "annihilator.mtg").unwrap(), *expected))
        .collect::<Vec<_>>();
    let mut names = std::collections::BTreeSet::from(["Mountain".to_owned()]);
    for (input, _) in &parsed {
        names.extend(crate::adapter::candidate_names(input));
    }
    let names = names.iter().map(String::as_str).collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards(&names).unwrap();
    let mut failures = Vec::new();
    for (parsed, expected) in parsed {
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let category = if expected.starts_with("illegal;") {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
        };
        let mut observations = Vec::new();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            match execute_fixture_with_path(
                build_fixture(&input, pack.clone()).unwrap(),
                &input,
                path,
            ) {
                Ok(result) if result.report.category == category => {
                    let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
                    for fact in expected.lines().skip(1).filter(|fact| !fact.is_empty()) {
                        if !output.lines().any(|line| line == fact) {
                            failures.push(format!(
                                "{} {path:?}: missing {fact}",
                                input.header.as_ref().unwrap().case_id
                            ));
                        }
                    }
                    if category == CaseCategory::Legal {
                        assert!(result.report.replay_checked);
                    }
                    observations.push(output);
                }
                Ok(result) => failures.push(format!(
                    "{} {path:?}: {:?}",
                    input.header.as_ref().unwrap().case_id,
                    result.report
                )),
                Err(error) => failures.push(format!(
                    "{} {path:?}: {error:?}",
                    input.header.as_ref().unwrap().case_id
                )),
            }
        }
        if observations.len() == 2 {
            assert_eq!(observations[0], observations[1]);
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
