//! The same cases cross the native and serialized recipient boundaries.
fn compare(cases: &[&str]) {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let paths = cases
        .iter()
        .map(|name| match *name {
            "licid-form-colorless" => std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/testdata/licid-form-colorless.mtg"),
            name => root.join(format!("foundation/05-effects/{name}.mtg")),
        })
        .collect::<Vec<_>>();
    compare_paths(&paths);
}

fn compare_paths(paths: &[std::path::PathBuf]) {
    let cases = paths
        .iter()
        .map(|path| {
            let source = std::fs::read(path).unwrap();
            let check = std::fs::read_to_string(path.with_extension("check")).unwrap();
            (path.clone(), source, check)
        })
        .collect::<Vec<_>>();
    let refs = cases
        .iter()
        .map(|(_, source, _)| source.as_slice())
        .collect::<Vec<_>>();
    let additional = include_str!("../../../fixtures/cards/licid-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&refs, &additional).unwrap();
    for (path, source, check) in &cases {
        let name = path.to_str().unwrap();
        let expected = u8::from(check.starts_with("illegal;"));
        let native = run(source, name, crate::ExecutionPath::Native);
        let recipient = run(source, name, crate::ExecutionPath::PlayerView);
        for (boundary, result) in [("native", &native), ("PlayerView", &recipient)] {
            assert_eq!(
                result.code,
                expected,
                "{boundary} {name}: {}",
                String::from_utf8_lossy(&result.output)
            );
        }
        if expected == 0 {
            assert_eq!(native.output, recipient.output, "{name}");
            let output = String::from_utf8_lossy(&native.output);
            for fact in check.lines().filter(|line| line.contains(" = ")) {
                assert!(
                    output.lines().any(|line| line.trim() == fact.trim()),
                    "{name}: missing {fact}\n{output}"
                );
            }
        }
    }
}

pub(crate) fn mana_variants_and_paid_endings_agree_through_serialized_player_views() {
    compare(&[
        "licid-form-white",
        "licid-form-blue",
        "licid-form-black",
        "licid-form-red",
        "licid-form-green",
        "licid-paid-ending-from-source",
    ]);
    compare_paths(&[std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/testdata/licid-form-colorless.mtg")]);
}

pub(crate) fn attachment_and_incarnation_boundaries_agree_through_serialized_player_views() {
    compare(&[
        "licid-self-attachment-fails",
        "licid-lost-target",
        "licid-lost-source",
        "licid-host-leaves",
    ]);
}

pub(crate) fn targeting_payment_and_removed_activation_refusals_agree_through_player_views() {
    compare(&[
        "licid-noncreature-target-rejected",
        "licid-end-wrong-color-rejected",
        "licid-activation-removed",
    ]);
}

pub(crate) fn exemplars_agree_through_serialized_player_views() {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets"
    ));
    let paths = [
        "STH/corrupting-licid",
        "STH/gliding-licid",
        "TMP/enraging-licid",
        "TMP/nurturing-licid",
    ]
    .map(|name| root.join(format!("{name}.mtg")));
    compare_paths(&paths);
}
