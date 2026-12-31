//! The mana spent to cast the spell that a permanent was (rules 400.7d and
//! 601.2h). A spell keeps its payment. As it becomes a permanent, the
//! permanent takes one record for each kind of mana, so that its abilities
//! read the payment for as long as it is that object.
//!
//! A pack with a program that asks for the sources of that mana also gives the
//! permanent one record for the source of each mana (rule 106.3).
//!
//! Recorded from the committed zone change, only for a pack with a program
//! that reads it. Work: the arrivals of one batch and their payments.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{
    CONVOKERS_SELECTOR, PERMANENT_DISTINCT_COLORS_SELECTOR, SNOW_MANA_SPENT_SELECTOR,
    TOTAL_MANA_SPENT_SELECTOR,
};

use super::mana_spent::CastingMana;
use super::query::RulesQuery;
use crate::state::{
    DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, GameInt,
    MagicEventKind, MagicState, ObjectReference, ObjectRole, ObjectState, RuleTag, RulesSource,
    TypedValue,
};

/// The slot of the record names the kind of mana, slot 6 the snow mana and
/// slot 7 a source of the mana.
pub(crate) const MARKER: DesignationKindId = crate::state::CASTING_MANA_DESIGNATION;
pub(crate) const RULE: RuleTag = RuleTag(400_007);
/// The slot of a record that names a source of the mana.
pub(crate) const SOURCE_SLOT: u16 = 7;
/// The slot of a record that names a creature that convoked the spell (rule
/// 702.51). The record stays when the creature leaves, and then names how it
/// last was.
pub(crate) const CONVOKED_SLOT: u16 = 8;

pub(super) fn record(
    state: &MagicState,
    pack: &crate::CardPack,
    event: &MagicEventKind,
) -> Vec<MagicEventKind> {
    let amounts_read = pack.tracks_casting_mana();
    let sources_read = pack.tracks_casting_mana_sources();
    let convokers_read = pack.records_convokers();
    if !amounts_read && !sources_read && !convokers_read {
        return Vec::new();
    }
    let MagicEventKind::ZoneChanged(batch) = event else {
        return Vec::new();
    };
    let mut records = Vec::new();
    for transition in &batch.transitions {
        let role = &transition.last_known.object.role;
        let amounts = if amounts_read {
            CastingMana::from_role(role).parts()
        } else {
            [0; 7]
        };
        let sources = if sources_read {
            paying_objects(state, role)
        } else {
            Vec::new()
        };
        // A permanent keeps who convoked the spell (rule 400.7d). The card
        // that becomes the spell has no record yet.
        let convokers = transition
            .last_known
            .object
            .designations
            .iter()
            .filter(|record| record.kind == MARKER && record.slot == CONVOKED_SLOT)
            .map(|record| record.value.clone())
            .collect::<Vec<_>>();
        if sources.is_empty() && convokers.is_empty() && amounts.iter().all(|amount| *amount == 0) {
            continue;
        }
        for successor in &transition.successors {
            let Some(object) = state.objects().get(successor.object.id) else {
                continue;
            };
            if !matches!(object.role, ObjectRole::Permanent(_)) {
                continue;
            }
            let before = object.designations.clone();
            let mut after = before.clone();
            let mut id = before
                .iter()
                .map(|value| value.id.0)
                .max()
                .unwrap_or(0)
                .max(state.next_transaction.0);
            let values = (0_u16..)
                .zip(amounts)
                .filter(|(_, amount)| *amount != 0)
                .map(|(slot, amount)| (slot, TypedValue::Integer(GameInt::new(amount))))
                .chain(
                    sources
                        .iter()
                        .map(|source| (SOURCE_SLOT, TypedValue::Object(source.clone()))),
                )
                .chain(convokers.iter().map(|value| (CONVOKED_SLOT, value.clone())));
            for (slot, value) in values {
                id = id.saturating_add(1);
                after.push(entry(state, id, slot, value));
            }
            records.push(MagicEventKind::ObjectDesignationsChanged {
                object: successor.object.id,
                before,
                after,
            });
        }
    }
    records
}

fn entry(state: &MagicState, id: u64, slot: u16, value: TypedValue) -> DesignationState {
    DesignationState {
        id: DesignationOccurrenceId(id),
        kind: MARKER,
        slot,
        value,
        source: RulesSource::Rule(RULE),
        created_at: state.next_timestamp,
        duration: Duration::Permanent,
    }
}

