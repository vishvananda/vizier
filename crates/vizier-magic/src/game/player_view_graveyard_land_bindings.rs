//! Admit a graveyard land offer using the recipient's public static abilities.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{CardPack, SemanticReferenceGraph};
use vizier_content_magic::{
    CardDefId, StaticLandPlayPermission, decode_static_land_play_permission,
};
use vizier_core::PlayerId;

pub(super) fn allows(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
    player: PlayerId,
    definition: Option<CardDefId>,
    back: bool,
    shown: &crate::state::CurrentCharacteristics,
) -> bool {
    let face = definition.and_then(|definition| {
        if back {
            pack.cast_back_face(definition)
                .and_then(|id| pack.catalog().face(id))
        } else {
            pack.default_face(definition)
        }
    });
    if face.is_none_or(|face| {
        pack.land_type()
            .is_none_or(|land| !face.type_line.card_types.contains(&land))
    }) {
        return false;
    }
    graph
        .battlefield
        .iter()
        .filter(|row| {
            row.characteristics.controller == Some(player)
                && row
                    .permanent
                    .as_ref()
                    .is_some_and(|permanent| !permanent.phased_out)
        })
        .flat_map(|row| &row.characteristics.abilities)
        .filter_map(|id| pack.catalog().ability(*id))
        .flat_map(|ability| &ability.programs.continuous)
        .filter_map(|id| pack.catalog().program(*id))
        .filter_map(|program| decode_static_land_play_permission(program).ok())
        .any(|permission| match permission {
            StaticLandPlayPermission::FromGraveyard => true,
            StaticLandPlayPermission::Additional(_)
            | StaticLandPlayPermission::EachPlayerAdditional(_)
            | StaticLandPlayPermission::Unlimited => false,
        })
        || crate::game::play_permission::recipient_allows(
            graph,
            pack,
            player,
            definition,
            vizier_rules::PlayZone::Graveyard,
            back,
            true,
            Some(shown),
        )
}
