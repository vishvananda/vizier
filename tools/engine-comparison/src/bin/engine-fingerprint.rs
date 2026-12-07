//! Compare semantic state and event identity across representation-only changes.
#[allow(dead_code)]
#[path = "../scenario.rs"]
mod scenario;
#[path = "../vizier_driver.rs"]
mod vizier_driver;

use vizier_core::Hash256;
use vizier_magic::ExecutionMode;

fn hex(hash: Hash256) -> String {
    hash.0.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn main() {
    let mut scenario = scenario::Scenario::load();
    let mut rows = Vec::new();
    for deck_size in [60, 240] {
        scenario.deck_size = deck_size;
        for mode in [ExecutionMode::Production, ExecutionMode::Search] {
            let transcript = vizier_driver::prepare(&scenario, mode);
            let mut engine = transcript.initial;
            let mut state_hashes = vec![hex(engine.state().canonical_hash())];
            let mut event_chain_hashes = vec![hex(engine.state().event_chain_hash())];
            for (meta, command) in transcript.commands {
                engine.submit(meta, command);
                if mode == ExecutionMode::Search {
                    engine.experimental_trim_search_history();
                }
                state_hashes.push(hex(engine.state().canonical_hash()));
                event_chain_hashes.push(hex(engine.state().event_chain_hash()));
            }
            assert_eq!(engine.state(), transcript.final_engine.state());
            rows.push(serde_json::json!({
                "deck_size_per_player": deck_size, "mode": format!("{mode:?}"),
                "state_hashes": state_hashes, "event_chain_hashes": event_chain_hashes,
            }));
        }
    }
    println!("{}", serde_json::to_string_pretty(&rows).unwrap());
}
