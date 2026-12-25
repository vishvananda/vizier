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
    // The card reads a rule of its own entry from the same record.
    let tapped = "Target creature you control perpetually gains \"This permanent enters tapped.\"";
    compile("Sorcery", tapped).unwrap_or_else(|error| panic!("{tapped}: {error}"));
    // A temporary effect has no record, so no entry reads its grant.
    let lost = "Target creature gains \"This permanent enters tapped.\" until end of turn.";
    compile("Sorcery", lost).expect_err(lost);
}

#[test]
fn a_land_enters_for_a_sacrifice_of_lands_or_goes_to_the_graveyard() {
    let program = |cost: &str, place: &str| {
        format!(
            "If this land would enter, {cost} instead. If you do, put this land onto the battlefield. If you don't, put it into {place}."
        )
    };
    for cost in [
        "sacrifice a Forest",
        "sacrifice an untapped Mountain",
        "sacrifice two untapped lands",
    ] {
        let text = program(cost, "its owner's graveyard");
        compile("Land", &text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    // A sacrifice of anything but lands has no entry question.
    let creature = program("sacrifice a creature", "its owner's graveyard");
    let error = compile("Land", &creature).expect_err(&creature);
    assert!(error.contains("compulsory entry payment"), "{error}");
}

#[test]
fn a_team_is_its_player_alone_in_a_game_without_teams() {
    let text = "Whenever this creature attacks, if your team controls another Warrior, this creature gets +1/+1 until end of turn.";
    compile("Creature — Human Warrior", text).unwrap_or_else(|error| panic!("{text}: {error}"));
}
