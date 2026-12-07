//! The rules history, hashed. Its facts are a multiset: the rules read what
//! happened, not in what order it was recorded, so the rules key hashes them
//! as a set and a position reached by two routes is one position.

use super::{hash_entity_id, hash_len, hash_object_reference};
use crate::state::hash_key::StateHasher;
use crate::state::{HistoryFact, HistoryFactKind, HistoryRecipient, HistorySpan, RulesHistory};

pub(in crate::state) fn hash_rules_history<H: StateHasher>(hash: &mut H, value: &RulesHistory) {
    hash_len(hash, value.facts.len());
    hash.begin_set();
    for fact in value.facts.iter() {
        hash_fact(hash, fact);
        hash.next_item();
    }
    hash.end_set();
}

fn hash_fact<H: StateHasher>(hash: &mut H, value: &HistoryFact) {
    hash_entity_id(hash, value.flow.slot, value.flow.generation);
    hash.u64(value.turn.0);
    hash.tag(match value.span {
        HistorySpan::Turn => 1,
        HistorySpan::Game => 2,
    });
    match &value.kind {
        HistoryFactKind::FriendlyTargeted { object } => {
            hash.tag(13);
            hash_object_reference(hash, object);
        }
        HistoryFactKind::PermanentAcquired {
            permanent,
            controller,
        } => {
            hash.tag(14);
            hash_object_reference(hash, permanent);
            hash.u32(controller.0);
        }
        HistoryFactKind::NonlandPermanentLeft => hash.tag(9),
        HistoryFactKind::SpellWarped => hash.tag(10),
        HistoryFactKind::Damage {
            source,
            source_types,
            recipient_types,
            recipient,
            amount,
        } => {
            hash.tag(1);
            hash_option_reference(hash, source.as_ref());
            hash.u32(u32::from(*source_types));
            hash.u32(u32::from(*recipient_types));
            hash_recipient(hash, recipient);
            hash.i64(amount.get());
        }
        HistoryFactKind::DamagedThisGame { source, recipient } => {
            hash.tag(2);
            hash_object_reference(hash, source);
            hash_recipient(hash, recipient);
        }
        HistoryFactKind::Died { creature, arrivals } => {
            hash.tag(3);
            hash_object_reference(hash, creature);
            hash.u64(arrivals.len() as u64);
            for arrival in arrivals {
                hash_object_reference(hash, arrival);
            }
        }
        HistoryFactKind::Drew {
            player,
            card,
            ordinal,
        } => {
            hash.tag(4);
            hash.u32(player.0);
            hash_option_reference(hash, card.as_ref());
            hash.u32(*ordinal);
        }
        HistoryFactKind::TappedForAbility { permanent, source } => {
            hash.tag(5);
            hash_option_reference(hash, permanent.as_ref());
            hash_object_reference(hash, source);
        }
        HistoryFactKind::LifeGained { player } => {
            hash.tag(11);
            hash.u32(player.0);
        }
        HistoryFactKind::PermanentLeft { controller } => {
            hash.tag(7);
            hash.u32(controller.0);
        }
        HistoryFactKind::NonlandPermanentEntered { controller } => {
            hash.tag(12);
            hash.u32(controller.0);
        }
        HistoryFactKind::Discarded { player, card } => {
            hash.tag(8);
            hash.u32(player.0);
            hash_object_reference(hash, card);
        }
        HistoryFactKind::TurnEnded { player } => {
            hash.tag(6);
            hash.u32(player.0);
        }
    }
}

fn hash_option_reference<H: StateHasher>(
    hash: &mut H,
    value: Option<&crate::state::ObjectReference>,
) {
    match value {
        Some(reference) => {
            hash.tag(1);
            hash_object_reference(hash, reference);
        }
        None => hash.tag(0),
    }
}

fn hash_recipient<H: StateHasher>(hash: &mut H, value: &HistoryRecipient) {
    match value {
        HistoryRecipient::Player(player) => {
            hash.tag(1);
            hash.u32(player.0);
        }
        HistoryRecipient::Object(object) => {
            hash.tag(2);
            hash_object_reference(hash, object);
        }
    }
}
