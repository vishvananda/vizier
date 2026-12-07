//! Learn must agree at each issued choice and serialized recipient boundary.
pub(super) fn assert_branches_and_exemplars_agree() {
    let paths: Vec<String> = [
        "lesson",
        "discard-draw",
        "decline",
        "empty-hand",
        "nonlesson",
        "entry",
        "death",
    ]
    .into_iter()
    .map(|name| format!("compliance/cases/foundation/learn/{name}.mtg"))
    .chain(
        [
            "pop-quiz",
            "cram-session",
            "professor-of-symbology",
            "eyetwitch",
        ]
        .into_iter()
        .map(|name| format!("compliance/cases/sets/STX/{name}.mtg")),
    )
    .collect();
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let sources: Vec<Vec<u8>> = paths
        .iter()
        .map(|path| std::fs::read(root.join(path)).unwrap())
        .collect();
    let refs: Vec<&[u8]> = sources.iter().map(Vec::as_slice).collect();
    let mut run = crate::adapter::fixture_session_for_sources(&refs).unwrap();
    for (path, source) in paths.iter().zip(&sources) {
        let native = run(source, path, crate::ExecutionPath::Native);
        let recipient = run(source, path, crate::ExecutionPath::PlayerView);
        for (boundary, result) in [("native", &native), ("PlayerView", &recipient)] {
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 0, "{boundary} {path}: {output}");
            let check = std::fs::read_to_string(root.join(path).with_extension("check")).unwrap();
            for expected in check.lines().filter(|line| !line.is_empty()) {
                assert!(
                    output.lines().any(|line| line == expected),
                    "{boundary} {path}: missing {expected}\n{output}"
                );
            }
        }
        assert_eq!(recipient.output, native.output, "observation {path}");
    }
}
