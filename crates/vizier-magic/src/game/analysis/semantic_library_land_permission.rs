//! Independent recipient admission of a known library-top land permission.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{CardPack, SemanticReferenceGraph};
use vizier_core::PlayerId;
impl SemanticReferenceGraph {
    pub(crate) fn library_land_definition_allowed(
        &self,
        pack: &CardPack,
        owner: PlayerId,
        definition: vizier_content_magic::CardDefId,
        back: bool,
    ) -> bool {
        let catalog = pack.catalog();
        let Some(land) = pack.land_type() else {
            return false;
        };
        let face = if back {
            pack.cast_back_face(definition)
                .and_then(|id| catalog.face(id))
        } else {
            pack.default_face(definition)
        };
        if face.is_none_or(|face| !face.type_line.card_types.contains(&land)) {
            return false;
        }
        self.battlefield
            .iter()
            .filter(|row| {
                row.characteristics.controller == Some(owner)
                    && row.permanent.as_ref().is_some_and(|p| !p.phased_out)
            })
            .flat_map(|row| &row.characteristics.abilities)
            .filter_map(|id| catalog.ability(*id))
            .flat_map(|ability| &ability.programs.continuous)
            .filter_map(|id| catalog.program(*id))
            .filter_map(|program| {
                vizier_content_magic::decode_static_library_top_permission(program).ok()
            })
            .any(|permission| match permission {
                vizier_content_magic::StaticLibraryTopPermission::PlayTypes { types, .. } => {
                    types & u32::from(vizier_content_magic::PermanentType::Land.runtime_bit()) != 0
                }
                vizier_content_magic::StaticLibraryTopPermission::Look
                | vizier_content_magic::StaticLibraryTopPermission::Reveal
                | vizier_content_magic::StaticLibraryTopPermission::CastSubtype(_) => false,
            })
            || crate::game::play_permission::recipient_allows(
                self,
                pack,
                owner,
                Some(definition),
                vizier_rules::PlayZone::LibraryTop,
                back,
                true,
                (!back)
                    .then(|| pack.default_face(definition))
                    .flatten()
                    .and_then(|face| {
                        crate::game::recipient_zone_card::values(
                            self,
                            pack,
                            owner,
                            vizier_content_magic::StaticZones::LIBRARY,
                            face.id,
                        )
                    })
                    .as_ref(),
            )
    }
}
