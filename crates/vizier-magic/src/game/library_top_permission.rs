//! Live static permissions follow the current controller and current library top.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_content_magic::{StaticLibraryTopPermission, decode_static_library_top_permission};
use vizier_core::{ObjectId, PlayerId};

use super::MagicEngine;
use crate::state::ZoneKind;

pub(super) fn can_look(engine: &MagicEngine, player: PlayerId) -> bool {
    super::player_rule_effect::looks_at_library_top(engine.rules_query(), player)
        || allows(engine, player, |permission| match permission {
            StaticLibraryTopPermission::Look => true,
            StaticLibraryTopPermission::PlayTypes { look, .. } => look,
            StaticLibraryTopPermission::Reveal | StaticLibraryTopPermission::CastSubtype(_) => {
                false
            }
        })
}

pub(super) fn reveals_top(engine: &MagicEngine, player: PlayerId) -> bool {
    // "Players play with the top card of their libraries revealed."
    engine
        .rules_query()
        .has_live_static_restriction(
            &vizier_content_magic::StaticRestriction::PlayersTopCardsRevealed,
        )
        .is_ok_and(|found| found)
        || allows(engine, player, |permission| match permission {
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
    let observer_free = engine.rules_query().has_observer_free_battlefield();
    if observer_free && !crate::state::verifying_memos() {
        return false;
    }
    let allowed = can_cast_uncached(engine, player, object, back);
    if observer_free && crate::state::verifying_memos() {
        assert!(
            !allowed,
            "observer-free battlefield should never grant library-top cast permission"
        );
    }
    allowed
}

fn can_cast_uncached(engine: &MagicEngine, player: PlayerId, object: ObjectId, back: bool) -> bool {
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
    if type_line_allows(engine, player, &type_line) {
        return true;
    }
    super::play_permission::announced_face(engine, object, back).is_some_and(|face| {
        let choices = engine
            .in_flight
            .as_ref()
            .filter(|_| announced_subject(engine) == Some((object, back)))
            .map_or_else(Default::default, |cursor| cursor.cast_choices.clone());
        let grants =
            super::graveyard_spell_permission::grants(engine, player, object, face, &choices);
        grants.allows_one()
            || super::graveyard_spell_permission::permission_choice_only(
                engine, player, object, face, &choices,
            )
    })
}

/// Whether a permission for card types lets `player` cast a face from the top
/// of the library. It has no use limit.
pub(super) fn type_permission_allows(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: vizier_content_magic::FaceDefId,
) -> bool {
    // The face that the card shows has the values that effects on the cards of
    // its zone give it (rules 601.3e and 613.1).
    if super::cost_spell_filter::shows(engine.rules_query(), card, face) {
        return engine
            .current_characteristics(card)
            .is_ok_and(|current| type_line_allows(engine, player, &current.type_line));
    }
    engine
        .pack
        .catalog()
        .face(face)
        .is_some_and(|face| type_line_allows(engine, player, &face.type_line))
}

fn type_line_allows(
    engine: &MagicEngine,
    player: PlayerId,
    type_line: &vizier_content_magic::TypeLine,
) -> bool {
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

/// Whether a permission of card types lets `player` play a land from the top
/// of their library.
pub(super) fn type_permission_plays_land(engine: &MagicEngine, player: PlayerId) -> bool {
    allows(engine, player, |permission| match permission {
        StaticLibraryTopPermission::PlayTypes { types, .. } => {
            types & u32::from(vizier_content_magic::PermanentType::Land.runtime_bit()) != 0
        }
        StaticLibraryTopPermission::Look
        | StaticLibraryTopPermission::Reveal
        | StaticLibraryTopPermission::CastSubtype(_) => false,
    })
}

pub(super) fn can_play_land(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    let observer_free = engine.rules_query().has_observer_free_battlefield();
    if observer_free && !crate::state::verifying_memos() {
        return false;
    }
    let allowed = is_top(engine, player, object)
        && (type_permission_plays_land(engine, player)
            || super::play_permission::land(
                engine,
                player,
                object,
                vizier_rules::PlayZone::LibraryTop,
            ));
    if observer_free && crate::state::verifying_memos() {
        assert!(
            !allowed,
            "observer-free battlefield should never grant library-top land play permission"
        );
    }
    allowed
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
                .filter(|ability| {
                    ability
                        .programs
                        .continuous
                        .iter()
                        .filter_map(|id| catalog.program(*id))
                        .filter_map(|program| decode_static_library_top_permission(program).ok())
                        .any(&matches)
                })
                // The condition of the ability holds now, or it permits
                // nothing (rule 604.2).
                .any(|ability| {
                    engine
                        .rules_query()
                        .static_guard_holds(source, ability.programs.condition)
                        .is_ok_and(|holds| holds)
                })
    })
}

pub(super) fn announced_cast(engine: &MagicEngine, viewer: PlayerId, object: ObjectId) -> bool {
    let Some(cursor) = &engine.in_flight else {
        return false;
    };
    if engine.decision_authority(cursor.decision_player) != Some(viewer) {
        return false;
    }
    announced_subject(engine) == Some((object, false))
        && can_cast(engine, cursor.meta.player, object, false)
        || announced_subject(engine) == Some((object, true))
            && can_cast(engine, cursor.meta.player, object, true)
}

/// The card and face of the cast that is being announced.
fn announced_subject(engine: &MagicEngine) -> Option<(ObjectId, bool)> {
    use crate::game::in_flight::InFlightSubject;
    match engine.in_flight.as_ref()?.subject {
        InFlightSubject::Cast(source) => Some((source, false)),
        InFlightSubject::CastBack(source) => Some((source, true)),
        InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => None,
    }
}

pub(super) fn is_top(engine: &MagicEngine, owner: PlayerId, object: ObjectId) -> bool {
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
