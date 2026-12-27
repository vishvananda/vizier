use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityTrait, CardDefId, FaceDefId, Layout, TriggerEventKind,
};

use super::CardPack;

impl CardPack {
    pub(crate) fn trigger_definitions_for_face(
        &self,
        id: CardDefId,
        face: Option<FaceDefId>,
        event: TriggerEventKind,
    ) -> Vec<&AbilityDefinition> {
        face.map_or_else(|| self.abilities(id), |face| self.abilities_of_face(face))
            .into_iter()
            .filter(|ability| {
                ability.kind == AbilityKind::Triggered
                    && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                    && ability
                        .trigger
                        .as_ref()
                        .is_some_and(|trigger| trigger.observes(event))
                    && ability.programs.resolution.is_some()
            })
            .collect()
    }
    pub(crate) fn modal_back_face(&self, id: CardDefId) -> Option<FaceDefId> {
        let card = self.catalog.card(id)?;
        if card.layout == Layout::ModalDfc && card.faces.len() == 2 {
            Some(card.faces[1])
        } else {
            None
        }
    }

    pub(crate) fn can_cast_face_at_instant_speed(&self, id: FaceDefId) -> bool {
        let Some(face) = self.catalog.face(id) else {
            return false;
        };
        self.iter_abilities_of_face(id)
            .any(|a| self.has_cleanup_flash(a))
            || self
                .core_types
                .instant
                .is_some_and(|instant| face.type_line.card_types.contains(&instant))
            || (!face.keywords.is_empty()
                && self
                    .catalog
                    .registries
                    .keywords
                    .id_for("Flash")
                    .is_some_and(|flash| face.keywords.contains(&flash)))
    }

    pub(crate) fn spell_ability_of_face(&self, id: FaceDefId) -> Option<&AbilityDefinition> {
        self.iter_abilities_of_face(id).find(|ability| {
            ability.kind == AbilityKind::Spell
                && ability.traits.contains(&AbilityTrait::SpellAbility)
                && ability.programs.resolution.is_some()
        })
    }

    pub(crate) fn aura_spell_ability_of_face(&self, id: FaceDefId) -> Option<&AbilityDefinition> {
        self.iter_abilities_of_face(id).find(|ability| {
            ability.kind == AbilityKind::Spell
                && ability.traits.contains(&AbilityTrait::AuraSpell)
                && ability.targets.len() == 1
        })
    }

    pub(crate) fn is_permanent_face(&self, id: FaceDefId) -> bool {
        self.catalog
            .face(id)
            .is_some_and(|face| self.has_permanent_type(&face.type_line))
    }

    pub(crate) fn has_permanent_type(&self, type_line: &vizier_content_magic::TypeLine) -> bool {
        self.core_types
            .permanent
            .iter()
            .flatten()
            .any(|kind| type_line.card_types.contains(kind))
    }

    pub(crate) fn is_aura_face(&self, id: FaceDefId) -> bool {
        let Some(aura) = self.aura_subtype() else {
            return false;
        };
        self.catalog
            .face(id)
            .is_some_and(|face| face.type_line.subtypes.contains(&aura))
    }

    pub(crate) fn iter_abilities_of_face(
        &self,
        id: FaceDefId,
    ) -> impl Iterator<Item = &AbilityDefinition> {
        self.catalog
            .face(id)
            .into_iter()
            .flat_map(|face| face.abilities.iter())
            .filter_map(|ability| self.catalog.ability(*ability))
    }

    pub(crate) fn abilities_of_face(&self, id: FaceDefId) -> Vec<&AbilityDefinition> {
        self.iter_abilities_of_face(id).collect()
    }

    pub(crate) fn face_enters_tapped(&self, id: FaceDefId) -> bool {
        self.iter_abilities_of_face(id)
            .any(|ability| self.always_enters_tapped(ability))
    }

    pub(crate) fn face_entry_tap_conditions(
        &self,
        id: FaceDefId,
    ) -> impl Iterator<Item = vizier_content_magic::ProgramId> + '_ {
        self.iter_abilities_of_face(id)
            .filter_map(|ability| self.entry_tap_condition(ability))
    }

    pub(crate) fn face_entry_tap_exceptions(
        &self,
        id: FaceDefId,
    ) -> impl Iterator<Item = vizier_content_magic::EntryTapException> + '_ {
        self.catalog
            .face(id)
            .into_iter()
            .flat_map(|face| face.abilities.iter())
            .filter_map(|id| self.catalog.ability(*id))
            .filter_map(|ability| self.entry_tap_exception(ability))
    }

    #[must_use]
    pub fn is_land_face(&self, id: FaceDefId) -> bool {
        self.catalog.face(id).is_some_and(|face| {
            self.core_types
                .land
                .is_some_and(|land| face.type_line.card_types.contains(&land))
        })
    }
}
