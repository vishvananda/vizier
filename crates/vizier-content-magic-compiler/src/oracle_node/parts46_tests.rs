//! Single missing parts with one rule each.

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let input = super::tests::probe_source(type_line, text);
    let (_, card) = grammar.compile_with_path(&input, &rules);
    card.map_err(|error| format!("{error:?}"))
}

#[test]
fn a_card_perpetually_gains_a_rule_or_a_trigger_of_its_spell() {
    for text in [
        "Target creature you control perpetually gains \"This creature can't be blocked.\"",
        "Target creature perpetually gains \"Creatures you control get +1/+0.\"",
        "Draw two cards, then nonland cards in your hand with mana value 3 or less perpetually gain \"When you cast this spell, you lose 1 life.\"",
    ] {
        compile("Sorcery", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    // A grant of a replacement has no reader yet.
    let tapped = "Target creature you control perpetually gains \"This permanent enters tapped.\"";
    let error = compile("Sorcery", tapped).expect_err(tapped);
    assert!(error.contains("grant of a keyword"), "{error}");
}
