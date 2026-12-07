//! Fading composes existing entry, counter query/proposal, upkeep and sacrifice owners.
//! Paired fixtures cover initial views, cast/payment handles, trigger placement,
//! resolution and departure. The sibling root tests wire-round-trip both viewers
//! and rebuild independent roots at the held spell and both upkeep branches.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;
#[path = "fading_recipient_root_tests.rs"]
pub(crate) mod roots;
macro_rules! case {
    ($path:literal) => {
        (
            include_str!(concat!("../../../compliance/cases/", $path, ".mtg")),
            include_str!(concat!("../../../compliance/cases/", $path, ".check")),
        )
    };
}
const FOUNDATION: [(&str, &str); 8] = [
    (
        include_str!("testdata/fading-entry-numbers.mtg"),
        include_str!("testdata/fading-entry-numbers.check"),
    ),
    case!("foundation/fading/last-counter"),
    case!("foundation/fading/empty-sacrifice"),
    case!("foundation/fading/other-counter"),
    case!("foundation/fading/opponent-upkeep"),
    case!("foundation/fading/without-keyword"),
    (
        include_str!("testdata/fading-multiple-instances.mtg"),
        include_str!("testdata/fading-multiple-instances.check"),
    ),
    case!("foundation/fading/lifetime"),
];
const EXEMPLARS: [(&str, &str, u32); 4] = [
    (case!("sets/NEM/skyshroud-ridgeback").0, "skyshroud", 2),
    (case!("sets/NEM/blastoderm").0, "blastoderm", 3),
    (case!("sets/NEM/cloudskate").0, "cloudskate", 3),
    (case!("sets/NEM/rejuvenation-chamber").0, "chamber", 2),
];

pub(super) fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_oracle_sources(include_str!(
            "../../../fixtures/cards/fading-exemplars.jsonl"
        ))
        .unwrap()
    })
}
fn facts(output: &str, check: &str) {
    for fact in check
        .lines()
        .filter(|line| !line.is_empty() && *line != "legal;")
    {
        let absent_counter = fact.strip_suffix(" = absent;").is_some_and(|field| {
            field.contains(".counter[")
                && !output
                    .lines()
                    .any(|line| line.starts_with(&format!("{field} = ")))
        });
        assert!(
            absent_counter || output.lines().any(|line| line == fact),
            "missing {fact}: {output}"
        );
    }
}
fn run(
    input: &proto::ComplianceInput,
    pack: &vizier_magic::CardPack,
    path: ExecutionPath,
) -> crate::ExecutedFixture {
    let mut fixture = build_fixture(input, pack.clone()).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let executed = execute_fixture_with_path(fixture, input, path).unwrap();
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    assert!(
        executed.report.outcomes.iter().all(|outcome| matches!(
            outcome.result(),
            proto::ActionResult::Committed | proto::ActionResult::Suspended
        )),
        "{:?}",
        executed.report
    );
    assert!(executed.report.replay_checked);
    executed
}
fn paired(input: &proto::ComplianceInput, pack: &vizier_magic::CardPack) -> String {
    let output =
        |path| serialize_observation(&observe(&run(input, pack, path), input).unwrap()).unwrap();
    let native = output(ExecutionPath::Native);
    assert_eq!(native, output(ExecutionPath::PlayerView));
    native
}
pub(crate) fn generic_fading_foundation_cases_match_through_both_recipients() {
    for (source, check) in FOUNDATION {
        let parsed = parse_input(source, "fading-foundation").unwrap();
        let pack = compiler().compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        facts(&paired(&input, &pack), check);
    }
}
fn assert_exemplar(exemplar: usize) {
    let (source, name, count) = EXEMPLARS[exemplar];
    {
        let parsed = parse_input(source, name).unwrap();
        let pack = compiler().compile_fixture(&parsed).unwrap();
        let mut input = elaborate_input(parsed, &pack).unwrap();
        let actions = input.actions.clone();
        let mut upkeeps = 0_u32;
        for (index, action) in actions.iter().enumerate() {
            if let Some(proto::action::Kind::Attack(_)) = &action.kind
                && action.actor.as_deref() == Some("A")
            {
                upkeeps += 1;
            }
            if !matches!(
                action.kind,
                Some(proto::action::Kind::Cast(_) | proto::action::Kind::Attack(_))
            ) || index == actions.len() - 1 && matches!(name, "blastoderm" | "cloudskate")
            {
                continue;
            }
            input.actions = actions[..=index].to_vec();
            let output = paired(&input, &pack);
            let removed = upkeeps.saturating_sub(1);
            if removed > count {
                facts(&output, "$subject.zone = A.graveyard;");
            } else {
                facts(
                    &output,
                    &format!(
                        "$subject.zone = battlefield;\n$subject.counter[\"fade\"] = {};",
                        if count == removed {
                            "absent".to_owned()
                        } else {
                            (count - removed).to_string()
                        }
                    ),
                );
            }
        }
    }
    if matches!(name, "blastoderm" | "cloudskate") {
        let parsed = parse_input(source, name).unwrap();
        let pack = compiler().compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let mut prefix = input.clone();
        prefix.actions.pop().unwrap();
        paired(&prefix, &pack);
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute_fixture_with_path(
                build_fixture(&input, pack.clone()).unwrap(),
                &input,
                path,
            );
            if let Err(error) = &result
                && path == ExecutionPath::PlayerView
                && error.kind() == crate::ComplianceErrorKind::RecipientRejected
            {
                continue;
            }
            let executed = result.unwrap();
            assert_eq!(executed.report.category, CaseCategory::Illegal);
            assert_eq!(executed.report.outcomes.len(), input.actions.len());
            assert!(
                executed.report.outcomes[..input.actions.len() - 1]
                    .iter()
                    .all(|outcome| matches!(
                        outcome.result(),
                        proto::ActionResult::Committed | proto::ActionResult::Suspended
                    ))
            );
            assert_eq!(
                executed.report.outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
        }
    }
}

pub(crate) fn skyshroud_entry_upkeeps_and_sacrifice_agree_through_both_recipients() {
    assert_exemplar(0);
}
pub(crate) fn blastoderm_entry_upkeeps_and_shroud_agree_through_both_recipients() {
    assert_exemplar(1);
}
pub(crate) fn cloudskate_entry_upkeeps_and_flying_agree_through_both_recipients() {
    assert_exemplar(2);
}
pub(crate) fn chamber_entry_upkeeps_life_and_sacrifice_agree_through_both_recipients() {
    assert_exemplar(3);
}
