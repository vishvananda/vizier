//! Compact checkpoint facts; primitive deltas use the observation codec.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_core::PlayerId;
use vizier_magic::recipient::history::{HistoryFlowHandle, HistoryTurnHandle, StreamHistoryFact};
use vizier_magic::state::{HistoryFact, HistoryFactKind, HistorySpan};
use vizier_protocol::vizier::recipient::v1 as wire;

use super::values::{
    decode_damage, decode_recipient, decode_reference, decode_tap, encode_damage, encode_recipient,
    encode_reference, encode_tap,
};
use super::{Error, Result, required};

pub(super) fn encode(value: &StreamHistoryFact) -> wire::HistoryFact {
    use wire::history_fact::Kind;
    wire::HistoryFact {
        flow: value.flow.0,
        turn: value.turn.0,
        span: match value.span {
            HistorySpan::Turn => wire::HistorySpan::Turn,
            HistorySpan::Game => wire::HistorySpan::Game,
        } as i32,
        kind: Some(match &value.kind {
            HistoryFactKind::NonlandPermanentLeft => Kind::NonlandPermanentLeft(true),
            HistoryFactKind::SpellWarped => Kind::SpellWarped(true),
            HistoryFactKind::Damage {
                source,
                source_types,
                recipient_types,
                recipient,
                amount,
            } => Kind::Damage(encode_damage(
                *source,
                *source_types,
                *recipient_types,
                recipient,
                *amount,
            )),
            HistoryFactKind::DamagedThisGame { source, recipient } => {
                Kind::DamagedThisGame(wire::HistoryDamagedThisGame {
                    source: Some(encode_reference(*source)),
                    recipient: Some(encode_recipient(recipient)),
                })
            }
            HistoryFactKind::PermanentAcquired {
                permanent,
                controller,
            } => Kind::PermanentAcquired(wire::HistoryControlAcquisition {
                permanent: Some(encode_reference(*permanent)),
                controller: controller.0,
            }),
            HistoryFactKind::FriendlyTargeted { object } => {
                Kind::FriendlyTargeted(encode_reference(*object))
            }
            HistoryFactKind::Died { creature, arrivals } => Kind::Died(wire::HistoryDeath {
                snapshot: Some(encode_reference(*creature)),
                arrivals: arrivals.iter().copied().map(encode_reference).collect(),
            }),
            HistoryFactKind::Drew {
                player,
                card,
                ordinal,
            } => Kind::Drew(wire::HistoryDrawFact {
                player: player.0,
                card: card.map(encode_reference),
                ordinal: *ordinal,
            }),
            HistoryFactKind::TappedForAbility { permanent, source } => {
                Kind::Tapped(encode_tap(*permanent, *source))
            }
            HistoryFactKind::LifeGained { player } => Kind::LifeGainedPlayer(player.0),
            HistoryFactKind::PermanentLeft { controller } => {
                Kind::PermanentLeftController(controller.0)
            }
            HistoryFactKind::NonlandPermanentEntered { controller } => {
                Kind::NonlandPermanentEnteredController(controller.0)
            }
            HistoryFactKind::Discarded { player, card } => {
                Kind::Discarded(wire::HistoryDiscarded {
                    player: player.0,
                    card: Some(encode_reference(*card)),
                })
            }
            HistoryFactKind::TurnEnded { player } => Kind::TurnEndedPlayer(player.0),
        }),
    }
}

pub(super) fn decode(value: wire::HistoryFact) -> Result<StreamHistoryFact> {
    use wire::history_fact::Kind;
    Ok(HistoryFact {
        flow: HistoryFlowHandle(value.flow),
        turn: HistoryTurnHandle(value.turn),
        span: match wire::HistorySpan::try_from(value.span) {
            Ok(wire::HistorySpan::Turn) => HistorySpan::Turn,
            Ok(wire::HistorySpan::Game) => HistorySpan::Game,
            Ok(wire::HistorySpan::Unspecified) | Err(_) => {
                return Err(Error::InvalidField("fact.span"));
            }
        },
        kind: match required(value.kind, "fact.kind")? {
            Kind::NonlandPermanentLeft(true) => HistoryFactKind::NonlandPermanentLeft,
            Kind::SpellWarped(true) => HistoryFactKind::SpellWarped,
            Kind::NonlandPermanentLeft(false) | Kind::SpellWarped(false) => {
                return Err(Error::InvalidField("history.unit"));
            }
            Kind::Damage(value) => {
                let damage = decode_damage(value)?;
                HistoryFactKind::Damage {
                    source: damage.source,
                    source_types: damage.source_types,
                    recipient_types: damage.recipient_types,
                    recipient: damage.recipient,
                    amount: damage.amount,
                }
            }
            Kind::DamagedThisGame(value) => HistoryFactKind::DamagedThisGame {
                source: decode_reference(required(value.source, "damaged.source")?)?,
                recipient: decode_recipient(required(value.recipient, "damaged.recipient")?)?,
            },
            Kind::LifeGainedPlayer(player) => HistoryFactKind::LifeGained {
                player: PlayerId(player),
            },
            Kind::PermanentLeftController(controller) => HistoryFactKind::PermanentLeft {
                controller: PlayerId(controller),
            },
            Kind::NonlandPermanentEnteredController(controller) => {
                HistoryFactKind::NonlandPermanentEntered {
                    controller: PlayerId(controller),
                }
            }
            Kind::PermanentAcquired(receipt) => HistoryFactKind::PermanentAcquired {
                permanent: decode_reference(required(
                    receipt.permanent,
                    "permanent_acquired.permanent",
                )?)?,
                controller: PlayerId(receipt.controller),
            },
            Kind::FriendlyTargeted(value) => HistoryFactKind::FriendlyTargeted {
                object: decode_reference(value)?,
            },
            Kind::Died(value) => HistoryFactKind::Died {
                creature: decode_reference(required(value.snapshot, "died.snapshot")?)?,
                arrivals: value
                    .arrivals
                    .into_iter()
                    .map(decode_reference)
                    .collect::<Result<_>>()?,
            },
            Kind::Drew(value) => HistoryFactKind::Drew {
                player: PlayerId(value.player),
                card: value.card.map(decode_reference).transpose()?,
                ordinal: value.ordinal,
            },
            Kind::Tapped(value) => {
                let (permanent, source) = decode_tap(value)?;
                HistoryFactKind::TappedForAbility { permanent, source }
            }
            Kind::Discarded(value) => HistoryFactKind::Discarded {
                player: PlayerId(value.player),
                card: decode_reference(required(value.card, "discarded.card")?)?,
            },
            Kind::TurnEndedPlayer(player) => HistoryFactKind::TurnEnded {
                player: PlayerId(player),
            },
        },
    })
}
