//! Permissions that a resolution gives for the card that a scan of a library
//! stops at, and permissions beside another rule of the same sentence.

fn compile(text: &str) -> Result<crate::CompiledCard, String> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let input = super::tests::probe_source("Sorcery", text);
    let (_, card) = grammar.compile_with_path(&input, &rules);
    card.map_err(|error| format!("{error:?}"))
}

#[test]
fn the_card_that_a_scan_stops_at_is_a_permitted_card() {
    for text in [
        "Exile cards from the top of your library until you exile a nonland card. You may cast that card this turn.",
        "Target opponent exiles cards from the top of their library until they exile a nonland card. Until end of turn, you may cast that card without paying its mana cost.",
        "Exile cards from the top of your library until you exile a nonland card. You may play that card this turn.",
    ] {
        compile(text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    // "That card" of a scan that stops at two cards does not say which.
    let two = "Exile cards from the top of your library until you exile two nonland cards. You may cast that card this turn.";
    assert!(compile(two).is_err(), "{two}");
}

#[test]
fn a_permission_and_another_rule_of_one_sentence_are_lowered_apart() {
    let text = "Exile the top two cards of your library. You may play those cards this turn. You may play an additional land this turn.";
    compile(text).unwrap_or_else(|error| panic!("{text}: {error}"));
}
