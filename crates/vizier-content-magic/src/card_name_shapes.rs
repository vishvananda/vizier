//! Which card types each card name has, for the choice of a name that a rule
//! restricts (CR 201.4 and 201.4a to 201.4f). The names are those of faces, so
//! one half of a split or double-faced card is a name and the two together
//! are not.
//!
//! A match pack holds the faces of its own cards only, but a player may name
//! any card. The parts core therefore carries one table for the whole release.
//!
//! Work: a match pack reads one entry for a name. A whole catalog holds every
//! face and scans them once.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::sync::Arc;
use vizier_rules::NameRestriction;

use crate::{CardNameId, DefinitionCatalog, FaceDefinition};

const LAND: u8 = 1;
const CREATURE: u8 = 2;
const ARTIFACT: u8 = 4;
const BASIC: u8 = 8;

/// For each card name the set of the combinations of the four facts that its
/// faces have: bit `n` stands for the combination `n`. Zero is a name that no
/// card has, such as the name of a token only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CardNameShapes(Arc<[u16]>);

impl CardNameShapes {
    pub(crate) fn from_entries(entries: Vec<u16>) -> Self {
        Self(entries.into())
    }

    pub(crate) fn entries(&self) -> &[u16] {
        &self.0
    }

    /// The table of a catalog that holds every face of the release.
    pub(crate) fn of_whole(catalog: &DefinitionCatalog) -> Self {
        let facts = Facts::of(catalog);
        let mut entries = vec![0_u16; catalog.registries.card_names.entries().len()];
        for face in &catalog.faces {
            if let Some(entry) = entries.get_mut(face.name.index() as usize) {
                *entry |= 1 << facts.shape(face);
            }
        }
        Self::from_entries(entries)
    }
}

struct Facts {
    land: Option<crate::CardTypeId>,
    creature: Option<crate::CardTypeId>,
    artifact: Option<crate::CardTypeId>,
    basic: Option<crate::SupertypeId>,
}

impl Facts {
    fn of(catalog: &DefinitionCatalog) -> Self {
        let kinds = &catalog.registries.card_types;
        Self {
            land: kinds.id_for("Land"),
            creature: kinds.id_for("Creature"),
            artifact: kinds.id_for("Artifact"),
            basic: catalog.registries.supertypes.id_for("Basic"),
        }
    }

    fn shape(&self, face: &FaceDefinition) -> u8 {
        let line = &face.type_line;
        let has = |kind: Option<crate::CardTypeId>| {
            kind.is_some_and(|kind| line.card_types.contains(&kind))
        };
        let basic = self
            .basic
            .is_some_and(|basic| line.supertypes.contains(&basic));
        (u8::from(has(self.land)) * LAND)
            | (u8::from(has(self.creature)) * CREATURE)
            | (u8::from(has(self.artifact)) * ARTIFACT)
            | (u8::from(basic) * BASIC)
    }
}

fn passes(entry: u16, restriction: NameRestriction) -> bool {
    (0..16_u8)
        .filter(|shape| entry & (1 << shape) != 0)
        .any(|shape| {
            let land = shape & LAND != 0;
            let creature = shape & CREATURE != 0;
            let artifact = shape & ARTIFACT != 0;
            let basic = shape & BASIC != 0;
            match restriction {
                NameRestriction::Any => true,
                NameRestriction::Nonland => !land,
                NameRestriction::Creature => creature,
                NameRestriction::Land => land,
                NameRestriction::NoncreatureNonland => !creature && !land,
                NameRestriction::NonartifactNonland => !artifact && !land,
                NameRestriction::NotBasicLand => !(basic && land),
                NameRestriction::NonbasicLand => land && !basic,
            }
        })
}

impl DefinitionCatalog {
    /// Whether a card of the release has this name and satisfies the
    /// restriction. The answer does not depend on the cards that a match
    /// pack loaded.
    #[must_use]
    pub fn admits_card_name(&self, name: CardNameId, restriction: NameRestriction) -> bool {
        if let Some(table) = &self.card_name_shapes {
            return table
                .entries()
                .get(name.index() as usize)
                .is_some_and(|entry| passes(*entry, restriction));
        }
        let facts = Facts::of(self);
        self.faces
            .iter()
            .filter(|face| face.name == name)
            .any(|face| passes(1 << facts.shape(face), restriction))
    }

    /// The card names of the release that satisfy the restriction, each once
    /// and in the order of their ids.
    #[must_use]
    pub fn card_names_within(&self, restriction: NameRestriction) -> Vec<CardNameId> {
        let whole;
        let table = if let Some(table) = &self.card_name_shapes {
            table
        } else {
            whole = CardNameShapes::of_whole(self);
            &whole
        };
        (0..)
            .zip(table.entries())
            .filter(|(_, entry)| passes(**entry, restriction))
            .map(|(index, _)| CardNameId::from_index(index))
            .collect()
    }
}
