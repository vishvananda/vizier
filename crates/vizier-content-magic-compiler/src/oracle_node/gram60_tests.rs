//! Readings of permissions, searches and choices.

fn lowers(type_line: &str, text: &str) {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let input = super::tests::probe_source(type_line, text);
    let (path, card) = grammar.compile_with_path(&input, &rules);
    assert_eq!(path, super::CompilePath::Node);
    assert!(card.is_ok(), "{text}");
}

/// Rule 601.2b: a cost that asks for a card is paid before the search, and
/// the later "you may" still chooses among the found cards.
#[test]
fn a_search_that_a_later_branch_chooses_from_stays_open_after_a_cost_choice() {
    lowers(
        "Creature — Human Scout",
        "{T}, Discard a card: Search your library for a Plains card and reveal it. If an opponent controls more lands than you, you may put that card onto the battlefield tapped. If you don't put the card onto the battlefield, put it into your hand. Then shuffle.",
    );
}

/// Rule 601.3: a permission for the turns in which its player put a lore
/// counter on the Saga.
#[test]
fn a_permission_of_a_saga_reads_the_lore_counters_of_the_turn() {
    lowers(
        "Enchantment — Saga",
        "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Exile the top card of your library. During any turn you put a lore counter on this Saga, you may play that card.\nII, III — Draw a card.",
    );
}
