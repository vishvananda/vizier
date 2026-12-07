//! Private diagnostic codec: these object IDs are never public viewer handles.
use prost::Message;
use std::error::Error;
use vizier_core::ObjectId;
use vizier_magic::{MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_protocol::vizier::mtg::v2;

pub const CODEC: &str = "discovery-object-id-v1";

pub fn encode(command: &MagicCommand) -> Result<Vec<u8>, Box<dyn Error>> {
    vizier_magic_wire::encode_command(command, |id| {
        Some(u64::from(id.slot) | (u64::from(id.generation) << 32))
    })
    .map(|message| message.encode_to_vec())
    .map_err(|error| format!("command: {error:?}").into())
}

pub fn decode(bytes: &[u8]) -> Result<MagicCommand, Box<dyn Error>> {
    let message = v2::MagicCommand::decode(bytes)?;
    vizier_magic_wire::decode_command(
        message,
        |handle| {
            ObjectId::try_from_parts(
                u32::try_from(handle & 0xffff_ffff).ok()?,
                u32::try_from(handle >> 32).ok()?,
            )
            .ok()
        },
        &[],
    )
    .map_err(|error| format!("command: {error:?}").into())
}

pub fn submit(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
    work: u32,
) -> MagicOutcome {
    if let Err(error) = engine.set_work_budget(work) {
        return MagicOutcome::Faulted(error);
    }
    // Unlike submit(), one tracked submission never drains an unbounded yield loop.
    engine.submit_tracked(meta, command).outcome
}

pub fn accepted(outcome: &MagicOutcome) -> bool {
    match outcome {
        MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_) | MagicOutcome::WorkYield(_) => false,
        MagicOutcome::Committed(_)
        | MagicOutcome::DecisionAborted
        | MagicOutcome::SuspendedValueChoice(_)
        | MagicOutcome::SuspendedVariables(_)
        | MagicOutcome::SuspendedModes(_)
        | MagicOutcome::Suspended(_)
        | MagicOutcome::SuspendedObjectChoice(_)
        | MagicOutcome::SuspendedTapState(_)
        | MagicOutcome::SuspendedBasicLandType(_)
        | MagicOutcome::SuspendedTextWord(_)
        | MagicOutcome::SuspendedManaAbility(_)
        | MagicOutcome::SuspendedDamageOrder(_)
        | MagicOutcome::SuspendedReplacement(_)
        | MagicOutcome::SuspendedObjectGroup(_)
        | MagicOutcome::SuspendedProliferate(_)
        | MagicOutcome::SuspendedVenture(_)
        | MagicOutcome::SuspendedComponent(_)
        | MagicOutcome::SuspendedDiscardPlacement(_)
        | MagicOutcome::SuspendedPayment(_) => true,
    }
}
