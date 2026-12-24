//! Offers to each player of a loop: all answer in turn order, and then those
//! who accepted act (rules 101.4 and 608.2d).

use super::tests::probe_source;
use crate::oracle_node::CompilePath;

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
fn each_player_may_give_up_a_permanent_or_a_whole_hand() {
    for text in [
        "At the beginning of your end step, each opponent may sacrifice a creature of their choice. Each opponent who doesn't loses 2 life.",
        "When this creature enters, each opponent may investigate. Each opponent who doesn't loses 1 life.",
        "When this creature enters, each player may shuffle their hand and graveyard into their library, then each player who does draws seven cards.",
    ] {
        compile("Creature", text).unwrap();
    }
}

/// Two permanents cannot be chosen in part, and counters on the permanents of
/// every accepting player have no single event yet.
#[test]
fn offers_without_a_whole_step_stay_refused() {
    for text in [
        "At the beginning of your end step, each opponent may sacrifice two creatures of their choice.",
        "When this creature enters, each opponent may put a +1/+1 counter on each creature they control.",
    ] {
        let error = compile("Creature", text).expect_err(text);
        assert!(error.contains("decision inside a player loop"), "{error}");
    }
}
