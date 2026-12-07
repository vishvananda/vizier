use std::hint::black_box;
use std::time::{Duration, Instant};

use vizier_core::{
    ActorId, ArenaSlotSnapshot, CheckedI64, ClientCommandId, DeterministicRng,
    GenerationalArenaSnapshot, MatchId, PlayerId, StateRevision, ValidateDomain,
};
use vizier_magic::CommandOrigin;
use vizier_magic::state::{
    CauseRef, CommittedBatch, CommittedEvent, CommittedResult, EventProvenance,
    IncrementalStateHash, MagicEventKind, MagicState, RuleTag, RulesSource, VisibilityScope,
    apply_committed_batch,
};

const PLAYER: PlayerId = PlayerId(1);

fn main() {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    let slot_count = parse_argument(&arguments, 0, 100_000);
    let batch_count = parse_argument(&arguments, 1, 100);
    let iterations = parse_argument(&arguments, 2, 5);
    assert!(batch_count > 0, "batch count must be positive");
    assert!(iterations > 0, "iteration count must be positive");

    let setup_started = Instant::now();
    let initial = synthetic_state(slot_count);
    let workload = build_workload(&initial, batch_count);
    let setup = setup_started.elapsed();

    let flat_initialization = median_initialization(iterations, || initial.legacy_flat_hash());
    let merkle_initialization = median_initialization(iterations, || {
        IncrementalStateHash::from_state(&initial).root()
    });

    let mut flat_samples = Vec::with_capacity(iterations);
    let mut merkle_samples = Vec::with_capacity(iterations);
    let mut reducer_samples = Vec::with_capacity(iterations);
    for iteration in 0..iterations {
        match iteration % 3 {
            0 => {
                flat_samples.push(time_flat_replay(&initial, &workload));
                merkle_samples.push(time_merkle_replay(&initial, &workload));
                reducer_samples.push(time_reducer_only(&initial, &workload));
            }
            1 => {
                merkle_samples.push(time_merkle_replay(&initial, &workload));
                reducer_samples.push(time_reducer_only(&initial, &workload));
                flat_samples.push(time_flat_replay(&initial, &workload));
            }
            _ => {
                reducer_samples.push(time_reducer_only(&initial, &workload));
                flat_samples.push(time_flat_replay(&initial, &workload));
                merkle_samples.push(time_merkle_replay(&initial, &workload));
            }
        }
    }

    println!("mode,slots,batches,iterations,setup_ms,initial_hash_ms,median_ms,events_per_second");
    print_result(
        "current_full_hash",
        slot_count,
        batch_count,
        iterations,
        setup,
        flat_initialization,
        median(&mut flat_samples),
    );
    print_result(
        "merkle",
        slot_count,
        batch_count,
        iterations,
        setup,
        merkle_initialization,
        median(&mut merkle_samples),
    );
    print_result(
        "reducer_only",
        slot_count,
        batch_count,
        iterations,
        setup,
        Duration::ZERO,
        median(&mut reducer_samples),
    );
}

struct Workload {
    batches: Vec<CommittedBatch>,
    merkle_roots: Vec<vizier_core::Hash256>,
    legacy_hashes: Vec<vizier_core::Hash256>,
    final_state: MagicState,
}

fn parse_argument(arguments: &[String], index: usize, default: usize) -> usize {
    arguments.get(index).map_or(default, |value| {
        value.parse().expect("positive integer argument")
    })
}

fn synthetic_state(slot_count: usize) -> MagicState {
    let match_id = MatchId([31; 16]);
    let rng = DeterministicRng::new(match_id, [47; 32], 0).snapshot();
    let state =
        MagicState::new_two_player(match_id, [PLAYER, PlayerId(2)], rng).expect("two-player state");
    let mut record = state.serialization_record();
    let slots = (0..slot_count)
        .map(|_| ArenaSlotSnapshot::Vacant { generation: 2 })
        .collect();
    let free = (0..slot_count)
        .map(|slot| u32::try_from(slot).expect("slot fits u32"))
        .collect();
    record.object_directory = record
        .instances
        .load_objects(GenerationalArenaSnapshot { slots, free })
        .expect("synthetic object arena");
    let state = MagicState::from_serialization_record(record);
    state.validate().expect("synthetic state validates");
    state
}

