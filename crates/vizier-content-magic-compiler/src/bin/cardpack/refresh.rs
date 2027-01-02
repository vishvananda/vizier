use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(test)]
use vizier_content_magic_compiler::OracleGrammarCompiler;
use vizier_content_magic_compiler::OracleGrammarSnapshot;
use vizier_content_magic_compiler::{
    CardCoverage, CardSource, CompiledCard, decode_scryfall_json_line, default_ruleset,
    import_scryfall_sets_json_lines,
};
use vizier_rules::Ruleset;

use super::admission::{SetAdmission, admit_set_with};
use super::set_audit::machine_audit_with_hash;
use super::{ToolError, create_parent, path_argument, read_source, require_end};

#[cfg(test)]
#[path = "refresh_tests.rs"]
mod tests;

/// Each thread holds the compiled cards of one set.
const MAXIMUM_REFRESH_THREADS: usize = 16;

struct Outputs {
    inventory: String,
    inventory_path: PathBuf,
    candidates: PathBuf,
    audit: PathBuf,
}

struct RefreshInputs {
    source: String,
    sets: Vec<Vec<CardSource>>,
    outputs: Vec<Outputs>,
}

#[cfg(test)]
fn command(arguments: &mut impl Iterator<Item = OsString>, batch: bool) -> Result<(), ToolError> {
    let inputs = read_inputs(arguments, batch)?;
    let grammar = OracleGrammarCompiler::shared()
        .map_err(|error| ToolError::OracleGrammar(error.to_string()))?;
    write_sets(
        inputs,
        OracleGrammarCompiler::compiler_hash().0,
        |card, ruleset| grammar.compile(card, ruleset),
        |card, ruleset| {
            grammar
                .compile(card, ruleset)
                .map_err(|coverage| first_diagnostic(&coverage))
        },
    )
}

pub(super) fn published_command(
    arguments: &mut impl Iterator<Item = OsString>,
    batch: bool,
    archive: &Path,
) -> Result<(), ToolError> {
    let inputs = read_inputs(arguments, batch)?;
    let ids = inputs
        .sets
        .iter()
        .flatten()
        .map(|card| card.oracle_id.clone())
        .collect();
    let snapshot = OracleGrammarSnapshot::load(archive, &ids)
        .map_err(|error| ToolError::OracleGrammar(error.to_string()))?;
    write_sets(
        inputs,
        OracleGrammarSnapshot::compiler_hash().0,
        |card, ruleset| snapshot.compile(card, ruleset),
        // A named card need not be in the sets, so its faces load by themselves.
        |card, ruleset| {
            OracleGrammarSnapshot::load(archive, &BTreeSet::from([card.oracle_id.clone()]))
                .map_err(|error| error.to_string())?
                .compile(card, ruleset)
                .map_err(|coverage| first_diagnostic(&coverage))
        },
    )
}

fn first_diagnostic(coverage: &CardCoverage) -> String {
    coverage
        .diagnostics
        .first()
        .map_or_else(String::new, |diagnostic| diagnostic.detail.clone())
}

#[derive(serde::Deserialize)]
struct NamedRow {
    name: String,
}

/// The one ordinary printed card that has `name` in the source.
fn named_source(source: &str, name: &str) -> Result<CardSource, String> {
    let mut found: Option<CardSource> = None;
    for line in source.lines().filter(|line| line.contains(name)) {
        // Another card can hold the name in its text or its parts. Only a row
        // of this name is decoded, so another kind of card refuses nothing.
        let row: NamedRow = serde_json::from_str(line).map_err(|error| error.to_string())?;
        if row.name != name {
            continue;
        }
        let card = decode_scryfall_json_line(line).map_err(|error| error.to_string())?;
        if !card.layout.eq_ignore_ascii_case("normal") {
            continue;
        }
        if found
            .as_ref()
            .is_some_and(|previous| previous.oracle_id != card.oracle_id)
        {
            return Err(format!("ambiguous named definition {name:?}"));
        }
        found = Some(card);
    }
    found.ok_or_else(|| format!("missing named definition {name:?}"))
}

