//! Replays the command a fault record names against the state it saved.
//!
//! Usage: `replay_fault STATE.pb PLAYER`, with the state a faulting capture
//! or arena wrote to `VIZIER_LEARN_FAULTS`. The recorded command must be a
//! priority pass, which carries no decision the snapshot would have lost; it
//! is submitted as `PLAYER` and the outcome printed. A fault that reproduces
//! here reproduces in a second rather than a replayed game.

use std::collections::BTreeMap;
use std::error::Error;

use vizier_core::{ActorId, ClientCommandId, PlayerId};
use vizier_magic::{
    CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicEngineRecord,
};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, player] = args.as_slice() else {
        return Err("usage: replay_fault STATE.pb PLAYER".into());
    };
    let player = PlayerId(player.parse()?);
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/supported-playtest.vzc"
    )))?;
    let state = vizier_magic_wire::decode_snapshot_bytes(&std::fs::read(path)?, &pack)
        .map_err(|error| format!("{error:?}"))?;
    let revision = state.revision();
    let mut engine = MagicEngine::from_serialization_record(
        pack,
        MagicEngineRecord {
            initial_state: state.clone(),
            journal_base_state: None,
            state,
            idempotency: BTreeMap::new(),
            batches: Vec::new(),
            had_committed_batch: false,
            last_priority_grant_cause: vizier_magic::PriorityGrantCause::TurnBoundary,
            in_flight: None,
            boundary_work: None,
            work_budget: vizier_magic::DEFAULT_WORK_BUDGET,
        },
    )
    .map_err(|error| format!("{error:?}"))?;
    let view = engine.project(player);
    println!(
        "turn {} {:?}/{:?}, priority {:?}",
        view.turn.ordinal, view.turn.phase, view.turn.step, view.priority.holder
    );
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: revision,
        origin: CommandOrigin::Player,
    };
    let outcome = engine.submit(meta, MagicCommand::PassPriority);
    println!("{outcome:?}");
    Ok(())
}
