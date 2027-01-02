//! Canonical integrity for primitive records; multiset comparison for summaries.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_core::{CanonicalEncode, CanonicalHasher, Hash256};

use super::{
    HistoryBatch, HistoryFlowBaseline, HistoryRecord, HistoryReference, HistoryStart,
    HistoryUnknown, StreamHistoryFact, StreamHistoryObservation,
};
use crate::state::{
    HistoryFactKind, HistoryMove, HistoryObservationKind, HistoryRecipient, HistorySpan,
    RulesHistoryFamily,
};

impl CanonicalEncode for HistoryBatch {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.bytes(b"vizier-rules-history-batch-v1");
        hash.u64(self.projection_epoch);
        hash.u64(self.records.len() as u64);
        for record in &self.records {
            match record {
                HistoryRecord::FlowOpened(value) => {
                    hash.tag(1);
                    baseline(hash, value);
                }
                HistoryRecord::Observed(value) => {
                    hash.tag(2);
                    observation(hash, value);
                }
            }
        }
    }
}

fn baseline(hash: &mut CanonicalHasher, value: &HistoryFlowBaseline) {
    hash.u64(value.flow.0);
    hash.u64(value.turn.0);
    hash.u64(value.players.len() as u64);
    for player in &value.players {
        hash.value(player);
    }
    hash.u32(value.capabilities.bits());
    match value.start {
        HistoryStart::Game => hash.tag(1),
        HistoryStart::Turn => hash.tag(2),
        HistoryStart::Unknown(reason) => {
            hash.tag(3);
            hash.tag(match reason {
                HistoryUnknown::AbsentBaseline => 1,
                HistoryUnknown::MissingSegment => 2,
                HistoryUnknown::UnsupportedEvidence => 3,
            });
        }
    }
}

fn reference(hash: &mut CanonicalHasher, value: HistoryReference) {
    match value {
        HistoryReference::Present(handle) => {
            hash.tag(1);
            hash.u64(handle);
        }
        HistoryReference::Snapshot(handle) => {
            hash.tag(2);
            hash.u64(handle.0);
        }
    }
}
fn optional_reference(hash: &mut CanonicalHasher, value: Option<HistoryReference>) {
    hash.bool(value.is_some());
    if let Some(value) = value {
        reference(hash, value);
    }
}
fn recipient(hash: &mut CanonicalHasher, value: &HistoryRecipient<HistoryReference>) {
    match value {
        HistoryRecipient::Player(player) => {
            hash.tag(1);
            hash.value(player);
        }
        HistoryRecipient::Object(object) => {
            hash.tag(2);
            reference(hash, *object);
        }
    }
}
fn observation(hash: &mut CanonicalHasher, value: &StreamHistoryObservation) {
    hash.u64(value.flow.0);
    hash.u64(value.turn.0);
    match &value.kind {
        HistoryObservationKind::NonlandPermanentLeft => hash.tag(9),
        HistoryObservationKind::SpellWarped => hash.tag(10),
        HistoryObservationKind::Damage {
            source,
            source_types,
            recipient_types,
            recipient: damaged,
            amount,
        } => {
            hash.tag(1);
            optional_reference(hash, *source);
            hash.tag(*source_types);
            hash.tag(*recipient_types);
            recipient(hash, damaged);
            hash.i64(amount.get());
        }
        HistoryObservationKind::LifeGained { player, amount } => {
            hash.tag(11);
            hash.value(player);
            hash.i64(amount.get());
        }
        HistoryObservationKind::Moved { object, change } => {
            hash.tag(16);
            optional_reference(hash, *object);
            history_move(hash, change);
        }
        HistoryObservationKind::Tallied {
            player,
            tally,
            amount,
        } => {
            hash.tag(15);
            hash.value(player);
            hash.tag(tally.tag());
            hash.i64(amount.get());
        }
        HistoryObservationKind::PermanentLeft { controller } => {
            hash.tag(7);
            hash.value(controller);
        }
        HistoryObservationKind::NonlandPermanentEntered { controller } => {
            hash.tag(12);
            hash.value(controller);
        }
        HistoryObservationKind::PermanentAcquired {
            permanent,
            controller,
        } => {
            hash.tag(14);
            reference(hash, *permanent);
            hash.value(controller);
        }
        HistoryObservationKind::FriendlyTargeted { object } => {
            hash.tag(13);
            reference(hash, *object);
        }
        HistoryObservationKind::Happened { object, happening } => {
            hash.tag(20);
            reference(hash, *object);
            hash.u64(u64::from(happening.code()));
        }
        HistoryObservationKind::CreatureDied { snapshot, arrivals } => {
            hash.tag(2);
            reference(hash, *snapshot);
            hash.u64(arrivals.len() as u64);
            for arrival in arrivals {
                reference(hash, *arrival);
            }
        }
        HistoryObservationKind::CardsDrawn { player, cards } => {
            hash.tag(3);
            hash.value(player);
            hash.u64(cards.len() as u64);
            for card in cards {
                optional_reference(hash, *card);
            }
        }
        HistoryObservationKind::Paired {
            act,
            actor,
            object,
            actor_face,
            object_face,
        } => {
            hash.tag(21);
            hash.tag(act.tag());
            reference(hash, *actor);
            reference(hash, *object);
            history_move(hash, actor_face);
            history_move(hash, object_face);
        }
        HistoryObservationKind::AbilityCostTapped { permanent, source } => {
            hash.tag(4);
            optional_reference(hash, *permanent);
            reference(hash, *source);
        }
        HistoryObservationKind::CardDiscarded { player, card } => {
            hash.tag(7);
            hash.value(player);
            reference(hash, *card);
        }
        HistoryObservationKind::TurnBegan { ending, player } => {
            hash.tag(5);
            hash.u64(ending.0);
            hash.value(player);
        }
        HistoryObservationKind::CombatEnded => hash.tag(22),
        HistoryObservationKind::Departed { old, snapshot } => {
            hash.tag(6);
            reference(hash, *old);
            reference(hash, *snapshot);
        }
    }
}

