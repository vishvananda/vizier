//! The rules history as a client sees it: the viewer's handles for objects
//! it was shown, cards for objects that have left.

#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_protocol::vizier::mtg::v2 as wire;

use super::history_move::{decode_history_move, decode_pair_face, encode_history_move};
use super::{WireError, decode_card_id, decode_player, encode_card_id, encode_player, required};
use crate::state::{HistoryFact, HistoryFactKind, HistoryRecipient, HistorySpan, PlayerTally};
use crate::{VisibleHistoryFact, VisibleHistoryObject};

pub(super) fn encode_visible_history_fact(value: &VisibleHistoryFact) -> wire::VisibleHistoryFact {
    use wire::visible_history_fact::Kind;
    wire::VisibleHistoryFact {
        turn: value.turn,
        of_game: value.span == HistorySpan::Game,
        kind: Some(match &value.kind {
            HistoryFactKind::NonlandPermanentLeft => Kind::NonlandPermanentLeft(true),
            HistoryFactKind::SpellWarped => Kind::SpellWarped(true),
            HistoryFactKind::Damage {
                source,
                source_types,
                recipient_types,
                recipient,
                amount,
            } => Kind::Damage(wire::VisibleHistoryDamage {
                source: source.as_ref().map(encode_object),
                source_types: u32::from(*source_types),
                recipient_types: u32::from(*recipient_types),
                recipient: Some(encode_recipient(recipient)),
                amount: amount.get(),
            }),
            HistoryFactKind::DamagedThisGame { source, recipient } => {
                Kind::DamagedThisGame(wire::VisibleHistoryDamagedThisGame {
                    source: Some(encode_object(source)),
                    recipient: Some(encode_recipient(recipient)),
                })
            }
            HistoryFactKind::PermanentAcquired {
                permanent,
                controller,
            } => Kind::PermanentAcquired(wire::VisibleHistoryControlAcquisition {
                permanent: Some(encode_object(permanent)),
                controller: Some(encode_player(*controller)),
            }),
            HistoryFactKind::FriendlyTargeted { object } => {
                Kind::FriendlyTargeted(encode_object(object))
            }
            HistoryFactKind::Happened { object, happening } => {
                Kind::Happened(wire::VisibleHistoryHappening {
                    object: Some(encode_object(object)),
                    happening: happening.code(),
                })
            }
            HistoryFactKind::Died { creature, arrivals } => Kind::Died(wire::VisibleHistoryDeath {
                creature: Some(encode_object(creature)),
                arrivals: arrivals.iter().map(encode_object).collect(),
            }),
            HistoryFactKind::Drew {
                player,
                card,
                ordinal,
            } => Kind::Drew(wire::VisibleHistoryDrew {
                player: Some(encode_player(*player)),
                card: card.as_ref().map(encode_object),
                ordinal: *ordinal,
            }),
            HistoryFactKind::TappedForAbility { permanent, source } => {
                Kind::TappedForAbility(wire::VisibleHistoryTapped {
                    permanent: permanent.as_ref().map(encode_object),
                    source: Some(encode_object(source)),
                })
            }
            HistoryFactKind::LifeGained { player, amount } => {
                Kind::LifeGained(wire::VisibleHistoryLifeGain {
                    player: Some(encode_player(*player)),
                    amount: amount.get(),
                })
            }
            HistoryFactKind::Tallied {
                player,
                tally,
                amount,
            } => Kind::Tallied(wire::VisibleHistoryPlayerTally {
                player: Some(encode_player(*player)),
                tally: u32::from(tally.tag()),
                amount: amount.get(),
            }),
            HistoryFactKind::PermanentLeft { controller } => {
                Kind::PermanentLeftController(encode_player(*controller))
            }
            HistoryFactKind::NonlandPermanentEntered { controller } => {
                Kind::NonlandPermanentEnteredController(encode_player(*controller))
            }
            HistoryFactKind::Discarded { player, card } => {
                Kind::Discarded(wire::VisibleHistoryDiscarded {
                    player: Some(encode_player(*player)),
                    card: Some(encode_object(card)),
                })
            }
            HistoryFactKind::TurnEnded { player } => Kind::TurnEnded(encode_player(*player)),
            HistoryFactKind::Paired {
                act,
                actor,
                object,
                actor_face,
                object_face,
            } => Kind::Paired(wire::VisibleHistoryPaired {
                act: u32::from(act.tag()),
                actor: Some(encode_object(actor)),
                object: Some(encode_object(object)),
                actor_face: Some(encode_history_move(actor_face)),
                object_face: Some(encode_history_move(object_face)),
            }),
            HistoryFactKind::Moved { object, change } => Kind::Moved(wire::VisibleHistoryMoved {
                object: object.as_ref().map(encode_object),
                change: Some(encode_history_move(change)),
            }),
        }),
    }
}

