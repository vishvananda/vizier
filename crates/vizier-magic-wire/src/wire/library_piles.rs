//! Checked progress shared by the authoritative and recipient-local pile codecs.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    WireError, decode_object_id, decode_player, encode_object_id, encode_player, required,
};
use crate::state::{PublicLibraryPilePhase as Phase, PublicLibraryPileRequest};
use vizier_core::PlayerId;
use vizier_protocol::vizier::mtg::{private::v2 as private, v2 as mtg};
use vizier_rules::library_pile_action::MAX_CARDS;

use mtg::library_pile_progress::Phase as WirePhase;

pub(super) fn encode_progress(progress: Phase) -> mtg::LibraryPileProgress {
    let (phase, opponent, first, choose_second) = match progress {
        Phase::Reveal => (WirePhase::Reveal, None, None, None),
        Phase::Nominate { first } => (WirePhase::Nominate, None, first, None),
        Phase::Partition { opponent } => (WirePhase::Partition, opponent, None, None),
        Phase::Choose { opponent, first } => (WirePhase::Choose, Some(opponent), Some(first), None),
        Phase::OrderGraveyard {
            opponent,
            first,
            choose_second,
        } => (
            WirePhase::OrderGraveyard,
            Some(opponent),
            Some(first),
            Some(choose_second),
        ),
    };
    mtg::LibraryPileProgress {
        phase: phase.into(),
        opponent: opponent.map(|player| player.0),
        first: first.map(u32::from),
        choose_second,
    }
}

pub(super) fn decode_progress(
    value: mtg::LibraryPileProgress,
    len: usize,
    maximum: u16,
) -> Result<Phase, WireError> {
    let error = || super::evaluation::invalid();
    if maximum == 0 || maximum > MAX_CARDS || len > usize::from(maximum) {
        return Err(error());
    }
    let phase = WirePhase::try_from(value.phase).map_err(|_| error())?;
    let opponent = value.opponent.map(PlayerId);
    let first = value
        .first
        .map(|bits| {
            u8::try_from(bits)
                .ok()
                .filter(|bits| *bits < (1 << len))
                .ok_or_else(error)
        })
        .transpose()?;
    if len == 0 && phase != WirePhase::Reveal {
        return Err(error());
    }
    match (phase, opponent, first, value.choose_second) {
        (WirePhase::Reveal, None, None, None) if len == 0 => Ok(Phase::Reveal),
        (WirePhase::Nominate, None, first, None) => Ok(Phase::Nominate { first }),
        (WirePhase::Partition, opponent, None, None) => Ok(Phase::Partition { opponent }),
        (WirePhase::Choose, Some(opponent), Some(first), None) => {
            Ok(Phase::Choose { opponent, first })
        }
        (WirePhase::OrderGraveyard, Some(opponent), Some(first), Some(choose_second)) => {
            Ok(Phase::OrderGraveyard {
                opponent,
                first,
                choose_second,
            })
        }
        (
            WirePhase::Unspecified
            | WirePhase::Reveal
            | WirePhase::Nominate
            | WirePhase::Partition
            | WirePhase::Choose
            | WirePhase::OrderGraveyard,
            _,
            _,
            _,
        ) => Err(error()),
    }
}

pub(super) fn encode_request(
    value: &PublicLibraryPileRequest,
) -> private::EvaluationPublicLibraryPiles {
    private::EvaluationPublicLibraryPiles {
        controller: Some(encode_player(value.controller)),
        count: u32::from(value.count),
        opponent_separates: value.opponent_separates,
        window: value.window.iter().copied().map(encode_object_id).collect(),
        progress: Some(encode_progress(value.phase)),
    }
}

pub(super) fn decode_request(
    value: private::EvaluationPublicLibraryPiles,
) -> Result<PublicLibraryPileRequest, WireError> {
    let count = u16::try_from(value.count).map_err(|_| super::evaluation::invalid())?;
    let phase = decode_progress(
        required(value.progress, "evaluation.public_library_piles.progress")?,
        value.window.len(),
        count,
    )?;
    Ok(PublicLibraryPileRequest {
        controller: decode_player(required(
            value.controller,
            "evaluation.public_library_piles.controller",
        )?),
        count,
        opponent_separates: value.opponent_separates,
        window: value
            .window
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        phase,
    })
}
