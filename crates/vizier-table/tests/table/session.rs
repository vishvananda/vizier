//! A session that is saved and restored goes on as the one it was saved from.

use magic_table_proto::{DecisionAnswer, RejectionReasonCode, SeatId, TerminalReason};
use vizier_core::PlayerId;
use vizier_magic::{MagicEngine, MagicOutcome};
use vizier_magic_wire::{
    decode_checkpoint_bytes, encode_checkpoint_bytes, encode_compacted_checkpoint_bytes,
};
use vizier_table::session::{TableError, TableOptions, TableSession};

use crate::support::{BLUE_BLACK, BURN, Deck, MADNESS, RED_GREEN, Table, WHITE_RED, engine, pack};

const PUBLIC: TableOptions = TableOptions { public_view: true };

fn reload(session: &TableSession, engine: &MagicEngine) -> TableSession {
    TableSession::from_bytes(&session.to_bytes().expect("bytes"), engine).expect("session")
}

/// Plays a game, or the start of one, and keeps a second session that leaves
/// memory before and after every command. Returns the sizes of its bytes.
fn play_with_a_twin(decks: &[Deck], seed: u64, most: usize) -> Vec<usize> {
    let mut table = Table::new(engine(pack(), decks, seed), seed, PUBLIC);
    let mut twin = reload(&table.session, &table.engine);
    let mut sizes = Vec::new();
    while !table.step.finished && sizes.len() < most {
        let (seat, answer) = table.ask();
        twin = reload(&twin, &table.engine);
        assert_eq!(twin.prompt(), table.session.prompt());
        assert_eq!(
            twin.decode(&table.engine, seat, &answer),
            table.session.decode(&table.engine, seat, &answer),
        );
        if !table.submit(seat, &answer) {
            continue;
        }
        twin = reload(&twin, &table.engine);
        table.observe();
        let step = twin.observe(&table.engine).expect("step");
        assert_eq!(step, table.step);
        let bytes = twin.to_bytes().expect("bytes");
        assert_eq!(bytes, table.session.to_bytes().expect("bytes"));
        sizes.push(bytes.len());
    }
    sizes
}

fn save_around_every_command(decks: &[Deck], seed: u64, most: usize) {
    let mut sizes = play_with_a_twin(decks, seed, most);
    sizes.sort_unstable();
    let (middle, largest) = (sizes[sizes.len() / 2], sizes[sizes.len() - 1]);
    eprintln!(
        "{} seats, seed {seed}: {} steps, session bytes median {middle}, largest {largest}",
        decks.len(),
        sizes.len(),
    );
    assert!(largest < 16 * 1024, "{largest} bytes");
}

#[test]
fn a_session_saved_around_every_command_plays_the_same_game() {
    save_around_every_command(&[RED_GREEN, WHITE_RED], 21, usize::MAX);
}

#[test]
fn a_session_of_control_decks_survives_every_command() {
    save_around_every_command(&[BLUE_BLACK, RED_GREEN], 23, usize::MAX);
}

#[test]
fn a_session_of_many_seats_survives_every_command() {
    save_around_every_command(&[RED_GREEN, WHITE_RED, BLUE_BLACK], 24, 150);
    save_around_every_command(&[BURN; 4], 25, usize::MAX);
}

/// The engine comes back from a checkpoint too, also from one without the
/// journal of what the session has observed.
#[test]
fn a_restored_session_goes_on_with_a_restored_engine() {
    let decks = [WHITE_RED, BLUE_BLACK];
    let mut live = Table::new(engine(pack(), &decks, 31), 31, PUBLIC);
    let mut moved = Table::new(engine(pack(), &decks, 31), 31, PUBLIC);
    while !live.step.finished {
        live.advance();
        let (seat, answer) = moved.ask();
        let accepted = moved.submit(seat, &answer);
        let count = moved.answers.len();
        if count.is_multiple_of(16) {
            // Between the command and its observation the engine must still
            // have the command's events.
            let bytes = encode_checkpoint_bytes(&moved.engine);
            moved.engine = decode_checkpoint_bytes(&bytes, pack().clone()).expect("engine");
            moved.session = reload(&moved.session, &moved.engine);
        }
        if accepted {
            moved.observe();
        }
        if count % 16 == 8 {
            let bytes = encode_compacted_checkpoint_bytes(&moved.engine).expect("checkpoint");
            moved.engine = decode_checkpoint_bytes(&bytes, pack().clone()).expect("engine");
            moved.session = reload(&moved.session, &moved.engine);
        }
        assert_eq!(moved.step, live.step);
    }
}

