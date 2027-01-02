//! Games with cards that ask for modes, numbers and words, played to the end.

use magic_table_proto::{AnswerSpec, DecisionAnswer, DecisionPrompt, PromptSpec, ValueDomain};
use vizier_table::session::{TableOptions, TableSession};

use crate::support::{Deck, TOO_MANY_ANSWERS, Table, engine, pack};

const WORDS: Deck = &[
    (26, "Island"),
    (4, "Mind Bend"),
    (4, "Glamerdye"),
    (4, "Magical Hack"),
    (22, "Air Elemental"),
];
const RED_CHOICES: Deck = &[
    (26, "Mountain"),
    (12, "Fiery Confluence"),
    (4, "Blaze"),
    (18, "Raging Goblin"),
];
const BLACK_CHOICES: Deck = &[
    (28, "Swamp"),
    (12, "Season of Loss"),
    (4, "Toxic Deluge"),
    (16, "Typhoid Rats"),
];

/// Plays a game to its end, loading the session from its bytes at every
/// prompt that `wanted` names, and returns those prompts with their answers.
fn play(
    decks: &[Deck],
    seed: u64,
    wanted: impl Fn(&DecisionPrompt) -> bool,
) -> Vec<(DecisionPrompt, DecisionAnswer)> {
    let engine = engine(pack(), decks, seed);
    let mut table = Table::new(engine, seed, TableOptions::default());
    let mut found = Vec::new();
    let mut refused = 0;
    while !table.step.finished {
        assert!(
            table.answers.len() < TOO_MANY_ANSWERS,
            "the game has no end"
        );
        let prompt = table.prompt().clone();
        let (seat, answer) = table.ask();
        if wanted(&prompt) {
            let bytes = table.session.to_bytes().expect("bytes");
            table.session = TableSession::from_bytes(&bytes, &table.engine).expect("session");
            found.push((prompt, answer.clone()));
        }
        if table.submit(seat, &answer) {
            refused = 0;
            table.observe();
            continue;
        }
        // Nothing but modes without a target may be refused, and a table ends
        // the game of a seat whose answers are refused again and again.
        refused += 1;
        assert!(
            refused < 3 && matches!(table.prompt().spec, PromptSpec::SelectModes { .. }),
            "seed {seed}: {answer:?} is refused: {:?}",
            table.rejections.last()
        );
    }
    found
}

#[test]
fn a_game_with_changes_of_text_goes_on_to_its_end() {
    let found = play(&[WORDS, WORDS], 21, |prompt| {
        matches!(prompt.spec, PromptSpec::ChooseValue { .. })
    });
    let mut sizes: Vec<_> = found
        .iter()
        .map(|(prompt, _)| match &prompt.spec {
            PromptSpec::ChooseValue {
                domain, options, ..
            } => (*domain == ValueDomain::BasicLandType, options.len()),
            other => panic!("{other:?}"),
        })
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    assert_eq!(sizes, [(false, 20), (false, 40), (true, 20)]);
}

#[test]
fn a_game_with_modes_and_an_x_goes_on_to_its_end() {
    let found = play(&[RED_CHOICES, BLACK_CHOICES], 23, |prompt| {
        matches!(
            prompt.spec,
            PromptSpec::SelectModes { .. } | PromptSpec::ChooseNumber { .. }
        )
    });
    let (mut repeated, mut weighed, mut paid) = (false, false, false);
    for (prompt, answer) in &found {
        let DecisionAnswer::Submit { payload, .. } = answer else {
            continue;
        };
        match (&prompt.spec, payload) {
            (PromptSpec::SelectModes { modes, budget, .. }, AnswerSpec::Modes { picks }) => {
                repeated |= budget.is_none() && modes.iter().all(|mode| mode.max_picks == 3);
                weighed |= budget.is_some() && picks.len() > 1;
            }
            (PromptSpec::ChooseNumber { .. }, AnswerSpec::Numbers { values }) => {
                paid |= values.iter().any(|&value| value > 0);
            }
            other => panic!("{other:?}"),
        }
    }
    assert!(repeated, "no mode could be chosen again");
    assert!(weighed, "no modes shared a budget");
    assert!(paid, "no X was more than zero");
}