pub(super) fn family_digest(facts: &[StreamHistoryFact], family: RulesHistoryFamily) -> Hash256 {
    let mut entries = facts
        .iter()
        .filter(|fact| fact.kind.family() == family)
        .map(|fact| {
            let mut hash = CanonicalHasher::new(b"vizier-stream-history-fact-v1");
            encode_fact(&mut hash, fact);
            hash.finish()
        })
        .collect::<Vec<_>>();
    entries.sort_unstable();
    let mut hash = CanonicalHasher::new(b"vizier-stream-history-family-v1");
    hash.tag(family_tag(family));
    hash.u64(entries.len() as u64);
    for entry in entries {
        hash.hash(entry);
    }
    hash.finish()
}

/// Whether two histories have the same moves, each with the subject that a
/// view gives it. A view names the subject of a move only while something else
/// names it, and a spell that became a permanent by that permanent.
pub(super) fn moves_agree(kept: &[StreamHistoryFact], given: &[StreamHistoryFact]) -> bool {
    let unnamed = |facts: &[StreamHistoryFact]| {
        facts
            .iter()
            .cloned()
            .map(|mut fact| {
                if let HistoryFactKind::Moved { object, .. } = &mut fact.kind {
                    *object = None;
                }
                fact
            })
            .collect::<Vec<_>>()
    };
    let moved = RulesHistoryFamily::Moved;
    family_digest(&unnamed(kept), moved) == family_digest(&unnamed(given), moved)
        && given.iter().all(|fact| {
            let HistoryFactKind::Moved {
                object: Some(named),
                change,
            } = &fact.kind
            else {
                return true;
            };
            kept.iter().any(|known| {
                let HistoryFactKind::Moved {
                    object: Some(object),
                    change: other,
                } = &known.kind
                else {
                    return false;
                };
                let departed = matches!(object, HistoryReference::Snapshot(_));
                let became_permanent = change.to == Some(vizier_rules::HistoryZone::Stack);
                other == change
                    && (object == named
                        || departed
                            && (became_permanent || matches!(named, HistoryReference::Snapshot(_))))
            })
        })
}

