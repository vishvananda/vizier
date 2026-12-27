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
        // The abilities the permanent would have face up: those of its copiable
        // values for a copy (rules 707.2 and 702.37e).
        let face_up: Vec<_> = if let Some(copy) = &card.copy {
            super::super::morph::copied_abilities(self, copy).collect()
        } else {
            let Some(face) = card
                .card_definition()
                .and_then(|definition| self.pack.default_face(definition))
            else {
                return Vec::new();
            };
            face.abilities
                .iter()
                .filter_map(|id| self.pack.catalog().ability(*id))
                .collect()
        };
        face_up
            .into_iter()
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
