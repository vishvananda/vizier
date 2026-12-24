//! CR 702.126: artifact taps replace generic payment, without producing mana.
use super::super::in_flight::InFlightSubject;
use super::{MagicEngine, ManaAbilityActivation};
use crate::state::{ManaExpiry, ManaKind, ManaUnit, ObjectReference, ObjectRole, ZoneKind};
use vizier_core::{EventSeq, PlayerId};

const IMPROVISE_ORDINAL: u32 = u32::MAX - 3;
const IMPROVISE_PAYMENT_EVENT: EventSeq = EventSeq(u64::MAX - 3);

pub(in crate::game) const fn is_improvise(activation: ManaAbilityActivation) -> bool {
    activation.ability_ordinal == IMPROVISE_ORDINAL
}

pub(in crate::game) const fn is_improvise_unit(unit: &ManaUnit) -> bool {
    unit.produced_by.0 == IMPROVISE_PAYMENT_EVENT.0 && matches!(unit.expires, ManaExpiry::Never)
}

pub(super) fn available(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Vec<ManaAbilityActivation> {
    let InFlightSubject::Cast(spell) = subject else {
        return Vec::new();
    };
    let Some(definition) = engine.card_definition(spell) else {
        return Vec::new();
    };
    if !engine.pack.has_keyword(definition, "Improvise")
        && !crate::game::spell_change::grants_while_cast(
            engine,
            player,
            subject,
            &vizier_rules::SpellAbility::Improvise,
        )
    {
        return Vec::new();
    }
    engine.objects_in(engine.location(ZoneKind::Battlefield, None)).iter().copied()
        .filter(|source| engine.controller(*source) == Some(player))
        .filter(|source| engine.current_characteristics_shared(*source).is_ok_and(|current| {
            engine.pack.catalog().registries.card_types.id_for("Artifact")
                .is_some_and(|kind| current.type_line.card_types.contains(&kind))
        }))
        .filter(|source| engine.state.objects().get(*source).is_some_and(|object| {
            matches!(&object.role, ObjectRole::Permanent(value) if !value.tapped && !value.phased_out)
        }))
        .map(|source| ManaAbilityActivation { source, ability_ordinal: IMPROVISE_ORDINAL, mana_kind: None, counters_removed: None, sacrifice: None, })
        .collect()
}

/// Preserve mana ability ordering, then pay improvise at the cost step.
pub(super) fn ordered_sources(
    sources: &[ManaAbilityActivation],
) -> impl Iterator<Item = &ManaAbilityActivation> {
    sources
        .iter()
        .filter(|source| !is_improvise(**source))
        .chain(sources.iter().filter(|source| is_improvise(**source)))
}

pub(in crate::game) fn unit(activation: ManaAbilityActivation) -> ManaUnit {
    ManaUnit {
        kind: ManaKind::Colorless,
        amount: 1_i64.into(),
        source: ObjectReference::Live(activation.source),
        produced_by: IMPROVISE_PAYMENT_EVENT,
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Never,
    }
}

/// Each artifact must actually pay {1}; unused assistance cannot become mana.
pub(in crate::game) fn finalize_payment(payment: &mut super::super::mana::ManaPayment) -> bool {
    if payment.remaining.iter().any(is_improvise_unit) {
        return false;
    }
    payment
        .record
        .payments
        .retain(|entry| entry.produced_by != IMPROVISE_PAYMENT_EVENT);
    true
}

#[cfg(test)]
#[path = "payment_improvise_tests.rs"]
pub(in crate::game) mod tests;
