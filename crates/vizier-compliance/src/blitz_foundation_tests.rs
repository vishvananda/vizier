//! Paired native and recipient execution of blitz, including independent roots.
//! Unified integration admission remains unverified until the integration lane runs it.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

fn verify(source: &str, expected: &str) {
    let compiler =
        CasePackCompiler::for_named_cards(&["Forest", "Island", "Mountain", "Plains", "Swamp"])
            .unwrap();
    verify_with_compiler(&compiler, source, expected);
}

fn verify_with_compiler(compiler: &CasePackCompiler, source: &str, expected: &str) {
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let source = if path == ExecutionPath::PlayerView {
            source.replace("tags = [", "tags = [\"boundary:recipient-root-order\", ")
        } else {
            source.to_owned()
        };
        let parsed = parse_input(&source, "blitz-foundation.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result =
            match execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path) {
                Ok(result) => result,
                Err(error)
                    if path == ExecutionPath::PlayerView && expected.starts_with("illegal;") =>
                {
                    assert_eq!(error.kind(), crate::ComplianceErrorKind::RecipientRejected);
                    continue;
                }
                Err(error) => panic!("{path:?}: {error}\n{source}"),
            };
        assert_eq!(
            result.report.category,
            if expected.starts_with("illegal;") {
                CaseCategory::Illegal
            } else {
                CaseCategory::Legal
            },
            "{path:?}: {:?}",
            result.report
        );
        if result.report.category == CaseCategory::Legal {
            assert!(result.report.replay_checked);
        }
        if result.report.category == CaseCategory::Legal {
            let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
            for fact in expected
                .lines()
                .filter(|line| !line.is_empty() && *line != "legal;")
            {
                assert!(
                    output.lines().any(|line| line == fact),
                    "{path:?}: missing {fact}\n{output}"
                );
            }
        }
    }
}

macro_rules! proof {
    ($slug:literal) => {
        verify(
            include_str!(concat!(
                "../../../compliance/cases/foundation/02-casting/blitz-",
                $slug,
                ".mtg"
            )),
            include_str!(concat!(
                "../../../compliance/cases/foundation/02-casting/blitz-",
                $slug,
                ".check"
            )),
        );
    };
}

pub(crate) fn cost_variants_and_death_draw_agree_through_both_recipients() {
    proof!("colored-cost");
    proof!("graveyard-life-cost");
    proof!("graveyard-discard-cost");
}

pub(crate) fn haste_and_incarnation_and_permission_near_misses_agree_through_both_recipients() {
    proof!("early-death");
    proof!("haste");
    proof!("countered-near-miss");
    proof!("normal-cast-near-miss");
    proof!("control-changed-near-miss");
    proof!("reentered-near-miss");
    proof!("graveyard-permission-near-miss");
}

pub(crate) fn exemplars_agree_through_both_recipients() {
    let sources = include_str!("../../../fixtures/cards/foundation/blitz-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<vizier_content_magic::CardSource>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Caldaia Strongarm",
            "Tenacious Underdog",
            "Sabin, Master Monk",
            "Forest",
            "Island",
            "Mountain",
            "Plains",
            "Swamp",
        ],
        &sources,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("../../../compliance/cases/sets/SNC/caldaia-strongarm.mtg"),
            include_str!("../../../compliance/cases/sets/SNC/caldaia-strongarm.check"),
        ),
        (
            include_str!("../../../compliance/cases/sets/SNC/tenacious-underdog.mtg"),
            include_str!("../../../compliance/cases/sets/SNC/tenacious-underdog.check"),
        ),
        (
            include_str!("../../../compliance/cases/sets/FIC/sabin-master-monk.mtg"),
            include_str!("../../../compliance/cases/sets/FIC/sabin-master-monk.check"),
        ),
    ] {
        verify_with_compiler(&compiler, source, expected);
    }
}

#[test]
fn hypothetical_blitz_costs_keep_the_exact_paid_shape_and_pending_trigger() {
    for (source, expected) in [
        (
            include_str!("testdata/blitz-zero-cost.mtg"),
            include_str!("testdata/blitz-zero-cost.check"),
        ),
        (
            include_str!("testdata/blitz-generic-cost.mtg"),
            include_str!("testdata/blitz-generic-cost.check"),
        ),
        (
            include_str!("testdata/blitz-hybrid-cost.mtg"),
            include_str!("testdata/blitz-hybrid-cost.check"),
        ),
        (
            include_str!("testdata/blitz-variable-cost.mtg"),
            include_str!("testdata/blitz-variable-cost.check"),
        ),
    ] {
        verify(source, expected);
    }
}

#[test]
fn hypothetical_blitz_x_locks_the_exact_alternative_payment() {
    let original = include_str!("testdata/blitz-variable-cost.mtg");
    let (setup, body) = original.split_once("actions {\n").unwrap();
    let (cast, _) = body.split_once('\n').unwrap();
    assert_eq!(cast.matches("variable x = 2").count(), 1);
    let paid = format!("{setup}actions {{\n{cast}\n  checkpoint;\n}}\n");
    let underpaid = format!(
        "{setup}actions {{\n{}\n  checkpoint;\n}}\n",
        cast.replace("variable x = 2", "variable x = 3"),
    );
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "blitz-x-paid",
            paid.as_bytes(),
            "legal;\nA.mana[0].amount = absent;\n",
        ),
        ("blitz-x-underpaid", underpaid.as_bytes(), "illegal;\n"),
    ]);
}
