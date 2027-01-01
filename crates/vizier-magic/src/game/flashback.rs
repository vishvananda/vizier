//! Flashback permission and provenance for spells cast from the graveyard.

use vizier_content_magic::{AdditionalCostDefinition, CostExprId, FaceDefId, FaceDefinition};

use super::in_flight::InFlightSubject;
use super::{MagicEngine, ObjectId, PlayerId};
use crate::CardPack;
use crate::state::StackChoices;
use crate::state::{CastMethod, ObjectRole, RuleTag, ZoneKind};
use vizier_content_magic::AbilityDefId;

/// CR 702.34: this cast method carries the leave-stack exile replacement.
pub(super) const FLASHBACK_CAST: RuleTag = RuleTag(70_234);

pub(super) fn cost_id(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<CostExprId> {
    let current = engine.state.active_object(object)?;
    (current.location == engine.location(ZoneKind::Graveyard, Some(player))
        && engine.owner(object) == Some(player))
    .then_some(())?;
    let face = engine.pack.default_face(engine.card_definition(object)?)?;
    let held = super::casting_abilities::held(engine, object);
    super::casting_abilities::flashback(&engine.pack, face, held.as_deref())
}

/// The price of each other grant. The default is the printed flashback
/// cost when present. Even when its mana matches, the printed alternative
/// may require additional payments that do not belong to a grant.
pub(super) fn alternatives(
    engine: &MagicEngine,
    subject: InFlightSubject,
    player: PlayerId,
) -> Vec<(AbilityDefId, CostExprId)> {
    let InFlightSubject::Cast(object) = subject else {
        return Vec::new();
    };
    if !engine.pack.rules_graveyard_cards()
        || !engine.object_in_player_region(object, ZoneKind::Graveyard, player)
        || engine.owner(object) != Some(player)
    {
        return Vec::new();
    }
    let pack = &engine.pack;
    let Some(face) = engine
        .card_definition(object)
        .and_then(|id| pack.default_face(id))
    else {
        return Vec::new();
    };
    let Some(current) = super::casting_abilities::held(engine, object) else {
        return Vec::new();
    };
    let Some(primary) = super::casting_abilities::flashback(pack, face, Some(&current)) else {
        return Vec::new();
    };
    let mut prices = Vec::new();
    let has_parts =
        face.flashback_cost == Some(primary) && !face.flashback_additional_costs.is_empty();
    for &id in &current.abilities {
        let Some(price) = super::casting_abilities::named_flashback(pack, face, id) else {
            continue;
        };
        let same = |other| pack.catalog().cost(price) == pack.catalog().cost(other);
        if (has_parts || !same(primary)) && !prices.iter().any(|&(_, cost)| same(cost)) {
            prices.push((id, price));
        }
    }
    prices
}

/// Resolve the election against the current incarnation, never against
/// just the pack. This also rejects an expired or unrelated grant.
pub(super) fn elected(
    engine: &MagicEngine,
    subject: InFlightSubject,
    player: PlayerId,
    choices: &StackChoices,
) -> Option<CostExprId> {
    let named = choices.offered?;
    alternatives(engine, subject, player)
        .into_iter()
        .find_map(|(id, cost)| (id == named).then_some(cost))
}

pub(super) fn label(engine: &MagicEngine, price: CostExprId) -> Option<String> {
    let mana = engine
        .pack
        .catalog()
        .cost(price)?
        .symbols
        .iter()
        .map(vizier_content_magic::mana_symbol_text)
        .collect::<String>();
    Some(format!("Flashback — {mana}"))
}

/// The one kind of offered flashback price that can ask the player for X.
/// The election itself is checked against the live grant at each boundary.
pub(super) fn variable_election(
    engine: &MagicEngine,
    subject: InFlightSubject,
) -> Option<AbilityDefId> {
    let InFlightSubject::Cast(object) = subject else {
        return None;
    };
    let id = super::offered_cost::elected(engine, object)?;
    let face = engine.pack.default_face(engine.card_definition(object)?)?;
    let price = super::casting_abilities::named_flashback(&engine.pack, face, id)?;
    engine.pack.cost_contains_x(price).then_some(id)
}

/// An alternative cost without X forces the X in the mana cost to zero
/// (107.3b). The default grant is not necessarily a named election.
pub(super) fn fixed_price(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    choices: &StackChoices,
) -> bool {
    if !engine.pack.rules_graveyard_cards() {
        return false;
    }
    let cost = if choices.offered.is_some() {
        elected(engine, InFlightSubject::Cast(object), player, choices)
    } else {
        cost_id(engine, object, player).filter(|_| face(engine, object).is_none())
    };
    cost.is_some_and(|cost| !engine.pack.cost_contains_x(cost))
}

/// The face whose printed flashback cost a cast of this graveyard card pays.
pub(super) fn face(engine: &MagicEngine, object: ObjectId) -> Option<&FaceDefinition> {
    if super::offered_cost::elected(engine, object).is_some() {
        return None;
    }
    let cost = cost_id(engine, object, engine.owner(object)?)?;
    engine
        .pack
        .default_face(engine.card_definition(object)?)
        .filter(|face| face.flashback_cost == Some(cost))
}

/// The parts other than mana that a spell's flashback cast paid.
pub(in crate::game) fn paid_parts<'a>(
    pack: &'a CardPack,
    spell: &crate::state::SpellState,
    face: FaceDefId,
) -> &'a [AdditionalCostDefinition] {
    if spell.cast_via != CastMethod::Alternative(FLASHBACK_CAST) || spell.choices.offered.is_some()
    {
        return &[];
    }
    pack.catalog()
        .face(face)
        .map_or(&[], |face| &face.flashback_additional_costs)
}

pub(super) fn can_cast(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    cost_id(engine, object, player).is_some()
}

/// Whether the cast of `object` is a flashback cast: the one that is announced,
/// or the one that its owner can announce from the graveyard.
pub(super) fn casting(engine: &MagicEngine, object: ObjectId) -> bool {
    let spell = engine
        .state
        .active_object(object)
        .and_then(|current| match &current.role {
            ObjectRole::Spell(spell) => Some(spell.cast_via),
            _ => None,
        });
    match spell {
        Some(cast_via) => cast_via == CastMethod::Alternative(FLASHBACK_CAST),
        None => engine
            .owner(object)
            .is_some_and(|owner| can_cast(engine, object, owner)),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeMap;

    use crate::CardPack;
    use crate::state::{Color, ManaRequirement};

    pub(crate) fn assert_printed_flashback_cost_is_distinct_from_normal_spell_cost() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007234","name":"Generic Flashback Destruction","layout":"normal","mana_cost":"{1}{R}","type_line":"Instant","oracle_text":"Destroy target artifact.\nFlashback {5}{U}{U}","keywords":["Flashback"]}"#;
        let pack = CardPack::from_json_lines(source).expect("flashback pack");
        let card = pack
            .id_for_oracle("00000000-0000-4000-8000-000000007234")
            .expect("card");
        let face = pack.default_face(card).expect("face");
        let flashback = face.flashback_cost.expect("printed flashback cost");
        assert_eq!(
            pack.locked_cost_options(flashback, &BTreeMap::new(), false),
            Some(vec![vec![
                ManaRequirement::Generic(5_i64.into()),
                ManaRequirement::Colored(Color::Blue, 1_i64.into()),
                ManaRequirement::Colored(Color::Blue, 1_i64.into()),
            ]])
        );
        assert_ne!(face.mana_cost, flashback);
    }
}

#[cfg(test)]
#[path = "flashback_checkpoint_tests.rs"]
mod checkpoint_tests;
