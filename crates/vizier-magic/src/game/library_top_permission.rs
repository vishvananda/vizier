//! Live static permissions follow the current controller and current library top.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_content_magic::{StaticLibraryTopPermission, decode_static_library_top_permission};
use vizier_core::{ObjectId, PlayerId};

use super::MagicEngine;
use crate::state::ZoneKind;

pub(super) fn can_look(engine: &MagicEngine, player: PlayerId) -> bool {
    allows(engine, player, |permission| match permission {
        StaticLibraryTopPermission::Look => true,
        StaticLibraryTopPermission::PlayTypes { look, .. } => look,
        StaticLibraryTopPermission::Reveal | StaticLibraryTopPermission::CastSubtype(_) => false,
    })
}

pub(super) fn reveals_top(engine: &MagicEngine, player: PlayerId) -> bool {
    allows(engine, player, |permission| match permission {
        StaticLibraryTopPermission::Reveal => true,
        StaticLibraryTopPermission::Look
        | StaticLibraryTopPermission::PlayTypes { .. }
        | StaticLibraryTopPermission::CastSubtype(_) => false,
    })
}

/// A current static look is a transient position right, not an object grant.
pub(super) fn visible_top(engine: &MagicEngine, viewer: PlayerId, object: ObjectId) -> bool {
    let query = engine.rules_query();
    let Some(region) = query
        .object(object)
        .and_then(|state| query.active_game().regions.get(state.location.region))
    else {
        return false;
    };
    let owner = match region.scope {
        crate::state::RegionScope::Player(owner) => owner,
        crate::state::RegionScope::Shared
        | crate::state::RegionScope::Team(_)
        | crate::state::RegionScope::Flow(_) => return false,
    };
    is_top(engine, owner, object)
        && (reveals_top(engine, owner)
            || (engine.decision_authority(owner) == Some(viewer)
                && (can_look(engine, owner) || announced_cast(engine, viewer, object))))
}

pub(super) fn can_cast(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    back: bool,
) -> bool {
    if !is_top(engine, player, object) {
        return false;
    }
    let Some(definition) = engine.card_definition(object) else {
        return false;
    };
    let type_line = if back {
        let Some(face) = engine
            .pack
            .cast_back_face(definition)
            .and_then(|face| engine.pack.catalog().face(face))
        else {
            return false;
        };
        face.type_line.clone()
    } else {
        let Ok(card) = engine.current_characteristics(object) else {
            return false;
        };
        card.type_line
    };
    if engine
        .pack
        .land_type()
        .is_some_and(|land| type_line.card_types.contains(&land))
    {
        return false;
    }
    allows(engine, player, |permission| {
        let subtype = match permission {
            StaticLibraryTopPermission::CastSubtype(subtype) => subtype,
            StaticLibraryTopPermission::Look | StaticLibraryTopPermission::Reveal => return false,
            StaticLibraryTopPermission::PlayTypes { types, .. } => {
                return [
                    vizier_content_magic::PermanentType::Artifact,
                    vizier_content_magic::PermanentType::Creature,
                    vizier_content_magic::PermanentType::Enchantment,
                    vizier_content_magic::PermanentType::Planeswalker,
                ]
                .into_iter()
                .any(|kind| {
                    types & u32::from(kind.runtime_bit()) != 0
                        && engine
                            .pack
                            .permanent_type_id(kind)
                            .is_some_and(|id| type_line.card_types.contains(&id))
                });
            }
        };
        engine
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for(subtype)
            .is_some_and(|subtype| type_line.subtypes.contains(&subtype))
    })
}

pub(super) fn can_play_land(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    is_top(engine, player, object)
        && allows(engine, player, |permission| match permission {
            StaticLibraryTopPermission::PlayTypes { types, .. } => {
                types & u32::from(vizier_content_magic::PermanentType::Land.runtime_bit()) != 0
            }
            StaticLibraryTopPermission::Look
            | StaticLibraryTopPermission::Reveal
            | StaticLibraryTopPermission::CastSubtype(_) => false,
        })
}

fn allows(
    engine: &MagicEngine,
    player: PlayerId,
    matches: impl Fn(StaticLibraryTopPermission<'_>) -> bool,
) -> bool {
    let catalog = engine.pack.catalog();
    let sources = engine.static_ability_source_candidates(|ability| {
        ability
            .programs
            .continuous
            .iter()
            .filter_map(|id| catalog.program(*id))
            .any(|program| decode_static_library_top_permission(program).is_ok())
    });
    sources.sources.into_iter().any(|source| {
        let Ok(characteristics) = engine.current_characteristics(source) else {
            return false;
        };
        characteristics.controller == Some(player)
            && characteristics
                .abilities
                .iter()
                .filter_map(|id| catalog.ability(*id))
                .flat_map(|ability| &ability.programs.continuous)
                .filter_map(|id| catalog.program(*id))
                .filter_map(|program| decode_static_library_top_permission(program).ok())
                .any(&matches)
    })
}

pub(super) fn announced_cast(engine: &MagicEngine, viewer: PlayerId, object: ObjectId) -> bool {
    use crate::game::in_flight::InFlightSubject;
    let Some(cursor) = &engine.in_flight else {
        return false;
    };
    if engine.decision_authority(cursor.decision_player) != Some(viewer) {
        return false;
    }
    let (source, back) = match cursor.subject {
        InFlightSubject::Cast(source) => (source, false),
        InFlightSubject::CastBack(source) => (source, true),
        InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return false,
    };
    source == object && can_cast(engine, cursor.meta.player, object, back)
}

fn is_top(engine: &MagicEngine, owner: PlayerId, object: ObjectId) -> bool {
    let location = engine.location(ZoneKind::Library, Some(owner));
    if let Some(domain) = engine.cost_query_regions.as_deref() {
        let Ok(context) = engine.state.active_flow_context() else {
            return false;
        };
        if domain.has(location) {
            return domain
                .objects(engine.match_id(), context, location)
                .and_then(|objects| objects.top(1))
                .is_some_and(|top| top == [crate::state::ObjectReference::Live(object)]);
        }
    }
    engine.objects_in(location).last() == Some(&object)
}
