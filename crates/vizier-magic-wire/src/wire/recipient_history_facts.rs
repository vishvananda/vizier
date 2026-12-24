//! Compact checkpoint facts; primitive deltas use the observation codec.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_core::PlayerId;
use vizier_magic::recipient::history::{HistoryFlowHandle, HistoryTurnHandle, StreamHistoryFact};
use vizier_magic::state::{HistoryFact, HistoryFactKind, HistorySpan, PlayerTally};
use vizier_protocol::vizier::recipient::v1 as wire;

use super::super::history_move::{decode_history_move, encode_history_move};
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
            HistoryFactKind::Happened { object, happening } => {
                Kind::Happened(wire::HistoryHappening {
                    object: Some(encode_reference(*object)),
                    happening: happening.code(),
                })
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
            HistoryFactKind::LifeGained { player, amount } => {
                Kind::LifeGained(wire::HistoryLifeGain {
                    player: player.0,
                    amount: amount.get(),
                })
            }
            HistoryFactKind::Tallied {
                player,
                tally,
                amount,
            } => Kind::Tallied(wire::HistoryPlayerTally {
                player: player.0,
                tally: u32::from(tally.tag()),
                amount: amount.get(),
            }),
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
            HistoryFactKind::Paired {
                act,
                actor,
                object,
                actor_face,
                object_face,
            } => Kind::Paired(wire::HistoryPaired {
                act: u32::from(act.tag()),
                actor: Some(encode_reference(*actor)),
                object: Some(encode_reference(*object)),
                actor_face: Some(encode_history_move(actor_face)),
                object_face: Some(encode_history_move(object_face)),
            }),
            HistoryFactKind::Moved { object, change } => Kind::Moved(wire::HistoryMoved {
                object: object.map(encode_reference),
                change: Some(encode_history_move(change)),
            }),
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
            Kind::LifeGainedPlayer(_) => {
                return Err(Error::InvalidField("fact.life_gained_player"));
            }
            Kind::LifeGained(gain) => {
                if gain.amount <= 0 {
                    return Err(Error::InvalidField("fact.life_gained.amount"));
                }
                HistoryFactKind::LifeGained {
                    player: PlayerId(gain.player),
                    amount: gain.amount.into(),
                }
            }
            Kind::Tallied(value) => {
                if value.amount <= 0 {
                    return Err(Error::InvalidField("fact.tallied.amount"));
                }
                HistoryFactKind::Tallied {
                    player: PlayerId(value.player),
                    tally: PlayerTally::from_tag(value.tally)
                        .ok_or(Error::InvalidField("fact.tallied.tally"))?,
                    amount: value.amount.into(),
                }
            }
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
            Kind::Happened(value) => HistoryFactKind::Happened {
                object: decode_reference(required(value.object, "happened.object")?)?,
                happening: vizier_magic::state::Happening::from_code(value.happening)
                    .ok_or(Error::InvalidField("history.happened.happening"))?,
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
            Kind::Paired(value) => {
                let pair = super::values::decode_pair(value)?;
                HistoryFactKind::Paired {
                    act: pair.0,
                    actor: pair.1,
                    object: pair.2,
                    actor_face: pair.3,
                    object_face: pair.4,
                }
            }
            Kind::Moved(value) => HistoryFactKind::Moved {
                object: value.object.map(decode_reference).transpose()?,
                change: decode_history_move(required(value.change, "moved.change")?)
                    .map_err(Error::InvalidField)?,
            },
        },
    })
}