pub(super) fn decode_visible_history_fact(
    value: wire::VisibleHistoryFact,
) -> Result<VisibleHistoryFact, WireError> {
    use wire::visible_history_fact::Kind;
    let kind = match required(value.kind, "history.kind")? {
        Kind::NonlandPermanentLeft(true) => HistoryFactKind::NonlandPermanentLeft,
        Kind::SpellWarped(true) => HistoryFactKind::SpellWarped,
        Kind::NonlandPermanentLeft(false) | Kind::SpellWarped(false) => {
            return Err(WireError::new(
                crate::WireErrorKind::InvalidBits,
                "history.unit",
            ));
        }
        Kind::Damage(damage) => HistoryFactKind::Damage {
            source: damage.source.map(decode_object).transpose()?,
            source_types: u8::try_from(damage.source_types).map_err(|_| {
                WireError::new(
                    crate::WireErrorKind::InvalidBits,
                    "history.damage.source_types",
                )
            })?,
            recipient_types: u8::try_from(damage.recipient_types).map_err(|_| {
                WireError::new(
                    crate::WireErrorKind::InvalidBits,
                    "history.damage.recipient_types",
                )
            })?,
            recipient: decode_recipient(required(damage.recipient, "history.damage.recipient")?)?,
            amount: damage.amount.into(),
        },
        Kind::DamagedThisGame(damage) => HistoryFactKind::DamagedThisGame {
            source: decode_object(required(damage.source, "history.damaged_this_game.source")?)?,
            recipient: decode_recipient(required(
                damage.recipient,
                "history.damaged_this_game.recipient",
            )?)?,
        },
        Kind::LifeGainedPlayer(_) => {
            return Err(WireError::new(
                crate::WireErrorKind::InvalidEnum,
                "history.life_gained_player",
            ));
        }
        Kind::LifeGained(gain) => {
            if gain.amount <= 0 {
                return Err(WireError::new(
                    crate::WireErrorKind::InvalidBits,
                    "history.life_gained.amount",
                ));
            }
            HistoryFactKind::LifeGained {
                player: decode_player(required(gain.player, "history.life_gained.player")?),
                amount: gain.amount.into(),
            }
        }
        Kind::Tallied(value) => {
            if value.amount <= 0 {
                return Err(WireError::new(
                    crate::WireErrorKind::InvalidBits,
                    "history.tallied.amount",
                ));
            }
            HistoryFactKind::Tallied {
                player: decode_player(required(value.player, "history.tallied.player")?),
                tally: PlayerTally::from_tag(value.tally).ok_or_else(|| {
                    WireError::new(crate::WireErrorKind::InvalidEnum, "history.tallied.tally")
                })?,
                amount: value.amount.into(),
            }
        }
        Kind::PermanentLeftController(controller) => HistoryFactKind::PermanentLeft {
            controller: decode_player(controller),
        },
        Kind::NonlandPermanentEnteredController(controller) => {
            HistoryFactKind::NonlandPermanentEntered {
                controller: decode_player(controller),
            }
        }
        Kind::PermanentAcquired(receipt) => HistoryFactKind::PermanentAcquired {
            permanent: decode_object(required(
                receipt.permanent,
                "history.permanent_acquired.permanent",
            )?)?,
            controller: decode_player(required(
                receipt.controller,
                "history.permanent_acquired.controller",
            )?),
        },
        Kind::FriendlyTargeted(object) => HistoryFactKind::FriendlyTargeted {
            object: decode_object(object)?,
        },
        Kind::Happened(value) => HistoryFactKind::Happened {
            object: decode_object(required(value.object, "history.happened.object")?)?,
            happening: crate::wire::decode_happening(value.happening)?,
        },
        Kind::Died(death) => HistoryFactKind::Died {
            creature: decode_object(required(death.creature, "history.died.creature")?)?,
            arrivals: death
                .arrivals
                .into_iter()
                .map(decode_object)
                .collect::<Result<_, _>>()?,
        },
        Kind::Drew(drew) => HistoryFactKind::Drew {
            player: decode_player(required(drew.player, "history.drew.player")?),
            card: drew.card.map(decode_object).transpose()?,
            ordinal: drew.ordinal,
        },
        Kind::TappedForAbility(tapped) => HistoryFactKind::TappedForAbility {
            permanent: tapped.permanent.map(decode_object).transpose()?,
            source: decode_object(required(
                tapped.source,
                "history.tapped_for_ability.source",
            )?)?,
        },
        Kind::Discarded(value) => HistoryFactKind::Discarded {
            player: decode_player(required(value.player, "discarded.player")?),
            card: decode_object(required(value.card, "discarded.card")?)?,
        },
        Kind::TurnEnded(player) => HistoryFactKind::TurnEnded {
            player: decode_player(player),
        },
        Kind::Paired(paired) => {
            let face = |change: Option<wire::HistoryMove>| {
                decode_pair_face(required(change, "history.paired.face")?)
                    .map_err(|field| WireError::new(crate::WireErrorKind::InvalidBits, field))
            };
            HistoryFactKind::Paired {
                act: super::state::rules_history::decode_pair_act(paired.act)?,
                actor: decode_object(required(paired.actor, "history.paired.actor")?)?,
                object: decode_object(required(paired.object, "history.paired.object")?)?,
                actor_face: face(paired.actor_face)?,
                object_face: face(paired.object_face)?,
            }
        }
        Kind::Moved(moved) => HistoryFactKind::Moved {
            object: moved.object.map(decode_object).transpose()?,
            change: decode_history_move(required(moved.change, "history.moved.change")?)
                .map_err(|field| WireError::new(crate::WireErrorKind::InvalidBits, field))?,
        },
    };
    Ok(HistoryFact {
        flow: (),
        turn: value.turn,
        span: if value.of_game {
            HistorySpan::Game
        } else {
            HistorySpan::Turn
        },
        kind,
    })
}

