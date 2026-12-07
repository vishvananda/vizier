use super::*;
use crate::game::{MagicCommandMeta, MagicOutcome, test_support};
use crate::state::{MagicEventKind, RuleTag, RulesSource};
use vizier_core::{ActorId, CheckedI64, ClientCommandId, MatchId, PlayerId};

struct PoolGuard(Vec<CommittedEvent>);

impl PoolGuard {
    fn enter() -> Self {
        Self(EVENT_BUFFER.take())
    }
}

impl Drop for PoolGuard {
    fn drop(&mut self) {
        EVENT_BUFFER.set(std::mem::take(&mut self.0));
    }
}

fn engine(mode: ExecutionMode) -> MagicEngine {
    let mut engine = MagicEngine::new(
        MatchId(*b"recycle-events01"),
        [3; 32],
        crate::CardPack::from_json_lines(test_support::CARDS).expect("pack"),
        [(PlayerId(1), Vec::new()), (PlayerId(2), Vec::new())],
    )
    .expect("engine");
    engine.set_execution_mode(mode);
    engine
}

fn change_life(engine: &mut MagicEngine, command: u64, before: i64, after: i64) -> MagicOutcome {
    let game = engine.state.root_game;
    engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command),
            actor: ActorId(101),
            player: PlayerId(1),
            base_revision: engine.state.revision(),
            origin: crate::CommandOrigin::Player,
        },
        RulesSource::Rule(RuleTag(1)),
        vec![MagicEventKind::LifeChanged {
            game,
            player: PlayerId(1),
            before: CheckedI64::new(before),
            after: CheckedI64::new(after),
        }],
    )
}

#[test]
fn only_search_reuses_empty_capacity_without_changing_records_or_rollback() {
    let _pool = PoolGuard::enter();
    for mode in [
        ExecutionMode::Search,
        ExecutionMode::Checked,
        ExecutionMode::Production,
    ] {
        let mut actual = engine(mode);
        let mut reference = actual.clone();
        EVENT_BUFFER.set(Vec::with_capacity(MAX_EVENT_CAPACITY));
        let allocation = EVENT_BUFFER.with_borrow(Vec::as_ptr);
        assert_eq!(
            actual.serialization_record(),
            reference.serialization_record()
        );
        let restored = MagicEngine::from_serialization_record(
            actual.pack.clone(),
            actual.serialization_record(),
        )
        .expect("restore is independent of scratch capacity");
        assert_eq!(
            restored.serialization_record(),
            actual.serialization_record()
        );
        for command in 1..=4 {
            let before = 19 + i64::try_from(command).unwrap();
            let outcome = change_life(&mut actual, command, before, before + 1);
            if mode == ExecutionMode::Search {
                assert_eq!(actual.batches.last().unwrap().events.as_ptr(), allocation);
                assert_eq!(EVENT_BUFFER.with_borrow(Vec::capacity), 0);
            } else {
                assert_eq!(EVENT_BUFFER.with_borrow(Vec::as_ptr), allocation);
            }
            // A second engine runs while the first owns its complete event batch.
            assert_eq!(
                outcome,
                change_life(&mut reference, command, before, before + 1)
            );
            assert_eq!(actual.batches, reference.batches);
            assert_eq!(
                actual.state.canonical_hash(),
                reference.state.canonical_hash()
            );
            actual.discard_search_history();
            reference.discard_search_history();
            EVENT_BUFFER.with_borrow(|buffer| {
                assert!(buffer.is_empty());
                assert_eq!(buffer.as_ptr(), allocation);
            });
        }
        if mode != ExecutionMode::Search {
            let before = actual.state.clone();
            assert_eq!(
                change_life(&mut actual, 5, 20, 30),
                change_life(&mut reference, 5, 20, 30)
            );
            assert_eq!(actual.state, before, "stale mutation must roll back");
            assert!(actual.batches.is_empty());
        }
    }
}

#[test]
fn oversized_batches_do_not_expand_the_thread_pool() {
    let _pool = PoolGuard::enter();
    let mut engine = engine(ExecutionMode::Search);
    assert!(matches!(
        change_life(&mut engine, 1, 20, 21),
        MagicOutcome::Committed(_)
    ));
    engine.batches[0]
        .events
        .reserve_exact(MAX_EVENT_CAPACITY + 1);
    assert!(engine.batches[0].events.capacity() > MAX_EVENT_CAPACITY);
    EVENT_BUFFER.set(Vec::with_capacity(8));
    let allocation = EVENT_BUFFER.with_borrow(Vec::as_ptr);
    engine.discard_search_history();
    assert!(engine.batches.is_empty());
    let buffer = take_event_buffer(ExecutionMode::Search);
    assert!(buffer.is_empty());
    assert_eq!(buffer.capacity(), 8);
    assert_eq!(buffer.as_ptr(), allocation);
    assert_eq!(take_event_buffer(ExecutionMode::Search).capacity(), 0);
}

#[test]
fn simultaneous_users_and_threads_never_share_an_owned_buffer() {
    let _pool = PoolGuard::enter();
    recycle_events(Vec::with_capacity(MAX_EVENT_CAPACITY));
    let first = take_event_buffer(ExecutionMode::Search);
    assert_eq!(first.capacity(), MAX_EVENT_CAPACITY);
    assert_eq!(take_event_buffer(ExecutionMode::Search).capacity(), 0);
    recycle_events(Vec::with_capacity(8));
    let second = take_event_buffer(ExecutionMode::Search);
    assert_ne!(first.as_ptr(), second.as_ptr());
    recycle_events(first);
    std::thread::spawn(|| {
        assert_eq!(take_event_buffer(ExecutionMode::Search).capacity(), 0);
        recycle_events(Vec::with_capacity(4));
        assert_eq!(take_event_buffer(ExecutionMode::Search).capacity(), 4);
    })
    .join()
    .expect("independent thread pool");
    assert_eq!(
        take_event_buffer(ExecutionMode::Search).capacity(),
        MAX_EVENT_CAPACITY
    );
}
