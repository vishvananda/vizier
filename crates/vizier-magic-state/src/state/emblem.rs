//! Registered identities for emblems placed by an ordered variant fixture.

use super::RuleTag;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixtureEmblem {
    ChandraAwakenedInferno,
}

impl FixtureEmblem {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::ChandraAwakenedInferno => "Chandra, Awakened Inferno emblem",
        }
    }

    /// Looks up the verified ability face without making an emblem a card.
    #[must_use]
    pub fn template(
        self,
        pack: &impl AsRef<vizier_content_magic::DefinitionCatalog>,
    ) -> Option<vizier_content_magic::CardDefId> {
        self.catalog_template(pack.as_ref())
    }

    fn catalog_template(
        self,
        catalog: &vizier_content_magic::DefinitionCatalog,
    ) -> Option<vizier_content_magic::CardDefId> {
        let id = catalog.id_for_name(self.name())?;
        let card = catalog.card(id)?;
        (card.layout == vizier_content_magic::Layout::Emblem).then_some(id)
    }

    #[must_use]
    pub const fn from_rule(rule: RuleTag) -> Option<Self> {
        match rule.0 {
            114_401 => Some(Self::ChandraAwakenedInferno),
            _ => None,
        }
    }

    #[must_use]
    pub const fn rule(self) -> RuleTag {
        match self {
            Self::ChandraAwakenedInferno => RuleTag(114_401),
        }
    }
}

#[doc(hidden)]
pub fn object_template(
    pack: &impl AsRef<vizier_content_magic::DefinitionCatalog>,
    object: &super::ObjectState,
) -> Option<vizier_content_magic::CardDefId> {
    let super::Representation::Emblem { definition, .. } = &object.representation else {
        return None;
    };
    ability_face(pack.as_ref(), *definition)?;
    Some(*definition)
}

/// Looks up the dedicated ability face used by a command-zone marker.
pub fn ability_face(
    catalog: &vizier_content_magic::DefinitionCatalog,
    definition: vizier_content_magic::CardDefId,
) -> Option<&vizier_content_magic::FaceDefinition> {
    vizier_content_magic::emblem_ability_face(catalog, definition)
}

// An emblem has its abilities, a controller and no other characteristic
// (rule 114.3). Retained records need this label and these abilities when an
// ability that the emblem supplied leaves its zone. The static ability and
// damage source readers use it too. It does not make the live emblem a card.
pub fn retained_metadata(
    catalog: &vizier_content_magic::DefinitionCatalog,
    object: &super::ObjectState,
) -> Option<super::CurrentCharacteristics> {
    let super::Representation::Emblem { definition, .. } = &object.representation else {
        return None;
    };
    let super::ObjectRole::Emblem { controller } = object.role else {
        return None;
    };
    let face = ability_face(catalog, *definition)?;
    Some(super::CurrentCharacteristics {
        name: face.name,
        colors: vizier_content_magic::ColorSet::from_bits(0).expect("no colors"),
        type_line: vizier_content_magic::TypeLine {
            supertypes: vizier_content_magic::TypeList::default(),
            card_types: vizier_content_magic::TypeList::default(),
            subtypes: vizier_content_magic::TypeList::default(),
        },
        abilities: face.abilities.iter().copied().collect(),
        keywords: vizier_content_magic::TypeList::default(),
        controller: Some(controller),
        power: None,
        toughness: None,
        base: None,
        loyalty: None,
        defense: None,
        text_substitutions: Vec::new(),
        mana_replacements: Vec::new(),
        landwalk_land_types: Vec::new(),
        landwalk_snow_land_types: Vec::new(),
    })
}
