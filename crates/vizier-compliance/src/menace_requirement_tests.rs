use crate::*;
use vizier_protocol::vizier::test::compliance::v1 as proto;

const LONE: &str = include_str!(
    "../../../compliance/cases/foundation/03-combat/menace-requirement-lone-eligible-blocker.mtg"
);
const PAIR: &str = include_str!(
    "../../../compliance/cases/foundation/03-combat/menace-requirement-two-eligible-blockers.mtg"
);
const OMITTED: &str = include_str!(
    "../../../compliance/cases/foundation/03-combat/menace-requirement-rejects-omitted-pair.mtg"
);
const SINGLE: &str = include_str!(
    "../../../compliance/cases/foundation/03-combat/menace-requirement-rejects-single-block.mtg"
);

const TEMP_LONE: &str = include_str!(
    "../../../compliance/cases/foundation/03-combat/menace-requirement-temporary-lone-blocker.mtg"
);
const TEMP_PAIR: &str = include_str!(
    "../../../compliance/cases/foundation/03-combat/menace-requirement-temporary-pair.mtg"
);
const TEMP_OMITTED: &str = include_str!(
    "../../../compliance/cases/foundation/03-combat/menace-requirement-temporary-rejects-omitted-pair.mtg"
);

#[test]
fn menace_requirements_respect_eligible_block_count() {
    check_requirements(ExecutionPath::Native);
}

#[test]
fn menace_requirement_recipient_actions_and_roots_agree() {
    check_requirements(ExecutionPath::PlayerView);
}

fn check_requirements(path: ExecutionPath) {
    let compiler = CasePackCompiler::new().unwrap();
    for (source, legal) in [
        (LONE, true),
        (PAIR, true),
        (OMITTED, false),
        (SINGLE, false),
        (TEMP_LONE, true),
        (TEMP_PAIR, true),
        (TEMP_OMITTED, false),
    ] {
        let source = if path == ExecutionPath::PlayerView {
            source.replace(
                "\"foundation:3\"",
                "\"foundation:3\", \"boundary:recipient-root-order\"",
            )
        } else {
            source.to_owned()
        };
        let parsed = parse_input(&source, "menace-requirement.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result =
            execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path).unwrap();
        assert_eq!(result.report.outcomes.len(), input.actions.len());
        assert_eq!(
            result.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{:?}",
            result.report
        );
        assert!(
            result.report.outcomes[..input.actions.len() - 1]
                .iter()
                .all(|outcome| outcome.result() != proto::ActionResult::Rejected)
        );
        assert_eq!(
            result.report.diagnostic.as_deref(),
            if legal { None } else { Some("illegal_blocker") }
        );
    }
}
