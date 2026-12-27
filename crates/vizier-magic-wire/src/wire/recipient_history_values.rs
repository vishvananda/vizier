//! Shared history value domains. The native fold owns semantic validation.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_core::PlayerId;
use vizier_magic::recipient::history::{
    HistoryCapabilities, HistoryFlowBaseline, HistoryFlowHandle, HistoryReference,
    HistorySnapshotHandle, HistoryStart, HistoryTurnHandle, HistoryUnknown, MAX_HISTORY_PLAYERS,
};
use vizier_magic::state::{GameInt, HistoryRecipient, RulesHistoryFamily};
use vizier_protocol::vizier::recipient::v1 as wire;

use super::super::history_move::decode_history_move;
use super::{Error, Result, required};

pub(super) fn family_tag(index: usize) -> u32 {
    match RulesHistoryFamily::ALL[index] {
        RulesHistoryFamily::Damage => 1,
        RulesHistoryFamily::DamagedThisGame => 2,
        RulesHistoryFamily::Died => 3,
        RulesHistoryFamily::Drew => 4,
        RulesHistoryFamily::TappedForAbility => 5,
        RulesHistoryFamily::TurnEnded => 6,
        RulesHistoryFamily::PermanentLeft => 7,
        RulesHistoryFamily::LifeGained => 10,
        RulesHistoryFamily::Discarded => 8,
        RulesHistoryFamily::NonlandLeftOrWarped => 9,
        RulesHistoryFamily::NonlandPermanentEntered => 11,
        RulesHistoryFamily::FriendlyTargeted => 12,
        RulesHistoryFamily::PermanentAcquired => 13,
        RulesHistoryFamily::PlayerTally => 14,
        RulesHistoryFamily::Moved => 15,
        RulesHistoryFamily::Happened => 16,
        RulesHistoryFamily::Paired => 17,
    }
}

pub(super) fn encode_baseline(value: &HistoryFlowBaseline) -> wire::HistoryBaseline {
    wire::HistoryBaseline {
        flow: value.flow.0,
        turn: value.turn.0,
        players: value.players.iter().map(|player| player.0).collect(),
        capabilities: value.capabilities.bits(),
        start: match value.start {
            HistoryStart::Game => wire::HistoryStart::Game,
            HistoryStart::Turn => wire::HistoryStart::Turn,
            HistoryStart::Unknown(HistoryUnknown::AbsentBaseline) => {
                wire::HistoryStart::AbsentBaseline
            }
            HistoryStart::Unknown(HistoryUnknown::MissingSegment) => {
                wire::HistoryStart::MissingSegment
            }
            // A validated fold never has this baseline; unsupported evidence
            // is a capability per family, not a missing timeline baseline.
            HistoryStart::Unknown(HistoryUnknown::UnsupportedEvidence) => {
                wire::HistoryStart::Unspecified
            }
        } as i32,
    }
}

pub(super) fn decode_baseline(value: wire::HistoryBaseline) -> Result<HistoryFlowBaseline> {
    if value.players.len() > MAX_HISTORY_PLAYERS {
        return Err(Error::TooLarge);
    }
    Ok(HistoryFlowBaseline {
        flow: HistoryFlowHandle(value.flow),
        turn: HistoryTurnHandle(value.turn),
        players: value.players.into_iter().map(PlayerId).collect(),
        capabilities: HistoryCapabilities::from_bits(value.capabilities).map_err(Error::History)?,
        start: match wire::HistoryStart::try_from(value.start) {
            Ok(wire::HistoryStart::Game) => HistoryStart::Game,
            Ok(wire::HistoryStart::Turn) => HistoryStart::Turn,
            Ok(wire::HistoryStart::AbsentBaseline) => {
                HistoryStart::Unknown(HistoryUnknown::AbsentBaseline)
            }
            Ok(wire::HistoryStart::MissingSegment) => {
                HistoryStart::Unknown(HistoryUnknown::MissingSegment)
            }
            Ok(wire::HistoryStart::Unspecified) | Err(_) => {
                return Err(Error::InvalidField("start"));
            }
        },
    })
}

pub(super) fn encode_reference(value: HistoryReference) -> wire::HistoryReference {
    use wire::history_reference::Kind;
    wire::HistoryReference {
        kind: Some(match value {
            HistoryReference::Present(handle) => Kind::Present(handle),
            HistoryReference::Snapshot(handle) => Kind::Snapshot(handle.0),
        }),
    }
}

