//! Event payload layouts and frequencies; no timing or allocation measurements.
#[expect(dead_code, reason = "Only the Vizier transcript is used here.")]
#[path = "../scenario.rs"]
mod scenario;
#[path = "../vizier_driver.rs"]
mod vizier_driver;

use std::collections::BTreeMap;
use std::mem::size_of;

use serde_json::{Value, json};
use vizier_magic::state::*;
use vizier_magic::{ExecutionMode, MagicOutcome};

fn layouts() -> Value {
    macro_rules! sizes {
        ($($ty:ty),* $(,)?) => {{
            let mut sizes = BTreeMap::new();
            $(sizes.insert(stringify!($ty), size_of::<$ty>());)*
            json!(sizes)
        }};
    }
    sizes!(
        MagicEventKind,
        CommittedEvent,
        ObjectState,
        StackChoices,
        CopyState,
        Option<CopyState>,
        EffectState,
        TurnMachineState,
        CombatState,
        Option<CombatState>,
        ZoneChangeBatch,
        RulesHistory,
        PermanentState,
        FaceState,
        ExecutionState,
        FlowScheduler,
        GameInstanceState,
        LastKnownState,
        RegionShuffleEvent,
    )
}

fn frequencies(scenario: &scenario::Scenario, mode: ExecutionMode) -> Value {
    let transcript = vizier_driver::prepare(scenario, mode);
    let mut engine = transcript.initial;
    let mut next_event = engine.state().next_event();
    let mut counts = BTreeMap::<String, usize>::new();
    let submissions = transcript.commands.len();
    for (meta, command) in transcript.commands {
        let outcome = engine.submit(meta, command);
        assert!(!matches!(
            outcome,
            MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_) | MagicOutcome::WorkYield(_)
        ));
        for batch in engine.batches() {
            for event in &batch.events {
                if event.sequence < next_event {
                    continue;
                }
                assert_eq!(event.sequence, next_event);
                next_event.0 += 1;
                // Debug's leading enum name is only an output label, never a
                // rules decision. Avoid storing entire payloads in the report.
                let debug = format!("{:?}", event.kind);
                let name = debug.split([' ', '{', '(']).next().unwrap();
                *counts.entry(name.to_owned()).or_default() += 1;
            }
        }
        if mode == ExecutionMode::Search {
            engine.experimental_trim_search_history();
        }
    }
    assert_eq!(engine.state(), transcript.final_engine.state());
    assert_eq!(next_event, engine.state().next_event());
    json!({
        "mode": format!("{mode:?}"), "deck_size_per_player": scenario.deck_size,
        "submissions": submissions, "committed_events": counts.values().sum::<usize>(),
        "event_counts": counts,
    })
}

fn main() {
    let mut scenario = scenario::Scenario::load();
    let mut rows = Vec::new();
    for deck_size in [60, 240] {
        scenario.deck_size = deck_size;
        for mode in [ExecutionMode::Search, ExecutionMode::Production] {
            rows.push(frequencies(&scenario, mode));
        }
    }
    println!("{}", serde_json::to_string_pretty(&json!({
        "note": "Native type layouts and committed event counts for the shared complete game. Setup events are excluded. Counts do not include temporary event clones or uncommitted proposals. Debug enum names label the output only. This is not a timing or allocation measurement.",
        "layouts_bytes": layouts(), "rows": rows,
    })).unwrap());
}
