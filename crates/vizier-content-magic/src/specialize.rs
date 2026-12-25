//! The family of a card that can specialize: the card and its five
//! specialized versions, one for each color.
//!
//! No rule of the Comprehensive Rules covers this digital procedure. The
//! card data names the six cards as components of each other. The color of a
//! version is the color that it adds to the base card; the version that adds
//! none is the version of the base color. A catalog that holds a card that can
//! specialize without all five versions is refused, because a player would
//! pay for an ability that does nothing.
//!
//! Work: one pass over the cards, and for each card that can specialize the
//! names of its components.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    CardDefId, CardNameId, CatalogError, ColorSet, ComponentKind, DefinitionCatalog, ManaColor,
};

/// The colors of the versions, in the order of their indexes.
pub const SPECIALIZE_COLORS: [ManaColor; 5] = ManaColor::ALL;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpecializeFamily {
    pub base: CardDefId,
    /// The version of each color, in the order of [`SPECIALIZE_COLORS`].
    pub versions: [CardDefId; 5],
}

impl DefinitionCatalog {
    /// The family of a card that can specialize or of one of its versions.
    #[must_use]
    pub fn specialize_family(&self, card: CardDefId) -> Option<SpecializeFamily> {
        self.specialize_families.get(&card).copied()
    }
}

pub(crate) fn index(
    catalog: &DefinitionCatalog,
) -> Result<BTreeMap<CardDefId, SpecializeFamily>, CatalogError> {
    let mut families = BTreeMap::new();
    let Some(keyword) = catalog.registries.keywords.id_for("Specialize") else {
        return Ok(families);
    };
    let bases = catalog.cards.iter().filter(|card| {
        catalog
            .face(card.default_face)
            .is_some_and(|face| face.keywords.contains(&keyword))
    });
    for base in bases {
        let family = family(catalog, base.id)?;
        for member in std::iter::once(family.base).chain(family.versions) {
            if families
                .insert(member, family)
                .is_some_and(|previous| previous != family)
            {
                return Err(CatalogError::InvalidReference);
            }
        }
    }
    Ok(families)
}

/// The names of a card and of the cards that its components name.
fn names(catalog: &DefinitionCatalog, card: CardDefId) -> Option<BTreeSet<CardNameId>> {
    let definition = catalog.card(card)?;
    let mut names = BTreeSet::from([definition.name]);
    for id in &definition.components {
        let component = catalog.component(*id)?;
        if component.kind == ComponentKind::ComboPiece {
            names.insert(component.name);
        }
    }
    Some(names)
}

fn colors(catalog: &DefinitionCatalog, card: CardDefId) -> Option<ColorSet> {
    let definition = catalog.card(card)?;
    catalog
        .face(definition.default_face)
        .map(|face| face.colors)
}

/// The family of this base card. A missing member and a member whose colors do
/// not fit are errors.
fn family(catalog: &DefinitionCatalog, base: CardDefId) -> Result<SpecializeFamily, CatalogError> {
    let members = names(catalog, base).ok_or(CatalogError::InvalidReference)?;
    if members.len() != SPECIALIZE_COLORS.len() + 1 {
        return Err(CatalogError::IncompleteSpecializeFamily);
    }
    let base_colors = colors(catalog, base).ok_or(CatalogError::InvalidReference)?;
    let base_name = catalog
        .card(base)
        .ok_or(CatalogError::InvalidReference)?
        .name;
    let mut versions = [None; 5];
    for name in members.iter().copied().filter(|name| *name != base_name) {
        let Some(version) = catalog.definition_for_name(name) else {
            return Err(CatalogError::IncompleteSpecializeFamily);
        };
        if names(catalog, version).as_ref() != Some(&members) {
            return Err(CatalogError::InvalidReference);
        }
        let index = version_color(base_colors, colors(catalog, version).unwrap_or_default())
            .ok_or(CatalogError::InvalidReference)?;
        if versions[index].replace(version).is_some() {
            return Err(CatalogError::InvalidReference);
        }
    }
    let [Some(white), Some(blue), Some(black), Some(red), Some(green)] = versions else {
        return Err(CatalogError::InvalidReference);
    };
    Ok(SpecializeFamily {
        base,
        versions: [white, blue, black, red, green],
    })
}

/// The index of the color that a version adds to the base card. A version
/// with the colors of a base card of one color is the version of that color.
fn version_color(base: ColorSet, version: ColorSet) -> Option<usize> {
    if version.bits() & base.bits() != base.bits() {
        return None;
    }
    let added = version.bits() & !base.bits();
    let color = if added == 0 { base.bits() } else { added };
    if color.count_ones() != 1 {
        return None;
    }
    SPECIALIZE_COLORS.iter().position(|candidate| {
        let mut only = ColorSet::default();
        only.insert(*candidate);
        only.bits() == color
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(colors: &[ManaColor]) -> ColorSet {
        let mut set = ColorSet::default();
        for color in colors {
            set.insert(*color);
        }
        set
    }

    #[test]
    fn a_version_has_the_color_that_it_adds() {
        let red = set(&[ManaColor::Red]);
        let version = |colors| version_color(red, set(colors));
        assert_eq!(version(&[ManaColor::Red]), Some(3));
        assert_eq!(version(&[ManaColor::White, ManaColor::Red]), Some(0));
        assert_eq!(version(&[ManaColor::Green, ManaColor::Red]), Some(4));
        assert_eq!(version(&[ManaColor::Green]), None);
        assert_eq!(
            version(&[ManaColor::Red, ManaColor::White, ManaColor::Blue]),
            None
        );
    }
}
