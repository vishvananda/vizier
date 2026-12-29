use std::env;
use std::error::Error;
use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;

use serde::Serialize;
use vizier_content_magic_compiler::{
    CardPackCompileError, CardSource, EvidenceManifest, MiddleTierUsage, OracleGrammarSnapshot,
    default_ruleset, link_catalog_dependencies, promote_cards,
};

#[derive(Serialize)]
struct Census {
    schema_version: u32,
    card_count: usize,
    cards: Vec<CardUsage>,
    bundled_cards: Vec<CardUsage>,
}

#[derive(Serialize)]
struct CardUsage {
    oracle_id: String,
    name: String,
    ability_ast: Vec<String>,
    effect_spec: Vec<String>,
    action_kind: Vec<String>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args_os().skip(1);
    let archive = arguments.next().ok_or("missing published face archive")?;
    let source_path = arguments.next().ok_or("missing source path")?;
    let evidence_path = arguments.next().ok_or("missing evidence path")?;
    let output_path = arguments.next().ok_or("missing output path")?;
    if arguments.next().is_some() {
        return Err("usage: middle-tier-census FACES SOURCE EVIDENCE OUTPUT".into());
    }

    let source = fs::read_to_string(source_path)?;
    let ids = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str::<CardSource>(line).map(|source| source.oracle_id))
        .collect::<Result<_, _>>()?;
    let snapshot = OracleGrammarSnapshot::load(Path::new(&archive), &ids)?;
    let ruleset = default_ruleset()?;
    let jobs = worker_count(env::var_os("VIZIER_PLAYTEST_JOBS").as_deref())?;
    let compiled = snapshot
        .compile_source_ordered(&source, &ruleset, jobs)
        .map_err(|error| match error {
            CardPackCompileError::Compilation(coverage) => format!(
                "card {} is not compiled: {:?}",
                coverage.oracle_id, coverage.diagnostics
            ),
            error => error.to_string(),
        })?;
    let evidence = EvidenceManifest::from_text(&fs::read_to_string(evidence_path)?)?;
    let promoted = promote_cards(compiled, &evidence)?;
    let source_count = promoted.cards.len();
    let mut cards = link_catalog_dependencies(promoted.cards, &ruleset)?
        .iter()
        .map(|card| {
            let MiddleTierUsage {
                ability_ast,
                effect_spec,
                action_kind,
            } = MiddleTierUsage::from_card(card);
            CardUsage {
                oracle_id: card.card.oracle_id.clone(),
                name: card.card.name.clone(),
                ability_ast: ability_ast.into_iter().collect(),
                effect_spec: effect_spec.into_iter().collect(),
                action_kind: action_kind.into_iter().collect(),
            }
        })
        .collect::<Vec<_>>();
    let bundled_cards = cards.split_off(source_count);
    let output = serde_json::to_string_pretty(&Census {
        schema_version: 2,
        card_count: cards.len(),
        cards,
        bundled_cards,
    })? + "\n";
    fs::write(output_path, output)?;
    Ok(())
}

fn worker_count(value: Option<&std::ffi::OsStr>) -> Result<NonZeroUsize, &'static str> {
    let Some(value) = value else {
        return Ok(NonZeroUsize::MIN);
    };
    value
        .to_str()
        .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse().ok())
        .ok_or("VIZIER_PLAYTEST_JOBS must be a positive integer")
}

#[cfg(test)]
mod tests {
    use super::worker_count;
    use std::ffi::OsStr;

    #[test]
    fn census_defaults_to_serial_and_accepts_only_positive_counts() {
        assert_eq!(worker_count(None).unwrap().get(), 1);
        assert_eq!(worker_count(Some(OsStr::new("4"))).unwrap().get(), 4);
        for invalid in ["", "0", "00", "-1", "+2", "many"] {
            assert!(worker_count(Some(OsStr::new(invalid))).is_err());
        }
    }
}
