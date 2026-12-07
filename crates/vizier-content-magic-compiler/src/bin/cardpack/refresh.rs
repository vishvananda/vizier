use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(test)]
use vizier_content_magic_compiler::OracleGrammarCompiler;
use vizier_content_magic_compiler::OracleGrammarSnapshot;
use vizier_content_magic_compiler::{
    CardCoverage, CardSource, CompiledCard, CoverageReport, default_ruleset,
    import_scryfall_sets_json_lines,
};
use vizier_rules::Ruleset;

use super::admission::admit_set_with;
use super::set_audit::machine_audit_with_hash;
use super::{ToolError, create_parent, path_argument, read_source, require_end};

#[cfg(test)]
#[path = "refresh_tests.rs"]
mod tests;

struct Outputs {
    inventory: String,
    inventory_path: PathBuf,
    candidates: PathBuf,
    audit: PathBuf,
}

struct RefreshInputs {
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
    )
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
    Ok(RefreshInputs { sets, outputs })
}

fn write_sets(
    inputs: RefreshInputs,
    compiler_hash: [u8; 32],
    compile: impl Fn(&CardSource, &Ruleset) -> Result<CompiledCard, Box<CardCoverage>>,
) -> Result<(), ToolError> {
    let RefreshInputs { sets, outputs } = inputs;
    let ruleset = default_ruleset()?;
    let admissions = sets
        .iter()
        .zip(&outputs)
        .map(|(cards, output)| {
            admit_set_with(cards, &ruleset, &compile).map_err(|error| ToolError::SetAdmission {
                inventory: output.inventory_path.clone(),
                error: Box::new(error),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    for ((cards, admission), output) in sets.iter().zip(admissions).zip(outputs) {
        write_outputs(
            cards,
            &admission.admitted,
            &admission.coverage,
            &output,
            compiler_hash,
        )?;
    }
    Ok(())
}

fn write_outputs(
    cards: &[CardSource],
    admitted: &[&CardSource],
    coverage: &CoverageReport,
    output: &Outputs,
    compiler_hash: [u8; 32],
) -> Result<(), ToolError> {
    let admitted = admitted
        .iter()
        .map(serde_json::to_string)
        .collect::<Result<Vec<_>, _>>()?;
    create_parent(&output.candidates)?;
    fs::write(&output.candidates, admitted.join("\n") + "\n")?;
    create_parent(&output.audit)?;
    fs::write(
        &output.audit,
        serde_json::to_string_pretty(&machine_audit_with_hash(cards, coverage, compiler_hash))?
            + "\n",
    )?;
    Ok(())
}
