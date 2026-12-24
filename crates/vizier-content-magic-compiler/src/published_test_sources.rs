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

/// The cards of `source` in its order. Each worker compiles one part of it.
pub(crate) fn compile(source: &str, ruleset: &Ruleset) -> Vec<CompiledCard> {
    let snapshot = snapshot();
    let lines = lines(source).collect::<Vec<_>>();
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    let part = lines.len().div_ceil(workers).max(1);
    std::thread::scope(|scope| {
        let parts = lines
            .chunks(part)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|line| snapshot.compile_json_line(line, ruleset).unwrap())
                        .collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>();
        parts
            .into_iter()
            .flat_map(|part| part.join().unwrap())
            .collect()
    })
}

fn lines(source: &str) -> impl Iterator<Item = &str> {
    source.lines().filter(|line| !line.trim().is_empty())
}

/// The published cards under the default ruleset, compiled once for all the
/// tests of a process.
pub(crate) fn supported() -> &'static [CompiledCard] {
    static CARDS: OnceLock<Vec<CompiledCard>> = OnceLock::new();
    CARDS.get_or_init(|| compile(SUPPORTED, &crate::default_ruleset().unwrap()))
}

/// The published card of each source line.
pub(crate) fn supported_by_line() -> std::collections::HashMap<&'static str, &'static CompiledCard>
{
    lines(SUPPORTED).zip(supported()).collect()
}
