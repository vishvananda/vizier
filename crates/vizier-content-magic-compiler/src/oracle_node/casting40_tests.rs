//! Permissions to play cards: deadlines that count the turns or steps of the
//! permitted player (rules 500.7 and 611.2a).

use vizier_rules::{DurationKind, DurationPlayer, DurationStep, Operation};

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let input = super::tests::probe_source(type_line, text);
    let (_, card) = grammar.compile_with_path(&input, &rules);
    card.map_err(|error| format!("{error:?}"))
}

/// The durations of the grants of the first ability.
fn durations(card: &crate::CompiledCard) -> Vec<DurationKind> {
    card.abilities[0]
        .program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ConstDuration { value, .. } = operation {
                Some(value.clone())
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn a_deadline_counts_the_turns_of_the_player_that_the_words_name() {
    let step = |player, step| DurationKind::UntilNextStep { player, step };
    for (type_line, text, duration) in [
        (
            "Sorcery",
            "Exile the top card of your library. Until end of combat on your next turn, you may play that card.",
            step(DurationPlayer::EffectController, DurationStep::CombatEnd),
        ),
        (
            "Sorcery",
            "Exile the top card of your library. During your next turn, you may play that card.",
            DurationKind::DuringNextTurn { capture: 0 },
        ),
        (
            "Sorcery",
            "Target player exiles the top card of their library. Until that player's next end step, they may play that card without paying its mana cost.",
            step(DurationPlayer::PermittedPlayer, DurationStep::End),
        ),
        (
            "Enchantment",
            "Whenever a creature is dealt damage, its controller may exile that many cards from the top of their library. They may play those cards until the end of their next turn.",
            step(DurationPlayer::PermittedPlayer, DurationStep::Cleanup),
        ),
        (
            "Creature — Dragon",
            "Whenever this creature deals combat damage to a player, exile the top card of your library. You may play that card for as long as this creature remains on the battlefield.",
            DurationKind::WhileSource,
        ),
    ] {
        let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert_eq!(durations(&card), [duration], "{text}");
    }
}

#[test]
fn a_deadline_of_a_third_player_is_refused() {
    // The grant has no register for the turns of a player who is neither.
    let text = "Target opponent exiles the top card of their library. Until that player's next end step, you may play that card.";
    assert!(compile("Sorcery", text).is_err(), "{text}");
}
