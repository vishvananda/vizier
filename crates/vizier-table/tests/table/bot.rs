//! Guest bots that get messages only.

use std::collections::BTreeMap;

use magic_table_proto::{
    CardRef, ClientToServerMessage, ClockSnapshot, DecisionAnswer, DeckCardEntry, DeckDisclosure,
    DeckSpec, DisclosedDeck, PROTOCOL_MINOR, PROTOCOL_VERSION, PromptSpec, RejectionReasonCode,
    SeatId, ServerToClientMessage, TerminalReason, TimeControl,
};
use vizier_magic::CardPack;
use vizier_table::bot::{BotError, BotMode, BotOptions, TableBot};
use vizier_table::host::VizierTableHost;
use vizier_table::session::{TableOptions, TableSession, TableStep};

use crate::support::{Deck, RED_GREEN, TOO_MANY_ANSWERS, WHITE_RED, engine, match_pack, pack};

const DECKS: [Deck; 2] = [RED_GREEN, WHITE_RED];

fn options(mode: BotMode, seat: u8) -> BotOptions {
    BotOptions {
        mode,
        max_nodes: 24,
        worlds: 1,
        max_depth: 2,
        seed: 40 + u64::from(seat),
        ..BotOptions::default()
    }
}

fn list(deck: Deck) -> DeckSpec {
    DeckSpec {
        main: deck
            .iter()
            .map(|&(count, name)| DeckCardEntry {
                card: CardRef::normal(name, None),
                count,
            })
            .collect(),
        sideboard: Vec::new(),
        commanders: Vec::new(),
        companion: None,
    }
}

fn game_start(seat: SeatId) -> ServerToClientMessage {
    let other = SeatId(1 - seat.0);
    let deck = |seat: SeatId| list(DECKS[usize::from(seat.0)]);
    ServerToClientMessage::GameStart {
        game_id: "game".to_owned(),
        format: "freeform".to_owned(),
        seat: Some(seat),
        num_seats: 2,
        bot_seed: 9,
        time_control: TimeControl {
            bank_ms: 60_000,
            increment_ms: 0,
            max_decision_ms: 60_000,
            network_grace_ms: 0,
            reconnect_grace_ms: 0,
        },
        deck_disclosure: DeckDisclosure::Open,
        own_deck: Some(deck(seat)),
        other_decks: BTreeMap::from([(other, DisclosedDeck::Exact { deck: deck(other) })]),
    }
}

/// What a server sends of a step to each seat.
fn messages(step: &TableStep) -> Vec<(SeatId, ServerToClientMessage)> {
    let message = |(&seat, view): (&SeatId, &_)| {
        let view: &magic_table_proto::messages::ViewerProjectionBundle = view;
        let game_id = "game".to_owned();
        let (cursor, events) = (view.cursor.clone(), view.events.clone());
        let observation = Some(Box::new(view.observation.clone()));
        let asked = step
            .prompts
            .iter()
            .find(|prompt| prompt.controller_seat == seat);
        let message = match asked {
            Some(prompt) => ServerToClientMessage::Choose {
                game_id,
                clock: ClockSnapshot {
                    remaining_bank_ms: 60_000,
                    max_decision_ms: 60_000,
                },
                cursor,
                events,
                observation,
                prompt: Box::new(prompt.clone()),
            },
            None => ServerToClientMessage::ObserveUpdate {
                game_id,
                cursor,
                events,
                observation,
            },
        };
        (seat, message)
    };
    step.seat_views.iter().map(message).collect()
}

fn new_bot(mode: BotMode, seat: u8, pack: &CardPack) -> TableBot {
    let mut bot = TableBot::new(options(mode, seat), Some(pack.clone()));
    let hello = ServerToClientMessage::HelloAck {
        protocol: PROTOCOL_VERSION.to_owned(),
        minor: PROTOCOL_MINOR,
        host_capabilities: VizierTableHost::with_pack(pack.clone()).capabilities(),
    };
    assert_eq!(bot.on_message(&hello), Ok(None));
    assert_eq!(bot.on_message(&game_start(SeatId(seat))), Ok(None));
    bot
}

/// Plays a game, or the start of one, and returns all answers. Before the
/// answer with the number `replaced` both bots are replaced by new ones.
fn play(mode: BotMode, pack: &CardPack, most: usize, replaced: usize) -> Vec<DecisionAnswer> {
    let mut engine = engine(pack, &DECKS, 3);
    let mut session = TableSession::new("game", &engine, TableOptions::default()).expect("session");
    let mut bots = [0, 1].map(|seat| new_bot(mode, seat, pack));
    let mut answers = Vec::new();
    let mut step = session.observe(&engine).expect("step");
    while !step.finished && answers.len() < most {
        assert!(answers.len() < TOO_MANY_ANSWERS, "the game has no end");
        if answers.len() == replaced {
            bots = [0, 1].map(|seat| new_bot(mode, seat, pack));
        }
        let mut reply = None;
        for (seat, message) in messages(&step) {
            let said = bots[usize::from(seat.0)]
                .on_message(&message)
                .expect("in order");
            assert_eq!(
                said.is_some(),
                matches!(message, ServerToClientMessage::Choose { .. })
            );
            reply = reply.or(said.map(|said| (seat, said)));
        }
        let (seat, ClientToServerMessage::Answer { answer, .. }) = reply.expect("an answer") else {
            panic!("not an answer");
        };
        let command = session.decode(&engine, seat, &answer).expect("command");
        let outcome = engine.submit(command.meta, command.command);
        assert_eq!(session.refusal(&outcome), None, "{answer:?}");
        answers.push(answer);
        step = session.observe(&engine).expect("step");
    }
    if most == usize::MAX {
        assert_eq!(step.terminal_reason, Some(TerminalReason::RulesOutcome));
    }
    answers
}

