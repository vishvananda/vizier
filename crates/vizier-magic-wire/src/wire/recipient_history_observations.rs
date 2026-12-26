//! Ordered primitive evidence. Unknown draws keep their occurrence slots.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_core::PlayerId;
use vizier_magic::recipient::history::{
    HistoryFlowHandle, HistoryRecord, HistoryTurnHandle, MAX_HISTORY_PLAYERS, MAX_HISTORY_RECORDS,
    StreamHistoryObservation,
};
use vizier_magic::state::{HistoryObservation, HistoryObservationKind, PlayerTally};
use vizier_protocol::vizier::recipient::v1 as wire;

use super::super::history_move::{decode_history_move, encode_history_move};
use super::values::{
    decode_baseline, decode_damage, decode_reference, decode_tap, encode_baseline, encode_damage,
    encode_reference, encode_tap,
};
use super::{Error, Result, required};

pub(super) fn check_record_bounds(records: &[wire::HistoryRecord]) -> Result<()> {
    use wire::history_observation::Kind;
    use wire::history_record::Kind as Record;
    if records.len() > MAX_HISTORY_RECORDS {
        return Err(Error::TooLarge);
    }
    let mut nested = 0;
    for record in records {
        nested += match &record.kind {
            Some(Record::FlowOpened(baseline)) => {
                if baseline.players.len() > MAX_HISTORY_PLAYERS {
                    return Err(Error::TooLarge);
                }
                baseline.players.len()
            }
            Some(Record::Observed(observation)) => match &observation.kind {
                Some(Kind::Drawn(draws)) => draws.cards.len(),
                Some(
                    Kind::Damage(_)
                    | Kind::FriendlyTargeted(_)
                    | Kind::Happened(_)
                    | Kind::PermanentAcquired(_)
                    | Kind::Died(_)
                    | Kind::Tapped(_)
                    | Kind::TurnBegan(_)
                    | Kind::Departed(_)
                    | Kind::LifeGainedPlayer(_)
                    | Kind::LifeGained(_)
                    | Kind::Tallied(_)
                    | Kind::Moved(_)
                    | Kind::Paired(_)
                    | Kind::PermanentLeftController(_)
                    | Kind::Discarded(_)
                    | Kind::NonlandPermanentLeft(_)
                    | Kind::SpellWarped(_)
                    | Kind::CombatEnded(_)
                    | Kind::NonlandPermanentEnteredController(_),
                )
                | None => 1,
            },
            None => 0,
        };
        if nested > MAX_HISTORY_RECORDS {
            return Err(Error::TooLarge);
        }
    }
    Ok(())
}

pub(super) fn encode_record(value: &HistoryRecord) -> wire::HistoryRecord {
    use wire::history_record::Kind;
    wire::HistoryRecord {
        kind: Some(match value {
            HistoryRecord::FlowOpened(baseline) => Kind::FlowOpened(encode_baseline(baseline)),
            HistoryRecord::Observed(observation) => Kind::Observed(encode(observation)),
        }),
    }
}

pub(super) fn decode_record(value: wire::HistoryRecord) -> Result<HistoryRecord> {
    use wire::history_record::Kind;
    Ok(match required(value.kind, "record.kind")? {
        Kind::FlowOpened(value) => HistoryRecord::FlowOpened(decode_baseline(value)?),
        Kind::Observed(value) => HistoryRecord::Observed(decode(value)?),
    })
}

