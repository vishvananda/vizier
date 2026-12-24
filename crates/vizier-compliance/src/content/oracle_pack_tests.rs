//! A release directory whose ledger reserves a removed card still takes the
//! overlay of a compliance case.

use vizier_content_magic::content_parts::{produce_release, write_release_directory};
use vizier_content_magic::{
    IdLedger, LoadedCardPack, OracleGrammarCompiler, OracleGrammarSnapshot, default_ruleset,
    draft_evidence,
};

use super::OraclePackCompiler;

const SLICE: &str = include_str!("../../../../fixtures/cards/vertical-slice.jsonl");
/// Sorts before every card of the slice, so its removal leaves the first ID.
const REMOVED: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000001","name":"Second Alarm","layout":"normal","mana_cost":"{2}{G}","type_line":"Instant","oracle_text":"Create a 2/2 green Bear creature token.","keywords":[],"produced_mana":null}"#;

fn link(source: &str, ledger: &mut IdLedger) -> LoadedCardPack {
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let rules = default_ruleset().unwrap();
    let cards = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| compiler.compile_json_line(line, &rules).unwrap())
        .collect::<Vec<_>>();
    let evidence = draft_evidence(&cards).unwrap();
    compiler
        .link_ledger_release(source, &evidence, ledger)
        .unwrap()
}

#[test]
fn a_release_with_a_reserved_id_takes_an_overlay() {
    let mut ledger = IdLedger::default();
    link(&format!("{}\n{REMOVED}\n", SLICE.trim_end()), &mut ledger);
    let mut smaller = link(SLICE, &mut ledger);
    assert!(!smaller.catalog.has_dense_tables());
    // The adapter takes only the pack of the published frontend.
    smaller.manifest.compiler_hash = OracleGrammarSnapshot::compiler_hash();
    let directory =
        std::env::temp_dir().join(format!("vizier-gapped-release-{}", std::process::id()));
    write_release_directory(&produce_release(&smaller).unwrap(), &directory).unwrap();

    let mut packs = OraclePackCompiler::new(&directory).unwrap();
    let pack = packs
        .compile(&[], &[], &["Savannah Lions".to_owned()])
        .unwrap();
    let added = pack.id_for_name("Savannah Lions").expect("added card");
    assert!(added.index() as usize >= smaller.catalog.cards.index_extent());
    assert!(pack.id_for_name("Lightning Bolt").is_some());
    assert!(pack.id_for_name("Second Alarm").is_none());
    std::fs::remove_dir_all(&directory).unwrap();
}
