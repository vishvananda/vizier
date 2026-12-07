//! State-owned memory, distinct from snapshot allocation traffic and process RSS.
//! Drop every other state owner before counting the bytes released by this one.
#[allow(dead_code)]
#[path = "../allocation.rs"]
mod allocation;
#[path = "../cantrip_driver.rs"]
#[allow(dead_code)]
mod cantrip_driver;
#[path = "../scenario.rs"]
mod scenario;
#[path = "../vizier_driver.rs"]
#[allow(dead_code)]
mod vizier_driver;

use std::hint::black_box;
use std::mem::{size_of, size_of_val};

use serde_json::{Value, json};
use vizier_magic::state::*;
use vizier_magic::{ExecutionMode, MagicEngine};

#[global_allocator]
static ALLOCATOR: allocation::Allocator = allocation::Allocator;

fn owned_heap<T>(value: T) -> u64 {
    let before = allocation::live_bytes();
    drop(black_box(value));
    before.checked_sub(allocation::live_bytes()).unwrap()
}

fn vizier_engine(scenario: &scenario::Scenario, terminal: bool) -> MagicEngine {
    let transcript = vizier_driver::prepare(scenario, ExecutionMode::Search);
    if terminal {
        transcript.final_engine
    } else {
        transcript.initial
    }
}

fn cantrip_game(scenario: &scenario::Scenario, terminal: bool) -> cantrip_engine::Game {
    let transcript = cantrip_driver::prepare(scenario);
    if terminal {
        transcript.final_game
    } else {
        transcript.initial
    }
}

fn state_rows(scenario: &scenario::Scenario, terminal: bool, snapshot: bool) -> [Value; 2] {
    let scope = if snapshot {
        "position_snapshot"
    } else {
        "isolated_original_state"
    };
    let engine = vizier_engine(scenario, terminal);
    let state = engine.state().clone();
    drop(engine);
    let objects = state.objects().len();
    let header = size_of_val(&state);
    let heap = owned_heap(state);
    let vizier = json!({
        "engine": "vizier", "deck_size_per_player": scenario.deck_size,
        "terminal": terminal, "scope": scope, "objects": objects,
        "inline_header_bytes": header, "owned_heap_bytes": heap,
        "total_requested_bytes": heap + header as u64,
        "position_plus_rules_log_bytes": heap + header as u64,
        "occupied_object_payload_bytes": objects * size_of::<ObjectState>(),
    });

    // Move the original state: preserve its capacities, pending journal, and caches.
    let game = cantrip_game(scenario, terminal);
    let original = game.state;
    // Cantrip's rules query this log outside GameState. Vizier's RulesHistory
    // lives inside MagicState, so include the log in the comparable total.
    let original_log = game.log;
    let log = if snapshot {
        let log = original_log.clone();
        drop(original_log);
        log
    } else {
        original_log
    };
    let log_header = size_of_val(&log);
    let log_entries = log.len();
    let log_heap = owned_heap(log);
    let state = if snapshot {
        let state = original.clone();
        drop(original);
        state
    } else {
        original
    };
    let objects = state.objects.len();
    let object_capacity = state.objects.capacity();
    let header = size_of_val(&state);
    let journal_len = state.journal.entries.len();
    let journal_capacity = state.journal.entries.capacity();
    let undo_size = size_of_val(&state.journal.entries[..]);
    fn element_size<T>(_: &[T]) -> usize {
        size_of::<T>()
    }
    let journal_buffer_bytes = journal_capacity * element_size(&state.journal.entries);
    let heap = owned_heap(state);
    let cantrip = json!({
        "engine": "cantrip", "deck_size_per_player": scenario.deck_size,
        "terminal": terminal, "scope": scope, "objects": objects,
        "object_capacity": object_capacity, "inline_header_bytes": header,
        "owned_heap_bytes": heap, "total_requested_bytes": heap + header as u64,
        "rules_log_entries": log_entries, "rules_log_heap_bytes": log_heap,
        "position_plus_rules_log_bytes": heap + log_heap + (header + log_header) as u64,
        "occupied_object_payload_bytes": objects * size_of::<cantrip_engine::Obj>(),
        "object_buffer_bytes": object_capacity * size_of::<cantrip_engine::Obj>(),
        "journal_len": journal_len, "journal_capacity": journal_capacity,
        "journal_occupied_inline_bytes": undo_size, "journal_buffer_bytes": journal_buffer_bytes,
    });
    [vizier, cantrip]
}

