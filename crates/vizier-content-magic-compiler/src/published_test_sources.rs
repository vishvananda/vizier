//! Pinned source fixtures shared by compiler tests over the verified pool.
#[cfg(feature = "oracle-grammar")]
use std::path::PathBuf;
use std::sync::OnceLock;

#[cfg(feature = "oracle-grammar")]
use crate::{CardSource, CompiledCard, OracleGrammarSnapshot};
#[cfg(feature = "oracle-grammar")]
use vizier_rules::Ruleset;

pub(crate) fn supported_source() -> &'static str {
    static SOURCE: OnceLock<String> = OnceLock::new();
    SOURCE.get_or_init(|| {
        std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/supported-playtest.jsonl"
        ))
        .expect("read supported playtest source fixture")
    })
}

#[cfg(feature = "oracle-grammar")]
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
        let identities = supported_source()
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
#[cfg(feature = "oracle-grammar")]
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

#[cfg(feature = "oracle-grammar")]
fn lines(source: &str) -> impl Iterator<Item = &str> {
    source.lines().filter(|line| !line.trim().is_empty())
}

/// The published cards under the default ruleset, compiled once for all the
/// tests of a process.
#[cfg(feature = "oracle-grammar")]
pub(crate) fn supported() -> &'static [CompiledCard] {
    static CARDS: OnceLock<Vec<CompiledCard>> = OnceLock::new();
    CARDS.get_or_init(|| compile(supported_source(), &crate::default_ruleset().unwrap()))
}

/// The published card of each source line.
#[cfg(feature = "oracle-grammar")]
pub(crate) fn supported_by_line() -> std::collections::HashMap<&'static str, &'static CompiledCard>
{
    lines(supported_source()).zip(supported()).collect()
}
