//! Delve substitutes one exiled graveyard card for one generic mana in a cast.
//! The payment planner carries typed source choices; the cast transaction owns
//! their zone changes and departed-source provenance. No mana is produced.
use super::super::in_flight::InFlightSubject;
use super::{MagicEngine, ManaAbilityActivation};
use crate::state::{
    MagicEventKind, ManaExpiry, ManaKind, ManaUnit, ObjectReference, ObjectRole, RegionPlacement,
    RulesSource, ZoneChangeRequest, ZoneKind,
};
use vizier_core::{EventSeq, ObjectId, PlayerId};

const DELVE_ORDINAL: u32 = u32::MAX - 1;
const DELVE_PAYMENT_EVENT: EventSeq = EventSeq(u64::MAX - 1);

pub(in crate::game) const fn is_delve(activation: ManaAbilityActivation) -> bool {
    is_delve_ordinal(activation.ability_ordinal)
}

pub(in crate::game) const fn is_delve_ordinal(ordinal: u32) -> bool {
    ordinal == DELVE_ORDINAL
}

/// What one payment can use once: a source, and for a sacrifice as its cost
/// each sacrificed permanent (rule 605.3a).
pub(in crate::game) fn source_key(activation: ManaAbilityActivation) -> SourceKey {
    (
        activation.source,
        is_delve(activation),
        activation.sacrifice,
    )
}

pub(in crate::game) type SourceKey = (ObjectId, bool, Option<ObjectId>);

pub(in crate::game) const fn is_delve_unit(unit: &ManaUnit) -> bool {
    unit.produced_by.0 == DELVE_PAYMENT_EVENT.0 && matches!(unit.expires, ManaExpiry::Never)
}