#[test]
fn guest_bots_play_a_game_to_the_end() {
    let answers = play(BotMode::Heuristic, pack(), usize::MAX, usize::MAX);
    eprintln!("{} answers", answers.len());
}

/// Without a clock the search depends on its messages and seed only, and it
/// needs no card beyond those of its match.
#[test]
fn a_searching_bot_repeats_itself_with_the_pack_of_one_match() {
    let whole = play(BotMode::Mcts, pack(), 90, usize::MAX);
    let small = play(BotMode::Mcts, &match_pack(&DECKS), 90, usize::MAX);
    assert_eq!(whole, small);
    let thumb = play(BotMode::Heuristic, pack(), 90, usize::MAX);
    assert_ne!(whole, thumb, "the search had no say");
}

#[test]
fn a_new_bot_goes_on_from_the_open_decision() {
    play(BotMode::Mcts, &match_pack(&DECKS), 60, 45);
}

#[test]
fn a_bot_answers_again_after_a_rejection() {
    let engine = engine(pack(), &DECKS, 3);
    let mut session = TableSession::new("game", &engine, TableOptions::default()).expect("session");
    let step = session.observe(&engine).expect("step");
    let prompt = step.prompts[0].clone();
    let seat = prompt.controller_seat;
    let mut bot = new_bot(BotMode::Heuristic, seat.0, pack());
    let (_, ask) = messages(&step)
        .into_iter()
        .find(|(to, _)| *to == seat)
        .expect("the asked seat");
    let PromptSpec::SelectAction { options } = &prompt.spec else {
        panic!("{prompt:?}");
    };
    let mut said = vec![bot.on_message(&ask).expect("in order").expect("an answer")];
    while said.len() < options.len() {
        let rejected = ServerToClientMessage::ActionRejected {
            game_id: "game".to_owned(),
            decision_seq: prompt.decision_seq,
            reason_code: RejectionReasonCode::ConstraintUnsatisfied,
            detail: "no".to_owned(),
            retries_left: 2,
            prompt: Box::new(prompt.clone()),
        };
        let next = bot
            .on_message(&rejected)
            .expect("in order")
            .expect("an answer");
        assert!(!said.contains(&next), "{next:?} again");
        said.push(next);
    }
}

#[test]
fn a_gap_in_the_events_is_asked_for_and_a_wrong_digest_is_an_error() {
    let mut engine = engine(pack(), &DECKS, 3);
    let mut session = TableSession::new("game", &engine, TableOptions::default()).expect("session");
    let mut steps = vec![session.observe(&engine).expect("step")];
    let mut thumb = vizier_table::heuristic::HeuristicBot::new(1);
    while steps.len() < 12 {
        let step = steps.last().expect("step");
        let prompt = &step.prompts[0];
        let seat = prompt.controller_seat;
        let answer = thumb.choose(seat, None, &[], prompt);
        let command = session.decode(&engine, seat, &answer).expect("command");
        engine.submit(command.meta, command.command);
        steps.push(session.observe(&engine).expect("step"));
    }
    // The first delivery starts the chain, with or without events.
    let to_first: Vec<_> = steps
        .iter()
        .map(|step| {
            let view = &step.seat_views[&SeatId(0)];
            (
                view.cursor.clone(),
                view.events.clone(),
                view.observation.clone(),
            )
        })
        .enumerate()
        .filter(|(at, (_, events, _))| *at == 0 || !events.is_empty())
        .map(|(_, delivery)| delivery)
        .collect();
    assert!(to_first.len() > 2);
    let update = |at: usize, with_view: bool| {
        let (cursor, events, observation) = to_first[at].clone();
        ServerToClientMessage::ObserveUpdate {
            game_id: "game".to_owned(),
            cursor,
            events,
            observation: with_view.then(|| Box::new(observation)),
        }
    };
    let mut bot = new_bot(BotMode::Heuristic, 0, pack());
    assert_eq!(bot.on_message(&update(0, false)), Ok(None));
    let resync = bot.on_message(&update(2, false)).expect("a gap");
    assert!(matches!(
        resync,
        Some(ClientToServerMessage::RequestResync { .. })
    ));
    assert_eq!(bot.cursor(), Some(&to_first[0].0));
    assert_eq!(bot.on_message(&update(2, true)), Ok(None));
    assert_eq!(bot.cursor(), Some(&to_first[2].0));

    let mut bot = new_bot(BotMode::Heuristic, 0, pack());
    let mut wrong = update(0, true);
    if let ServerToClientMessage::ObserveUpdate { cursor, .. } = &mut wrong {
        cursor.digest.replace_range(..1, "x");
    }
    let broken = bot.on_message(&wrong);
    assert!(
        matches!(broken, Err(BotError::BrokenStream { .. })),
        "{broken:?}"
    );
}
