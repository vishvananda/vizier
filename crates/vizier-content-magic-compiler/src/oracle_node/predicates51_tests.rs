//! Targets drawn from the cards exiled with the source (rule 607.2a).

use super::tests::{audit, probe_source};
use crate::oracle_node::CompilePath;

fn assert_node(type_line: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        audit(type_line, text)
    );
    let card = card.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked)
        .unwrap_or_else(|error| panic!("catalog {text}: {error:?}"));
}

#[test]
fn targets_can_name_cards_exiled_with_the_source() {
    for (type_line, text) in [
        (
            "Creature",
            "{X}{W}: Put target card with mana value X exiled with this creature into its owner's \
             graveyard. You gain X life.",
        ),
        (
            "Creature",
            "{X}{B}: Put target creature card with mana value X exiled with this creature into \
             its owner's graveyard.",
        ),
        (
            "Legendary Creature",
            "When this creature specializes, target creature card exiled with this creature \
             perpetually loses all abilities and has base power and toughness 1/1.",
        ),
    ] {
        assert_node(type_line, text);
    }
}
