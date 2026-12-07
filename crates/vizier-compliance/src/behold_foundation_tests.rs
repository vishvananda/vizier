//! Behold witnesses, alternatives and timing cross both command boundaries.
#[test]
fn behold_foundations_agree_through_native_and_player_view() {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/behold"
    ));
    let mut paths = std::fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "mtg"))
        .collect::<Vec<_>>();
    paths.sort();
    run_cases(&paths);
}

#[test]
fn behold_exemplars_agree_through_native_and_player_view() {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets"
    ));
    let paths = [
        "TDM/caustic-exhale",
        "TDM/molten-exhale",
        "ECL/lys-alana-dignitary",
        "ECL/silvergill-mentor",
    ]
    .map(|name| root.join(format!("{name}.mtg")));
    run_cases(&paths);
}

fn run_cases(paths: &[std::path::PathBuf]) {
    let sources = paths
        .iter()
        .map(|path| std::fs::read(path).unwrap())
        .collect::<Vec<_>>();
    let refs = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&refs).unwrap();
    for (path, source) in paths.iter().zip(&sources) {
        let expected = std::fs::read_to_string(path.with_extension("check")).unwrap();
        let code = u8::from(expected.starts_with("illegal;"));
        let name = path.to_str().unwrap();
        let native = run(source, name, crate::ExecutionPath::Native);
        assert_eq!(
            native.code,
            code,
            "native {name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        let recipient = run(source, name, crate::ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            code,
            "PlayerView {name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        if code == 0 {
            assert_eq!(native.output, recipient.output, "observation {name}");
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
