//! Record completed cast announcements from their public stack incarnation.

use super::{
    EngineFault, evaluator::RuntimeQueries, query::RulesQuery, query_environment::RulesEnvironment,
};
use crate::state::{
    MagicEventKind, MagicState, ObjectLocation, ObjectReference, ObjectRole, PlayerTurnUsage,
    TurnUsageKind, ZoneChangeBatch, ZoneKind,
};
use vizier_content_magic::SpellCastQualifier;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn outside_hand(
    query: RulesQuery<'_>,
    caster: PlayerId,
    origin: ObjectLocation,
) -> bool {
    origin.region != query.location(ZoneKind::Hand, Some(caster)).region
}

pub(super) fn recorded_cast(
    state: &MagicState,
    environment: RulesEnvironment<'_>,
    batch: &ZoneChangeBatch,
    card: ObjectId,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let Some((object, spell)) = batch
        .transitions
        .iter()
        .filter(|transition| transition.old_object == card)
        .flat_map(|transition| &transition.successors)
        .find_map(|successor| match &successor.object.role {
            ObjectRole::Spell(spell) => Some((&successor.object, spell)),
            _ => None,
        })
    else {
        return Ok(None);
    };
    let game = object.game;
    let flow = state
        .active_or_enclosing_flow(game)
        .ok_or(EngineFault::ZoneTriggerRegion)?;
    let query = environment
        .for_flow(state, flow.address())
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    if object.location != query.location(ZoneKind::Stack, None) {
        return Err(EngineFault::ZoneTriggerRegion);
    }
    let caster = spell.controller;
    let before = &query
        .active_game()
        .players
        .get(&caster)
        .ok_or(EngineFault::ZoneTriggerRegion)?
        .turn_usage;
    let mut after = after_cast(before, outside_hand(query, caster, spell.cast_from))
        .ok_or(EngineFault::SpellCountOverflow)?;
    for qualifier in qualifiers(query, object.id)? {
        let count = &mut after.qualified_spells_cast[qualifier.index()];
        *count = count
            .checked_add(1_i64.into())
            .map_err(|_| EngineFault::SpellCountOverflow)?;
    }
    Ok(Some(MagicEventKind::TurnUsageChanged {
        game,
        player: caster,
        before: before.clone(),
        after,
    }))
}

pub(in crate::game) fn qualifiers(
    query: RulesQuery<'_>,
    object: ObjectId,
) -> Result<impl Iterator<Item = SpellCastQualifier>, EngineFault> {
    let live_current;
    let (card_types, color_bits) = if let Some((face, _)) = query.plain_static_free_face(object) {
        (face.type_line.card_types.as_slice(), face.colors.bits())
    } else {
        live_current = query
            .current_characteristics_shared(object)
            .map_err(|_| EngineFault::Characteristics)?;
        (
            live_current.type_line.card_types.as_slice(),
            live_current.colors.bits(),
        )
    };
    let registry = &query.pack.catalog().registries.card_types;
    let has_type = |name| {
        registry
            .id_for(name)
            .is_some_and(|kind| card_types.contains(&kind))
    };
    let instant = has_type("Instant");
    Ok([
        (SpellCastQualifier::Enchantment, has_type("Enchantment")),
        (SpellCastQualifier::Noncreature, !has_type("Creature")),
        (SpellCastQualifier::Instant, instant),
        (
            SpellCastQualifier::InstantOrSorcery,
            instant || has_type("Sorcery"),
        ),
        (
            SpellCastQualifier::Multicolored,
            color_bits.count_ones() > 1,
        ),
        (
            SpellCastQualifier::ManaCostContainsX,
            query.object_has_card_property(
                &ObjectReference::Live(object),
                vizier_rules::CardProperty::ManaCostContainsX,
            ) == Some(true),
        ),
    ]
    .into_iter()
    .filter_map(|(qualifier, matches)| matches.then_some(qualifier)))
}

pub(super) fn after_cast(
    before: &PlayerTurnUsage,
    outside_own_hand: bool,
) -> Option<PlayerTurnUsage> {
    let mut after = before.clone();
    after.record(TurnUsageKind::SpellCast, 1_i64.into()).ok()?;
    if outside_own_hand {
        after
            .record(TurnUsageKind::NonhandSpellCast, 1_i64.into())
            .ok()?;
    }
    Some(after)
}