fn encode(value: &StreamHistoryObservation) -> wire::HistoryObservation {
    use wire::history_observation::Kind;
    wire::HistoryObservation {
        flow: value.flow.0,
        turn: value.turn.0,
        kind: Some(match &value.kind {
            HistoryObservationKind::NonlandPermanentLeft => Kind::NonlandPermanentLeft(true),
            HistoryObservationKind::SpellWarped => Kind::SpellWarped(true),
            HistoryObservationKind::Damage {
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
            HistoryObservationKind::LifeGained { player, amount } => {
                Kind::LifeGained(wire::HistoryLifeGain {
                    player: player.0,
                    amount: amount.get(),
                })
            }
            HistoryObservationKind::Tallied {
                player,
                tally,
                amount,
            } => Kind::Tallied(wire::HistoryPlayerTally {
                player: player.0,
                tally: u32::from(tally.tag()),
                amount: amount.get(),
            }),
            HistoryObservationKind::PermanentLeft { controller } => {
                Kind::PermanentLeftController(controller.0)
            }
            HistoryObservationKind::NonlandPermanentEntered { controller } => {
                Kind::NonlandPermanentEnteredController(controller.0)
            }
            HistoryObservationKind::PermanentAcquired {
                permanent,
                controller,
            } => Kind::PermanentAcquired(wire::HistoryControlAcquisition {
                permanent: Some(encode_reference(*permanent)),
                controller: controller.0,
            }),
            HistoryObservationKind::FriendlyTargeted { object } => {
                Kind::FriendlyTargeted(encode_reference(*object))
            }
            HistoryObservationKind::Happened { object, happening } => {
                Kind::Happened(wire::HistoryHappening {
                    object: Some(encode_reference(*object)),
                    happening: happening.code(),
                })
            }
            HistoryObservationKind::CreatureDied { snapshot, arrivals } => {
                Kind::Died(wire::HistoryDeath {
                    snapshot: Some(encode_reference(*snapshot)),
                    arrivals: arrivals.iter().copied().map(encode_reference).collect(),
                })
            }
            HistoryObservationKind::CardsDrawn { player, cards } => {
                Kind::Drawn(wire::HistoryDraws {
                    player: player.0,
                    cards: cards
                        .iter()
                        .map(|card| wire::HistoryDrawCard {
                            card: card.map(encode_reference),
                        })
                        .collect(),
                })
            }
            HistoryObservationKind::AbilityCostTapped { permanent, source } => {
                Kind::Tapped(encode_tap(*permanent, *source))
            }
            HistoryObservationKind::CardDiscarded { player, card } => {
                Kind::Discarded(wire::HistoryDiscarded {
                    player: player.0,
                    card: Some(encode_reference(*card)),
                })
            }
            HistoryObservationKind::TurnBegan { ending, player } => {
                Kind::TurnBegan(wire::HistoryTurnBegan {
                    ending: ending.0,
                    player: player.0,
                })
            }
            HistoryObservationKind::CombatEnded => Kind::CombatEnded(true),
            HistoryObservationKind::Departed { old, snapshot } => {
                Kind::Departed(wire::HistoryDeparture {
                    old: Some(encode_reference(*old)),
                    snapshot: Some(encode_reference(*snapshot)),
                })
            }
            HistoryObservationKind::Paired {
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
            HistoryObservationKind::Moved { object, change } => Kind::Moved(wire::HistoryMoved {
                object: object.map(encode_reference),
                change: Some(encode_history_move(change)),
            }),
        }),
    }
}

fn decode(value: wire::HistoryObservation) -> Result<StreamHistoryObservation> {
    use wire::history_observation::Kind;
    Ok(HistoryObservation {
        flow: HistoryFlowHandle(value.flow),
        turn: HistoryTurnHandle(value.turn),
        kind: match required(value.kind, "observation.kind")? {
            Kind::NonlandPermanentLeft(true) => HistoryObservationKind::NonlandPermanentLeft,
            Kind::SpellWarped(true) => HistoryObservationKind::SpellWarped,
            Kind::NonlandPermanentLeft(false) | Kind::SpellWarped(false) => {
                return Err(Error::InvalidField("history.unit"));
            }

            Kind::Damage(value) => {
                let damage = decode_damage(value)?;
                HistoryObservationKind::Damage {
                    source: damage.source,
                    source_types: damage.source_types,
                    recipient_types: damage.recipient_types,
                    recipient: damage.recipient,
                    amount: damage.amount,
                }
            }
            Kind::LifeGainedPlayer(_) => {
                return Err(Error::InvalidField("observation.life_gained_player"));
            }
            Kind::LifeGained(gain) => {
                if gain.amount <= 0 {
                    return Err(Error::InvalidField("observation.life_gained.amount"));
                }
                HistoryObservationKind::LifeGained {
                    player: PlayerId(gain.player),
                    amount: gain.amount.into(),
                }
            }
            Kind::Tallied(value) => {
                if value.amount <= 0 {
                    return Err(Error::InvalidField("observation.tallied.amount"));
                }
                HistoryObservationKind::Tallied {
                    player: PlayerId(value.player),
                    tally: PlayerTally::from_tag(value.tally)
                        .ok_or(Error::InvalidField("observation.tallied.tally"))?,
                    amount: value.amount.into(),
                }
            }
            Kind::PermanentLeftController(controller) => HistoryObservationKind::PermanentLeft {
                controller: PlayerId(controller),
            },
            Kind::NonlandPermanentEnteredController(controller) => {
                HistoryObservationKind::NonlandPermanentEntered {
                    controller: PlayerId(controller),
                }
            }
            Kind::PermanentAcquired(receipt) => HistoryObservationKind::PermanentAcquired {
                permanent: decode_reference(required(
                    receipt.permanent,
                    "permanent_acquired.permanent",
                )?)?,
                controller: PlayerId(receipt.controller),
            },
            Kind::FriendlyTargeted(value) => HistoryObservationKind::FriendlyTargeted {
                object: decode_reference(value)?,
            },
            Kind::Happened(value) => HistoryObservationKind::Happened {
                object: decode_reference(required(value.object, "happened.object")?)?,
                happening: vizier_magic::state::Happening::from_code(value.happening)
                    .ok_or(Error::InvalidField("history.happened.happening"))?,
            },
            Kind::Died(value) => HistoryObservationKind::CreatureDied {
                snapshot: decode_reference(required(value.snapshot, "died.snapshot")?)?,
                arrivals: value
                    .arrivals
                    .into_iter()
                    .map(decode_reference)
                    .collect::<Result<_>>()?,
            },
            Kind::Drawn(value) => HistoryObservationKind::CardsDrawn {
                player: PlayerId(value.player),
                cards: value
                    .cards
                    .into_iter()
                    .map(|card| card.card.map(decode_reference).transpose())
                    .collect::<Result<_>>()?,
            },
            Kind::Tapped(value) => {
                let (permanent, source) = decode_tap(value)?;
                HistoryObservationKind::AbilityCostTapped { permanent, source }
            }
            Kind::Paired(value) => {
                let pair = super::values::decode_pair(value)?;
                HistoryObservationKind::Paired {
                    act: pair.0,
                    actor: pair.1,
                    object: pair.2,
                    actor_face: pair.3,
                    object_face: pair.4,
                }
            }
            Kind::Moved(value) => HistoryObservationKind::Moved {
                object: value.object.map(decode_reference).transpose()?,
                change: decode_history_move(required(value.change, "moved.change")?)
                    .map_err(Error::InvalidField)?,
            },
            Kind::Discarded(value) => HistoryObservationKind::CardDiscarded {
                player: PlayerId(value.player),
                card: decode_reference(required(value.card, "discarded.card")?)?,
            },
            Kind::TurnBegan(value) => HistoryObservationKind::TurnBegan {
                ending: HistoryTurnHandle(value.ending),
                player: PlayerId(value.player),
            },
            Kind::CombatEnded(true) => HistoryObservationKind::CombatEnded,
            Kind::CombatEnded(false) => {
                return Err(Error::InvalidField("observation.combat_ended"));
            }
            Kind::Departed(value) => HistoryObservationKind::Departed {
                old: decode_reference(required(value.old, "departed.old")?)?,
                snapshot: decode_reference(required(value.snapshot, "departed.snapshot")?)?,
            },
        },
    })
}
