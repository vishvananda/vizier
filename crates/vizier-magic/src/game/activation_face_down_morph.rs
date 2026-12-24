//! Morph activations of a face-down source.
use super::MagicEngine;

impl MagicEngine {
    pub(super) fn face_down_morph_activated_abilities(
        &self,
        source: vizier_core::ObjectId,
        zone: vizier_content_magic::AbilityZone,
    ) -> Vec<(u32, &vizier_content_magic::AbilityDefinition)> {
        if !super::super::face_down_cast::is_face_down(self, source) {
            return Vec::new();
        }
        let Some(card) = self
            .state
            .objects()
            .get(source)
            .and_then(|object| object.representation.card_like())
        else {
            return Vec::new();
        };
        if card.copy.is_some() {
            return Vec::new();
        }
        let Some(definition) = card.card_definition() else {
            return Vec::new();
        };
        let Some(face) = self.pack.default_face(definition) else {
            return Vec::new();
        };
        face.abilities
            .iter()
            .filter_map(|id| self.pack.catalog().ability(*id))
            .filter(|ability| {
                ability.kind == vizier_content_magic::AbilityKind::Activated
                    && ability.active_zones.zones.contains(&zone)
                    && ability.activation.is_some()
                    && (super::super::morph::is_printed_morph(&self.pack, ability)
                        || ability
                            .programs
                            .resolution
                            .and_then(|program| self.pack.catalog().program(program))
                            .is_some_and(|program| {
                                super::super::program_action::turns_source_face_up(
                                    &program.operations,
                                )
                            }))
            })
            .map(|ability| (ability.ordinal, ability))
            .collect()
    }
}
