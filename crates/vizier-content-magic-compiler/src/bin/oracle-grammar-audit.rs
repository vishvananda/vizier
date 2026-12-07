//! Audit Oracle Grammar compilation and catalog admission by card.

use std::collections::BTreeMap;
use std::error::Error;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::num::NonZeroUsize;
use std::thread;

use serde_json::{Value, json};
use vizier_content_magic_compiler::{
    CardCoverage, CardSource, CatalogRulesTextPolicy, CompiledCard, Diagnostic,
    OracleGrammarCompiler, OracleGrammarSnapshot, UnsupportedReason, compile_catalog,
    default_ruleset,
};
use vizier_content_text::evidence::format_hash;
use vizier_rules::Ruleset;

const USAGE: &str =
    "usage: oracle-grammar-audit SOURCE.jsonl [--published-faces faces.jsonl.gz [--jobs N]]";

enum OracleInput {
    Live(Box<OracleGrammarCompiler>),
    Published(OracleGrammarSnapshot),
}

impl OracleInput {
    fn compile(
        &self,
        source: &CardSource,
        ruleset: &Ruleset,
    ) -> Result<CompiledCard, Box<CardCoverage>> {
        match self {
            Self::Live(compiler) => compiler.compile(source, ruleset),
            Self::Published(snapshot) => snapshot.compile(source, ruleset),
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let source = args.next().ok_or(USAGE)?;
    let mut faces_path = None;
    let mut jobs = None;
    while let Some(flag) = args.next() {
        let path = args.next().ok_or(USAGE)?;
        match flag.to_str() {
            Some("--published-faces") => set_path(&mut faces_path, path)?,
            Some("--jobs") if jobs.is_none() => {
                jobs = Some(path.to_str().ok_or(USAGE)?.parse::<NonZeroUsize>()?);
            }
            _ => return Err(USAGE.into()),
        }
    }
    if jobs.is_some() && faces_path.is_none() {
        return Err(USAGE.into());
    }
    let cards = read_cards(BufReader::new(File::open(source)?))?;
    let names = dependency_names(&cards);
    let grammar = match faces_path {
        None => OracleInput::Live(Box::new(OracleGrammarCompiler::load()?)),
        Some(path) => OracleInput::Published(OracleGrammarSnapshot::load(
            std::path::Path::new(&path),
            &cards.iter().map(|card| card.oracle_id.clone()).collect(),
        )?),
    };
    let ruleset = default_ruleset()?;
    let mut output = BufWriter::new(io::stdout().lock());
    let worker_count = jobs
        .map_or(1, NonZeroUsize::get)
        .min(thread::available_parallelism().map_or(1, NonZeroUsize::get));
    if worker_count > 1
        && let OracleInput::Published(snapshot) = &grammar
    {
        audit_parallel(
            snapshot,
            &cards,
            &names,
            &mut output,
            &ruleset,
            worker_count,
        )?;
        output.flush()?;
        return Ok(());
    }
    for source in &cards {
        write_row(
            &mut output,
            &audit_card(
                source,
                &names,
                |source| grammar.compile(source, &ruleset),
                &ruleset,
            ),
        )?;
    }
    output.flush()?;
    Ok(())
}

fn audit_parallel(
    snapshot: &OracleGrammarSnapshot,
    cards: &[CardSource],
    names: &DependencyNames<'_>,
    output: &mut impl Write,
    ruleset: &Ruleset,
    worker_count: usize,
) -> Result<(), Box<dyn Error>> {
    let chunk_size = cards.len().div_ceil(worker_count).max(1);
    thread::scope(|scope| {
        let workers = cards
            .chunks(chunk_size)
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|source| {
                            audit_card(
                                source,
                                names,
                                |source| snapshot.compile(source, ruleset),
                                ruleset,
                            )
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect::<Vec<_>>();
        for worker in workers {
            for row in worker
                .join()
                .map_err(|_| "published AST audit worker panicked")?
            {
                write_row(output, &row)?;
            }
        }
        Ok(())
    })
}

fn write_row(output: &mut impl Write, row: &Value) -> Result<(), Box<dyn Error>> {
    serde_json::to_writer(&mut *output, row)?;
    output.write_all(b"\n")?;
    Ok(())
}

fn set_path(slot: &mut Option<OsString>, path: OsString) -> Result<(), Box<dyn Error>> {
    if slot.replace(path).is_some() {
        return Err(USAGE.into());
    }
    Ok(())
}

fn read_cards(input: impl BufRead) -> Result<Vec<CardSource>, Box<dyn Error>> {
    let mut cards = Vec::new();
    for line in input.lines() {
        let line = line?;
        if !line.trim().is_empty() {
            cards.push(serde_json::from_str(&line)?);
        }
    }
    Ok(cards)
}

type DependencyNames<'a> = BTreeMap<&'a str, Option<&'a CardSource>>;

fn dependency_names(cards: &[CardSource]) -> DependencyNames<'_> {
    let mut names = DependencyNames::new();
    for card in cards
        .iter()
        .filter(|card| card.local_id.is_none() && card.layout.eq_ignore_ascii_case("normal"))
    {
        names
            .entry(&card.name)
            .and_modify(|entry| {
                if entry.is_some_and(|previous| previous.oracle_id != card.oracle_id) {
                    *entry = None;
                }
            })
            .or_insert(Some(card));
    }
    names
}

fn audit_card(
    source: &CardSource,
    names: &DependencyNames<'_>,
    compile: impl Fn(&CardSource) -> Result<CompiledCard, Box<CardCoverage>>,
    ruleset: &Ruleset,
) -> Value {
    let identity = json!({ "oracle_id": source.oracle_id, "name": source.name });
    let compiled = match compile(source) {
        Ok(compiled) => compiled,
        Err(coverage) => return json!({ "card": identity, "unsupported": diagnostics(&coverage) }),
    };
    let linked = CompiledCard::with_named_conjure_dependencies(vec![compiled], |name| {
        let source = names
            .get(name)
            .copied()
            .flatten()
            .ok_or_else(|| format!("missing or ambiguous named definition {name:?}"))?;
        compile(source).map_err(|coverage| {
            let mut detail = format!("named definition {name:?} does not compile");
            if let Some(diagnostic) = coverage.diagnostics.first() {
                detail.push_str(": ");
                detail.push_str(&diagnostic.detail);
            }
            detail
        })
    });
    let linked = match linked {
        Ok(linked) => linked,
        Err(detail) => {
            let refusal = Diagnostic {
                reason: UnsupportedReason::UnsupportedSyntax,
                face: None,
                ability: None,
                source_start: 0,
                source_end: 0,
                detail,
            };
            return json!({ "card": identity, "unsupported": [diagnostic_value(&refusal)] });
        }
    };
    match compile_catalog(
        ruleset,
        linked,
        None,
        CatalogRulesTextPolicy::RequireComplete,
    ) {
        Ok(compiled) => json!({
            "card": identity,
            "catalog_hash": format_hash(compiled.catalog.canonical_hash()),
        }),
        Err(error) => json!({ "card": identity, "catalog_error": error.to_string() }),
    }
}

fn diagnostics(coverage: &CardCoverage) -> Vec<Value> {
    coverage.diagnostics.iter().map(diagnostic_value).collect()
}

fn diagnostic_value(diagnostic: &Diagnostic) -> Value {
    json!({
        "reason": diagnostic.reason.code(),
        "face": diagnostic.face,
        "ability": diagnostic.ability,
        "detail": diagnostic.detail,
    })
}
