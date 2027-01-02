//! The rule of a static ability about how often abilities trigger.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{ArtifactError, Decoder, Encoder, decode_id, encode_id, unknown};
use crate::{
    TargetPredicateInput, TriggerCause, TriggerCauseEvent, TriggerRuleDefinition,
    TriggerRuleEffect, TriggerRuleFilter,
};

pub(super) fn encode(
    encoder: &mut Encoder,
    rule: &TriggerRuleDefinition,
) -> Result<(), ArtifactError> {
    // No printed rule stops a room ability from triggering.
    encoder.u8(match (rule.effect, rule.own_rooms) {
        (TriggerRuleEffect::AdditionalTime, false) => 1,
        (TriggerRuleEffect::DoesNotTrigger, false) => 2,
        (TriggerRuleEffect::AdditionalTime, true) => 3,
        (TriggerRuleEffect::DoesNotTrigger, true) => return Err(ArtifactError::InvalidReference),
    });
    encoder.option(rule.abilities.as_ref(), encode_filter)?;
    encoder.option(rule.cause.as_ref(), |encoder, cause| {
        encoder.u8(match cause.event {
            TriggerCauseEvent::Enters => 1,
            TriggerCauseEvent::Dies => 2,
            TriggerCauseEvent::LeavesBattlefield => 3,
            TriggerCauseEvent::Attacks => 4,
            TriggerCauseEvent::CastsOrCopies => 5,
            TriggerCauseEvent::TurnsFaceUp => 6,
            TriggerCauseEvent::Draws => 7,
            TriggerCauseEvent::ControllerGainsLife => 8,
        });
        encoder.option(cause.object.as_ref(), encode_filter)
    })
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<TriggerRuleDefinition, ArtifactError> {
    let (effect, own_rooms) = match decoder.u8()? {
        1 => (TriggerRuleEffect::AdditionalTime, false),
        2 => (TriggerRuleEffect::DoesNotTrigger, false),
        3 => (TriggerRuleEffect::AdditionalTime, true),
        tag => return Err(unknown("trigger rule effect", tag)),
    };
    let abilities = decoder.option(decode_filter)?;
    let cause = decoder.option(|decoder| {
        let event = match decoder.u8()? {
            1 => TriggerCauseEvent::Enters,
            2 => TriggerCauseEvent::Dies,
            3 => TriggerCauseEvent::LeavesBattlefield,
            4 => TriggerCauseEvent::Attacks,
            5 => TriggerCauseEvent::CastsOrCopies,
            6 => TriggerCauseEvent::TurnsFaceUp,
            7 => TriggerCauseEvent::Draws,
            8 => TriggerCauseEvent::ControllerGainsLife,
            tag => return Err(unknown("trigger cause event", tag)),
        };
        Ok(TriggerCause {
            event,
            object: decoder.option(decode_filter)?,
        })
    })?;
    Ok(TriggerRuleDefinition {
        abilities,
        own_rooms,
        cause,
        effect,
    })
}

fn encode_filter(encoder: &mut Encoder, filter: &TriggerRuleFilter) -> Result<(), ArtifactError> {
    vizier_content_codec::encode_predicate(encoder, &filter.predicate)?;
    encoder.len(filter.inputs.len())?;
    for input in &filter.inputs {
        match input {
            TargetPredicateInput::Controller => encoder.u8(1),
            TargetPredicateInput::Subtype(subtype) => {
                encoder.u8(2);
                encode_id(encoder, *subtype);
            }
            TargetPredicateInput::Source => encoder.u8(3),
            // A rule about triggered abilities reads no computed value.
            TargetPredicateInput::ChosenX
            | TargetPredicateInput::Counted { .. }
            | TargetPredicateInput::EventPlayer
            | TargetPredicateInput::SourceSuccessor
            | TargetPredicateInput::EventSuccessor
            | TargetPredicateInput::DefendingPlayer
            | TargetPredicateInput::ActivePlayer
            | TargetPredicateInput::EventObject(_)
            | TargetPredicateInput::ControllerGraveyardSize
            | TargetPredicateInput::SourceTimesKicked
            | TargetPredicateInput::ScaledX { .. }
            | TargetPredicateInput::EventAmount => {
                return Err(ArtifactError::InvalidReference);
            }
        }
    }
    Ok(())
}

fn decode_filter(decoder: &mut Decoder<'_>) -> Result<TriggerRuleFilter, ArtifactError> {
    Ok(TriggerRuleFilter {
        predicate: vizier_content_codec::decode_predicate(decoder)?,
        inputs: decoder.vec(|decoder| match decoder.u8()? {
            1 => Ok(TargetPredicateInput::Controller),
            2 => Ok(TargetPredicateInput::Subtype(decode_id(decoder)?)),
            3 => Ok(TargetPredicateInput::Source),
            tag => Err(unknown("trigger rule input", tag)),
        })?,
    })
}
