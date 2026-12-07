//! Shared evolve proofs include recipient execution and checkpoint/replay boundaries.
use crate::ExecutionPath;

pub(crate) fn foundation_cases_match_through_native_and_recipient_execution() {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/evolve"
    ));
    let mut paths = std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "mtg"))
        .collect::<Vec<_>>();
    paths.sort();
    assert_eq!(paths.len(), 15);
    assert_cases(&paths);
}

pub(crate) fn exemplars_match_through_native_and_recipient_execution() {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets/GTC"
    ));
    let paths = [
        "adaptive-snapjaw",
        "cloudfin-raptor",
        "crocanura",
        "shambleshark",
    ]
    .map(|slug| root.join(format!("{slug}.mtg")));
    let compiler = crate::CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/foundation-evolve-exemplars.jsonl"
    ))
    .unwrap();
    for path in paths {
        let source = std::fs::read_to_string(&path).unwrap();
        let parsed = crate::parse_input(&source, path.to_str().unwrap()).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let mut observations = Vec::new();
        for execution in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
            let result = crate::execute_fixture_with_path(fixture, &input, execution).unwrap();
            assert_eq!(
                result.report.category,
                crate::CaseCategory::Legal,
                "{}: {:?}",
                path.display(),
                result.report
            );
            assert!(result.report.replay_checked);
            let observation =
                crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap();
            let check = std::fs::read_to_string(path.with_extension("check")).unwrap();
            for assertion in check.lines().filter(|line| !line.is_empty()) {
                assert!(
                    observation.contains(assertion),
                    "{}: missing {assertion}\n{observation}",
                    path.display()
                );
            }
            observations.push(observation);
        }
        assert_eq!(observations[0], observations[1], "{}", path.display());
    }
}

fn assert_cases(paths: &[std::path::PathBuf]) {
    let sources = paths
        .iter()
        .map(|path| std::fs::read(path).unwrap())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(
        &sources.iter().map(Vec::as_slice).collect::<Vec<_>>(),
    )
    .unwrap();
    for (path, source) in paths.iter().zip(&sources) {
        let native = run(source, path.to_str().unwrap(), ExecutionPath::Native);
        assert_eq!(
            native.code,
            0,
            "{}: {}",
            path.display(),
            String::from_utf8_lossy(&native.output)
        );
        let output = String::from_utf8_lossy(&native.output);
        let check = std::fs::read_to_string(path.with_extension("check")).unwrap();
        for assertion in check.lines().filter(|line| !line.is_empty()) {
            let holds = if let Some(key) = assertion.strip_suffix(" = absent;") {
                !output
                    .lines()
                    .any(|line| line.starts_with(&format!("{key} = ")))
            } else {
                output.contains(assertion)
            };
            assert!(holds, "{}: missing {assertion}\n{output}", path.display());
        }
        let recipient = run(source, path.to_str().unwrap(), ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            0,
            "{}: {}",
            path.display(),
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(native.output, recipient.output, "{}", path.display());
    }
}
