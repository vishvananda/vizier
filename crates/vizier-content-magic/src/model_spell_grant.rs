//! Spell domains reuse the static ability-grant owner without selecting permanents.

#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    DefinitionCatalog, StaticControllerScope, StaticObjectRelation, StaticSelectorDefinition,
    TypeLine,
};

impl StaticObjectRelation {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Any => 1,
            Self::Source => 2,
            Self::OtherThanSource => 3,
            Self::Token => 14,
            Self::OtherTokenThanSource => 15,
            Self::Nontoken => 11,
            Self::OtherNontokenThanSource => 12,
            Self::AttachedToSource => 4,
            Self::ChosenCreatureType => 5,
            Self::PairedWithSource => 6,
            Self::SpellsCastBySourceController(SpellGrantFilter::All) => 7,
            Self::SpellsCastBySourceController(SpellGrantFilter::Noncreature) => 8,
            Self::SpellsCastBySourceController(SpellGrantFilter::InstantOrSorcery) => 9,
            Self::EnchantedByAnyAura => 10,
            Self::EquippedByAnyEquipment => 16,
            // Provisional; coordinate a new catalog version before admission.
            Self::CardsInSourceControllerGraveyard => 13,
            Self::ChosenColor => 17,
            // The domain follows the tag wherever the relation is written.
            Self::InZones(_) => 18,
        }
    }
}

/// Type domains for static spell-ability grants. These do not select permanents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpellGrantFilter {
    All,
    Noncreature,
    InstantOrSorcery,
}

impl SpellGrantFilter {
    #[must_use]
    pub fn matches(self, catalog: &DefinitionCatalog, types: &TypeLine) -> bool {
        let has = |name| {
            catalog
                .registries
                .card_types
                .id_for(name)
                .is_some_and(|id| types.card_types.contains(&id))
        };
        match self {
            Self::All => true,
            Self::Noncreature => !has("Creature"),
            Self::InstantOrSorcery => has("Instant") || has("Sorcery"),
        }
    }
}

impl StaticSelectorDefinition {
    /// Only the represented spell domain may qualify this spell-grant selector.
    #[must_use]
    pub fn spell_grant_filter(&self) -> Option<SpellGrantFilter> {
        let StaticObjectRelation::SpellsCastBySourceController(filter) = self.object_relation
        else {
            return None;
        };
        (self.permanent_types.is_empty()
            && self.excluded_permanent_types.is_empty()
            && self.subtypes.is_empty()
            && self.supertype.is_none()
            && self.color.is_none()
            && !self.color_negated
            && self.controller == StaticControllerScope::Any
            && self.tapped.is_none()
            && self.source_tapped.is_none()
            && self.object_filter.is_none()
            && !self.attacking
            && !self.blocking)
            .then_some(filter)
    }
}
