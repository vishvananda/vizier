//! Structured keywords must survive Oracle-only source normalization.
use super::{ExecutionPath, execute_source_with_path};

pub(super) fn assert_colorlessness() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    for case in ["devoid-colored-card-in-hand", "devoid-colored-creature"] {
        let relative = format!("compliance/cases/foundation/05-effects/{case}.mtg");
        let source = std::fs::read(root.join(&relative)).unwrap();
        let mut observations = Vec::new();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute_source_with_path(&source, &relative, path);
            assert_eq!(
                result.code,
                0,
                "{path:?}: {}",
                String::from_utf8_lossy(&result.output)
            );
            assert!(
                String::from_utf8_lossy(&result.output)
                    .lines()
                    .any(|line| line == "$subject.colors = [];"),
                "{path:?} must preserve the structured Devoid keyword: {}",
                String::from_utf8_lossy(&result.output)
            );
            observations.push(result.output);
        }
        assert_eq!(observations[0], observations[1]);
    }
}
