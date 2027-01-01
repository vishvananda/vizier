use vizier_core::{ObjectId, PlayerId};
use vizier_rules::PlayZone;

use super::MagicEngine;
use crate::state::{
    EffectKind, ObjectReference, ObjectRole, RuleQueryKind, StackChoices, TypedValue, ZoneKind,
};

/// Whether an exact exiled card incarnation may be played by `player`, or a
/// card in the player's graveyard that a resolution named.
///
/// Each permission captures the object immediately before its move to exile.
/// Only that move's direct successor qualifies; later objects in the same
/// physical lineage do not regain an expired permission.
pub(super) fn allows(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    allows_for(engine, player, object, Use::Cast(Faces::Some))
}

/// `allows` for a land play, which a permission for an exile record can name
/// without a permission to cast the card.
pub(super) fn allows_land(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    allows_for(engine, player, object, Use::Land)
}

/// `allows` for a cast of one announced face, which a filtered grant can
/// leave out.
pub(super) fn allows_face(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    back: bool,
) -> bool {
    allows_for(engine, player, object, Use::Cast(Faces::Announced { back }))
}

/// Whether an offer of this face is kept back: a grant names the card, and
/// neither it nor another permission lets this face be cast.
pub(super) fn withholds_face(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    back: bool,
) -> bool {
    engine
        .rules_query()
        .object(object)
        .is_some_and(|card| card.location == engine.location(ZoneKind::Exile, None))
        && super::play_grant::names(engine, player, object)
        && !super::play_grant::may_cast(engine, player, object, back)
        && !allows_for(engine, player, object, Use::Cast(Faces::Ungranted))
}

#[derive(Debug, Clone, Copy)]
enum Faces {
    /// Some spell face of the card, at a cost that a grant does not waive.
    Some,
    Announced {
        back: bool,
    },
    /// Only the permissions that no resolution gave.
    Ungranted,
}

#[derive(Debug, Clone, Copy)]
enum Use {
    Land,
    Cast(Faces),
}

/// Whether the static permissions for this card in exile allow a cast of the
/// face.
fn permission_allows(engine: &MagicEngine, player: PlayerId, object: ObjectId, back: bool) -> bool {
    super::play_permission::announced_face(engine, object, back).is_some_and(|face| {
        super::play_permission::cast_grants(engine, player, object, face, &StackChoices::default())
            .allows_cast()
    })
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
        || allows_for(engine, player, object, Use::Land)
        || super::library_top_permission::can_play_land(engine, player, object)
}

fn allows_for(engine: &MagicEngine, player: PlayerId, object: ObjectId, used: Use) -> bool {
    allows_by(engine, player, object, used, true)
}

/// Whether a permission that no resolution gave, and that is not of an exile
/// record, lets `player` cast the card.
pub(super) fn allows_without_grant(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
) -> bool {
    allows_by(engine, player, object, Use::Cast(Faces::Ungranted), false)
}

/// Whether something other than a permission for an exile record lets
/// `player` cast the card. Such a cast uses no permission of that record.
pub(super) fn allows_unrecorded(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    back: bool,
) -> bool {
    let used = Use::Cast(Faces::Announced { back });
    allows_by(engine, player, object, used, false)
}

fn allows_by(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    used: Use,
    recorded: bool,
) -> bool {
    let query = engine.rules_query();
    let Some(card) = query.object(object) else {
        return false;
    };
    if !matches!(card.role, ObjectRole::ZoneCard) {
        return false;
    }
    let exiled = card.location == query.location(ZoneKind::Exile, None);
    // A grant can name a card of the graveyard of any player.
    if !exiled && card.location != query.location(ZoneKind::Graveyard, query.owner(object)) {
        return false;
    }
    let casting = matches!(used, Use::Cast(_));
    // A grant names players, who need not own the card.
    let granted = match used {
        Use::Land => super::play_grant::may_play_land(engine, player, object),
        Use::Cast(Faces::Some) => super::play_grant::may_cast_paid(engine, player, object),
        Use::Cast(Faces::Announced { back }) => {
            super::play_grant::may_cast(engine, player, object, back)
        }
        Use::Cast(Faces::Ungranted) => false,
    };
    // Every other permission here is for a card in exile.
    if granted || !exiled {
        return granted;
    }
    if casting
        && super::resolution_evaluation::draw_cast::normal_play(engine)
        && super::resolution_evaluation::draw_cast::cast_context(engine, object, player).is_some()
    {
        return true;
    }
    // A foretold card has no characteristics in exile. Its public
    // permission is cast-only, even if the hidden face is a land.
    if card
        .representation
        .card_like()
        .is_some_and(|row| super::foretell::foretold(row.face.face_down))
    {
        if !casting || !super::foretell::can_cast(engine, object, player) {
            return false;
        }
        let spell = |back| {
            super::play_permission::announced_face(engine, object, back)
                .is_some_and(|face| !engine.pack.is_land_face(face))
        };
        return match used {
            Use::Land => false,
            Use::Cast(Faces::Announced { back }) => spell(back),
            Use::Cast(Faces::Some | Faces::Ungranted) => spell(false) || spell(true),
        };
    }
    if super::warp::can_cast_exiled(engine, object, player) {
        return true;
    }
    if casting && super::airbend::can_cast(engine, object, player) {
        return true;
    }
    if query.magic_state().has_objects_with_designations()
        && let Some(source) = super::prepared::linked_source(query, object)
    {
        return query.controller(source) == Some(player)
            && query.object(source).is_some_and(|permanent| {
                matches!(&permanent.role, ObjectRole::Permanent(status) if !status.phased_out)
                    && permanent
                        .designations
                        .iter()
                        .any(|designation| designation.kind == crate::state::PREPARED_DESIGNATION)
            });
    }
    // A permission for an exile record names cards of any owner.
    let through_record = recorded && super::play_permission::records(engine, player, object);
    if through_record {
        let permitted = match used {
            Use::Land => super::play_permission::land(engine, player, object, PlayZone::Exile),
            Use::Cast(faces) => {
                let back = matches!(faces, Faces::Announced { back: true });
                permission_allows(engine, player, object, back)
            }
        };
        if permitted {
            return true;
        }
    }
    // An Adventure names its caster, who need not own the card.
    if super::adventure_layout::exiled_main_face_is_castable(query, object, player) {
        return true;
    }
    if query.owner(object) != Some(player) {
        return false;
    }
    if super::plot::can_cast(engine, player, object) {
        return true;
    }
    // A record's permission was read above. What is left is the card's own.
    // A caller that asks for no record must not get one here, or a cast would
    // use none of the uses of a limited permission for a record.
    if casting
        && !through_record
        && if recorded {
            permission_allows(engine, player, object, false)
        } else {
            super::play_permission::own_card_allows(engine, player, object)
        }
    {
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
