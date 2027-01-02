use crate::game::test_support::{
    BEARS, Driver, FOREST, empty_board_command, engine_with_decks, patterned_deck,
};
use crate::game::{MagicEngine, MagicOutcome};
use vizier_core::{MatchId, StateRevision};

/// A match in which nobody does anything, with one batch for each command.
fn played(commands: usize) -> (MagicEngine, Driver) {
    let deck = patterned_deck(FOREST, BEARS);
    let mut engine = engine_with_decks(MatchId(*b"journal-window-1"), &deck, &deck);
    let mut driver = Driver::new();
    for _ in 0..commands {
        let (player, command) = empty_board_command(&engine);
        driver.commit(&mut engine, player, command);
    }
    assert_eq!(engine.batches().len(), commands);
    (engine, driver)
}

#[test]
fn a_match_goes_on_as_before_without_its_early_journal() {
    let (mut whole, mut driver) = played(10);
    let mut tail = whole.clone();
    let first = whole.batches()[6].base_revision;
    tail.forget_journal_before(first).unwrap();

    assert_eq!(tail.batches(), &whole.batches()[6..]);
    assert_eq!(tail.idempotency.len(), 4);
    assert_eq!(tail.state(), whole.state());
    // The tail replays from its new base, as a restore demands.
    driver.checkpoint(&tail);
    for _ in 0..4 {
        let (player, command) = empty_board_command(&whole);
        let meta = driver.meta(&whole, player);
        let expected = whole.submit(meta, command.clone());
        assert!(matches!(expected, MagicOutcome::Committed(_)));
        assert_eq!(tail.submit(meta, command), expected);
        driver.next_command += 1;
    }
    assert_eq!(tail.state(), whole.state());

    // Forgetting more later gives what forgetting it at once would have.
    let mut once = whole.clone();
    let later = whole.batches()[9].base_revision;
    tail.forget_journal_before(later).unwrap();
    once.forget_journal_before(later).unwrap();
    assert_eq!(tail.serialization_record(), once.serialization_record());
}

#[test]
fn a_command_sent_twice_is_still_known_inside_the_window() {
    let (mut engine, _) = played(8);
    let first = engine.batches()[5].base_revision;
    engine.forget_journal_before(first).unwrap();
    let batch = engine.batches()[1].clone();
    let stored = engine.idempotency[&(batch.actor, batch.command)].clone();
    let hash = engine.state().canonical_hash();
    assert_eq!(
        engine.submit(stored.meta, stored.command),
        MagicOutcome::Committed(batch)
    );
    assert_eq!(engine.state().canonical_hash(), hash);
}

#[test]
fn a_command_sent_again_after_the_window_changes_nothing() {
    let (mut engine, _) = played(8);
    let first = engine.batches()[5].base_revision;
    let old = engine.batches()[1].clone();
    let stored = engine.idempotency[&(old.actor, old.command)].clone();
    engine.forget_journal_before(first).unwrap();
    let record = engine.serialization_record();
    assert!(matches!(
        engine.submit(stored.meta, stored.command),
        MagicOutcome::Rejected(_)
    ));
    engine.forget_journal_before(first).unwrap();
    assert_eq!(engine.serialization_record(), record);
}

#[test]
fn nothing_goes_at_a_revision_that_starts_no_batch() {
    let (mut engine, _) = played(3);
    let record = engine.serialization_record();
    for revision in [
        engine.batches()[0].base_revision,
        engine.state().revision,
        StateRevision(u64::MAX),
    ] {
        engine.forget_journal_before(revision).unwrap();
        assert_eq!(engine.serialization_record(), record);
    }
}
