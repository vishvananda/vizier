//! Check the live instruction for a chosen card that resumes a priority pass.
use crate::{InFlightSubject, MagicCommand, MagicEngine, MagicEngineRecord};
use vizier_core::ObjectId;

#[derive(Clone, Copy)]
pub(super) enum ElectedPlay {
    Cast(ObjectId),
    Land(ObjectId),
}

pub(super) fn elected_play(record: &MagicEngineRecord) -> Option<ElectedPlay> {
    let cursor = record.in_flight.as_ref()?;
    let stored = record
        .idempotency
        .get(&(cursor.meta.actor, cursor.meta.command_id))?;
    if !matches!(stored.command, MagicCommand::PassPriority) {
        return None;
    }
    if let InFlightSubject::Cast(card) = cursor.subject {
        return Some(ElectedPlay::Cast(card));
    }
    if let InFlightSubject::PlayLand(card) = cursor.subject {
        return Some(ElectedPlay::Land(card));
    }
    None
}

pub(super) fn validate(
    engine: &MagicEngine,
    play: Option<ElectedPlay>,
) -> Result<(), super::WireError> {
    let source = match play {
        None => return Ok(()),
        Some(ElectedPlay::Cast(card)) => engine
            .madness_cast_instruction_source(card)
            .or_else(|| engine.controlled_spell_cast_instruction_source(card))
            .or_else(|| engine.controlled_land_play_instruction_source(card))
            .or_else(|| engine.evaluated_cast_instruction_source(card)),
        Some(ElectedPlay::Land(card)) => engine.controlled_land_play_instruction_source(card),
    };
    source.map(|_| ()).ok_or_else(|| {
        super::WireError::new(
            super::WireErrorKind::InvalidInFlight,
            "checkpoint.play_instruction",
        )
    })
}
