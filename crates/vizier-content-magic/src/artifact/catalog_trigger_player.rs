//! Stable trigger player tags, including unknown-tag refusal.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{ArtifactError, Decoder, Encoder, unknown};

pub(super) fn encode_trigger_player(encoder: &mut Encoder, player: crate::TriggerPlayer) {
    match player {
        crate::TriggerPlayer::AbilityController => encoder.u8(1),
        crate::TriggerPlayer::OpponentOfAbilityController => encoder.u8(8),
        crate::TriggerPlayer::FirstWillingOpponent => encoder.u8(9),
        crate::TriggerPlayer::SubjectController => encoder.u8(2),
        crate::TriggerPlayer::EventActor => encoder.u8(10),
        crate::TriggerPlayer::ActivePlayer => encoder.u8(3),
        crate::TriggerPlayer::AnyPlayer => encoder.u8(6),
        crate::TriggerPlayer::DefendingPlayer => encoder.u8(7),
        crate::TriggerPlayer::TargetOwner { target_group } => {
            encoder.u8(4);
            encoder.u16(target_group);
        }
        crate::TriggerPlayer::TargetPlayer { target_group } => {
            encoder.u8(5);
            encoder.u16(target_group);
        }
    }
}

pub(super) fn decode_trigger_player(
    decoder: &mut Decoder<'_>,
) -> Result<crate::TriggerPlayer, ArtifactError> {
    match decoder.u8()? {
        1 => Ok(crate::TriggerPlayer::AbilityController),
        8 => Ok(crate::TriggerPlayer::OpponentOfAbilityController),
        9 => Ok(crate::TriggerPlayer::FirstWillingOpponent),
        2 => Ok(crate::TriggerPlayer::SubjectController),
        10 => Ok(crate::TriggerPlayer::EventActor),
        3 => Ok(crate::TriggerPlayer::ActivePlayer),
        7 => Ok(crate::TriggerPlayer::DefendingPlayer),
        4 => Ok(crate::TriggerPlayer::TargetOwner {
            target_group: decoder.u16()?,
        }),
        5 => Ok(crate::TriggerPlayer::TargetPlayer {
            target_group: decoder.u16()?,
        }),
        6 => Ok(crate::TriggerPlayer::AnyPlayer),
        tag => Err(unknown("resolution player", tag)),
    }
}