fn read_inputs(
    arguments: &mut impl Iterator<Item = OsString>,
    batch: bool,
) -> Result<RefreshInputs, ToolError> {
    let source = path_argument(arguments.next())?;
    let mut outputs = Vec::new();
    while let Some(inventory) = arguments.next() {
        let inventory = path_argument(Some(inventory))?;
        let candidates = path_argument(arguments.next())?;
        let audit = path_argument(arguments.next())?;
        outputs.push(Outputs {
            inventory: fs::read_to_string(&inventory)?,
            inventory_path: inventory,
            candidates,
            audit,
        });
        if !batch {
            require_end(arguments)?;
            break;
        }
    }
    if outputs.is_empty() {
        return Err(ToolError::Usage);
    }
    let source = read_source(&source)?;
    let inventories = outputs
        .iter()
        .map(|output| output.inventory.as_str())
        .collect::<Vec<_>>();
    let sets = import_scryfall_sets_json_lines(&source, &inventories)?;
    Ok(RefreshInputs {
        source,
        sets,
        outputs,
    })
}

fn write_sets(
    inputs: RefreshInputs,
    compiler_hash: [u8; 32],
    compile: impl Fn(&CardSource, &Ruleset) -> Result<CompiledCard, Box<CardCoverage>> + Sync,
    compile_named: impl Fn(&CardSource, &Ruleset) -> Result<CompiledCard, String> + Sync,
) -> Result<(), ToolError> {
    let RefreshInputs {
        source,
        sets,
        outputs,
    } = inputs;
    let ruleset = default_ruleset()?;
    let loaded = Mutex::new(BTreeMap::<String, Result<CompiledCard, String>>::new());
    let load = |name: &str| {
        let mut loaded = loaded.lock().map_err(|error| error.to_string())?;
        if let Some(card) = loaded.get(name) {
            return card.clone();
        }
        let card = named_source(&source, name).and_then(|card| {
            compile_named(&card, &ruleset)
                .map_err(|detail| format!("named definition {name:?} does not compile: {detail}"))
        });
        loaded.insert(name.to_owned(), card.clone());
        card
    };
    let admissions = in_order(sets.len(), |index| {
        admit_set_with(&sets[index], &ruleset, &compile, &mut |name| load(name)).map_err(|error| {
            ToolError::SetAdmission {
                inventory: outputs[index].inventory_path.clone(),
                error: Box::new(error),
            }
        })
    })?;
    for ((cards, admission), output) in sets.iter().zip(admissions).zip(outputs) {
        write_outputs(cards, &admission, &output, compiler_hash)?;
    }
    Ok(())
}

/// Runs `work` for each index on a few threads and returns the results in
/// index order, or the first error in that order.
fn in_order<T: Send>(
    count: usize,
    work: impl Fn(usize) -> Result<T, ToolError> + Sync,
) -> Result<Vec<T>, ToolError> {
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAXIMUM_REFRESH_THREADS);
    let next = AtomicUsize::new(0);
    let mut results = std::thread::scope(|scope| {
        let workers = (0..threads.min(count))
            .map(|_| {
                super::card_worker().spawn_scoped(scope, || {
                    let mut done = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        if index >= count {
                            return done;
                        }
                        done.push((index, work(index)));
                    }
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok::<_, std::io::Error>(
            workers
                .into_iter()
                .flat_map(|worker| match worker.join() {
                    Ok(done) => done,
                    Err(panic) => std::panic::resume_unwind(panic),
                })
                .collect::<Vec<_>>(),
        )
    })?;
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, result)| result).collect()
}

fn write_outputs(
    cards: &[CardSource],
    admission: &SetAdmission<'_>,
    output: &Outputs,
    compiler_hash: [u8; 32],
) -> Result<(), ToolError> {
    let admitted = admission
        .admitted
        .iter()
        .map(|card| serde_json::to_string(card).map(|row| row + "\n"))
        .collect::<Result<String, _>>()?;
    create_parent(&output.candidates)?;
    fs::write(&output.candidates, admitted)?;
    create_parent(&output.audit)?;
    fs::write(
        &output.audit,
        serde_json::to_string_pretty(&machine_audit_with_hash(
            cards,
            &admission.coverage,
            &admission.named,
            compiler_hash,
        ))? + "\n",
    )?;
    Ok(())
}