fn history_move(hash: &mut CanonicalHasher, value: &HistoryMove) {
    hash.tag(value.from.map_or(0, vizier_rules::HistoryZone::tag));
    hash.tag(value.to.map_or(0, vizier_rules::HistoryZone::tag));
    // The higher bits are clear for a move that is no attack, no Kindred
    // object, no sacrifice and no cast with a recorded fact, which keeps its
    // earlier hash.
    hash.tag(
        u8::from(value.departed)
            | u8::from(value.attacked) << 1
            | u8::from(value.kindred) << 2
            | u8::from(value.sacrificed) << 3
            | u8::from(value.kicked) << 4
            | u8::from(value.face_down) << 5
            | u8::from(!value.keywords.is_empty()) << 6
            | u8::from(value.damage.is_some()) << 7,
    );
    if let Some(damage) = value.damage {
        hash.tag(
            u8::from(damage.combat) | u8::from(damage.permanent) << 1 | u8::from(damage.spell) << 2,
        );
        hash.i64(damage.amount);
        hash.tag(u8::from(damage.player.is_some()));
        if let Some(player) = damage.player {
            hash.value(&player);
        }
        hash.u64(u64::from(damage.source));
    }
    if !value.departed && value.to == Some(vizier_rules::HistoryZone::Stack) {
        let count =
            u8::from(value.cast_names[0].is_some()) + u8::from(value.cast_names[1].is_some());
        // The low two bits are the number of names (zero through two).
        hash.tag(count | u8::from(value.treasure_mana) << 2);
        for name in value.cast_names.iter().flatten() {
            hash.u64(u64::from(name.index()));
        }
    }
    if !value.keywords.is_empty() {
        hash.u64(value.keywords.len() as u64);
        for keyword in &value.keywords {
            hash.u64(u64::from(keyword.index()));
        }
    }
    hash.tag(value.card_types);
    hash.tag(value.supertypes);
    hash.u64(value.subtypes.len() as u64);
    for subtype in &value.subtypes {
        hash.u64(u64::from(subtype.index()));
    }
    hash.tag(value.colors);
    hash.i64(value.mana_value);
    hash.i64(value.power);
    hash.i64(value.toughness);
    hash.tag(u8::from(value.token));
    match value.controller {
        Some(controller) => {
            hash.tag(1);
            hash.value(&controller);
        }
        None => hash.tag(0),
    }
    hash.value(&value.owner);
}
fn family_tag(family: RulesHistoryFamily) -> u8 {
    match family {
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
fn encode_fact(hash: &mut CanonicalHasher, value: &StreamHistoryFact) {
    hash.u64(value.flow.0);
    hash.u64(value.turn.0);
    hash.tag(match value.span {
        HistorySpan::Turn => 1,
        HistorySpan::Game => 2,
    });
    hash.tag(family_tag(value.kind.family()));
    match &value.kind {
        HistoryFactKind::NonlandPermanentLeft => hash.tag(7),
        HistoryFactKind::SpellWarped => hash.tag(8),
        HistoryFactKind::Damage {
            source,
            source_types,
            recipient_types,
            recipient: damaged,
            amount,
        } => {
            optional_reference(hash, *source);
            hash.tag(*source_types);
            hash.tag(*recipient_types);
            recipient(hash, damaged);
            hash.i64(amount.get());
        }
        HistoryFactKind::DamagedThisGame {
            source,
            recipient: damaged,
        } => {
            reference(hash, *source);
            recipient(hash, damaged);
        }
        HistoryFactKind::FriendlyTargeted { object } => reference(hash, *object),
        HistoryFactKind::Happened { object, happening } => {
            reference(hash, *object);
            hash.u64(u64::from(happening.code()));
        }
        HistoryFactKind::PermanentAcquired {
            permanent,
            controller,
        } => {
            reference(hash, *permanent);
            hash.value(controller);
        }
        HistoryFactKind::Died { creature, arrivals } => {
            reference(hash, *creature);
            hash.u64(arrivals.len() as u64);
            for arrival in arrivals {
                reference(hash, *arrival);
            }
        }
        HistoryFactKind::Drew {
            player,
            card,
            ordinal,
        } => {
            hash.value(player);
            optional_reference(hash, *card);
            hash.u32(*ordinal);
        }
        HistoryFactKind::Paired {
            act,
            actor,
            object,
            actor_face,
            object_face,
        } => {
            hash.tag(act.tag());
            reference(hash, *actor);
            reference(hash, *object);
            history_move(hash, actor_face);
            history_move(hash, object_face);
        }
        HistoryFactKind::TappedForAbility { permanent, source } => {
            optional_reference(hash, *permanent);
            reference(hash, *source);
        }
        HistoryFactKind::PermanentLeft { controller }
        | HistoryFactKind::NonlandPermanentEntered { controller } => hash.value(controller),
        HistoryFactKind::Discarded { player, card } => {
            hash.value(player);
            reference(hash, *card);
        }
        HistoryFactKind::LifeGained { player, amount } => {
            hash.value(player);
            hash.i64(amount.get());
        }
        HistoryFactKind::TurnEnded { player } => hash.value(player),
        HistoryFactKind::Moved { object, change } => {
            optional_reference(hash, *object);
            history_move(hash, change);
        }
        HistoryFactKind::Tallied {
            player,
            tally,
            amount,
        } => {
            hash.value(player);
            hash.tag(tally.tag());
            hash.i64(amount.get());
        }
    }
}
