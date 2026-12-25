//! Which zone an object is in, as a zone domain asks (rules 113.6 and 613.1).

#![forbid(clippy::wildcard_enum_match_arm)]

#[cfg(test)]
#[path = "static_zones_tests.rs"]
mod tests;

use vizier_content_magic::{StaticZoneDomain, StaticZones};
use vizier_core::ObjectId;

use crate::state::{
    CardSubstrate, MagicState, ObjectRole, ObjectState, VirtualObjectKind, ZoneKind,
};

/// The zone of an object that has characteristics, or `None` for one that no
/// zone domain describes: a phased-out permanent, an ability or an emblem.
pub(crate) fn zone_of(state: &MagicState, object: &ObjectState) -> Option<StaticZones> {
    match &object.role {
        ObjectRole::Permanent(permanent) => {
            (!permanent.phased_out).then_some(StaticZones::BATTLEFIELD)
        }
        ObjectRole::Spell(_) => Some(StaticZones::STACK),
        ObjectRole::ZoneCard => match state
            .instances
            .get(object.game)?
            .regions
            .get(object.location.region)
            .filter(|region| !crate::state::variant_deck::is_variant_deck(region))?
            .kind
        {
            ZoneKind::Graveyard => Some(StaticZones::GRAVEYARD),
            ZoneKind::Hand => Some(StaticZones::HAND),
            ZoneKind::Library => Some(StaticZones::LIBRARY),
            ZoneKind::Exile => Some(StaticZones::EXILE),
            ZoneKind::Stack => Some(StaticZones::STACK),
            ZoneKind::Command => Some(StaticZones::COMMAND),
            ZoneKind::Battlefield | ZoneKind::Ante => None,
        },
        ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => None,
    }
}

/// Whether the object is a card (rule 108.2): a token and a copy of a spell
/// are none.
fn is_card(object: &ObjectState) -> bool {
    object
        .representation
        .card_like()
        .is_some_and(|card| match card.substrate {
            CardSubstrate::Components { .. }
            | CardSubstrate::Opaque { .. }
            | CardSubstrate::Virtual {
                kind: VirtualObjectKind::Conjured,
                ..
            } => true,
            CardSubstrate::Token { .. }
            | CardSubstrate::Virtual {
                kind: VirtualObjectKind::SpellCopy | VirtualObjectKind::RulesCreated,
                ..
            } => false,
        })
}

/// Whether `domain` of a contribution of `source` describes `object`.
pub(super) fn describes(
    state: &MagicState,
    object: ObjectId,
    source: ObjectId,
    domain: StaticZoneDomain,
) -> bool {
    let Some(candidate) = state.objects().get(object) else {
        return false;
    };
    zone_of(state, candidate)
        .is_some_and(|zone| domain.admits(zone, is_card(candidate), object == source))
        && state
            .objects()
            .get(source)
            .is_some_and(|source| source.game == candidate.game)
}
