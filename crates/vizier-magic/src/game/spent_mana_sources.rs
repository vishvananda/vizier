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

/// The distinct sources of one payment, as each is read now.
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
        if !sources.contains(&source) {
            sources.push(source);
        }
    }
    Some(sources)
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
            .filter(|record| record.kind == super::casting_mana::MARKER)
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
