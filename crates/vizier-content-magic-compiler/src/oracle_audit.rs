//! Audit Oracle Grammar compilation and catalog admission by card.

use std::collections::BTreeMap;
use std::error::Error;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::num::NonZeroUsize;
use std::thread;

use crate::{
    CardCoverage, CardSource, CatalogRulesTextPolicy, CompiledCard, CompiledCatalog, Diagnostic,
    OracleGrammarCompiler, OracleGrammarSnapshot, UnsupportedReason, compile_catalog,
    default_ruleset,
    oracle_node::{AbilityAudit, CompilePath, NodeAuditError},
};
use serde_json::{Value, json};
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
    ) -> (CompilePath, Result<CompiledCard, Box<CardCoverage>>) {
        match self {
            Self::Live(compiler) => compiler.compile_with_path(source, ruleset),
            Self::Published(snapshot) => snapshot.compile_with_path(source, ruleset),
        }
    }

    fn audit_nodes(&self, source: &CardSource) -> Result<Vec<AbilityAudit>, NodeAuditError> {
        match self {
            Self::Live(compiler) => compiler.audit_nodes(source),
            Self::Published(snapshot) => snapshot.audit_nodes(source),
        }
    }
}

type RuntimeCheck = fn(CompiledCatalog) -> Result<(), String>;

/// Run the command-line audit with an optional engine check on each catalog.
/// The host consumes the same catalog whose hash is reported. Keeping the
/// callback here lets the compiler audit run without linking the game.
///
/// # Errors
/// Returns argument, grammar, input or output errors. Per-card refusals are
/// recorded in the corresponding JSON line so the full corpus can be audited.
pub fn run(runtime: Option<RuntimeCheck>) -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let source = args.next().ok_or(USAGE)?;
    let mut faces_path = None;
    let mut jobs = None;
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--published-faces") => set_path(&mut faces_path, args.next().ok_or(USAGE)?)?,
            Some("--jobs") if jobs.is_none() => {
                jobs = Some(
                    args.next()
                        .ok_or(USAGE)?
                        .to_str()
                        .ok_or(USAGE)?
                        .parse::<NonZeroUsize>()?,
                );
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
            runtime,
        )?;
        output.flush()?;
        return Ok(());
    }
    for source in &cards {
        let mut row = audit_card(
            source,
            &names,
            |source| grammar.compile(source, &ruleset),
            &ruleset,
            runtime,
        );
        row["node"] = node_value(grammar.audit_nodes(source));
        write_row(&mut output, &row)?;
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
    runtime: Option<RuntimeCheck>,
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
                            isolated(source, || {
                                let mut row = audit_card(
                                    source,
                                    names,
                                    |source| snapshot.compile_with_path(source, ruleset),
                                    ruleset,
                                    runtime,
                                );
                                row["node"] = node_value(snapshot.audit_nodes(source));
                                row
                            })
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

/// One card whose compilation panics is an error row of that card. The other
/// cards of the audit still get their rows.
fn isolated(source: &CardSource, audit: impl FnOnce() -> Value) -> Value {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(audit)).unwrap_or_else(|panic| {
        let detail = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("no message");
        json!({
            "card": { "oracle_id": source.oracle_id, "name": source.name },
            "lowering": { "path": "node" },
            "catalog_error": format!("panic: {detail}"),
            "legacy": [],
            "node": [],
        })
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
    compile: impl Fn(&CardSource) -> (CompilePath, Result<CompiledCard, Box<CardCoverage>>),
    ruleset: &Ruleset,
    runtime: Option<RuntimeCheck>,
) -> Value {
    let identity = json!({ "oracle_id": source.oracle_id, "name": source.name });
    let (path, result) = compile(source);
    let compiled = match result {
        Ok(compiled) => compiled,
        Err(coverage) => {
            return json!({ "card": identity, "lowering": path, "unsupported": diagnostics(&coverage) });
        }
    };
    let linked = CompiledCard::with_named_conjure_dependencies(vec![compiled], |name| {
        let source = names
            .get(name)
            .copied()
            .flatten()
            .ok_or_else(|| format!("missing or ambiguous named definition {name:?}"))?;
        compile(source).1.map_err(|coverage| {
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
            return json!({ "card": identity, "lowering": path, "unsupported": [diagnostic_value(&refusal)] });
        }
    };
    match compile_catalog(
        ruleset,
        linked,
        None,
        CatalogRulesTextPolicy::RequireComplete,
    ) {
        Ok(compiled) => {
            let mut row = json!({
                "card": identity,
                "lowering": path,
                "catalog_hash": format_hash(compiled.catalog.canonical_hash()),
                "legacy": [],
            });
            if let Some(check) = runtime {
                row["runtime_error"] = json!(check(compiled).err());
            }
            row
        }
        Err(error) => json!({
            "card": identity,
            "lowering": path,
            "catalog_error": error.to_string(),
            "legacy": [],
        }),
    }
}

/// Every ability's node lowering result. An admitted ability has no refusals.
fn node_value(audits: Result<Vec<AbilityAudit>, NodeAuditError>) -> Value {
    match audits {
        Ok(audits) => audits
            .iter()
            .map(|ability| {
                json!({
                    "face": ability.face,
                    "ordinal": ability.ordinal,
                    "refusals": ability.refusals.iter().map(|refusal| json!({
                        "form": refusal.form,
                        "path": refusal.path.to_string(),
                        "capability": refusal.capability.code(),
                        "beneath": refusal.beneath,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect(),
        Err(NodeAuditError(detail)) => json!({ "error": detail }),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_program_keyword_keeps_the_selected_path() {
        let compiler = OracleGrammarCompiler::shared().expect("grammar");
        let ruleset = default_ruleset().expect("ruleset");
        let card: CardSource = serde_json::from_value(json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f001",
            "name": "Node Probe",
            "layout": "normal",
            "mana_cost": "{1}",
            "type_line": "Creature — Bird",
            "oracle_text": "Flying",
            "power": "1",
            "toughness": "1",
            "keywords": ["Flying"],
        }))
        .expect("card");
        let names = dependency_names(std::slice::from_ref(&card));
        let audit = |runtime| {
            audit_card(
                &card,
                &names,
                |source| compiler.compile_with_path(source, &ruleset),
                &ruleset,
                runtime,
            )
        };
        let normal = audit(None);
        assert!(normal.get("runtime_error").is_none());
        let loaded = audit(Some(|_| Ok(())));
        assert_eq!(loaded.get("runtime_error"), Some(&Value::Null));
        let rejected = audit(Some(|_| Err("invalid operation".into())));
        assert_eq!(rejected["runtime_error"], "invalid operation");
        assert_eq!(rejected["catalog_hash"], normal["catalog_hash"]);
        assert!(normal["catalog_hash"].is_string(), "{normal}");
        assert_eq!(normal["lowering"], json!({"path": "node"}));
        assert_eq!(normal["legacy"], json!([]));
    }
}