fn build_workload(initial: &MagicState, batch_count: usize) -> Workload {
    let mut state = initial.clone();
    let mut batches = Vec::with_capacity(batch_count);
    let mut merkle = IncrementalStateHash::from_state(&state);
    let mut merkle_roots = Vec::with_capacity(batch_count);
    let mut legacy_hashes = Vec::with_capacity(batch_count);
    for index in 0..batch_count {
        let command = ClientCommandId(u64::try_from(index + 1).expect("command fits u64"));
        let before = if index % 2 == 0 { 20 } else { 19 };
        let after = if index % 2 == 0 { 19 } else { 20 };
        let base_revision = state.revision();
        let first_event = state.next_event();
        let event = life_event(&state, command, before, after);
        apply_committed_batch(&mut state, std::slice::from_ref(&event))
            .expect("generate committed batch");
        merkle.refresh_after_batch(&state, std::slice::from_ref(&event));
        let rebuilt = IncrementalStateHash::from_state(&state);
        assert_eq!(
            merkle.root(),
            rebuilt.root(),
            "incremental Merkle root diverged after batch {index}"
        );
        merkle_roots.push(merkle.root());
        legacy_hashes.push(state.legacy_flat_hash());
        batches.push(CommittedBatch {
            command,
            actor: ActorId(1),
            origin: CommandOrigin::Player,
            base_revision,
            revision: state.revision(),
            first_event,
            events: vec![event],
            result: CommittedResult::Applied,
            event_chain_hash: state.event_chain_hash(),
            state_hash: state.canonical_hash(),
        });
    }
    Workload {
        batches,
        merkle_roots,
        legacy_hashes,
        final_state: state,
    }
}

fn time_flat_replay(initial: &MagicState, workload: &Workload) -> Duration {
    let mut state = initial.clone();
    let started = Instant::now();
    for (batch, expected_hash) in workload.batches.iter().zip(&workload.legacy_hashes) {
        validate_batch_header(&state, batch);
        apply_committed_batch(&mut state, &batch.events).expect("legacy flat replay reducer");
        assert_eq!(state.legacy_flat_hash(), *expected_hash);
    }
    let elapsed = started.elapsed();
    assert_eq!(state, workload.final_state);
    black_box(state.event_chain_hash());
    elapsed
}

fn time_merkle_replay(initial: &MagicState, workload: &Workload) -> Duration {
    let mut state = initial.clone();
    let mut merkle = IncrementalStateHash::from_state(&state);
    let started = Instant::now();
    for (batch, expected_root) in workload.batches.iter().zip(&workload.merkle_roots) {
        validate_batch_header(&state, batch);
        apply_committed_batch(&mut state, &batch.events).expect("Merkle replay reducer");
        merkle.refresh_after_batch(&state, &batch.events);
        assert_eq!(state.revision(), batch.revision);
        assert_eq!(state.event_chain_hash(), batch.event_chain_hash);
        assert_eq!(merkle.root(), *expected_root);
    }
    let elapsed = started.elapsed();
    assert_eq!(state, workload.final_state);
    black_box(merkle.root());
    elapsed
}

fn time_reducer_only(initial: &MagicState, workload: &Workload) -> Duration {
    let mut state = initial.clone();
    let started = Instant::now();
    for batch in &workload.batches {
        apply_committed_batch(&mut state, &batch.events).expect("reducer-only replay");
    }
    let elapsed = started.elapsed();
    assert_eq!(state, workload.final_state);
    black_box(state.event_chain_hash());
    elapsed
}

fn validate_batch_header(state: &MagicState, batch: &CommittedBatch) {
    assert_eq!(state.revision(), batch.base_revision);
    assert_eq!(
        batch.base_revision.0.checked_add(1).map(StateRevision),
        Some(batch.revision)
    );
    assert_eq!(
        batch.events.first().map(|event| event.sequence),
        Some(batch.first_event)
    );
    assert_eq!(
        batch.events.first().map(|event| event.provenance.cause),
        Some(CauseRef::Command(batch.command))
    );
    assert_ne!(batch.actor.0, 0);
    assert_eq!(batch.result, CommittedResult::Applied);
}

fn median_initialization(
    iterations: usize,
    mut initialize: impl FnMut() -> vizier_core::Hash256,
) -> Duration {
    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let started = Instant::now();
        black_box(initialize());
        samples.push(started.elapsed());
    }
    median(&mut samples)
}

fn median(samples: &mut [Duration]) -> Duration {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn print_result(
    mode: &str,
    slots: usize,
    batches: usize,
    iterations: usize,
    setup: Duration,
    initialization: Duration,
    elapsed: Duration,
) {
    let batch_count = f64::from(u32::try_from(batches).expect("batch count fits u32"));
    println!(
        "{mode},{slots},{batches},{iterations},{:.3},{:.3},{:.3},{:.1}",
        milliseconds(setup),
        milliseconds(initialization),
        milliseconds(elapsed),
        batch_count / elapsed.as_secs_f64(),
    );
}

fn life_event(
    state: &MagicState,
    command: ClientCommandId,
    before: i64,
    after: i64,
) -> CommittedEvent {
    CommittedEvent {
        sequence: state.next_event(),
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(1)),
            cause: CauseRef::Command(command),
            parent: None,
            transaction: state.serialization_record().next_transaction,
        },
        visibility: VisibilityScope::Public,
        kind: MagicEventKind::LifeChanged {
            game: state.header().root_game,
            player: PLAYER,
            before: CheckedI64::new(before),
            after: CheckedI64::new(after),
        },
    }
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}
