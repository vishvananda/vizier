//! CR 701.67 payment assistance: tapping is a cost, never mana production.
use super::super::in_flight::InFlightSubject;
use super::{MagicEngine, ManaAbilityActivation};
use crate::state::{
    ManaExpiry, ManaKind, ManaUnit, ObjectReference, ObjectRole, StackChoices, ZoneKind,
};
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
    if super::super::resolution_evaluation::mana_payment::waterbend_maximum(engine).is_some()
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
    let choices = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject == subject)
        .and_then(|cursor| match &cursor.stage {
            super::super::in_flight::InFlightStage::Payment(choices) => Some(choices),
            _ => None,
        });
    casting_cost_with(engine, subject, choices)
}

/// The fixed waterbend of the spell and that of the chosen casting form.
pub(in crate::game) fn casting_cost_with(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: Option<&StackChoices>,
) -> Option<u32> {
    if !matches!(
        subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) {
        return None;
    }
    let form = choices
        .and_then(|choices| crate::game::casting_branch::selected_cost(engine, subject, choices));
    engine
        .ability_for_subject(subject)?
        .additional_costs
        .iter()
        .chain(form.into_iter().flat_map(|form| &form.additional_costs))
        .try_fold(None, |total, cost| match stated_amount(cost, choices) {
            Some(amount) => Some(Some(total.unwrap_or(0_u32).checked_add(amount)?)),
            None => Some(total),
        })?
}

/// The waterbend amount of one part of a casting cost. A part that the
/// announced X fixes has none before X is announced.
fn stated_amount(
    cost: &vizier_content_magic::AdditionalCostDefinition,
    choices: Option<&StackChoices>,
) -> Option<u32> {
    use vizier_content_magic::{AdditionalCostDefinition as Cost, CostAmount};
    if let Cost::Waterbend(amount) = cost {
        return Some(u32::from(*amount));
    }
    let Cost::Counted {
        each,
        amount: CostAmount::ChosenX,
        ..
    } = cost
    else {
        return None;
    };
    let Cost::Waterbend(each) = **each else {
        return None;
    };
    let x = choices?.variables.get(&crate::state::VariableId(0))?.get();
    u32::try_from(x).ok()?.checked_mul(u32::from(each))
}

/// Every permanent that can help to pay a waterbend cost.
pub(in crate::game) fn helper_count(engine: &MagicEngine, player: PlayerId) -> usize {
    helpers(engine, player).len()
}

/// The generic mana that helpers can pay of the waterbend of a chosen form,
/// before payment records the form. A helper that also makes mana is left out,
/// so no permanent counts twice. One pass over the sources and the helpers.
pub(in crate::game) fn form_help(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> u32 {
    // A recorded or printed waterbend already offers the helpers.
    if casting_cost(engine, subject).is_some() {
        return 0;
    }
    let Some(amount) = casting_cost_with(engine, subject, Some(choices))
        .or_else(|| announced_activation(engine, subject, choices))
    else {
        return 0;
    };
    let makers: std::collections::BTreeSet<_> = engine
        .payment_mana_candidates(player, subject, false)
        .into_iter()
        .filter(|activation| !is_waterbend(*activation))
        .map(|activation| activation.source)
        .collect();
    let count = helpers(engine, player)
        .into_iter()
        .filter(|helper| !makers.contains(&helper.source))
        .count();
    amount.min(u32::try_from(count).unwrap_or(u32::MAX))
}

/// The waterbend of an activation whose X is not recorded yet: the cost that
/// `choices` announce. `maximum` reads X from the payment cursor, so before
/// payment it gives the helpers no amount to pay (rule 701.67a).
fn announced_activation(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<u32> {
    let recorded = engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject == subject
            && matches!(
                cursor.stage,
                super::super::in_flight::InFlightStage::Payment(_)
            )
    });
    if recorded || choices.variables.is_empty() {
        return None;
    }
    let InFlightSubject::ActivatedAbility(activation) = subject else {
        return None;
    };
    activation_amount(engine, activation, &choices.variables)
}

/// The generic mana of the waterbend cost of an activation.
fn activation_amount(
    engine: &MagicEngine,
    activation: super::super::AbilityActivation,
    variables: &std::collections::BTreeMap<crate::state::VariableId, crate::state::GameInt>,
) -> Option<u32> {
    let ability = engine
        .effective_activated_ability_definition(activation.source, activation.ability_ordinal)?;
    if ability.activation.as_ref()?.dynamic_mana_cost
        != Some(vizier_content_magic::ActivationManaCost::Waterbend)
    {
        return None;
    }
    engine
        .locked_activation_mana_cost_for_source(activation.source, ability, variables)?
        .into_iter()
        .try_fold(0_u32, |total, requirement| {
            if let crate::state::ManaRequirement::Generic(amount) = requirement {
                total.checked_add(u32::try_from(amount.get()).ok()?)
            } else {
                Some(total)
            }
        })
}

/// The requirements that remain when helpers pay `help` generic mana.
pub(in crate::game) fn without_help(
    requirements: &[crate::state::ManaRequirement],
    help: u32,
) -> Vec<crate::state::ManaRequirement> {
    let mut left = i64::from(help);
    requirements
        .iter()
        .copied()
        .map(|requirement| {
            if let crate::state::ManaRequirement::Generic(amount) = requirement {
                let paid = left.min(amount.get().max(0));
                left -= paid;
                crate::state::ManaRequirement::Generic(vizier_core::CheckedI64::new(
                    amount.get() - paid,
                ))
            } else {
                requirement
            }
        })
        .collect()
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

/// Tapping to waterbend pays generic mana and spends none (rule 701.67a).
pub(in crate::game) fn finalize(payment: &mut super::super::mana::ManaPayment) {
    payment.remaining.retain(|unit| !is_waterbend_unit(unit));
    payment
        .record
        .payments
        .retain(|entry| entry.produced_by != WATERBEND_PAYMENT_EVENT);
}

/// Whether `maximum` reads the X of this activation from the payment cursor:
/// its helpers pay up to the X that the cursor records (rule 701.67a). The
/// cursor stays in place while such a payment is read.
pub(in crate::game) fn reads_cursor(ability: &vizier_content_magic::AbilityDefinition) -> bool {
    ability
        .activation
        .as_ref()
        .and_then(|cost| cost.dynamic_mana_cost)
        == Some(vizier_content_magic::ActivationManaCost::Waterbend)
}

pub(in crate::game) fn maximum(engine: &MagicEngine, subject: InFlightSubject) -> Option<u32> {
    if engine
        .in_flight
        .as_ref()
        .is_some_and(|cursor| cursor.subject == subject)
        && let Some(maximum) =
            super::super::resolution_evaluation::mana_payment::waterbend_maximum(engine)
    {
        return Some(maximum);
    }
    if let Some(cost) = casting_cost(engine, subject) {
        return Some(cost);
    }
    let InFlightSubject::ActivatedAbility(activation) = subject else {
        return None;
    };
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
    activation_amount(engine, activation, &variables)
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
