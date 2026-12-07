use super::*;

const ATTACK_GOAD: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/03-combat/goad-attack-trigger.mtg"
));

pub(super) fn attack_trigger_target_choice_resumes_after_attack_declaration() {
    let source = ATTACK_GOAD.replace("B attack [] at A hold;", "B attack [$subject] at A hold;");
    let parsed = crate::parse_input(&source, "goad-attack-trigger.mtg").expect("case");
    let pack = crate::compile_fixture_pack(&parsed).expect("pack");
    let input = crate::elaborate_input(parsed, &pack).expect("input");
    let fixture = crate::build_fixture(&input, pack).expect("fixture");
    let executed = execute_fixture(fixture, &input).expect("execution");
    assert_eq!(executed.report.category, CaseCategory::Legal);
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    assert!(
        executed
            .report
            .outcomes
            .iter()
            .all(|outcome| { outcome.result() != proto::ActionResult::Rejected })
    );
    assert_eq!(
        executed
            .report
            .outcomes
            .last()
            .expect("final attack")
            .result(),
        proto::ActionResult::Committed,
    );
}

#[test]
fn explore_empty_library_adds_one_counter_and_checks_replay() {
    local_entry_explore_compiles_like_oracle_and_rejects_operands();
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/05-effects/explore-empty-library.mtg"
    ));
    let parsed = crate::parse_input(source, "explore-empty.mtg").unwrap();
    let pack = crate::compile_fixture_pack(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(result.report.category, CaseCategory::Legal);
    assert!(result.report.replay_checked);
    let observation = crate::observe(&result, &input).unwrap();
    let state = observation.state.unwrap();
    let subject = state
        .objects
        .iter()
        .find(|object| object.alias == "subject")
        .unwrap();
    assert_eq!(subject.characteristics.as_ref().unwrap().power, Some(2));
    assert_eq!(subject.characteristics.as_ref().unwrap().toughness, Some(3));
}

fn local_entry_explore_compiles_like_oracle_and_rejects_operands() {
    let source = include_str!("testdata/explore-empty-local-original.mtg");
    let local = source.replace(
        "oracle_text = \"When this creature enters, it explores.\";",
        "abilities { trigger source_enters explore; }",
    );
    let parsed = crate::parse_input(&local, "local-explore.mtg").unwrap();
    let pack = crate::compile_fixture_pack(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(result.report.category, CaseCategory::Legal);
    assert!(result.report.replay_checked);
    for malformed in ["explore 2;", "explore { count = 2; }"] {
        let invalid = local.replace("explore;", malformed);
        assert!(crate::parse_input(&invalid, "invalid-explore.mtg").is_err());
    }
}
