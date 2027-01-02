//! A local card of type plane or scheme takes the layout of its type, so its
//! abilities are in force in the command zone.
use crate::{CaseCategory, CasePackCompiler};

/// Runs the case, finds each expected fact in the observation and returns the
/// observation.
pub(super) fn run(source: &str, expected: &str) -> String {
    let parsed = crate::parse_input(source, "local-layout.mtg").unwrap();
    let pack = CasePackCompiler::for_named_cards(&["Island"])
        .unwrap()
        .compile_fixture(&parsed)
        .unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let executed =
        crate::execute_fixture(crate::build_fixture(&input, pack).unwrap(), &input).unwrap();
    let report = &executed.report;
    assert_eq!(report.category, CaseCategory::Legal, "{report:?}");
    assert!(report.replay_checked);
    let output = crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap();
    for fact in expected.lines().filter(|line| *line != "legal;") {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
    output
}

/// The face-up plane gives its bonus to each creature of its controller, and
/// the plane below it in the deck gives none (rules 311.4 and 901.7).
#[test]
fn a_local_plane_acts_from_the_command_zone() {
    run(
        include_str!("testdata/local-plane-layout.mtg"),
        include_str!("testdata/local-plane-layout.check"),
    );
}

/// The top scheme is set in motion, its ability resolves and the scheme goes to
/// the bottom of its deck (rules 904.9 and 904.10).
#[test]
fn a_local_scheme_triggers_when_it_is_set_in_motion() {
    run(
        include_str!("testdata/local-scheme-layout.mtg"),
        include_str!("testdata/local-scheme-layout.check"),
    );
}
