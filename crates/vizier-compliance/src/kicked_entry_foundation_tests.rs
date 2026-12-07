//! Kicked entry composes the existing casting choice, counter replacement and
//! locked keyword grant. Native and both recipient views exercise payment,
//! entry, rejection, checkpoint and reentry. Unified lane admission remains
//! unverified until the integration owner runs its source-bound report.
use crate::{CaseCategory, CasePackCompiler, ExecutionPath};

fn run_case(source: &str, expected: &str) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&["Plains", "Island", "Swamp", "Mountain", "Forest"])
            .unwrap()
    });
    let parsed = crate::parse_input(source, "kicked-entry.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let category = if expected.starts_with("illegal;") {
        CaseCategory::Illegal
    } else {
        CaseCategory::Legal
    };
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
        let result = crate::execute_fixture_with_path(fixture, &input, path).unwrap();
        assert_eq!(
            result.report.category, category,
            "{path:?}: {:?}",
            result.report
        );
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{path:?}: {:?}",
            result.report
        );
        let committed = input.actions.len() - usize::from(category == CaseCategory::Illegal);
        assert!(
            result.report.outcomes[..committed]
                .iter()
                .all(|o| o.result()
                    == vizier_protocol::vizier::test::compliance::v1::ActionResult::Committed),
            "{path:?}: {:?}",
            result.report
        );
        if category == CaseCategory::Legal {
            assert!(result.report.replay_checked);
            let text =
                crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap();
            for assertion in expected.lines().filter(|s| !s.is_empty() && *s != "legal;") {
                let holds = if let Some(field) = assertion.strip_suffix(" = absent;") {
                    !text
                        .lines()
                        .any(|line| line.starts_with(&format!("{field} = ")))
                } else {
                    text.lines().any(|line| line == assertion)
                };
                assert!(holds, "{path:?}: missing {assertion}\n{text}");
            }
            observations.push(text);
        }
    }
    if observations.len() == 2 {
        assert_eq!(observations[0], observations[1]);
    }
}

pub(crate) fn counters_are_present_at_entry_only_for_kicked_spells() {
    run_case(
        include_str!("../../../compliance/cases/foundation/kicked-entry/counters.mtg"),
        include_str!("../../../compliance/cases/foundation/kicked-entry/counters.check"),
    );
    run_case(
        include_str!("testdata/kicked-entry-counter-variants-original.mtg"),
        include_str!("testdata/kicked-entry-counter-variants-original.check"),
    );
}

pub(crate) fn conditional_fear_applies_at_entry_and_is_lost_on_reentry() {
    run_case(
        include_str!("../../../compliance/cases/foundation/kicked-entry/fear-rejects-white.mtg"),
        include_str!("../../../compliance/cases/foundation/kicked-entry/fear-rejects-white.check"),
    );
    run_case(
        include_str!("../../../compliance/cases/foundation/kicked-entry/unkicked-no-fear.mtg"),
        include_str!("../../../compliance/cases/foundation/kicked-entry/unkicked-no-fear.check"),
    );
    run_case(
        include_str!("testdata/foundation-kicked-entry-original/fear-without-counters.mtg"),
        include_str!("testdata/foundation-kicked-entry-original/fear-without-counters.check"),
    );
    run_case(
        include_str!("../../../compliance/cases/foundation/kicked-entry/reentry.mtg"),
        include_str!("../../../compliance/cases/foundation/kicked-entry/reentry.check"),
    );
}

#[test]
fn concurrent_kicked_grants_survive_another_incarnations_reentry() {
    crate::kicked_entry_packet_review_tests::cragplate_baloth();
    crate::kicked_entry_packet_review_tests::viashino_branchrider();
    crate::kicker_mayhem_packet_review_tests::kicker_is_additional_and_cannot_be_paid_with_one_less_mana();
    let reentry = include_str!("../../../compliance/cases/foundation/kicked-entry/reentry.mtg");
    let subject = reentry
        .lines()
        .find(|line| line.contains(" as $subject {"))
        .unwrap();
    let other = subject.replace("$subject", "$other");
    let source = reentry
        .replace("colorless: 7, black: 4", "colorless: 10, black: 6")
        .replace(subject, &format!("{subject}\n{other}"))
        .replace(
            "  A cast $destroy",
            "  A cast $other hold choosing { choice 0 = true; };\n  A pass priority; B pass priority;\n  A cast $destroy",
        );
    run_case(
        &source,
        "legal;\n$subject.counter[\"+1/+1\"] = absent;\n$subject.power = 1;\n$subject.toughness = 1;\n$other.counter[\"+1/+1\"] = 2;\n$other.power = 3;\n$other.toughness = 3;",
    );
    let blocked = source
        .replace("A attack [$subject]", "A attack [$other]")
        .replace("$blocker -> $subject", "$blocker -> $other");
    run_case(&blocked, "illegal;");
}
