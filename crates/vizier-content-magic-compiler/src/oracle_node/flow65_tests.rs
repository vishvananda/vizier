//! Searches of several players that end with each card on top.
use super::CompilePath;
use super::tests::probe_source;

fn compile(type_line: &str, text: &str) -> Result<(), String> {
    let source = probe_source(type_line, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = card.map_err(|_| format!("{:?}", compiler.audit_nodes(&source)))?;
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Ok(())
}

#[test]
fn each_searcher_puts_the_own_card_on_top() {
    compile(
        "Sorcery",
        "Choose two target players. Each of them searches their library for a card, then shuffles \
         and puts that card on top.",
    )
    .unwrap();
}

#[test]
fn several_cards_of_one_searcher_on_top_stay_refused() {
    let error = compile(
        "Sorcery",
        "Choose two target players. Each of them searches their library for up to two cards, then \
         shuffles and puts those cards on top.",
    )
    .expect_err("an order among two cards");
    assert!(
        error.contains("order of several cards of each searcher"),
        "{error}"
    );
}