/// The records that a spell takes as it is cast, one for each creature that
/// convoked it, in the order of the payment.
pub(in crate::game) fn convoke_records(
    state: &MagicState,
    convokers: &[ObjectReference],
) -> Vec<DesignationState> {
    (state.next_transaction.0.saturating_add(1)..)
        .zip(convokers)
        .map(|(id, creature)| {
            entry(
                state,
                id,
                CONVOKED_SLOT,
                TypedValue::Object(creature.clone()),
            )
        })
        .collect()
}

/// Whether a creature that convoked `host`, or the spell that it was, is
/// `creature`. Work: the records of `host`.
pub(in crate::game) fn convoked(host: &ObjectState, creature: &ObjectReference) -> bool {
    convoker_records(host).any(|named| named == creature)
}

fn convoker_records(host: &ObjectState) -> impl Iterator<Item = &ObjectReference> {
    host.designations
        .iter()
        .filter(|record| record.kind == MARKER && record.slot == CONVOKED_SLOT)
        .filter_map(|record| {
            if let TypedValue::Object(named) = &record.value {
                Some(named)
            } else {
                None
            }
        })
}

/// The source of each mana that paid for a spell that was not a copy. One
/// that left is named by how it last was.
fn paying_objects(state: &MagicState, role: &ObjectRole) -> Vec<ObjectReference> {
    let ObjectRole::Spell(spell) = role else {
        return Vec::new();
    };
    if spell.cast_via == crate::state::CastMethod::Copy {
        return Vec::new();
    }
    let mut sources = Vec::new();
    for paid in &spell.payment.payments {
        let RulesSource::Object(source) = &paid.source else {
            continue;
        };
        let source = match source {
            ObjectReference::Live(id) if state.objects().get(*id).is_none() => state
                .last_known
                .latest_for(*id)
                .map(ObjectReference::LastKnown),
            ObjectReference::Live(_) | ObjectReference::LastKnown(_) => Some(source.clone()),
        };
        if let Some(source) = source
            && paid.amount > GameInt::ZERO
        {
            let mana = super::spent_mana_sources::units(paid.amount);
            sources.extend(std::iter::repeat_n(source, mana));
        }
    }
    sources
}

/// Whether the records of a permanent name `source` as a source of its mana.
pub(in crate::game) fn names_source(object: &ObjectState, source: &ObjectReference) -> bool {
    object.designations.iter().any(|record| {
        record.kind == MARKER
            && record.slot == SOURCE_SLOT
            && matches!(&record.value, TypedValue::Object(named) if named == source)
    })
}

/// Whether a record of a permanent is one that this module made.
pub(in crate::game) fn valid_record(value: &TypedValue, slot: u16, source: &RulesSource) -> bool {
    let amount = matches!(value, TypedValue::Integer(amount) if amount.get() > 0) && slot < 7;
    let object =
        matches!(value, TypedValue::Object(_)) && matches!(slot, SOURCE_SLOT | CONVOKED_SLOT);
    (amount || object) && *source == RulesSource::Rule(RULE)
}

/// One number of the payment of `source`: a spell reads its own payment, and
/// a permanent reads its records. The selector is the total, one color as a
/// mask, the most of one color as zero, the number of colors or the snow mana.
pub(in crate::game) fn read(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    selector: i64,
) -> Option<i64> {
    if selector == CONVOKERS_SELECTOR {
        // The number counts a creature that left since.
        let host = query.reference_object(source);
        let count = host.map_or(0, |host| convoker_records(host).count());
        return i64::try_from(count).ok();
    }
    let payment = match query.reference_object(source) {
        None => CastingMana::default(),
        Some(object) => match &object.role {
            ObjectRole::Spell(_) => CastingMana::from_role(&object.role),
            ObjectRole::Permanent(_) => {
                let mut parts = [0_i64; 7];
                for record in object
                    .designations
                    .iter()
                    .filter(|record| record.kind == MARKER)
                {
                    if let TypedValue::Integer(amount) = record.value
                        && let Some(total) = parts.get_mut(usize::from(record.slot))
                    {
                        *total = total.saturating_add(amount.get());
                    }
                }
                CastingMana::from_parts(parts)
            }
            ObjectRole::ZoneCard
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => CastingMana::default(),
        },
    };
    match selector {
        TOTAL_MANA_SPENT_SELECTOR => Some(payment.total()),
        PERMANENT_DISTINCT_COLORS_SELECTOR => Some(payment.colors()),
        SNOW_MANA_SPENT_SELECTOR => Some(payment.snow()),
        0 => Some(payment.spent(None)),
        mask => u8::try_from(mask)
            .ok()
            .and_then(vizier_content_magic::ManaColor::from_runtime_bit)
            .map(|color| payment.spent(Some(color))),
    }
}
