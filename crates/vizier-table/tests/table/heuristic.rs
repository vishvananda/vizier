//! Heuristic bots play whole games, and a saved one plays like a live one.

use magic_table_proto::{AnswerSpec, DecisionAnswer, SeatId, TerminalReason};
use vizier_table::heuristic::HeuristicBot;
use vizier_table::session::TableOptions;

use crate::support::{BLUE_BLACK, BURN, Deck, RED_GREEN, Table, WHITE_RED, engine, pack};

fn table(decks: &[Deck], seed: u64) -> Table {
    Table::new(engine(pack(), decks, seed), seed, TableOptions::default())
}

fn play_to_the_end(decks: &[Deck], seeds: [u64; 2]) {
    for seed in seeds {
        let mut table = table(decks, seed);
        table.play();
        let view = &table.step.seat_views[&SeatId(0)];
        eprintln!(
            "seed {seed}: {} answers, turn {}, {:?} won",
            table.answers.len(),
            view.observation.turn,
            table.step.winners,
        );
        assert_eq!(
            table.step.terminal_reason,
            Some(TerminalReason::RulesOutcome)
        );
        assert_eq!(table.step.winners.len(), 1);
        assert_eq!(table.rejections, []);
    }
}

#[test]
fn red_green_and_white_red_bots_play_to_the_end() {
    play_to_the_end(&[RED_GREEN, WHITE_RED], [1, 3]);
}

#[test]
fn white_red_and_blue_black_bots_play_to_the_end() {
    play_to_the_end(&[WHITE_RED, BLUE_BLACK], [1, 3]);
}

#[test]
fn blue_black_and_red_green_bots_play_to_the_end() {
    play_to_the_end(&[BLUE_BLACK, RED_GREEN], [1, 2]);
}

#[test]
fn four_heuristic_bots_play_a_game_to_its_end() {
    let mut table = table(&[BURN; 4], 5);
    table.play();
    eprintln!("four seats: {} answers", table.answers.len());
    assert_eq!(
        table.step.terminal_reason,
        Some(TerminalReason::RulesOutcome)
    );
    assert_eq!(table.step.winners.len(), 1);
    assert_eq!(table.rejections, []);
}

#[test]
fn a_bot_saved_between_all_decisions_gives_the_same_answers() {
    for (decks, seed) in [([RED_GREEN, WHITE_RED], 3), ([WHITE_RED, BLUE_BLACK], 1)] {
        let mut live = table(&decks, seed);
        live.play();
        let mut saved = table(&decks, seed);
        let mut largest = 0;
        while !saved.step.finished {
            saved.advance();
            for bot in &mut saved.bots {
                let bytes = serde_json::to_vec(bot).expect("bytes");
                largest = largest.max(bytes.len());
                let restored: HeuristicBot = serde_json::from_slice(&bytes).expect("bot");
                assert_eq!(restored, *bot);
                *bot = restored;
            }
        }
        assert_eq!(saved.answers, live.answers);
        assert_eq!(saved.step, live.step);
        eprintln!("seed {seed}: largest bot {largest} bytes");
        assert!(largest < 8_192, "{largest} bytes");
    }
}

/// A host that rejects everything gets a different answer each time until the
/// bot knows no more, and the bot then still answers in form.
#[test]
fn a_rejected_answer_is_not_repeated_while_there_is_another() {
    let mut table = table(&[RED_GREEN, WHITE_RED], 1);
    let mut checked = 0;
    while !table.step.finished && checked < 200 {
        let prompt = table.prompt().clone();
        let seat = prompt.controller_seat;
        let view = table.step.seat_views[&seat].observation.clone();
        let mut bot = table.bots[usize::from(seat.0)].clone();
        let mut given: Vec<DecisionAnswer> = Vec::new();
        let options = match &prompt.spec {
            magic_table_proto::PromptSpec::SelectAction { options } => options.len(),
            _ => 1,
        };
        for _ in 0..options {
            let answer = bot.choose(seat, Some(&view), &[], &prompt);
            assert!(!given.contains(&answer), "{answer:?} again for {prompt:?}");
            bot.rejected(&prompt, &answer);
            given.push(answer);
        }
        for _ in 0..40 {
            let answer = bot.choose(seat, Some(&view), &[], &prompt);
            bot.rejected(&prompt, &answer);
            if let DecisionAnswer::Submit {
                payload: AnswerSpec::Choose { choice_id },
                ..
            } = answer
            {
                assert!(!choice_id.0.is_empty());
            }
        }
        checked += 1;
        table.advance();
    }
}
