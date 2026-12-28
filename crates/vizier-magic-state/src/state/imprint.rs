//! CR 607 links are scoped to one source incarnation and one ability origin.
//! Intrinsic abilities use the source as their origin; gained abilities use
//! the card that supplied the ability, even when their definitions are equal.
use super::{
    CharacteristicError, CharacteristicRules, EffectKind, MagicState, ObjectReference,
    RuleQueryKind, RuleTag, RulesSource, TypedValue, ZoneKind,
};
use vizier_content_magic::{AbilityDefId, AbilityKind, DefinitionCatalog};
use vizier_core::ObjectId;

pub const LINKED_CARD: RuleTag = RuleTag(607_002);

/// Only this exact exile incarnation can supply the gained abilities.
/// Once it departs, the retained record can never apply to a successor.
pub fn current_card(state: &MagicState, effect: &super::EffectState) -> Option<ObjectId> {
    let [
        TypedValue::Object(ObjectReference::Live(card)),
        TypedValue::Integer(_),
        TypedValue::Object(_),
    ] = effect.captured.as_slice()
    else {
        return None;
    };
    let object = state.objects().get(*card)?;
    (object.game == effect.game
        && state
            .instances
            .get(object.game)?
            .regions
            .get(object.location.region)?
            .kind
            == ZoneKind::Exile)
        .then_some(*card)
}

fn card_for_origin(
    query: &super::RuleQueryEffect,
    captured: &[TypedValue],
    group: u32,
    origin: &ObjectReference,
) -> Option<ObjectId> {
    if query.kind != RuleQueryKind::Permission
        || query.query != LINKED_CARD
        || query.predicate.is_some()
        || query.priority != 0
    {
        return None;
    }
    let [
        TypedValue::Object(ObjectReference::Live(card)),
        TypedValue::Integer(link),
        TypedValue::Object(donor),
    ] = captured
    else {
        return None;
    };
    (*link == i64::from(group).into() && donor == origin).then_some(*card)
}

pub fn cards(
    state: &MagicState,
    source: ObjectId,
    group: u32,
    origin: &ObjectReference,
) -> Vec<ObjectId> {
    let mut cards = Vec::new();
    for (_, effect) in state.active_effects() {
        if effect.source != RulesSource::Object(ObjectReference::Live(source)) {
            continue;
        }
        let EffectKind::Query(query) = &effect.kind else {
            continue;
        };
        let Some(card) = card_for_origin(query, &effect.captured, group, origin) else {
            continue;
        };
        if current_card(state, effect) == Some(card) {
            cards.push(card);
        }
    }
    cards.sort_unstable();
    cards.dedup();
    cards
}

pub fn granted_instances(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    group: u32,
) -> Result<Vec<(AbilityDefId, ObjectReference)>, CharacteristicError> {
    let mut abilities = Vec::new();
    for card in cards(state, source, group, &ObjectReference::Live(source)) {
        let current =
            super::characteristics::derive_before_power_toughness(state, catalog, rules, card)?;
        for id in current.abilities {
            let definition = catalog
                .ability(id)
                .ok_or(CharacteristicError::UnknownAbility)?;
            if definition.kind == AbilityKind::Activated {
                abilities.push((id, ObjectReference::Live(card)));
            }
        }
    }
    abilities.sort_unstable_by_key(|(id, origin)| (*id, origin.clone()));
    Ok(abilities)
}

pub(super) fn apply(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    group: u32,
    current: &mut super::CurrentCharacteristics,
) -> Result<bool, CharacteristicError> {
    let granted = granted_instances(state, catalog, rules, source, group)?;
    let changed = !granted.is_empty();
    current
        .abilities
        .extend(granted.into_iter().map(|(id, _)| id));
    current.abilities.sort_unstable();
    Ok(changed)
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::{
        LINKED_CARD, ObjectId, ObjectReference, RuleQueryKind, TypedValue, card_for_origin,
    };
    use crate::state::RuleQueryEffect;

    pub fn linked_exile_refuses_another_group_or_copied_ability_origin() {
        let source = ObjectReference::Live(ObjectId::try_from_parts(1, 1).unwrap());
        let donor = ObjectReference::Live(ObjectId::try_from_parts(2, 1).unwrap());
        let other_incarnation = ObjectReference::Live(ObjectId::try_from_parts(2, 2).unwrap());
        let exiled = ObjectId::try_from_parts(3, 1).unwrap();
        let query = RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: LINKED_CARD,
            predicate: None,
            priority: 0,
        };
        let mut captured = vec![
            TypedValue::Object(ObjectReference::Live(exiled)),
            TypedValue::Integer(7.into()),
            TypedValue::Object(source.clone()),
        ];
        assert_eq!(card_for_origin(&query, &captured, 7, &source), Some(exiled));
        assert_eq!(card_for_origin(&query, &captured, 8, &source), None);
        assert_eq!(card_for_origin(&query, &captured, 7, &donor), None);
        captured[2] = TypedValue::Object(donor.clone());
        assert_eq!(card_for_origin(&query, &captured, 7, &donor), Some(exiled));
        assert_eq!(card_for_origin(&query, &captured, 7, &source), None);
        assert_eq!(
            card_for_origin(&query, &captured, 7, &other_incarnation),
            None
        );
        let mut wrong_kind = query;
        wrong_kind.kind = RuleQueryKind::Restriction;
        assert_eq!(card_for_origin(&wrong_kind, &captured, 7, &donor), None);
        captured.pop();
        assert_eq!(card_for_origin(&query, &captured, 7, &donor), None);
    }
}
