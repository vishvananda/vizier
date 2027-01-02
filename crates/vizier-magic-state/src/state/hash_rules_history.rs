//! The rules history, hashed. Its facts are a multiset: the rules read what
//! happened, not in what order it was recorded, so the rules key hashes them
//! as a set and a position reached by two routes is one position.

use super::{hash_entity_id, hash_len, hash_object_reference};
use crate::state::hash_key::StateHasher;
use crate::state::{
    HistoryFact, HistoryFactKind, HistoryMove, HistoryRecipient, HistorySpan, RulesHistory,
};

pub(in crate::state) fn hash_rules_history<H: StateHasher>(hash: &mut H, value: &RulesHistory) {
    hash_len(hash, value.facts.len());
    hash.begin_set();
    for fact in &value.facts {
        hash_fact(hash, fact);
        hash.next_item();
    }
    hash.end_set();
}

pub(in crate::state) fn hash_history_facts<H: StateHasher>(hash: &mut H, facts: &[HistoryFact]) {
    hash_len(hash, facts.len());
    hash.begin_set();
    for fact in facts {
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
        HistoryFactKind::Happened { object, happening } => {
            hash.tag(20);
            hash_object_reference(hash, object);
            hash.u64(u64::from(happening.code()));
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
        HistoryFactKind::LifeGained { player, amount } => {
            hash.tag(11);
            hash.u32(player.0);
            hash.i64(amount.get());
        }
        HistoryFactKind::Tallied {
            player,
            tally,
            amount,
        } => {
            hash.tag(15);
            hash.u32(player.0);
            hash.tag(tally.tag());
            hash.i64(amount.get());
        }
        HistoryFactKind::Moved { object, change } => {
            hash.tag(16);
            hash_option_reference(hash, object.as_ref());
            hash_move(hash, change);
        }
        HistoryFactKind::Paired {
            act,
            actor,
            object,
            actor_face,
            object_face,
        } => {
            hash.tag(21);
            hash.tag(act.tag());
            hash_object_reference(hash, actor);
            hash_object_reference(hash, object);
            hash_move(hash, actor_face);
            hash_move(hash, object_face);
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

fn hash_move<H: StateHasher>(hash: &mut H, value: &HistoryMove) {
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
            hash.u32(player.0);
        }
        hash.u32(damage.source);
    }
    if !value.departed && value.to == Some(vizier_rules::HistoryZone::Stack) {
        let count =
            u8::from(value.cast_names[0].is_some()) + u8::from(value.cast_names[1].is_some());
        // The low two bits are the number of names (zero through two).
        hash.tag(count | u8::from(value.treasure_mana) << 2);
        for name in value.cast_names.iter().flatten() {
            hash.u32(name.index());
        }
    }
    if !value.keywords.is_empty() {
        hash_len(hash, value.keywords.len());
        for keyword in &value.keywords {
            hash.u32(keyword.index());
        }
    }
    hash.u32(u32::from(value.card_types));
    hash.u32(u32::from(value.supertypes));
    hash_len(hash, value.subtypes.len());
    for subtype in &value.subtypes {
        hash.u32(subtype.index());
    }
    hash.u32(u32::from(value.colors));
    hash.i64(value.mana_value);
    hash.i64(value.power);
    hash.i64(value.toughness);
    // A move that was of no modified permanent keeps its earlier hash.
    hash.tag(u8::from(value.token) | u8::from(value.modified) << 1);
    match value.controller {
        Some(controller) => {
            hash.tag(1);
            hash.u32(controller.0);
        }
        None => hash.tag(0),
    }
    hash.u32(value.owner.0);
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
