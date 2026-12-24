use vizier_content_magic::{AbilityDefinition, FaceDefId};

use crate::CardPack;

impl CardPack {
    #[must_use]
    pub(crate) fn spell_ability_definition_for_face(
        &self,
        face: FaceDefId,
    ) -> Option<&AbilityDefinition> {
        let ability = self.face_spell_info(face)?.spell_ability?;
        self.catalog().ability(ability)
    }
}