pub(super) fn decode_reference(value: wire::HistoryReference) -> Result<HistoryReference> {
    use wire::history_reference::Kind;
    match required(value.kind, "reference.kind")? {
        Kind::Present(0) | Kind::Snapshot(0) => Err(Error::InvalidField("reference")),
        Kind::Present(handle) => Ok(HistoryReference::Present(handle)),
        Kind::Snapshot(handle) => Ok(HistoryReference::Snapshot(HistorySnapshotHandle(handle))),
    }
}

type Pair = (
    vizier_rules::PairAct,
    HistoryReference,
    HistoryReference,
    std::sync::Arc<vizier_magic::state::HistoryMove>,
    std::sync::Arc<vizier_magic::state::HistoryMove>,
);

pub(super) fn decode_pair(value: wire::HistoryPaired) -> Result<Pair> {
    let face = |change: Option<vizier_protocol::vizier::mtg::v2::HistoryMove>| {
        decode_history_move(required(change, "paired.face")?).map_err(Error::InvalidField)
    };
    Ok((
        u8::try_from(value.act)
            .ok()
            .and_then(vizier_rules::PairAct::from_tag)
            .ok_or(Error::InvalidField("paired.act"))?,
        decode_reference(required(value.actor, "paired.actor")?)?,
        decode_reference(required(value.object, "paired.object")?)?,
        face(value.actor_face)?,
        face(value.object_face)?,
    ))
}

pub(super) fn encode_recipient(
    value: &HistoryRecipient<HistoryReference>,
) -> wire::HistoryRecipient {
    use wire::history_recipient::Kind;
    wire::HistoryRecipient {
        kind: Some(match value {
            HistoryRecipient::Player(player) => Kind::Player(player.0),
            HistoryRecipient::Object(reference) => Kind::Object(encode_reference(*reference)),
        }),
    }
}

pub(super) fn decode_recipient(
    value: wire::HistoryRecipient,
) -> Result<HistoryRecipient<HistoryReference>> {
    use wire::history_recipient::Kind;
    match required(value.kind, "recipient.kind")? {
        Kind::Player(player) => Ok(HistoryRecipient::Player(PlayerId(player))),
        Kind::Object(reference) => Ok(HistoryRecipient::Object(decode_reference(reference)?)),
    }
}

pub(super) fn encode_damage(
    source: Option<HistoryReference>,
    source_types: u8,
    recipient_types: u8,
    recipient: &HistoryRecipient<HistoryReference>,
    amount: GameInt,
) -> wire::HistoryDamage {
    wire::HistoryDamage {
        source: source.map(encode_reference),
        source_types: u32::from(source_types),
        recipient_types: u32::from(recipient_types),
        recipient: Some(encode_recipient(recipient)),
        amount: amount.get(),
    }
}

pub(super) struct Damage {
    pub source: Option<HistoryReference>,
    pub source_types: u8,
    pub recipient_types: u8,
    pub recipient: HistoryRecipient<HistoryReference>,
    pub amount: GameInt,
}

pub(super) fn decode_damage(value: wire::HistoryDamage) -> Result<Damage> {
    Ok(Damage {
        source: value.source.map(decode_reference).transpose()?,
        source_types: u8::try_from(value.source_types)
            .map_err(|_| Error::InvalidField("source_types"))?,
        recipient_types: u8::try_from(value.recipient_types)
            .map_err(|_| Error::InvalidField("recipient_types"))?,
        recipient: decode_recipient(required(value.recipient, "damage.recipient")?)?,
        amount: GameInt::new(value.amount),
    })
}

pub(super) fn encode_tap(
    permanent: Option<HistoryReference>,
    source: HistoryReference,
) -> wire::HistoryTap {
    wire::HistoryTap {
        permanent: permanent.map(encode_reference),
        source: Some(encode_reference(source)),
    }
}

pub(super) fn decode_tap(
    value: wire::HistoryTap,
) -> Result<(Option<HistoryReference>, HistoryReference)> {
    Ok((
        value.permanent.map(decode_reference).transpose()?,
        decode_reference(required(value.source, "tap.source")?)?,
    ))
}
