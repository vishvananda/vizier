//! Verified command-zone templates and their typed creating-ability edges.

use std::collections::BTreeSet;
use vizier_core::CanonicalHasher;
use vizier_rules::{ActionKind, Operation};

use crate::{
    AbilityDefinition, AbilityKind, AbilityOwner, AbilityZone, CardDefId, CardIdentity,
    DefinitionCatalog, FaceDefinition, Layout, LocalCardId, card_identity,
};

const TEMPLATE_NAMESPACE: &str = "80000000-0000-4000-8000-000000000002";

/// Derive the logical identity of an embedded command-zone template.
#[must_use]
pub fn embedded_emblem_identity(creator: CardIdentity<'_>, face: u32, ordinal: u32) -> LocalCardId {
    let mut key = CanonicalHasher::new(b"vizier-embedded-emblem-v1");
    match creator {
        CardIdentity::Oracle(id) => {
            key.tag(1);
            key.bytes(id.as_bytes());
        }
        CardIdentity::Local(id) => {
            key.tag(2);
            key.bytes(id.namespace.as_bytes());
            key.bytes(id.card.as_bytes());
            key.u32(id.revision);
        }
    }
    key.u32(face);
    key.u32(ordinal);
    let digest = key.finish();
    let mut prefix = [0; 16];
    prefix.copy_from_slice(&digest.0[..16]);
    let mut uuid = u128::from_be_bytes(prefix);
    uuid = (uuid & !(0xf << 76 | 0x3 << 62)) | (8 << 76) | (2 << 62);
    LocalCardId {
        namespace: TEMPLATE_NAMESPACE.to_owned(),
        card: format!(
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            uuid >> 96,
            (uuid >> 80) & 0xffff,
            (uuid >> 64) & 0xffff,
            (uuid >> 48) & 0xffff,
            uuid & 0xffff_ffff_ffff,
        ),
        revision: 1,
    }
}

/// Locate an emblem template's single nonphysical ability face.
#[must_use]
pub fn emblem_ability_face(
    catalog: &DefinitionCatalog,
    definition: CardDefId,
) -> Option<&FaceDefinition> {
    let card = catalog.card(definition)?;
    let face = catalog.face(card.default_face)?;
    (card.layout == Layout::Emblem
        && card.faces.as_slice() == [face.id]
        && face.card == definition
        && !face.abilities.is_empty())
    .then_some(face)
}

pub(crate) fn valid_template(catalog: &DefinitionCatalog, definition: CardDefId) -> bool {
    emblem_ability_face(catalog, definition).is_some_and(|face| {
        face.abilities.iter().all(|id| {
            catalog.ability(*id).is_some_and(|ability| {
                ability.owner == AbilityOwner::Face(face.id)
                    && ability.kind == AbilityKind::Triggered
                    && ability.trigger.is_some()
                    && ability.active_zones.zones.len() == 1
                    && ability.active_zones.zones.contains(&AbilityZone::Command)
                    && ability.emblem_definition.is_none()
            })
        })
    })
}

fn is_derived_binding(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    definition: CardDefId,
) -> bool {
    let AbilityOwner::Face(owner_id) = ability.owner else {
        return false;
    };
    let Some(owner) = catalog
        .face(owner_id)
        .and_then(|face| catalog.card(face.card))
    else {
        return false;
    };
    let Some(creator) = card_identity(&owner.oracle_id, owner.local_id.as_ref()) else {
        return false;
    };
    let Some(face) = owner.faces.iter().position(|id| *id == owner_id) else {
        return false;
    };
    let Some(template) = catalog
        .card(definition)
        .and_then(|card| card.local_id.as_ref())
    else {
        return false;
    };
    u32::try_from(face)
        .is_ok_and(|face| *template == embedded_emblem_identity(creator, face, ability.ordinal))
}

pub(crate) fn valid_binding(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let creates_emblem = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::EmblemCreation,
                        ..
                    }
                )
            })
        });
    match ability.emblem_definition {
        Some(id) => {
            creates_emblem
                && valid_template(catalog, id)
                && is_derived_binding(catalog, ability, id)
        }
        None => !creates_emblem,
    }
}

/// The only local definitions eligible to travel in the printed release are
/// verified nonphysical templates linked by their official creator.
#[must_use]
pub fn contains_only_official_and_embedded_definitions(catalog: &DefinitionCatalog) -> bool {
    let mut internal = BTreeSet::new();
    for ability in &catalog.abilities {
        if let Some(definition) = ability.emblem_definition {
            let AbilityOwner::Face(owner) = ability.owner else {
                return false;
            };
            if catalog
                .face(owner)
                .and_then(|face| catalog.card(face.card))
                .is_none_or(|card| card.local_id.is_some())
                || !valid_binding(catalog, ability)
            {
                return false;
            }
            internal.insert(definition);
        }
    }
    catalog.cards.iter().all(|card| {
        (card.local_id.is_none() && card.layout != Layout::Emblem) || internal.contains(&card.id)
    })
}