#[test]
fn burn_decks_play_to_the_end_and_whoever_is_asked_is_told() {
    let engine = engine(pack(), &[MADNESS, MADNESS], 32);
    let mut table = Table::new(engine, 32, TableOptions::default());
    let mut given_up = 0;
    while !table.step.finished {
        assert!(table.answers.len() < 2_500, "the game has no end");
        let asked = table.prompt().controller_seat;
        table.advance();
        let gave_up = matches!(table.answers.last(), Some(DecisionAnswer::Cancel { .. }));
        let next = table.step.prompts.first();
        given_up += usize::from(gave_up && next.is_some_and(|next| next.controller_seat != asked));
    }
    assert!(table.rejections.is_empty(), "{:?}", table.rejections);
    assert!(given_up > 0, "no seat was asked after another gave up");
}

#[test]
fn a_repeated_observation_has_no_events_and_the_same_prompt() {
    let mut table = Table::new(engine(pack(), &[RED_GREEN, WHITE_RED], 41), 41, PUBLIC);
    while !table.step.finished {
        table.advance();
        let first = table.step.clone();
        let bytes = table.session.to_bytes().expect("bytes");
        for _ in 0..2 {
            let again = table.session.observe(&table.engine).expect("step");
            assert_eq!(again.prompts, first.prompts);
            assert_eq!(again.silent_seats, first.silent_seats);
            assert_eq!(
                (again.finished, &again.winners, again.terminal_reason),
                (first.finished, &first.winners, first.terminal_reason)
            );
            for (seat, view) in &again.seat_views {
                let before = &first.seat_views[seat];
                assert!(view.events.is_empty());
                assert_eq!(view.observation, before.observation);
                assert_eq!(view.cursor.prev_seq, view.cursor.seq);
                assert_eq!(view.cursor.seq, before.cursor.seq);
                assert_eq!(view.cursor.digest, before.cursor.digest);
            }
        }
        assert_eq!(table.session.to_bytes().expect("bytes"), bytes);
    }
}

#[test]
fn an_answer_is_taken_only_from_its_seat_and_only_once() {
    let mut table = Table::new(engine(pack(), &[RED_GREEN, WHITE_RED], 51), 51, PUBLIC);
    for _ in 0..20 {
        let (seat, answer) = table.ask();
        let other = SeatId(1 - seat.0);
        let refused = table.session.decode(&table.engine, other, &answer);
        assert_eq!(
            refused.expect_err("another seat").reason_code,
            RejectionReasonCode::UnauthorizedSeat
        );
        let command = table
            .session
            .decode(&table.engine, seat, &answer)
            .expect("command");
        let outcome = table.engine.submit(command.meta, command.command.clone());
        assert_eq!(table.session.refusal(&outcome), None);
        // Before the next observation the same answer is late. The command
        // itself has its ID, so the engine does it once.
        let late = table.session.decode(&table.engine, seat, &answer);
        assert_eq!(
            late.expect_err("a late answer").reason_code,
            RejectionReasonCode::StaleInteractionId
        );
        if let MagicOutcome::Committed(_) = outcome {
            let revision = table.engine.state().revision;
            let again = table.engine.submit(command.meta, command.command);
            assert_eq!(again, outcome);
            assert_eq!(table.engine.state().revision, revision);
        }
        table.observe();
        let stale = table.session.decode(&table.engine, seat, &answer);
        assert!(stale.is_err(), "{stale:?}");
    }
}

#[test]
fn a_concession_ends_the_game_for_the_other_seat() {
    for steps in [0, 5, 60] {
        for leaver in [SeatId(0), SeatId(1)] {
            let decks = [WHITE_RED, RED_GREEN];
            let mut table = Table::new(engine(pack(), &decks, 61), 61, PUBLIC);
            for _ in 0..steps {
                table.advance();
            }
            let command = table
                .session
                .concede(&table.engine, leaver)
                .expect("command");
            assert_eq!(command.meta.player, PlayerId(u32::from(leaver.0) + 1));
            let outcome = table.engine.submit(command.meta, command.command);
            assert_eq!(table.session.refusal(&outcome), None);
            table.observe();
            assert!(table.step.finished);
            assert!(table.step.prompts.is_empty());
            assert_eq!(table.step.winners, [SeatId(1 - leaver.0)]);
            assert_eq!(table.step.terminal_reason, Some(TerminalReason::Conceded));
            let late = table
                .session
                .decode(&table.engine, leaver, &DecisionAnswer::Concede);
            assert!(late.is_err());
        }
    }
}

#[test]
fn a_forfeit_ends_a_table_of_two_without_the_engine() {
    let decks = [WHITE_RED, RED_GREEN];
    let mut table = Table::new(engine(pack(), &decks, 71), 71, PUBLIC);
    for _ in 0..40 {
        table.advance();
    }
    let step = table
        .session
        .forfeit(&table.engine, SeatId(0))
        .expect("step");
    assert!(step.finished && step.prompts.is_empty());
    assert_eq!(step.winners, [SeatId(1)]);
    let mut session = reload(&table.session, &table.engine);
    let again = session.observe(&table.engine).expect("step");
    assert_eq!((again.finished, again.winners), (true, step.winners));

    let decks = [WHITE_RED, RED_GREEN, BLUE_BLACK];
    let mut table = Table::new(engine(pack(), &decks, 72), 72, PUBLIC);
    assert_eq!(
        table.session.forfeit(&table.engine, SeatId(0)),
        Err(TableError::GameGoesOn(vec![SeatId(1), SeatId(2)]))
    );
    assert_eq!(
        table.session.observe(&table.engine).expect("step").prompts,
        table.step.prompts
    );
}

