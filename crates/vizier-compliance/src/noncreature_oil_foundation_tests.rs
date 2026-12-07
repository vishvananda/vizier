//! Recipient impact: a new counter identity and Oracle composition reuse the
//! existing cast trigger, shared counter procedure and ordered library action.
//! Paired cases round-trip both views and rebuild independent roots at setup,
//! announcement, trigger resolution, paid activation and hidden scry choices.
//! Local recipient proof does not certify the unified integration checkout.
pub(crate) fn foundations_and_exemplar_agree_through_recipients() {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let paths = [
        "foundation/noncreature-oil/noncreature-types",
        "foundation/noncreature-oil/creature-misses",
        "foundation/noncreature-oil/controller",
        "foundation/noncreature-oil/before-spell-resolution",
        "foundation/noncreature-oil/draw-then-scry",
        "foundation/noncreature-oil/cost-before-resolution",
        "foundation/noncreature-oil/missing-oil",
        "sets/ONE/serum-sovereign",
    ];
    let sources =
        paths.map(|path| std::fs::read_to_string(root.join(format!("{path}.mtg"))).unwrap());
    let oracle = serde_json::from_str(include_str!(
        "../../../fixtures/cards/foundation/noncreature-oil.jsonl"
    ))
    .unwrap();
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(
        &sources.iter().map(String::as_bytes).collect::<Vec<_>>(),
        &[oracle],
    )
    .unwrap();
    for (name, source) in paths.iter().zip(&sources) {
        let check = std::fs::read_to_string(root.join(format!("{name}.check"))).unwrap();
        let expected_code = u8::from(check.starts_with("illegal;"));
        let mut observations = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = run(source.as_bytes(), name, path);
            let output = String::from_utf8(result.output).unwrap();
            assert_eq!(result.code, expected_code, "{name} {path:?}: {output}");
            if expected_code == 0 {
                for expected in check.lines().filter(|line| !line.is_empty()) {
                    if let Some(fact) = expected.strip_suffix(" = absent;") {
                        assert!(
                            !output
                                .lines()
                                .any(|line| line.starts_with(&format!("{fact} = "))),
                            "{name} {path:?}: unexpected {fact}\n{output}"
                        );
                    } else {
                        assert!(
                            output.lines().any(|line| line == expected),
                            "{name} {path:?}: missing {expected}\n{output}"
                        );
                    }
                }
                observations.push(output);
            } else {
                // The only refused command must be the unpaid activation.
                let prefix = format!(
                    "{}actions {{ A pass priority; }}\n",
                    source.split_once("actions {").unwrap().0
                );
                let allowed = run(prefix.as_bytes(), name, path);
                assert_eq!(
                    allowed.code,
                    0,
                    "{name} {path:?} prefix: {}",
                    String::from_utf8_lossy(&allowed.output)
                );
            }
        }
        if expected_code == 0 {
            assert_eq!(observations[0], observations[1], "{name}");
        }
    }
}
