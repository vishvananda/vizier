//! The rules history: what the rules read of a game's past.

#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    WireError, decode_entity, decode_player, encode_entity, encode_player, required, wire,
};
use crate::state::{
    HistoryFact, HistoryFactKind, HistoryRecipient, HistorySpan, PlayerTally, RulesHistory,
};
use crate::wire::history_move::{decode_history_move, decode_pair_face, encode_history_move};
use crate::wire::{decode_reference, decode_turn_id, encode_reference, encode_turn_id};

pub(crate) fn encode_rules_history(value: &RulesHistory) -> wire::RulesHistory {
    wire::RulesHistory {
        facts: value.facts.iter().map(encode_fact).collect(),
    }
}

pub(crate) fn decode_rules_history(value: wire::RulesHistory) -> Result<RulesHistory, WireError> {
    Ok(RulesHistory {
        facts: value
            .facts
            .into_iter()
            .map(decode_fact)
            .collect::<Result<Vec<_>, _>>()?
            .into(),
    })
}

pub(crate) fn encode_fact(value: &HistoryFact) -> wire::HistoryFact {
    use wire::history_fact::Kind;
    let HistoryFact {
        flow,
        turn,
        span,
        kind,
    } = value;
    wire::HistoryFact {
        flow: Some(encode_entity(*flow)),
        turn: Some(encode_turn_id(*turn)),
        span: match span {
            HistorySpan::Turn => wire::HistorySpan::Turn,
            HistorySpan::Game => wire::HistorySpan::Game,
        }
        .into(),
        kind: Some(match kind {
            HistoryFactKind::NonlandPermanentLeft => Kind::NonlandPermanentLeft(true),
            HistoryFactKind::SpellWarped => Kind::SpellWarped(true),
            HistoryFactKind::Damage {
                source,
                source_types,
                recipient_types,
                recipient,
                amount,
            } => Kind::Damage(wire::HistoryDamage {
                source: source.as_ref().map(encode_reference),
                source_types: u32::from(*source_types),
                recipient_types: u32::from(*recipient_types),
                recipient: Some(encode_recipient(recipient)),
                amount: amount.get(),
            }),
            HistoryFactKind::DamagedThisGame { source, recipient } => {
                Kind::DamagedThisGame(wire::HistoryDamagedThisGame {
                    source: Some(encode_reference(source)),
                    recipient: Some(encode_recipient(recipient)),
                })
            }
            HistoryFactKind::PermanentAcquired {
                permanent,
                controller,
            } => Kind::PermanentAcquired(wire::HistoryControlAcquisition {
                permanent: Some(encode_reference(permanent)),
                controller: Some(encode_player(*controller)),
            }),
            HistoryFactKind::FriendlyTargeted { object } => {
                Kind::FriendlyTargeted(encode_reference(object))
            }
            HistoryFactKind::Happened { object, happening } => {
                Kind::Happened(wire::HistoryHappening {
                    object: Some(encode_reference(object)),
                    happening: happening.code(),
                })
            }
            HistoryFactKind::Died { creature, arrivals } => Kind::Died(wire::HistoryDeath {
                creature: Some(encode_reference(creature)),
                arrivals: arrivals.iter().map(encode_reference).collect(),
            }),
            HistoryFactKind::Drew {
                player,
                card,
                ordinal,
            } => Kind::Drew(wire::HistoryDrew {
                player: Some(encode_player(*player)),
                card: card.as_ref().map(encode_reference),
                ordinal: *ordinal,
            }),
            HistoryFactKind::TappedForAbility { permanent, source } => {
                Kind::TappedForAbility(wire::HistoryTappedForAbility {
                    permanent: permanent.as_ref().map(encode_reference),
                    source: Some(encode_reference(source)),
                })
            }
            HistoryFactKind::LifeGained { player, amount } => {
                Kind::LifeGained(wire::HistoryLifeGain {
                    player: Some(encode_player(*player)),
                    amount: amount.get(),
                })
            }
            HistoryFactKind::Tallied {
                player,
                tally,
                amount,
            } => Kind::Tallied(wire::HistoryPlayerTally {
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
                Kind::Discarded(wire::HistoryDiscarded {
                    player: Some(encode_player(*player)),
                    card: Some(encode_reference(card)),
                })
            }
            HistoryFactKind::TurnEnded { player } => Kind::TurnEnded(encode_player(*player)),
            HistoryFactKind::Paired {
                act,
                actor,
                object,
                actor_face,
                object_face,
            } => Kind::Paired(wire::HistoryPaired {
                act: u32::from(act.tag()),
                actor: Some(encode_reference(actor)),
                object: Some(encode_reference(object)),
                actor_face: Some(encode_history_move(actor_face)),
                object_face: Some(encode_history_move(object_face)),
            }),
            HistoryFactKind::Moved { object, change } => Kind::Moved(wire::HistoryMoved {
                object: object.as_ref().map(encode_reference),
                change: Some(encode_history_move(change)),
            }),
        }),
    }
}

pub(crate) fn decode_fact(value: wire::HistoryFact) -> Result<HistoryFact, WireError> {
    use wire::history_fact::Kind;
    let span = match wire::HistorySpan::try_from(value.span) {
        Ok(wire::HistorySpan::Turn) => HistorySpan::Turn,
        Ok(wire::HistorySpan::Game) => HistorySpan::Game,
        Ok(wire::HistorySpan::Unspecified) | Err(_) => {
            return Err(WireError::new(
                crate::WireErrorKind::InvalidEnum,
                "history_fact.span",
            ));
        }
    };
    let kind = match required(value.kind, "history_fact.kind")? {
        Kind::NonlandPermanentLeft(true) => HistoryFactKind::NonlandPermanentLeft,
        Kind::SpellWarped(true) => HistoryFactKind::SpellWarped,
        Kind::NonlandPermanentLeft(false) | Kind::SpellWarped(false) => {
            return Err(WireError::new(
                crate::WireErrorKind::InvalidBits,
                "history.unit",
            ));
        }

        Kind::PermanentAcquired(receipt) => HistoryFactKind::PermanentAcquired {
            permanent: decode_reference(required(
                receipt.permanent,
                "history_fact.permanent_acquired.permanent",
            )?)?,
            controller: decode_player(required(
                receipt.controller,
                "history_fact.permanent_acquired.controller",
            )?),
        },
        Kind::Damage(damage) => HistoryFactKind::Damage {
            source: damage.source.map(decode_reference).transpose()?,
            source_types: u8::try_from(damage.source_types).map_err(|_| {
                WireError::new(
                    crate::WireErrorKind::InvalidBits,
                    "history_fact.damage.source_types",
                )
            })?,
            recipient_types: u8::try_from(damage.recipient_types).map_err(|_| {
                WireError::new(
                    crate::WireErrorKind::InvalidBits,
                    "history_fact.damage.recipient_types",
                )
            })?,
            recipient: decode_recipient(required(
                damage.recipient,
                "history_fact.damage.recipient",
            )?)?,
            amount: damage.amount.into(),
        },
        Kind::DamagedThisGame(damage) => HistoryFactKind::DamagedThisGame {
            source: decode_reference(required(
                damage.source,
                "history_fact.damaged_this_game.source",
            )?)?,
            recipient: decode_recipient(required(
                damage.recipient,
                "history_fact.damaged_this_game.recipient",
            )?)?,
        },
        Kind::LifeGainedPlayer(_) => {
            return Err(WireError::new(
                crate::WireErrorKind::InvalidEnum,
                "history_fact.life_gained_player",
            ));
        }
        Kind::LifeGained(gain) => {
            if gain.amount <= 0 {
                return Err(WireError::new(
                    crate::WireErrorKind::InvalidBits,
                    "history_fact.life_gained.amount",
                ));
            }
            HistoryFactKind::LifeGained {
                player: decode_player(required(gain.player, "history_fact.life_gained.player")?),
                amount: gain.amount.into(),
            }
        }
        Kind::Tallied(value) => {
            if value.amount <= 0 {
                return Err(WireError::new(
                    crate::WireErrorKind::InvalidBits,
                    "history_fact.tallied.amount",
                ));
            }
            HistoryFactKind::Tallied {
                player: decode_player(required(value.player, "history_fact.tallied.player")?),
                tally: PlayerTally::from_tag(value.tally).ok_or_else(|| {
                    WireError::new(
                        crate::WireErrorKind::InvalidEnum,
                        "history_fact.tallied.tally",
                    )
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
        Kind::FriendlyTargeted(object) => HistoryFactKind::FriendlyTargeted {
            object: decode_reference(object)?,
        },
        Kind::Happened(value) => HistoryFactKind::Happened {
            object: decode_reference(required(value.object, "history.happened.object")?)?,
            happening: crate::wire::decode_happening(value.happening)?,
        },
        Kind::Died(death) => HistoryFactKind::Died {
            creature: decode_reference(required(death.creature, "history.died.creature")?)?,
            arrivals: death
                .arrivals
                .into_iter()
                .map(decode_reference)
                .collect::<Result<_, _>>()?,
        },
        Kind::Drew(drew) => HistoryFactKind::Drew {
            player: decode_player(required(drew.player, "history_fact.drew.player")?),
            card: drew.card.map(decode_reference).transpose()?,
            ordinal: drew.ordinal,
        },
        Kind::TappedForAbility(tapped) => HistoryFactKind::TappedForAbility {
            permanent: tapped.permanent.map(decode_reference).transpose()?,
            source: decode_reference(required(
                tapped.source,
                "history_fact.tapped_for_ability.source",
            )?)?,
        },
        Kind::Discarded(value) => HistoryFactKind::Discarded {
            player: decode_player(required(value.player, "discarded.player")?),
            card: decode_reference(required(value.card, "discarded.card")?)?,
        },
        Kind::TurnEnded(player) => HistoryFactKind::TurnEnded {
            player: decode_player(player),
        },
        Kind::Paired(paired) => {
            let face = |change: Option<wire::HistoryMove>| {
                decode_pair_face(required(change, "history_fact.paired.face")?)
                    .map_err(|field| WireError::new(crate::WireErrorKind::InvalidBits, field))
            };
            HistoryFactKind::Paired {
                act: decode_pair_act(paired.act)?,
                actor: decode_reference(required(paired.actor, "history_fact.paired.actor")?)?,
                object: decode_reference(required(paired.object, "history_fact.paired.object")?)?,
                actor_face: face(paired.actor_face)?,
                object_face: face(paired.object_face)?,
            }
        }
        Kind::Moved(moved) => HistoryFactKind::Moved {
            object: moved.object.map(decode_reference).transpose()?,
            change: decode_history_move(required(moved.change, "history_fact.moved.change")?)
                .map_err(|field| WireError::new(crate::WireErrorKind::InvalidBits, field))?,
        },
    };
    Ok(HistoryFact {
        flow: decode_entity(required(value.flow, "history_fact.flow")?)?,
        turn: decode_turn_id(value.turn, "history_fact.turn")?,
        span,
        kind,
    })
}

pub(crate) fn decode_pair_act(tag: u32) -> Result<vizier_rules::PairAct, WireError> {
    u8::try_from(tag)
        .ok()
        .and_then(vizier_rules::PairAct::from_tag)
        .ok_or_else(|| WireError::new(crate::WireErrorKind::InvalidBits, "history.paired.act"))
}

fn encode_recipient(value: &HistoryRecipient) -> wire::HistoryRecipient {
    use wire::history_recipient::Kind;
    wire::HistoryRecipient {
        kind: Some(match value {
            HistoryRecipient::Player(player) => Kind::Player(encode_player(*player)),
            HistoryRecipient::Object(object) => Kind::Object(encode_reference(object)),
        }),
    }
}

fn decode_recipient(value: wire::HistoryRecipient) -> Result<HistoryRecipient, WireError> {
    use wire::history_recipient::Kind;
    Ok(match required(value.kind, "history_recipient.kind")? {
        Kind::Player(player) => HistoryRecipient::Player(decode_player(player)),
        Kind::Object(object) => HistoryRecipient::Object(decode_reference(object)?),
    })
}
