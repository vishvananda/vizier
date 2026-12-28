//! Reuse identical printed inputs within one immutable source-index build.
use vizier_content_magic::{CardDefId, DefinitionCatalog, FaceDefId};
use vizier_core::ObjectId;

use super::{
    CharacteristicError, CharacteristicRules, MagicState, base_static_contribution_scopes,
};
use crate::state::{
    CardSubstrate, ComponentArrangement, ObjectRole, ObjectState, fast_hash::FastMap,
};

use super::Scopes;

#[derive(PartialEq, Eq, Hash)]
struct PrintedSourceKey {
    definition: CardDefId,
    face: FaceDefId,
    permanent: bool,
    region: Option<crate::state::RegionId>,
}

impl PrintedSourceKey {
    fn for_object(object: &ObjectState) -> Option<Self> {
        let permanent = match object.role {
            ObjectRole::Permanent(_) => true,
            ObjectRole::ZoneCard => false,
            ObjectRole::Spell(_)
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => return None,
        };
        let card = object.representation.card_like()?;
        // Two cards of one definition can have gained different abilities.
        if crate::state::perpetual::granted_abilities(&object.designations)
            .next()
            .is_some()
        {
            return None;
        }
        if card.copy.is_some() || card.face.face_down.is_some() {
            return None;
        }
        let definition = match &card.substrate {
            CardSubstrate::Components {
                arrangement: ComponentArrangement::Mutated { .. },
                ..
            }
            | CardSubstrate::Token { .. }
            | CardSubstrate::Opaque { .. } => return None,
            CardSubstrate::Components { definition, .. }
            | CardSubstrate::Virtual { definition, .. } => *definition,
        };
        // Permanent/zone-card base values have no chosen-X operand. Keying
        // non-permanents by their RegionId uniquely identifies their zone
        // without repeated region-arena lookups on every library card.
        Some(Self {
            definition,
            face: card.face.face,
            permanent,
            region: (!permanent).then_some(object.location.region),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CachedPrintedSource {
    pub(super) scopes: Scopes,
    pub(super) supplies_from_a_zone: bool,
    pub(super) keyword_changes: (bool, bool, bool),
}

#[derive(Default)]
pub struct PrintedSourceCache {
    entries: FastMap<PrintedSourceKey, CachedPrintedSource>,
}

impl PrintedSourceCache {
    pub(super) fn entry(
        &mut self,
        state: &MagicState,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        id: ObjectId,
        object: &ObjectState,
    ) -> Result<CachedPrintedSource, CharacteristicError> {
        let key = PrintedSourceKey::for_object(object);
        if let Some(value) = key.as_ref().and_then(|key| self.entries.get(key)) {
            if crate::state::verifying_memos() {
                assert_eq!(
                    value.scopes,
                    base_static_contribution_scopes(state, catalog, rules, id)?
                );
                assert_eq!(
                    value.supplies_from_a_zone,
                    super::targets::supplies_from_a_zone(state, catalog, id)
                );
                assert_eq!(
                    value.keyword_changes,
                    super::targets::printed_keyword_changes(state, catalog, id)
                );
            }
            return Ok(*value);
        }
        let value = CachedPrintedSource {
            scopes: base_static_contribution_scopes(state, catalog, rules, id)?,
            supplies_from_a_zone: super::targets::supplies_from_a_zone(state, catalog, id),
            keyword_changes: super::targets::printed_keyword_changes(state, catalog, id),
        };
        if let Some(key) = key {
            self.entries.insert(key, value);
        }
        Ok(value)
    }

    #[cfg(feature = "test-support")]
    pub fn scopes(
        &mut self,
        state: &MagicState,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        id: ObjectId,
        object: &ObjectState,
    ) -> Result<Scopes, CharacteristicError> {
        Ok(self.entry(state, catalog, rules, id, object)?.scopes)
    }

    #[cfg(feature = "test-support")]
    #[must_use]
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }
}
