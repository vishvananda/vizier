//! Native replay plus both recipients' serialized views and independent roots.
use std::path::Path;

#[test]
fn relative_power_foundations_agree_through_both_recipients() {
    let root = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/relative-blocker-power"
    ));
    let names = [
        "above",
        "attacker-counter",
        "below",
        "blocker-counter",
        "equal",
        "negative-above",
        "negative-below",
        "negative-equal",
        "other-attacker",
    ];
    let paths = names.map(|name| root.join(format!("{name}.mtg")));
    let sources = paths
        .iter()
        .map(|path| std::fs::read(path).unwrap())
        .collect::<Vec<_>>();
    let refs = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&refs).unwrap();
    for (path, source) in paths.iter().zip(&sources) {
        let expected = std::fs::read_to_string(path.with_extension("check")).unwrap();
        let code = u8::from(expected.starts_with("illegal;"));
        if code == 1 {
            assert_final_block_is_refused(source);
        }
        let name = path.to_str().unwrap();
        let native = run(source, name, crate::ExecutionPath::Native);
        let recipient = run(source, name, crate::ExecutionPath::PlayerView);
        for (route, output) in [("native", &native), ("PlayerView", &recipient)] {
            assert_eq!(
                output.code,
                code,
                "{route} {name}: {}",
                String::from_utf8_lossy(&output.output)
            );
        }
        if code == 0 {
            assert_eq!(native.output, recipient.output, "{name}");
            let output = String::from_utf8_lossy(&native.output);
            for fact in expected.lines().filter(|line| line.contains(" = ")) {
                assert!(
                    output.lines().any(|line| line.trim() == fact.trim()),
                    "{name}: missing {fact}\n{output}"
                );
            }
        }
    }
}

fn assert_final_block_is_refused(source: &[u8]) {
    use vizier_protocol::vizier::test::compliance::v1::ActionResult;
    let parsed =
        crate::parse_input(std::str::from_utf8(source).unwrap(), "relative-power.mtg").unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards(&[]).unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Illegal);
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    let (last, prefix) = executed.report.outcomes.split_last().unwrap();
    assert!(
        prefix
            .iter()
            .all(|outcome| outcome.result() == ActionResult::Committed)
    );
    assert_eq!(last.result(), ActionResult::Rejected);
}
