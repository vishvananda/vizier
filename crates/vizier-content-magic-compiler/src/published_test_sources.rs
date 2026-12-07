//! Pinned source fixtures shared by compiler tests over the verified pool.
use std::path::PathBuf;
use std::sync::OnceLock;

use crate::{CardSource, CompiledCard, OracleGrammarSnapshot};
use vizier_rules::Ruleset;

pub(crate) const SUPPORTED: &str = include_str!("../../../fixtures/cards/supported-playtest.jsonl");

pub(crate) fn snapshot() -> &'static OracleGrammarSnapshot {
    static SNAPSHOT: OnceLock<OracleGrammarSnapshot> = OnceLock::new();
    SNAPSHOT.get_or_init(|| {
        let faces = std::env::var_os("VIZIER_ORACLE_FACES").map_or_else(
            || {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../research/snapshots/oracle-faces.jsonl.gz")
            },
            PathBuf::from,
        );
        let identities = SUPPORTED
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str::<CardSource>(line).unwrap().oracle_id)
            .collect();
        OracleGrammarSnapshot::load(&faces, &identities).unwrap_or_else(|error| {
            panic!(
                "load pinned Oracle Grammar faces at {}: {error}. Restore oracle_grammar_faces with scripts/sync_research.py.",
                faces.display()
            )
        })
    })
}

pub(crate) fn compile(source: &str, ruleset: &Ruleset) -> Vec<CompiledCard> {
    let snapshot = snapshot();
    source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| snapshot.compile_json_line(line, ruleset).unwrap())
        .collect()
}
