//! Cold producer diagnostic. Counts resident definitions, not process/heap bytes.
use std::collections::BTreeMap;
use std::error::Error;
use vizier_content_magic::catalog_closure::DefinitionRow;
use vizier_content_magic::{CardDefId, load_cardpack};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let file = args
        .next()
        .ok_or("usage: catalog_closure CARDPACK DEFINITION_ID...")?;
    let roots = args
        .map(|value| value.parse::<u32>().map(CardDefId::from_index))
        .collect::<Result<_, _>>()?;
    let pack = load_cardpack(&std::fs::read(file)?)?;
    let catalog = &pack.catalog;
    let closure = catalog.definition_closure(&roots)?;
    let mut selected = BTreeMap::new();
    for row in closure.rows() {
        let table = match row {
            DefinitionRow::Card(_) => "cards",
            DefinitionRow::Face(_) => "faces",
            DefinitionRow::Ability(_) => "abilities",
            DefinitionRow::Token(_) => "tokens",
            DefinitionRow::Cost(_) => "costs",
            DefinitionRow::Program(_) => "programs",
            DefinitionRow::Component(_) => "components",
            DefinitionRow::Printing(_) => "printings",
        };
        *selected.entry(table).or_insert(0_usize) += 1;
    }
    let full = BTreeMap::from([
        ("cards", catalog.cards.len()),
        ("faces", catalog.faces.len()),
        ("abilities", catalog.abilities.len()),
        ("tokens", catalog.tokens.len()),
        ("costs", catalog.costs.len()),
        ("programs", catalog.programs.len()),
        ("components", catalog.components.len()),
        ("printings", catalog.printings.len()),
    ]);
    println!(
        "{}",
        serde_json::json!({"full":full,"closure":selected,"physical_roots":roots.len(),"shared_tokens_and_dungeons":true})
    );
    Ok(())
}
