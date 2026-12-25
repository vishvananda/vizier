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

/// The durations of the grants of the first ability, with those of its
/// branches.
fn durations(card: &crate::CompiledCard) -> Vec<DurationKind> {
    let mut blocks = vec![card.abilities[0].program.operations.as_slice()];
    let mut durations = Vec::new();
    while let Some(block) = blocks.pop() {
        for operation in block {
            if let Operation::ConstDuration { value, .. } = operation {
                durations.push(value.clone());
            }
            blocks.extend(vizier_rules::register_flow::blocks(operation));
        }
    }
    durations
}

#[test]
fn a_deadline_counts_the_turns_of_the_player_that_the_words_name() {
    let step = |player, step| DurationKind::UntilNextStep { player, step };
    for (type_line, text, duration) in [
        (
            "Enchantment",
            "Raid — At the beginning of each of your postcombat main phases, if you attacked this turn, exile the top card of your library. Until end of combat on your next turn, you may play that card.",
            step(DurationPlayer::EffectController, DurationStep::CombatEnd),
        ),
        (
            "Sorcery",
            "Exile the top card of your library. During your next turn, you may play that card.",
            DurationKind::DuringNextTurn { capture: 0 },
        ),
        (
            "Creature",
            "When this creature enters, choose one or both. Each mode must target a different player.\n• Target player exiles the top card of their library. Until that player's next end step, they may play that card without paying its mana cost.\n• Target player creates two Treasure tokens.",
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
fn a_deadline_that_a_later_exile_sets_is_refused() {
    let text = "Whenever you cast a spell with mana value 4 or greater, you may exile the top card of your library. If you do, you may play that card until you exile another card with this creature.";
    let audits = super::tests::audit("Creature", text);
    assert!(
        format!("{audits:?}").contains("this duration of a permission"),
        "{audits:?}"
    );
}