fn encode_object(value: &VisibleHistoryObject) -> wire::VisibleHistoryObject {
    wire::VisibleHistoryObject {
        handle: value.handle,
        card: value.card.map(encode_card_id),
    }
}

fn decode_object(value: wire::VisibleHistoryObject) -> Result<VisibleHistoryObject, WireError> {
    Ok(VisibleHistoryObject {
        handle: value.handle,
        card: value
            .card
            .map(|card| decode_card_id(Some(card), "history.object.card"))
            .transpose()?,
    })
}

fn encode_recipient(
    value: &HistoryRecipient<VisibleHistoryObject>,
) -> wire::VisibleHistoryRecipient {
    use wire::visible_history_recipient::Kind;
    wire::VisibleHistoryRecipient {
        kind: Some(match value {
            HistoryRecipient::Player(player) => Kind::Player(encode_player(*player)),
            HistoryRecipient::Object(object) => Kind::Object(encode_object(object)),
        }),
    }
}

fn decode_recipient(
    value: wire::VisibleHistoryRecipient,
) -> Result<HistoryRecipient<VisibleHistoryObject>, WireError> {
    use wire::visible_history_recipient::Kind;
    Ok(match required(value.kind, "history.recipient.kind")? {
        Kind::Player(player) => HistoryRecipient::Player(decode_player(player)),
        Kind::Object(object) => HistoryRecipient::Object(decode_object(object)?),
    })
}
