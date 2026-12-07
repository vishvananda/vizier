//! Outlast reuses admitted activation, payment, source-counter and grant shapes.
//! Exercise the same fixtures natively and through both recipients' wire views.
use std::path::Path;

fn run_cases(names: &[&str]) {
    let root = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/outlast"
    ));
    let paths = names
        .iter()
        .map(|name| root.join(format!("{name}.mtg")))
        .collect::<Vec<_>>();
    let sources = paths
        .iter()
        .map(|path| std::fs::read(path).unwrap())
        .collect::<Vec<_>>();
    let refs = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&refs).unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains", "Island", "Swamp", "Mountain", "Forest",
    ])
    .unwrap();
    for (path, source) in paths.iter().zip(&sources) {
        let expected = std::fs::read_to_string(path.with_extension("check")).unwrap();
        let code = u8::from(expected.starts_with("illegal;"));
        if code == 1 {
            assert_only_final_action_is_refused(&compiler, source);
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
            assert_eq!(native.output, recipient.output, "observation {name}");
            let output = String::from_utf8_lossy(&native.output);
            for fact in expected.lines().filter(|line| line.contains(" = ")) {
                let holds = if let Some(field) = fact.strip_suffix(" = absent;") {
                    !output
                        .lines()
                        .any(|line| line.starts_with(&format!("{field} = ")))
                } else {
                    output.lines().any(|line| line.trim() == fact.trim())
                };
                assert!(holds, "{name}: missing {fact}\n{output}");
            }
        }
    }
}

pub(crate) fn outlast_resolution_and_grant_agree_through_both_recipients() {
    run_cases(&["activation", "pending", "grant"]);
}

pub(crate) fn outlast_timing_and_cost_refusals_agree_through_both_recipients() {
    run_cases(&[
        "end-step",
        "opponent-turn",
        "summoning-sick",
        "tapped",
        "wrong-mana",
        "insufficient-mana",
        "nonempty-stack",
    ]);
}

pub(crate) fn outlast_grant_scope_refusals_agree_through_both_recipients() {
    run_cases(&["grant-other", "grant-wrong-subtype", "grant-opponent"]);
}

fn assert_only_final_action_is_refused(compiler: &crate::CasePackCompiler, source: &[u8]) {
    use vizier_protocol::vizier::test::compliance::v1::ActionResult;
    let parsed = crate::parse_input(std::str::from_utf8(source).unwrap(), "outlast.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        executed.report.category,
        crate::CaseCategory::Illegal,
        "{:?}",
        executed.report
    );
    assert_eq!(
        executed.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        executed.report
    );
    let (last, prefix) = executed.report.outcomes.split_last().unwrap();
    assert!(
        prefix
            .iter()
            .all(|outcome| outcome.result() == ActionResult::Committed)
    );
    assert_eq!(last.result(), ActionResult::Rejected);
}
