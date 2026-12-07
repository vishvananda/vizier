//! Splice's typed costs join the ordinary payment continuation.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

fn run(source: &str, category: CaseCategory) -> String {
    let parsed = parse_input(source, "splice-nonmana.mtg").unwrap();
    let names = crate::adapter::candidate_names(&parsed);
    let names = names
        .iter()
        .map(String::as_str)
        .chain(crate::content::FIXTURE_BASIC_LANDS)
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards(&names).unwrap();
    run_with_compiler(&compiler, source, category)
}

pub(super) fn run_with_compiler(
    compiler: &CasePackCompiler,
    source: &str,
    category: CaseCategory,
) -> String {
    let parsed = parse_input(source, "splice-nonmana.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut fixture = build_fixture(&input, pack).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let executed =
        execute_fixture(fixture, &input).unwrap_or_else(|error| panic!("{source}: {error:?}"));
    assert_eq!(executed.report.category, category, "{:?}", executed.report);
    assert_eq!(
        executed.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        executed.report
    );
    let preceding = input.actions.len() - usize::from(category == CaseCategory::Illegal);
    assert!(
        executed.report.outcomes[..preceding]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                vizier_protocol::vizier::test::compliance::v1::ActionResult::Committed
                    | vizier_protocol::vizier::test::compliance::v1::ActionResult::Suspended
            )),
        "{:?}",
        executed.report
    );
    if category == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
    }
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

pub(crate) fn sacrifice_splice_executes_and_retains_card_without_changing_unselected_permanents() {
    let output = run(
        include_str!("../../../compliance/cases/foundation/02-casting/splice-nonmana-paid.mtg"),
        CaseCategory::Legal,
    );
    for fact in [
        "A.life = 23;",
        "$victim.damage = 4;",
        "$one.zone = B.graveyard;",
        "$two.zone = A.graveyard;",
        "$text.zone = A.hand;",
        "$foreign.zone = battlefield;",
        "$wrong.zone = battlefield;",
    ] {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}: {output}"
        );
    }
    run(
        include_str!("testdata/splice-nonmana-creatures.mtg"),
        CaseCategory::Legal,
    );
    let output = run(
        include_str!("../../../compliance/cases/foundation/02-casting/splice-nonmana-declined.mtg"),
        CaseCategory::Legal,
    );
    assert!(output.contains("A.life = 23;"));
    assert!(output.contains("$one.zone = battlefield;"));
    assert!(output.contains("$two.zone = battlefield;"));
}

pub(crate) fn sacrifice_splice_refuses_wrong_subtype_controller_count_and_host() {
    for source in [
        include_str!(
            "../../../compliance/cases/foundation/02-casting/splice-nonmana-wrong-subtype.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/02-casting/splice-nonmana-wrong-controller.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/02-casting/splice-nonmana-short-payment.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/02-casting/splice-nonmana-non-arcane.mtg"
        ),
    ] {
        run(source, CaseCategory::Illegal);
    }
}

#[test]
fn splice_payment_rejects_ineligible_objects_on_both_paths() {
    let sources: [&[u8]; 4] = [
        include_bytes!(
            "../../../compliance/cases/foundation/02-casting/splice-exile-wrong-graveyard.mtg"
        ),
        include_bytes!(
            "../../../compliance/cases/foundation/02-casting/splice-exile-wrong-zone.mtg"
        ),
        include_bytes!(
            "../../../compliance/cases/foundation/02-casting/splice-nonmana-wrong-controller.mtg"
        ),
        include_bytes!(
            "../../../compliance/cases/foundation/02-casting/splice-nonmana-wrong-subtype.mtg"
        ),
    ];
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for source in sources {
        // Ensure the rejected action is the final payment choice, not an earlier step.
        run(std::str::from_utf8(source).unwrap(), CaseCategory::Illegal);
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = execute(source, "splice-exile-wrong-object", path);
            assert_eq!(result.code, 1, "{:?}", result.output);
            assert_eq!(
                result.output,
                b"chosen object cannot pay the additional cost"
            );
        }
    }
}