fn load(bytes: &[u8], engine: &MagicEngine) -> Result<(), TableError> {
    TableSession::from_bytes(bytes, engine).map(|_| ())
}

#[test]
fn bytes_of_another_game_or_form_are_refused() {
    let decks = [WHITE_RED, RED_GREEN];
    let mut table = Table::new(engine(pack(), &decks, 81), 81, PUBLIC);
    let start = table.engine.clone();
    for _ in 0..30 {
        table.advance();
    }
    let bytes = table.session.to_bytes().expect("bytes");
    assert_eq!(load(&bytes, &table.engine), Ok(()));
    let other = engine(pack(), &decks, 82);
    assert!(matches!(
        load(&bytes, &other),
        Err(TableError::WrongMatch { .. })
    ));
    assert!(matches!(
        load(&bytes, &start),
        Err(TableError::EngineBehind { .. })
    ));

    // The same match, played on from the start in another way.
    let mut fork = Table::new(start, 81, PUBLIC);
    while fork.engine.state().revision <= table.engine.state().revision {
        let prompt = fork.prompt().clone();
        let seat = prompt.controller_seat;
        let (_, usual) = fork.ask();
        let magic_table_proto::PromptSpec::SelectAction { options } = &prompt.spec else {
            fork.submit(seat, &usual);
            fork.observe();
            continue;
        };
        let pass = options.last().expect("option").choice_id.clone();
        let answer = DecisionAnswer::Submit {
            interaction_id: prompt.interaction_id.clone(),
            payload: magic_table_proto::AnswerSpec::Choose { choice_id: pass },
        };
        if !fork.submit(seat, &answer) {
            assert!(fork.submit(seat, &usual));
        }
        fork.observe();
    }
    assert!(matches!(
        load(&bytes, &fork.engine),
        Err(TableError::OtherHistory { .. })
    ));

    assert_eq!(load(b"", &table.engine), Err(TableError::NotASession));
    assert_eq!(load(b"{}", &table.engine), Err(TableError::NotASession));
    let mut newer = bytes.clone();
    newer[4] = 200;
    assert_eq!(
        load(&newer, &table.engine),
        Err(TableError::UnknownVersion(200))
    );
    for at in (5..bytes.len()).step_by(97) {
        let cut = load(&bytes[..at], &table.engine);
        assert!(
            matches!(cut, Err(TableError::Malformed(_))),
            "{at}: {cut:?}"
        );
    }
}

/// Events that are gone cannot be told any more, and the session says so.
#[test]
fn an_engine_without_the_unobserved_events_is_refused() {
    let decks = [WHITE_RED, RED_GREEN];
    let mut table = Table::new(engine(pack(), &decks, 91), 91, PUBLIC);
    for _ in 0..30 {
        table.advance();
    }
    let revision = table.engine.state().revision;
    while table.engine.state().revision == revision {
        let (seat, answer) = table.ask();
        assert!(table.submit(seat, &answer));
        if table.engine.state().revision == revision {
            table.observe();
        }
    }
    let bytes = encode_compacted_checkpoint_bytes(&table.engine).expect("checkpoint");
    let compacted = decode_checkpoint_bytes(&bytes, pack().clone()).expect("engine");
    let before = table.session.to_bytes().expect("bytes");
    assert!(matches!(
        table.session.observe(&compacted),
        Err(TableError::EventsNotRetained { .. })
    ));
    assert_eq!(table.session.to_bytes().expect("bytes"), before);
    table.observe();
}

#[test]
fn an_engine_may_forget_all_that_the_session_has_shown() {
    let start = || Table::new(engine(pack(), &[BLUE_BLACK, RED_GREEN], 15), 15, PUBLIC);
    let (mut whole, mut forgetful) = (start(), start());
    let mut forgotten = 0;
    for _ in 0..150 {
        let unshown = forgetful.session.first_unshown_event().expect("observed");
        let kept = forgetful.engine.batches();
        let first = kept.iter().rfind(|batch| batch.first_event.0 <= unshown);
        if let Some(revision) = first.map(|batch| batch.base_revision) {
            forgetful
                .engine
                .forget_journal_before(revision)
                .expect("a journal that replays");
        }
        whole.advance();
        forgetful.advance();
        assert_eq!(whole.step, forgetful.step);
        forgotten = whole.engine.batches().len() - forgetful.engine.batches().len();
    }
    assert!(forgotten > 20, "only {forgotten} batches were forgotten");
}
