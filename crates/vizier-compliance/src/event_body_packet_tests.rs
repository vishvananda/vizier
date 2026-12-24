//! Native recipient-impact review: an event body runs inside the resolution
//! that caused its event, and that resolution waits in the body's evaluation.
//! Both players' questions and a later instruction that reads the result of
//! the body are run here from the registered foundation cases.
//! Recipient support is unverified pending the unified integration report.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};

const NAMES: &[&str] = &[
    "Forest",
    "Island",
    "Mountain",
    "Swamp",
    "Words of Worship",
    "Tomorrow, Azami's Familiar",
    "Night's Whisper",
    "Sign in Blood",
    "Zap",
    "Angel of Suffering",
];

#[test]
fn a_resolution_waits_for_its_event_body() {
    let compiler = CasePackCompiler::for_named_cards(NAMES).unwrap();
    for source in [
        include_str!(
            "../../../compliance/cases/foundation/event-bodies/a-draw-body-asks-inside-a-resolution.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/event-bodies/the-opponent-answers-inside-a-resolution.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/event-bodies/a-damage-body-runs-before-the-next-instruction.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/event-bodies/the-next-draw-runs-the-body.mtg"
        ),
    ] {
        let parsed = parse_input(source, "event-body.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
        assert_eq!(
            result.report.category,
            CaseCategory::Legal,
            "{:?}",
            result.report
        );
        assert_eq!(result.report.outcomes.len(), input.actions.len());
        assert!(result.report.replay_checked);
    }
}