fn snapshot_rows(scenario: &scenario::Scenario, terminal: bool) -> [Value; 2] {
    let engine = vizier_engine(scenario, terminal);
    let before = allocation::live_bytes();
    let fork = black_box(engine.clone());
    let heap = allocation::live_bytes() - before;
    let vizier = json!({
        "engine": "vizier", "deck_size_per_player": scenario.deck_size,
        "terminal": terminal, "scope": "additional_engine_fork",
        "additional_heap_bytes": heap,
    });
    drop(fork);
    drop(engine);

    let game = cantrip_game(scenario, terminal);
    let before = allocation::live_bytes();
    let fork = black_box(game.fork_for_search());
    let heap = allocation::live_bytes() - before;
    let cantrip = json!({
        "engine": "cantrip", "deck_size_per_player": scenario.deck_size,
        "terminal": terminal, "scope": "additional_engine_fork",
        "additional_heap_bytes": heap,
    });
    drop(fork);
    drop(game);
    [vizier, cantrip]
}

fn layouts() -> Value {
    macro_rules! sizes {
        ($($ty:ty),* $(,)?) => {{
            let mut map = serde_json::Map::new();
            $(map.insert(stringify!($ty).into(), json!(size_of::<$ty>()));)*
            Value::Object(map)
        }};
    }
    sizes!(
        cantrip_engine::GameState,
        cantrip_engine::Obj,
        cantrip_engine::Copiable,
        cantrip_engine::StackItem,
        cantrip_engine::ObjectId,
        cantrip_engine::Zone,
        MagicState,
        ObjectState,
        Representation,
        CardLikeRepresentation,
        CardSubstrate,
        FaceState,
        ObjectRole,
        PermanentState,
        SpellState,
        StackAbilityState,
        StackChoices,
        LockedCost,
        PaymentRecord,
        ObjectProvenance,
        CardComponentState,
        ObjectLocation,
        ObjectReference,
        InherentAbilityState,
        GameInstanceState,
        GameFlowState,
        PlayerState,
        CopiableValues,
        MagicEventKind,
        CommittedEvent,
        vizier_core::ObjectId,
        CandidateRole,
        CandidateObject,
    )
}

// Layout experiment only. These types are never used by either rules engine.
// Keep all common fields inline, moving only large stack-only payloads out.
#[allow(dead_code)]
enum CandidateRole {
    ZoneCard,
    Permanent(PermanentState),
    Spell(Box<SpellState>),
    StackAbility(Box<StackAbilityState>),
    InherentAbility(InherentAbilityState),
    Emblem { controller: vizier_core::PlayerId },
}

#[allow(dead_code)]
struct CandidateObject {
    id: vizier_core::ObjectId,
    game: GameInstanceId,
    location: ObjectLocation,
    representation: Representation,
    role: CandidateRole,
    counters: CounterBag,
    designations: DesignationSet,
    provenance: ObjectProvenance,
    created_at: Timestamp,
    entered_location_at: Timestamp,
}

fn main() {
    // Initialize stdout before measuring. All setup and projections are untimed.
    eprintln!("Measuring state ownership; these are not timing samples");
    let mut scenario = scenario::Scenario::load();
    let mut rows = Vec::new();
    for deck_size in [60, 240] {
        scenario.deck_size = deck_size;
        for terminal in [false, true] {
            rows.extend(state_rows(&scenario, terminal, false));
            rows.extend(state_rows(&scenario, terminal, true));
            rows.extend(snapshot_rows(&scenario, terminal));
        }
    }
    println!("{}", serde_json::to_string_pretty(&json!({
        "layouts_bytes": layouts(), "measurements": rows,
        "method": "Isolate state by dropping all other engine/transcript owners, then count requested bytes freed by dropping it. Vizier's state clone shares backing storage. Original-state rows move Cantrip's original state, retaining capacities, journal and caches. Position-snapshot rows use GameState::clone, which omits Cantrip's journal/layer cache and copies vectors at their occupied length; Vizier keeps existing shared capacities. The position_plus_rules_log_bytes field additionally includes Cantrip's external rules-readable log and its Vec header; Vizier's RulesHistory is already in state. Excludes catalog, engine tree, allocator overhead and thread-local caches. Fork rows measure additional live heap with parent alive, not total footprint. Candidate types are layout experiments only, never used by either engine."
    })).unwrap());
}
