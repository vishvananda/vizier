use std::env;
use std::error::Error;
use std::fs;
use std::io;
use std::path::Path;

use vizier_content_magic_compiler::{
    OracleGrammarCompiler, capacity_fixture, default_ruleset, draft_evidence,
};

fn main() -> Result<(), Box<dyn Error>> {
    let output = env::args_os()
        .nth(1)
        .ok_or_else(|| io::Error::other("usage: capacity-cardpack OUTPUT [DEFINITIONS]"))?;
    let definitions = env::args()
        .nth(2)
        .map(|value| value.parse::<usize>())
        .transpose()?
        .unwrap_or(10_000);
    let source = capacity_fixture::generated_source(definitions, false);
    let compiler = OracleGrammarCompiler::load()?;
    let ruleset = default_ruleset()?;
    let cards = source
        .lines()
        .map(|line| {
            compiler
                .compile_json_line(line, &ruleset)
                .map_err(|error| format!("{error:?}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let evidence = draft_evidence(&cards)?;
    let artifact = compiler.compile_cardpack_artifact(&source, &evidence)?;
    let output = Path::new(&output);
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(output, &artifact)?;
    println!(
        "capacity cardpack: definitions={definitions} artifact_bytes={}",
        artifact.len()
    );
    Ok(())
}
