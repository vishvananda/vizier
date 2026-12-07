//! CR 701.67 payment assistance: tapping is a cost, never mana production.
use super::super::in_flight::InFlightSubject;
use super::{MagicEngine, ManaAbilityActivation};
use crate::state::{ManaExpiry, ManaKind, ManaUnit, ObjectReference, ObjectRole, ZoneKind};
use vizier_core::{EventSeq, PlayerId};

const WATERBEND_ORDINAL: u32 = u32::MAX - 2;
const WATERBEND_PAYMENT_EVENT: EventSeq = EventSeq(u64::MAX - 2);

pub(in crate::game) const fn is_waterbend(activation: ManaAbilityActivation) -> bool {
    activation.ability_ordinal == WATERBEND_ORDINAL
}

pub(in crate::game) const fn is_waterbend_unit(unit: &ManaUnit) -> bool {
    unit.produced_by.0 == WATERBEND_PAYMENT_EVENT.0 && matches!(unit.expires, ManaExpiry::Never)
}

pub(super) fn available(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Vec<ManaAbilityActivation> {
    if super::super::resolution_evaluation::waterbend::current(engine).is_some()
        && engine
            .in_flight
            .as_ref()
            .is_some_and(|cursor| cursor.subject == subject)
    {
        return helpers(engine, player);
    }
    if casting_cost(engine, subject).is_some() {
        return helpers(engine, player);
    }
    let InFlightSubject::ActivatedAbility(activation) = subject else {
        return Vec::new();
    };
    let Some(ability) = engine
        .effective_activated_ability_definition(activation.source, activation.ability_ordinal)
    else {
        return Vec::new();
    };
    if ability.activation.as_ref().is_none_or(|cost| {
        cost.dynamic_mana_cost != Some(vizier_content_magic::ActivationManaCost::Waterbend)
    }) {
        return Vec::new();
    }
    helpers(engine, player)
}

pub(in crate::game) fn casting_cost(engine: &MagicEngine, subject: InFlightSubject) -> Option<u32> {
    if !matches!(
        subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) {
        return None;
    }
    engine
        .ability_for_subject(subject)?
        .additional_costs
        .iter()
        .try_fold(None, |total, cost| {
            if let vizier_content_magic::AdditionalCostDefinition::Waterbend(amount) = cost {
                Some(Some(
                    total.unwrap_or(0_u32).checked_add(u32::from(*amount))?,
                ))
            } else {
                Some(total)
            }
        })?
}

fn helpers(engine: &MagicEngine, player: PlayerId) -> Vec<ManaAbilityActivation> {
    engine.objects_in(engine.location(ZoneKind::Battlefield, None)).iter().copied()
        .filter(|source| engine.controller(*source) == Some(player))
        .filter(|source| engine.current_characteristics_shared(*source).is_ok_and(|current| ["Creature", "Artifact"].into_iter().any(|name| engine.pack.catalog().registries.card_types.id_for(name).is_some_and(|kind| current.type_line.card_types.contains(&kind)))))
        .filter(|source| engine.state.objects().get(*source).is_some_and(|object| matches!(&object.role, ObjectRole::Permanent(value) if !value.tapped && !value.phased_out)))
        .map(|source| ManaAbilityActivation { source, ability_ordinal: WATERBEND_ORDINAL, mana_kind: None, counters_removed: None, sacrifice: None, })
        .collect()
}

pub(in crate::game) fn unit(activation: ManaAbilityActivation) -> ManaUnit {
    ManaUnit {
        kind: ManaKind::Colorless,
        amount: 1_i64.into(),
        source: ObjectReference::Live(activation.source),
        produced_by: WATERBEND_PAYMENT_EVENT,
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Never,
    }
}

pub(in crate::game) fn finalize(payment: &mut super::super::mana::ManaPayment, event: EventSeq) {
    payment.remaining.retain(|unit| !is_waterbend_unit(unit));
    for unit in &mut payment.record.payments {
        if unit.produced_by == WATERBEND_PAYMENT_EVENT {
            unit.produced_by = event;
        }
    }
}

pub(in crate::game) fn maximum(engine: &MagicEngine, subject: InFlightSubject) -> Option<u32> {
    if engine
        .in_flight
        .as_ref()
        .is_some_and(|cursor| cursor.subject == subject)
        && let Some(request) = super::super::resolution_evaluation::waterbend::current(engine)
    {
        return Some(request.cost);
    }
    if let Some(cost) = casting_cost(engine, subject) {
        return Some(cost);
    }
    let InFlightSubject::ActivatedAbility(activation) = subject else {
        return None;
    };
    let ability = engine
        .effective_activated_ability_definition(activation.source, activation.ability_ordinal)?;
    if ability.activation.as_ref()?.dynamic_mana_cost
        != Some(vizier_content_magic::ActivationManaCost::Waterbend)
    {
        return None;
    }
    let variables = engine
        .in_flight
        .as_ref()
        .and_then(|cursor| match &cursor.stage {
            super::super::in_flight::InFlightStage::Payment(choices) => {
                Some(choices.variables.clone())
            }
            _ => None,
        })
        .unwrap_or_default();
    engine
        .locked_activation_mana_cost_for_source(activation.source, ability, &variables)?
        .into_iter()
        .try_fold(0_u32, |total, requirement| {
            if let crate::state::ManaRequirement::Generic(amount) = requirement {
                total.checked_add(u32::try_from(amount.get()).ok()?)
            } else {
                Some(total)
            }
        })
}

pub(in crate::game) fn bound_units(pool: &[ManaUnit], available: &mut [i64], maximum: u32) {
    let mut remaining = i64::from(maximum);
    for (unit, available) in pool.iter().zip(available) {
        if is_waterbend_unit(unit) {
            *available = (*available).min(remaining);
            remaining -= *available;
        }
    }
}

#[cfg(test)]
#[path = "payment_waterbend_cast_tests.rs"]
mod cast_tests;

#[cfg(test)]
#[path = "payment_waterbend_tests.rs"]
pub(in crate::game) mod tests;

#[cfg(test)]
#[path = "payment_waterbend_view_tests.rs"]
mod view_tests;
