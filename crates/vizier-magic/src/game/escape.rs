//! CR 702.138: a graveyard alternative cost, without a leave-stack replacement.
use super::in_flight::InFlightSubject;
use super::{MagicEngine, ObjectId, PlayerId};
use crate::state::{RuleTag, StackChoices, ZoneKind};
use vizier_content_magic::{AbilityDefId, EscapeDefinition};

pub(super) const ESCAPE_CAST: RuleTag = RuleTag(70_238);

pub(super) fn definition(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<EscapeDefinition> {
    let current = engine.state.active_object(object)?;
    (current.location == engine.location(ZoneKind::Graveyard, Some(player))
        && engine.owner(object) == Some(player))
    .then_some(())?;
    let face = engine.pack.default_face(engine.card_definition(object)?)?;
    let held = super::casting_abilities::held(engine, object);
    super::casting_abilities::escape(&engine.pack, face, held.as_deref())
}

/// Other escape prices in announcement order. Keep the ability identity
/// for payment, but collapse repeated grants of the same cost (CR 118.9a).
pub(super) fn alternatives(
    engine: &MagicEngine,
    subject: InFlightSubject,
    player: PlayerId,
) -> Vec<(AbilityDefId, EscapeDefinition)> {
    let InFlightSubject::Cast(object) = subject else {
        return Vec::new();
    };
    if !engine.pack.rules_graveyard_cards()
        || !engine.object_in_player_region(object, ZoneKind::Graveyard, player)
    {
        return Vec::new();
    }
    let Some(face) = engine
        .card_definition(object)
        .and_then(|card| engine.pack.default_face(card))
    else {
        return Vec::new();
    };
    let Some(current) = super::casting_abilities::held(engine, object) else {
        return Vec::new();
    };
    let pack = &engine.pack;
    let Some(primary) = super::casting_abilities::escape(pack, face, Some(&current)) else {
        return Vec::new();
    };
    let mut prices = Vec::new();
    for &id in &current.abilities {
        let Some(price) = super::casting_abilities::named_escape(pack, face, id) else {
            continue;
        };
        let same = |other: &EscapeDefinition| {
            price.exile_count == other.exile_count
                && pack.catalog().cost(price.cost) == pack.catalog().cost(other.cost)
        };
        if !same(&primary) && !prices.iter().any(|(_, other)| same(other)) {
            prices.push((id, price));
        }
    }
    prices
}

/// Resolve an offered ability against this recipient's current grants.
/// An unrelated cost or an expired grant cannot supply either component.
pub(super) fn elected(
    engine: &MagicEngine,
    subject: InFlightSubject,
    player: PlayerId,
    choices: &StackChoices,
) -> Option<EscapeDefinition> {
    let named = choices.offered?;
    alternatives(engine, subject, player)
        .into_iter()
        .find_map(|(id, price)| (id == named).then_some(price))
}

pub(super) fn label(engine: &MagicEngine, price: &EscapeDefinition) -> Option<String> {
    let cost = engine.pack.catalog().cost(price.cost)?;
    let mana = cost
        .symbols
        .iter()
        .map(vizier_content_magic::mana_symbol_text)
        .collect::<String>();
    let n = price.exile_count;
    let noun = if n == 1 { "card" } else { "cards" };
    Some(format!(
        "Escape — {mana}, exile {n} other {noun} from your graveyard"
    ))
}

pub(super) fn can_cast(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    definition(engine, object, player).is_some()
}

pub(super) fn cost_id(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<vizier_content_magic::CostExprId> {
    Some(definition(engine, object, player)?.cost)
}

#[cfg(test)]
#[path = "escape_tests.rs"]
pub(in crate::game) mod tests;
