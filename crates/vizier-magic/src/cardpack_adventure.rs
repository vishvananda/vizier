use vizier_content_magic::{AbilityDefinition, AbilityKind, AbilityTrait, FaceDefId};

use crate::CardPack;

impl CardPack {
    #[must_use]
    pub(crate) fn spell_ability_definition_for_face(
        &self,
        face: FaceDefId,
    ) -> Option<&AbilityDefinition> {
        let catalog = self.catalog();
        catalog
            .face(face)?
            .abilities
            .iter()
            .filter_map(|id| catalog.ability(*id))
            .find(|ability| {
                ability.kind == AbilityKind::Spell
                    && ability.traits.contains(&AbilityTrait::SpellAbility)
                    && ability.programs.resolution.is_some()
            })
    }
}