pub(super) fn available(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Vec<ManaAbilityActivation> {
    if !applies(engine, player, subject) {
        return Vec::new();
    }
    engine
        .objects_in(engine.location(ZoneKind::Graveyard, Some(player)))
        .iter()
        .copied()
        .filter(|source| {
            *source != subject.object()
                && engine
                    .state
                    .objects()
                    .get(*source)
                    .is_some_and(|object| !object.is_token())
        })
        .map(exile)
        .collect()
}

/// Whether the spell has delve, printed or given to it (rule 702.66a).
pub(in crate::game) fn applies(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> bool {
    matches!(subject, InFlightSubject::Cast(spell)
        if engine.card_definition(spell)
            .is_some_and(|definition| engine.pack.has_keyword(definition, "Delve")))
        || crate::game::spell_change::grants_while_cast(
            engine,
            player,
            subject,
            &vizier_rules::SpellAbility::Delve,
        )
}

pub(in crate::game) const fn exile(source: ObjectId) -> ManaAbilityActivation {
    ManaAbilityActivation {
        source,
        ability_ordinal: DELVE_ORDINAL,
        mana_kind: None,
        sacrifice: None,
        counters_removed: None,
    }
}

pub(in crate::game) fn from_mana_sacrifice(
    engine: &MagicEngine,
    player: PlayerId,
    activation: ManaAbilityActivation,
) -> Option<ManaAbilityActivation> {
    let source = activation.source;
    let definition =
        engine.effective_mana_ability_definition(source, activation.ability_ordinal)?;
    let disposition = definition.activation.as_ref()?.source_disposition;
    if !disposition.is_sacrifice() || engine.owner(source) != Some(player) {
        return None;
    }
    let request = engine
        .activation_source_disposition_request(source, disposition)
        .ok()??;
    let request = [request];
    let requests = crate::game::damage_death_replacement::replace_death_requests(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        &request,
    )
    .ok()?;
    let transition = engine.zone_batch(&requests).ok()?.transitions.pop()?;
    graveyard_successor(engine, player, &transition).map(|_| exile(source))
}

fn graveyard_successor(
    engine: &MagicEngine,
    player: PlayerId,
    transition: &crate::state::ZoneTransition,
) -> Option<ObjectId> {
    let location = engine.location(ZoneKind::Graveyard, Some(player));
    let mut cards = transition
        .successors
        .iter()
        .filter(|entry| entry.object.location == location && !entry.object.is_token());
    let first = cards.next()?.object.id;
    cards.next().is_none().then_some(first)
}

pub(in crate::game) fn unit(activation: ManaAbilityActivation) -> ManaUnit {
    ManaUnit {
        kind: ManaKind::Colorless,
        amount: 1_i64.into(),
        source: ObjectReference::Live(activation.source),
        produced_by: DELVE_PAYMENT_EVENT,
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Never,
    }
}

pub(in crate::game) fn paid_cards(
    record: &crate::state::PaymentRecord,
) -> impl Iterator<Item = ManaAbilityActivation> + '_ {
    record.payments.iter().filter_map(|entry| {
        if entry.produced_by == DELVE_PAYMENT_EVENT
            && let RulesSource::Object(ObjectReference::Live(source)) = entry.source
        {
            Some(exile(source))
        } else {
            None
        }
    })
}

fn exile_request(engine: &MagicEngine, object: ObjectId) -> ZoneChangeRequest {
    ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Exile, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
}

/// Resolve contingent picks against the actual cost prefix. The decision names
/// the mana source, while the exile and payment record name its successor.
pub(in crate::game) fn settle(
    engine: &MagicEngine,
    meta: crate::MagicCommandMeta,
    player: PlayerId,
    subject: InFlightSubject,
    plan: &mut super::ManaSourcePaymentPlan,
    record: Option<&mut crate::state::PaymentRecord>,
) -> Result<(), crate::CommandRejection> {
    use crate::CommandRejection::CannotPay;
    let selected = std::mem::take(&mut plan.delve);
    if selected.is_empty() {
        return Ok(());
    }
    let location = engine.location(ZoneKind::Graveyard, Some(player));
    let source = RulesSource::Object(ObjectReference::Live(subject.object()));
    let events = if selected
        .iter()
        .any(|id| !engine.objects_in(location).contains(id))
    {
        let prefix = crate::game::command::BoundaryPlan {
            before: plan.mutations.clone(),
            zone_change_batches: plan.zone_change_batches.clone(),
            ..Default::default()
        };
        engine
            .preview_boundary_prefix_events(meta, source, prefix)
            .map_err(|_| CannotPay)?
            .1
    } else {
        Vec::new()
    };
    let mut remapped = std::collections::BTreeMap::new();
    let mut requests = Vec::with_capacity(selected.len());
    for id in selected {
        let object = if engine.objects_in(location).contains(&id) {
            id
        } else {
            let successor = events
                .iter()
                .find_map(|event| match &event.kind {
                    MagicEventKind::ZoneChanged(batch) => batch
                        .transitions
                        .iter()
                        .find(|transition| transition.old_object == id)
                        .and_then(|transition| graveyard_successor(engine, player, transition)),
                    _ => None,
                })
                .ok_or(CannotPay)?;
            remapped.insert(id, successor);
            successor
        };
        requests.push(exile_request(engine, object));
    }
    if let Some(record) = record {
        for entry in &mut record.payments {
            if entry.produced_by == DELVE_PAYMENT_EVENT
                && let RulesSource::Object(ObjectReference::Live(id)) = &mut entry.source
                && let Some(successor) = remapped.get(id)
            {
                *id = *successor;
            }
        }
    }
    if let Some(host) = crate::game::exile_record::reading_card(
        &engine.state,
        engine.pack.catalog(),
        subject.object(),
    ) {
        crate::game::exile_record::mark(&engine.state, &mut requests, host);
    }
    plan.zone_change_batches.push(requests);
    Ok(())
}

/// Every chosen card must actually replace a generic mana payment (702.66b).
/// Refusal precedes all zone changes, so overpayment cannot exile extra cards.
pub(in crate::game) fn finalize_payment(
    payment: &mut super::super::mana::ManaPayment,
    event: EventSeq,
) -> bool {
    if payment.remaining.iter().any(is_delve_unit) {
        return false;
    }
    for entry in &mut payment.record.payments {
        if entry.produced_by == DELVE_PAYMENT_EVENT {
            entry.produced_by = event;
        }
    }
    true
}

#[cfg(test)]
#[path = "payment_delve_tests.rs"]
pub(in crate::game) mod tests;
