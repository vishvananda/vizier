//! Run the compiler audit and verify that the game can load every admitted
//! catalog, including its linked dependencies, with its own ruleset and hash.

use vizier_content_magic_compiler::{CompiledCatalog, oracle_audit};
use vizier_magic::CardPack;

fn check(compiled: CompiledCatalog) -> Result<(), String> {
    CardPack::from_compiled_catalog(compiled.catalog, compiled.ruleset, compiled.canonical_hash)
        .map(drop)
        .map_err(|error| format!("{error:?}"))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    oracle_audit::run(Some(check))
}
