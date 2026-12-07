use vizier_core::{ObjectId, PlayerId};

use super::MagicEngine;
use crate::state::{EffectKind, ObjectReference, ObjectRole, RuleQueryKind, TypedValue, ZoneKind};

/// Whether an exact exiled card incarnation may be played by `player`.
///
/// Each permission captures the object immediately before its move to exile.
/// Only that move's direct successor qualifies; later objects in the same
/// physical lineage do not regain an expired permission.
pub(super) fn allows(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    allows_for(engine, player, object, true)
}

/// Land plays cannot use a cast-only airbend permission.
pub(super) fn land_origin_allowed(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
) -> bool {
    engine.object_in_player_region(object, ZoneKind::Hand, player)
        || super::graveyard_land_play::allows(engine, player, object)
        || super::mayhem::can_play(engine, object, player)
        || super::warp::graveyard_allowed(engine, object, player)
        || allows_for(engine, player, object, false)
        || super::library_top_permission::can_play_land(engine, player, object)
}

fn allows_for(engine: &MagicEngine, player: PlayerId, object: ObjectId, casting: bool) -> bool {
    let query = engine.rules_query();
    let Some(card) = query.object(object) else {
        return false;
    };
    if card.location != query.location(ZoneKind::Exile, None)
        || !matches!(card.role, ObjectRole::ZoneCard)
    {
        return false;
    }
    if casting
        && super::resolution_evaluation::draw_cast::normal_play(engine)
        && super::resolution_evaluation::draw_cast::cast_context(engine, object, player).is_some()
    {
        return true;
    }
    if super::warp::can_cast_exiled(engine, object, player) {
        return true;
    }
    if casting && super::airbend::can_cast(engine, object, player) {
        return true;
    }
    if super::foretell::can_cast(engine, object, player) {
        return true;
    }
    if let Some(source) = super::prepared::linked_source(query, object) {
        return query.controller(source) == Some(player)
            && query.object(source).is_some_and(|permanent| {
                matches!(&permanent.role, ObjectRole::Permanent(status) if !status.phased_out)
                    && permanent
                        .designations
                        .iter()
                        .any(|designation| designation.kind == crate::state::PREPARED_DESIGNATION)
            });
    }
    if query.owner(object) != Some(player) {
        return false;
    }
    if super::plot::can_cast(engine, player, object) {
        return true;
    }
    if super::adventure_layout::exiled_main_face_is_castable(query, object) {
        return true;
    }
    query.effects().any(|(_, effect)| {
        let EffectKind::Query(rule) = &effect.kind else {
            return false;
        };
        let reference = if rule.query == super::library_top_exile::PLAY_EXILED_CARD
            || rule.query == crate::state::REPLACEABLE_TOP_EXILE_GRANT
        {
            let Some(TypedValue::Object(reference)) = effect.captured.first() else {
                return false;
            };
            reference
        } else if rule.query == super::linked_exile_mana::CAST_PERMISSION {
            let Some(reference) = super::linked_exile_mana::permission_card(effect) else {
                return false;
            };
            reference
        } else {
            return false;
        };
        rule.kind == RuleQueryKind::Permission
            && effect.controller == Some(player)
            && query.duration_active(&effect.duration)
            && super::linked_exile_mana::current_exiled_card(query, reference)
                == Some(ObjectReference::Live(object))
    })
}
