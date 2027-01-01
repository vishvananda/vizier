//! The sources of the mana spent on an object (rules 106.3 and 601.2h). Each
//! payment names the object that made its mana. That object is read as it is,
//! or as it last was when it left (rule 608.2h).
//!
//! A spell or an ability on the stack reads its own payment. A permanent reads
//! the records that it took from the spell that it was (`casting_mana`, rule
//! 400.7d). Work: the payments of one object.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::query::RulesQuery;
use crate::state::{
    CastMethod, ObjectReference, ObjectRole, PaymentRecord, RulesSource, TypedValue,
};

/// The source of each mana of one payment, as each is read now. A source
/// that paid two mana is there twice (rule 106.3).
pub(super) fn of_payment(
    query: RulesQuery<'_>,
    payment: &PaymentRecord,
) -> Option<Vec<ObjectReference>> {
    let mut sources = Vec::new();
    for paid in &payment.payments {
        if paid.amount <= crate::state::GameInt::ZERO {
            continue;
        }
        // Mana that a rule let a player spend has no source object.
        let source = match &paid.source {
            RulesSource::Object(source) => source,
            RulesSource::Ability(_) | RulesSource::Rule(_) | RulesSource::Format(_) => continue,
        };
        let source = query.as_it_last_was(source)?.into_owned();
        sources.extend(std::iter::repeat_n(source, units(paid.amount)));
    }
    Some(sources)
}

/// The entries of one source. A payment above the bound of a selection keeps
/// one entry more than the bound, so that a count of it fails and is not
/// short.
pub(super) fn units(amount: crate::state::GameInt) -> usize {
    let bound = usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1;
    usize::try_from(amount.get()).map_or(bound, |mana| mana.min(bound))
}

/// The sources of the mana spent on `object`. An object that no mana paid for
/// has none.
pub(super) fn of(query: RulesQuery<'_>, object: &ObjectReference) -> Option<Vec<ObjectReference>> {
    let object = query.as_it_last_was(object)?;
    let state = query.reference_object(&object)?;
    match &state.role {
        ObjectRole::Spell(spell) if spell.cast_via != CastMethod::Copy => {
            of_payment(query, &spell.payment)
        }
        ObjectRole::StackAbility(ability) => of_payment(query, &ability.payment),
        ObjectRole::Permanent(_) => state
            .designations
            .iter()
            .filter(|record| {
                record.kind == super::casting_mana::MARKER
                    && record.slot == super::casting_mana::SOURCE_SLOT
            })
            .filter_map(|record| match &record.value {
                TypedValue::Object(source) => Some(source),
                TypedValue::Bool(_)
                | TypedValue::Integer(_)
                | TypedValue::Player(_)
                | TypedValue::Component(_)
                | TypedValue::AbilityDefinition(_)
                | TypedValue::BasicLandType(_)
                | TypedValue::CardDefinition(_)
                | TypedValue::CardName(_)
                | TypedValue::CreatureType(_)
                | TypedValue::CardType(_)
                | TypedValue::Color(_)
                | TypedValue::KeywordAbility(_)
                | TypedValue::Rule(_) => None,
            })
            .map(|source| {
                query
                    .as_it_last_was(source)
                    .map(std::borrow::Cow::into_owned)
            })
            .collect(),
        ObjectRole::Spell(_)
        | ObjectRole::ZoneCard
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => Some(Vec::new()),
    }
}

/// The sources of the mana that cast the resolving spell, or the source of the
/// resolving ability.
pub(super) fn of_casting(query: RulesQuery<'_>) -> Option<Vec<ObjectReference>> {
    if let Some(spell) = query.entering_spell() {
        return of(query, &ObjectReference::Live(spell));
    }
    let resolving = query.active_flow().stack.resolving.as_ref()?;
    match &query.reference_object(resolving)?.role {
        ObjectRole::StackAbility(ability) => of(query, &ability.source),
        ObjectRole::Spell(_) => of(query, resolving),
        ObjectRole::Permanent(_)
        | ObjectRole::ZoneCard
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => Some(Vec::new()),
    }
}

/// The sources of the mana spent to activate the ability that is resolving
/// (rule 602.2b). None outside a resolution.
pub(super) fn of_activation(query: RulesQuery<'_>) -> Option<Vec<ObjectReference>> {
    if let Some(payment) = query.activation_payment() {
        return of_payment(query, payment);
    }
    let resolving = query.active_flow().stack.resolving.as_ref()?;
    match &query.reference_object(resolving)?.role {
        ObjectRole::StackAbility(ability) => of_payment(query, &ability.payment),
        ObjectRole::Spell(_)
        | ObjectRole::Permanent(_)
        | ObjectRole::ZoneCard
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => Some(Vec::new()),
    }
}

/// Other stack objects do not supply an activation receipt.
fn activation_mana(query: RulesQuery<'_>) -> Option<super::mana_spent::CastingMana> {
    if let Some(payment) = query.activation_payment() {
        return Some(super::mana_spent::CastingMana::from_payment(payment));
    }
    let resolving = query.active_flow().stack.resolving.as_ref()?;
    match &query.reference_object(resolving)?.role {
        ObjectRole::StackAbility(ability) => match ability.kind {
            crate::state::StackAbilityKind::Activated => Some(
                super::mana_spent::CastingMana::from_payment(&ability.payment),
            ),
            crate::state::StackAbilityKind::Triggered { .. }
            | crate::state::StackAbilityKind::ReflexiveTriggered { .. } => None,
        },
        ObjectRole::Spell(_)
        | ObjectRole::Permanent(_)
        | ObjectRole::ZoneCard
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => None,
    }
}

pub(super) fn activation_colors(query: RulesQuery<'_>) -> Option<i64> {
    Some(activation_mana(query)?.colors())
}

/// Mana spent as though it were a different color still has its actual color.
pub(super) fn activation_color_mask(
    query: RulesQuery<'_>,
) -> Option<vizier_content_magic::ColorSet> {
    let spent = activation_mana(query)?;
    let mut colors = vizier_content_magic::ColorSet::default();
    for color in vizier_content_magic::ManaColor::ALL {
        if spent.spent(Some(color)) > 0 {
            colors.insert(color);
        }
    }
    Some(colors)
}
